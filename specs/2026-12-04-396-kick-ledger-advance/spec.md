# Spec: Watcher-lane kick ledger advances on successful synthesis (#396)

**Status:** Draft
**Branch:** `lane/396-kick-ledger-advance`
**Issue:** #396 — watcher-lane deposit rows stay `queued_watcher` forever after
a successful synthesis.
**Ruling:** owner-ruled a bug (D11, `docs/ROADMAP.md` Step 2 gate): the
deposit ledger advances on successful synthesis. The owner directed this lane
to proceed through implementation and bring the merge ask.

## 1. Problem

When a deposit kick loses the vault-lock race to a running watcher, the kick
records `queued_watcher` and the pipeline worker owns the deposit's outcome
(`src-tauri/src/wisdom_deposit.rs:692-717`). The worker's failure arm honors
that ownership: a typed `SynthesisFailure` flips the row to `failed` via
`mark_watcher_lane_synthesis_failed`
(`src-tauri/src/wisdom_deposit.rs:632-667`, called from
`src-tauri/src/pipeline/mod.rs:358-377`). The worker's success arm does
nothing. A deposit that synthesizes fully — the librarian stamps
`documents.synth_hash` (`src-tauri/src/librarian/synthesis.rs:1566`) — keeps
its ledger row at `queued_watcher` forever. The crash-honesty ledger then says
"queued" for a deposit that succeeded. Live evidence: two rows on the
2026-11-26 ledger check (#396 issue body), one post-#323.

INTENT rule 3 (honest answers) is violated by the ledger itself. This is the
same class of dishonesty #298 fixed for the kick-owned lane; the watcher lane
kept the gap as a #298 non-goal
(`specs/2026-11-09-deposit-kick-honest-failure/spec.md` §3) and now gets its
own fix.

## 2. Root cause

`src-tauri/src/pipeline/mod.rs:337-386` matches `generate_summary` in two
arms:

- `Err` arm: flips the ledger to `failed` for `SynthesisFailure` (#325),
  journals other errors.
- `Ok` arm: falls through. No ledger write exists for success. The librarian
  stamps the watermark internally, so the ledger never hears about it.

## 3. Decisions

**D1 — mirror the failure arm on success.** The `Ok` arm calls a new
`mark_watcher_lane_synthesis_succeeded(conn, vault_root, doc_path)` in
`src-tauri/src/wisdom_deposit.rs`. It flips the row to `ingested` with
`error = NULL`, guarded exactly like the failure flip: only while the row
still reads `queued_watcher`, matched through `deposit_doc_key_forms` so
canonical and virtual root spellings both fire. Non-deposit documents match
no ledger row and update 0 rows, so the call is safe for every pipeline file.

The two flips share one helper. The failure wrapper passes
`("failed", Some(reason))`; the success wrapper passes `("ingested", None)`.
The `WHERE state = 'queued_watcher'` guard is part of the shared SQL, so a
newer kick's state (`pending` from a re-deposit) can never be clobbered by
either arm.

**D2 — any `Ok(())` is success.** Zero-proposal synthesis returns `Ok(())`
and stamps the watermark (#298 D4 pins this as a real success). It advances
the ledger to `ingested` too, same as the kick-owned lane reports it.

**D3 — no new state, no migration.** The CHECK vocabulary
(`pending|chunked|ingested|failed|no_ingest_host|queued_watcher`,
`src-tauri/src/db/connection.rs:793-800`) already contains `ingested`. The
spec adds no state and no migration.

**D4 — document `queued_watcher` as transient.** The
`wisdom_deposit_status` tool description
(`src-tauri/src/mcp_server.rs:275`) gains one sentence: `queued_watcher` is
transient — the watcher-lane worker advances the row to `ingested` on
success or `failed` on synthesis failure. The module doc on
`mark_watcher_lane_synthesis_failed` (`wisdom_deposit.rs:618-631`) is
reworded to describe the pair (the failure path is no longer the only
worker-owned outcome).

## 4. Non-goals

- Not changing the kick-owned lane (`run_kick_with`'s own success path).
- Not changing the failure path beyond the shared-helper refactor; its
  behavior and tests stay identical.
- Not adding replication for `deposit_kick_state`: the ledger is brain-local
  by design (§7 confirms no outbox surface carries it).
- Not touching `ct librarian run` recovery behavior.

## 5. Rejected alternatives

- **New ledger state `synthesized`** — a CHECK-constraint change and
  migration for zero information gain over `ingested`.
- **Advance from `synthesis.rs` at the watermark write** — synthesis is
  document-generic and has no deposit context; only the worker layer knows
  the vault root needed for the ledger key match (#325 review).
- **Advance from `ct librarian run`** — the run is a recovery path; the
  watcher-lane worker owns the outcome by #325's contract. Duplicating the
  write there risks double-write races against the worker for no gain.

## 6. Files touched

- `src-tauri/src/wisdom_deposit.rs` — shared flip helper, success wrapper,
  reworded module docs, unit tests.
- `src-tauri/src/pipeline/mod.rs` — `Ok` arm calls the success wrapper.
- `src-tauri/src/mcp_server.rs` — tool description sentence.
- Tests live in `src-tauri/src/wisdom_deposit.rs` `#[cfg(test)]`, mirroring
  the existing watcher-lane flip tests at `:4019-4114`.

## 7. Test plan

1. **RED→GREEN:** a `queued_watcher` row plus a successful
   `generate_summary` in the worker lane ends `ingested` with `error = NULL`;
   `deposit_status_row` reports `state: ingested`.
2. **Clobber pins:** the flip does not touch a row that a re-deposit moved to
   `pending`; the failure flip keeps its existing pin (rows flip only from
   `queued_watcher`).
3. **0-row pin:** a non-deposit document's success updates 0 rows.
4. **D2 pin:** valid-but-zero-proposals output advances the row to
   `ingested` (mirrors the #298 D4 pin, watcher-lane form).
5. Suites stay green: `cargo --manifest-path src-tauri/Cargo.toml test --lib
   --features test-utils`, plus `librarian_evidence_e2e` and the
   `wisdom_deposit`/`pipeline` integration suites.

## 8. Two-machine benchmark (D11 requirement)

D11 rules the ledger change runs INTENT's two-machine test (INTENT quality
bar: only the ingesting machine retires a fact; ingesting the same file
twice creates no duplicates). Verification on scratch brains with real
embeddings:

1. Two scratch brains, one shared vault file deposited to both. Ingest both.
   Assert no duplicate facts and that retire authority stays with the
   ingesting machine.
2. Assert `deposit_kick_state` is brain-local: grep the outbox and sync
   surfaces for the table name; record the negative result in the PR.
3. Results land in the spec's Errata section (the durable home), never in
   the transient ledger.

## 9. Risks

- The success arm now writes the ledger on every pipeline file pass. The
  key-match probe is the same shape the failure arm has shipped since #325;
  the single root resolution is reused. Cost is one indexed lookup per
  synthesized document.
- A crash between watermark stamp and ledger flip still leaves
  `queued_watcher`; that window is one statement wide and no worse than the
  status quo — the ledger stays crash-honest to the write it observed.
