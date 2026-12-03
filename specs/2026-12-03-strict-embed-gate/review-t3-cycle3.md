# T3 cycle 3 (delta over rev 2→3) — findings and controller dispositions

Reviewer: opus/low delta, session 764bc56a-a483-4b55-be7c-fd912b06f5a3, $0.33 of $2 cap, 4 turns.
Verdict: REQUEST CHANGES. Adjudication: **both findings + the nit REAL** (premises verified in-tree); folded in rev 4.

## Dispositions

- **Finding 1 (REAL — verified `lib.rs:5321-5330`: `Some(handle) => !handle.is_finished()`, never reads DATABASE_URL).** The M1 fold DID rest on a false premise. W8.4 item 3 rewritten: `outbox_is_configured` requires a SEMANTIC CHANGE — it keys on the outbox config (configured `DATABASE_URL`) + privacy mode, not handle liveness. New AC8.6 states the config-keyed rule; the startup and live-flip failure modes are named.
- **Finding 2 (REAL — verified `outbox/postgres.rs:130-133`: plain `OutboxWorkerHandle` return; `postgres.rs:235`: the task error path emits).** W8.4 item 1 rewritten: `spawn_postgres_worker` signature changes to `Option<OutboxWorkerHandle>`; Strict returns `None` before task spawn (so the emitting error path never runs); caller updates named (startup stores None, switch_vault skips, `start_outbox_worker` returns a defined typed gated response — not silent success). New AC8.7.
- **Nit (REAL — verified `lib.rs:2564`, `:5315` emit unconditionally).** New W8.4 item 4: the flip's stop cancels the handle directly WITHOUT the emit; the emitting stop paths are named as must-not-reuse.

Prior-round findings re-adjudicated by the reviewer: n1, n3, n4, n5 FIXED; M2, M3, M4, M5, M6 FIXED as written; B1, n2 fixed in text but dependent on finding 1 — now resolved by the W8.4 item 3 rewrite.

## Changed text since your last review (rev 3 → rev 4)

- W8.4 item 1 (signature change paragraph — NEW text).
- W8.4 item 3 (rewritten: config-keyed `outbox_is_configured`).
- W8.4 item 4 (NEW: non-emitting live stop path).
- W8.4 items 5-7 (renumbered only).
- AC8.6 (rewritten), AC8.7 (NEW).
- Front-matter status line (rev 4).
