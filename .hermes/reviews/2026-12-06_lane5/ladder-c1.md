# Ladder cycle 1 — T3 Opus (claude-opus-5-5, fresh ctx, 6 turns, $0.39)
# Scope: delta 65f5567b..ee6b3772 + r1 dispositions. VERDICT: APPROVE (0 blocking).
# N1/N2/N3 non-blocking carry-forwards -> folded into T2+T3 child dispatch.

VERDICT: APPROVE

**Ladder cycle 1, T3 Opus, delta `65f5567b..ee6b3772`**

All five accepted findings are folded as their dispositions describe, and I found no regression. The fold's only new logic is the column-index bookkeeping and the `source_type` probe, and both are correct. I list three non-blocking items below (N1–N3) so the record is accurate. None of them needs another cycle. I did not run cargo (read-only brief), so the claims that tests pass rest on reading the code, not on running it.

## Fold verification

**1. F1 (MAJOR in r1): VERIFIED, APPROVE.**
- `VALID_TO_ARM_CLAUSE` (`src-tauri/src/wisdom_match.rs:894-895`) is now the only copy of the clause. `temporal_arms_sql` uses it (`:955`) and so does `wisdom_kind.rs:200-203` (`NOT ({})`).
- The text is the same as before the fold. The old arm used a `\` line continuation, which collapses to `OR (typeof…`, and that matches the constant. The full-WHERE snapshot tests at `wisdom_match.rs:5210-5234` still assert the expanded text, so the refactor is pinned.
- The old hand-typed copy in `wisdom_kind.rs` is gone. I grepped and found no `valid_to IS NULL` text left in that file.
- Making it `pub(crate)` rather than `pub` (like `SUPERSEDED_ARM_CLAUSE`) is fine, because the only user is inside the crate.

**2. F2 (MINOR): VERIFIED, and the adaptation is APPROVED.**
- `FORGOTTEN_EVENT_EXISTS_SQL` and `LIVE_EVENT_EXISTS_SQL` are at `wisdom_match.rs:901,907`.
- The C4 flag is now `{FORGOTTEN_EVENT_EXISTS_SQL} AND NOT {LIVE_EVENT_EXISTS_SQL}` (`wisdom_kind.rs:215-217`). That has the same meaning as the old retyped `EXISTS … AND NOT EXISTS …`.
- `FORGOTTEN_ENTRY_ARM_SQL` is unchanged. After the `\` continuations collapse, its subqueries read `EXISTS (SELECT 1 FROM llm_wiki_events fe WHERE fe.related_entry_id = e.id AND fe.forgotten_at IS NOT NULL)` and the matching `le` subquery, which are exactly the constants. So the containment test (`wisdom_match.rs:5751-5754`) will pass.
- **On the adaptation:** the finding wanted any drift between the arm and C4 to fail a test. A containment check does that. Any edit to either constant, or to either subquery inside the arm, breaks `contains`. The arm can still gain clauses outside the subqueries, but those do not affect C4. It also matches the disposition's own fallback, option (b). The finding's intent is met.
- **Record nit, not code:** the dispositions table says `FORGOTTEN_ENTRY_ARM_SQL` was "rebuilt via `concat!` byte-identical". It was not; the literal is untouched and pinned by the test, as the brief and the code comment (`:980-986`) correctly say. Fix that row at the next ledger touch.

**3. F3 (MINOR): VERIFIED, APPROVE, with N1 and N2 below.**
- The indices cannot get out of step. The base SELECT has three columns (0–2), and `col` starts at 3. Each of the five branches (okf, source, superseded, expired, forgotten) pushes exactly one comma-led expression, either the real column/flag or `NULL`/`0`, and then increments `col` once. That gives 3, 4, 5, 6, 7.
- The `r.get(col_*)` reads (`wisdom_kind.rs:238-244`) use the captured values.
- On a degraded shape, `NULL` read into `Option<String>` comes back as `None`, and `0` read into `i64` comes back as `0`. Both are correct.
- The `has_okf_type` check that r1 found dead is now live, because the SELECT itself is conditional.
- **The probe:** it is one extra `PRAGMA table_info` per classify call, on a manual operator verb with at most 50 ids, run once and not per row. It is read-only and propagates errors (fails closed). That is acceptable in the classify path.

**4. F4 (MINOR): VERIFIED, APPROVE.**
- The `RED STUBS` comment is gone. `validate_target` now has an accurate doc comment (`:58-60`).
- The RED narrative is gone from the module doc. Its replacement (`:4-6`) describes the module's invariants.

**5. F5 (MINOR): VERIFIED, APPROVE, with N3 below.**
- `db_unchanged_and_clear_classification` now looks rows up by id (`:829-852`).
- `classify_pre_db_validation_precedes_any_db_read` (`:859-870`) uses a bare in-memory connection. The order in `classify` is cap, then `validate_target`, then empty check, then DB, so `"Fact"` gets the "kind must be one of" error and not a SQL error.
- `row_with_forgotten_and_live_event_is_eligible` (`:873-891`) covers the `NOT EXISTS` half of C4.

## Non-blocking items (carry forward, no further cycle needed)

**N1. NIT: a comment claims something false.** `src-tauri/src/wisdom_kind.rs:158-160`
- The comment says the `source_type` probe "rides the same column snapshot `temporal_columns_shape_only` already takes". It does not. `:161` calls `existing_columns` a second time, so there are two separate PRAGMA reads.
- This causes no bug: classify runs no DDL in between, and every flag fails closed.
- **Fix (optional, T2 or later):** take one snapshot. Either use `entry_recall_arms(conn)?` (`wisdom_match.rs:526`), which already returns `has_source_type` and the temporal flags from one snapshot, or reword the comment to say "a second probe of the same table".

**N2. MINOR (carry-forward): the degraded-shape path has no test.** `wisdom_kind.rs:173-186`
- r1 F3 asked for "a test on a degraded shape, or document why". The fold added the `NULL` branches, which are the only new logic, but no test covers them.
- I checked the indices by reading the code and they are correct, so this does not block.
- **Fix:** add one test that creates a minimal `llm_wiki_entries` (id, entity_id, deleted_at only), with no `llm_wiki_events` table, and asserts that classify returns `Eligible` with `okf_type`/`source_type` `None` and every flag false. Fold it into T2's first commit.

**N3. NIT: the cap test does not prove its name.** `wisdom_kind.rs:894-902`
- `run_level_refusal_over_cap_happens_before_db_read` still runs against a seeded schema, so it does not show the cap check comes before any DB read. The disposition's "2 pre-DB coverage gaps" closed only the validation half.
- **Fix:** swap in `Connection::open_in_memory()`, a one-line change. The test should still pass, because the cap check is the first statement in `classify`.

**Carried from r1:** F6 (duplicate ids count twice against the cap) stays deferred to T2's brief, as the dispositions say. Nothing in this fold changes it.

**Ladder result:** cycle 1 APPROVES T1. The ladder can move on to T4 Fable or to T2, as the controller decides.