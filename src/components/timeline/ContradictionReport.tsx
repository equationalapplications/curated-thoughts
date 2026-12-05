import { useCallback, useEffect, useRef, useState } from "react";
import {
  contradictionReport,
  retireOlderFact,
  reverseContradiction,
  type ContradictionRow,
} from "../../lib/tauri";

const VERDICT_LABELS: Record<ContradictionRow["verdict"], string> = {
  retire: "Replaced",
  keep_both: "Open conflict",
  route: "Sent to you",
  no_target: "Nothing to replace",
  already_replaced: "Already replaced",
  reversed: "Reversed",
};

const DAY_MS = 86_400_000;
/** The backend's default page size. */
const PAGE_SIZE = 200;

/**
 * The contradiction report (#346 W8.2): what was replaced and which conflicts
 * are open, newest first. Nothing here waits for the person; they can reverse
 * a replacement or retire the older fact of an open conflict.
 */
export function ContradictionReport() {
  const [rows, setRows] = useState<ContradictionRow[] | null>(null);
  const [days, setDays] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [more, setMore] = useState(false);
  const [loadingOlder, setLoadingOlder] = useState(false);
  // What the person is looking at now, and the newest read of it: a read
  // that outlives its filter must neither use it nor overwrite the rows.
  const view = useRef({ days, pages: 1 });
  const latest = useRef(0);

  /** One page of the current filter, starting after `last`. */
  const readPage = useCallback(async (last?: ContradictionRow) => {
    const { days } = view.current;
    const next = await contradictionReport({
      limit: PAGE_SIZE,
      ...(days === null ? {} : { since_ms: Date.now() - days * DAY_MS }),
      ...(last && { before_ms: last.created_at, before_id: last.id }),
    });
    return Array.isArray(next) ? next : [];
  }, []);

  /** Re-read every page on screen: the filter or the log changed. */
  const refresh = useCallback(async () => {
    const request = ++latest.current;
    const { pages } = view.current;
    try {
      let all: ContradictionRow[] = [];
      let full = false;
      for (let page = 0; page < pages; page += 1) {
        const batch = await readPage(all[all.length - 1]);
        all = all.concat(batch);
        full = batch.length === PAGE_SIZE;
        if (!full) break;
      }
      if (request !== latest.current) return;
      setRows(all);
      setMore(full);
      setLoadError(null);
    } catch (err) {
      if (request !== latest.current) return;
      // Rows already shown stay; a first read that failed shows none.
      setRows((shown) => shown ?? []);
      setLoadError(String(err));
    }
  }, [readPage]);

  /** Append the next page; the pages already shown are not read again. */
  async function loadOlder() {
    const request = ++latest.current;
    setLoadingOlder(true);
    try {
      const batch = await readPage(rows?.[rows.length - 1]);
      if (request !== latest.current) return;
      view.current.pages += 1;
      setRows((shown) => (shown ?? []).concat(batch));
      setMore(batch.length === PAGE_SIZE);
      setLoadError(null);
    } catch (err) {
      if (request !== latest.current) return;
      setLoadError(String(err));
    } finally {
      setLoadingOlder(false);
    }
  }

  useEffect(() => {
    view.current = { days, pages: 1 };
    void refresh();
  }, [days, refresh]);

  async function act(command: (logId: string) => Promise<void>, logId: string) {
    setBusy(true);
    setError(null);
    try {
      await command(logId);
    } catch (err) {
      setError(String(err));
    } finally {
      await refresh();
      setBusy(false);
    }
  }

  return (
    <section aria-label="Contradiction report">
      <label>
        Show{" "}
        <select
          value={days ?? ""}
          onChange={(e) => {
            setDays(e.target.value ? Number(e.target.value) : null);
            // Another filter's rows must not stand in for this one's.
            setRows(null);
            setMore(false);
          }}
        >
          <option value="">all time</option>
          <option value="7">last 7 days</option>
          <option value="30">last 30 days</option>
        </select>
      </label>

      {[loadError, error].map(
        (message, i) =>
          message && (
            <p key={i} role="alert" className="error-banner">
              {message}
            </p>
          ),
      )}

      {rows === null ? (
        <p className="queue-empty">Loading…</p>
      ) : rows.length === 0 ? (
        <p className="queue-empty">No contradictions recorded.</p>
      ) : (
        <ul className="queue-rows">
          {rows.map((row) => (
            <li key={row.id} className="queue-row">
              <div className="queue-row-main">
                <div className="queue-row-meta">
                  <span className="queue-row-provenance">
                    {VERDICT_LABELS[row.verdict]}
                  </span>
                  <span>{row.reason.replaceAll("_", " ")}</span>
                  <time>{new Date(row.created_at).toLocaleString()}</time>
                  {row.proposal_id && row.verdict === "route" && (
                    <span>Proposal: {row.proposal_status ?? "gone"}</span>
                  )}
                </div>
                <h3 className="queue-row-title">
                  {row.target_title ?? row.target_id}
                </h3>
                {row.incoming_id && (
                  <p className="queue-row-body">
                    ↳ {row.incoming_title ?? row.incoming_id}
                  </p>
                )}
              </div>
              <div className="queue-row-actions">
                {row.can_reverse && (
                  <button
                    disabled={busy}
                    onClick={() => void act(reverseContradiction, row.id)}
                  >
                    Reverse
                  </button>
                )}
                {row.can_retire_older && (
                  <button
                    disabled={busy}
                    onClick={() => void act(retireOlderFact, row.id)}
                  >
                    Retire the older fact
                  </button>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}

      {more && (
        <button
          disabled={busy || loadingOlder}
          onClick={() => void loadOlder()}
        >
          Load older
        </button>
      )}
    </section>
  );
}
