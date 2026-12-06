# Ladder cycle 5 — T3 Opus (claude-opus-5-5, fresh ctx, 9 turns, $0.37)
# Scope: delta 8bd26505..cfc94063 (C4-fold). VERDICT: APPROVE.
# F1-F4 all verified fixed (discrimination receipt confirmed; F2 exercises the real
# rename path; F3 trigger fires on the audit leg, error context proves the leg;
# F4 allow-list covers exactly the paths present, cut sound, grouped-import edge
# handled). T5 CLOSED.

Checks are done. Every finding verifies, so the verdict is APPROVE.

VERDICT: APPROVE

Ladder cycle 5 covers delta `8bd26505..cfc94063` on `lane5-kind-tagging`. It is test-only: 4 files, +315/−14. The two `src/` edits sit inside `#[cfg(test)]` blocks. I read the cycle-4 verdict, the fold report and the full diff, and checked them against the production code. I ran no cargo.

## Required findings

**F1 (MAJOR) — fixed.**
- `tools/tests/ct_kind_set_reads.rs` now gives the untyped peer `fact_repo2` a `created_at` of 200 instead of 100. The tiebreak is tier, then `created_at` newest first, then id. So before the retag the untyped peer really does win.
- Before the retag, the test asserts the peer sorts ahead of `fact_repo`. After the retag, it asserts `fact_repo` sorts ahead of the peer. That is a real order flip, not just a presence check. Each check reads a fresh `ct wisdom brief --json`.
- The fold author removed the bump for one run and the test failed at the pre-retag check (`untyped at 1, fact_repo at 0`), as expected. That run shows the fixture discriminates, and that the `brain_db()` update reaches the database the CLI reads.
- Only the brief leg checks order. Recall has no tier ordering, so its leg rightly checks only `kind: rule`. The `lesson`→`trap` test has no ordering check, so it needs no change.

**F2 — fixed.**
- `rename_payload_keeps_builder_usage_fields_null_and_zero` in `src-tauri/src/db/areas_rename.rs` seeds `last_accessed_at = 555` and `access_count = 7`.
- It calls the real `areas_rename(&conn, &cfg, "ent-hub", "old", "new", true)`; the last argument is `execute` (`areas_rename.rs:77`). There is no mock. The call goes through the production `wiki_fact_outbox_payload` (`:259`) and `push_entries_outbox`.
- It asserts exactly one outbox Update, with `last_accessed_at` null and `access_count` 0. That is the pin spec item 11 asked for. If the shared builder ever starts reading stored usage, this test fails.

**F3 — fixed.**
- The trigger is `BEFORE INSERT ON curated_agent_log` with `RAISE(ABORT, …)` and no WHEN clause. Any insert into that table fires it, so client and tool values don't affect it.
- The audit leg is the only writer to that table on this path: `log_agent_access_checked_with_summary(…).context("kind set audit insert")` at `kind_retag.rs:312-320`. It runs after the UPDATE and the outbox push. A failure earlier in the run would surface a different context.
- The test asserts that `err.contains("audit insert")`, which proves the audit leg is what failed. It also asserts `okf_type` is still `None`, 0 outbox Updates and 0 audit rows. So the column change and the outbox rows are shown to roll back.

**F4 — fixed.**
- **Paths in the code:** I listed every `crate::` path before the first `#[cfg(test)]` in each file (`kind_retag.rs:354`, `wisdom_kind.rs:283`). In `kind_retag.rs`: `db::areas_rename` (doc link at `:4`), `db::commit`, `db::outbox_format`, `db::proposals_review` and `wisdom_kind`. In `wisdom_kind.rs`: `wisdom_match` only.
- **Coverage:** the allow-list has exactly these six entries, no more and no fewer.
- **Cut:** still sound. The split at the first `#[cfg(test)]` cuts off no production code.
- **Grouped imports:** the scanner stops at `{`. A grouped import like `use crate::{librarian, …}` reduces to `crate`, which matches no allowed entry and fails.
- **Banned tokens:** kept, and extended with `librarian::`, `embedder::`, `embed_scheme` and `embed_sweep`. These cover a `super::super::librarian::` route too.

## Optional findings (both addressed)

**F5 — accepted.**
- `untouched_tables_full_row_snapshot` seeds one `queue_denials` row. It compares full `SELECT * … ORDER BY 1` rows: denials must be byte-identical, and the entry row may change only in `okf_type` and `updated_at`.
- Matching that exact two-column list makes the check strict in both directions.

**F6 — accepted, including the deviation.**
- The refused row is `user_stated`, with one forgotten event and no live one.
- With `execute=false`, `kind_retag` returns `Ok` with `refused=[("stated-1","forgotten")]` and writes nothing. That matches the code: refusals become errors only on the execute path.
- With `execute=true`, it returns an all-or-nothing error naming `stated-1: forgotten`.
- Both modes assert 0 outbox rows, 0 audit rows, and both rows' kinds unchanged.

## Can any new test never fail?

None found.
- F1 has a recorded failing run.
- F2 fails if the shared builder or the rename path changes the usage fields.
- F3 fails if the rollback breaks or the error context changes.
- The F4 allow-list fails on any new `crate::` path.
- F5 fails on any extra changed column or any change to the denial row.
- F6 fails if the dry run writes anything or the execute run doesn't refuse.

## Residual items (non-blocking)

1. The F4 scan looks only at `crate::` paths. A future `super::`/`self::` route to a sibling `db` module that isn't a model module would get past both the allow-list and the banned tokens. No such path exists today.
2. In F6's `execute=true` pass the dry run runs first, on the same connection. It is harmless, but the second iteration repeats the first iteration's dry checks.
3. In F5 the denial row matches the fact only through `document_path`. That is enough for the "rows left alone" contract.

F1–F4 are all fixed, which meets cycle 4's exit condition. The verdict is APPROVE.