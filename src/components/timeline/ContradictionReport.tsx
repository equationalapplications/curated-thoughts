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
  const [pages, setPages] = useState(1);
  const [more, setMore] = useState(false);
  // What the person is looking at now, and the newest read of it: a reload
  // that outlives its filter must neither use it nor overwrite the rows.
  const view = useRef({ days, pages });
  const latest = useRef(0);

  const refresh = useCallback(async () => {
    const request = ++latest.current;
    const { days, pages } = view.current;
    const filter =
      days === null ? {} : { since_ms: Date.now() - days * DAY_MS };
    try {
      let all: ContradictionRow[] = [];
      let cursor: { before_ms?: number; before_id?: string } = {};
      let full = false;
      for (let page = 0; page < pages; page += 1) {
        const next = await contradictionReport({ ...filter, ...cursor });
        const batch = Array.isArray(next) ? next : [];
        all = all.concat(batch);
        full = batch.length === PAGE_SIZE;
        if (!full) break;
        const last = batch[batch.length - 1];
        cursor = { before_ms: last.created_at, before_id: last.id };
      }
      if (request !== latest.current) return;
      setRows(all);
      setMore(full);
      setLoadError(null);
    } catch (err) {
      if (request !== latest.current) return;
      setRows([]);
      setMore(false);
      setLoadError(String(err));
    }
  }, []);

  useEffect(() => {
    view.current = { days, pages };
    void refresh();
  }, [days, pages, refresh]);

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
            setPages(1);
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
        <button disabled={busy} onClick={() => setPages((n) => n + 1)}>
          Load older
        </button>
      )}
    </section>
  );
}
