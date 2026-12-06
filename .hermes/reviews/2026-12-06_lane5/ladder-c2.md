# Ladder cycle 2 — T3 Opus (claude-opus-5-5, fresh ctx, 13 turns, $0.85)
# Scope: delta 71f8081c..e0c3ad74 (T2+T3). VERDICT: APPROVE (0 blocking).
# D1-D5 all ACCEPT. Findings 1-3 MINOR + 4 NITs -> fold child before PR leaves draft.

VERDICT: APPROVE

**Ladder cycle 2: T2+T3, delta `71f8081c..e0c3ad74`.** This was a read-only review; I did not run cargo. The transactional write path is correct, and I found no blocking issues. There are three minor findings and four nits. I recommend carrying all of them forward to the next task, as cycle 1 did.

## Disclosed deviations (D1–D5)

- **D1 dedupe before the cap: ACCEPT.** §A calls `--id` "the rows to tag" and Q11 caps "50 per run". A repeated id names the same row, so counting distinct rows matches what the cap is for. Q8's all-or-nothing rule applies to ids that fail validation, and a duplicate does not fail. The dedupe happens in two places, `tools/src/cmds.rs` (before any file or db touch) and `kind_retag.rs:102`, and both apply it in the same order. It needs a spec Errata entry at T6, as disclosed.
- **D2 exit codes 0/1: ACCEPT.** The spec has no exit-code table. The report's own §E pointer is right that §E is the frontend reset section. Binary 0/1 matches the binary's error path. One correction for the record: a **dry run that contains refused ids also exits 1**, via the `bail!` after the per-id lines and the `--json` early return. So "dry run exits 0" holds only for dry runs with no refusals. That behavior is sensible (it is a refusal), but the Errata should say it exactly.
- **D3 `--json`: ACCEPT.** §A lists it. The spec outranks the brief on detail. (See finding 1 for a defect on one path.)
- **D4 N1 fail-closed probe: ACCEPT.**
  - `entry_recall_arms` (`wisdom_match.rs:532-550`) changes only by three added fields. Its `sql`, `needs_now` and the existing flags are computed exactly as before, so its own strictness is unchanged.
  - Every other caller is untouched: `wisdom_brief.rs:430`, `tool_dispatch.rs:481`, `tools/src/queries.rs:207/727/882` and `calibrate_two_stage.rs:1175/1226`. No struct literal of `RecallArms` exists outside `wisdom_match.rs`, and the compile gate would catch one.
  - The recall render is therefore identical by construction, not only by the ct_wisdom_match 31/0 run.
  - The only behavior change is in `classify`. A brain with no `llm_wiki_entries` table now errors instead of degrading, while missing optional columns still degrade. The N2 test pins the degraded case.
- **D5 ct_watch_e2e parallel flake: ACCEPT.** The delta touches no watch code (the diffstat is 8 files, none in the watch path), and the serial rerun passed 2/0. The controller should add it to the known-flake list for the record.

## Highest-risk checks

1. **TOCTOU: PASS.** `Transaction::new_unchecked(conn, Immediate)` at `kind_retag.rs:126` comes before any read. `classify(db, …)` runs on the transaction's connection (`:131`). This is the same posture as `areas_rename.rs:60-66`.
2. **Rollback: PASS.** Rusqlite's `Transaction` rolls back on drop by default. Every exit after BEGIN drops the transaction uncommitted, so it rolls back:
   - the refused-ids `bail!` (`:139`)
   - the count mismatch (`:212`)
   - each `?` on the from-map, bump, UPDATE, payload SELECT, `FactTemporal::load_many`, the `ok_or` and `push_entries_outbox`
   - the audit failure (`:306`)

   `commit()` is called only at `:149` (the no-op, where nothing was written) and `:308`.
3. **Outbox parity: PASS.**
   - The payload SELECT runs after the UPDATE, so payload `okf_type` is the new column value (`:256`). Under `--clear` it is NULL.
   - There is one `Update` per row of `written` (the eligible ids only). Unchanged and refused rows get none.
   - `last_accessed_at` and `access_count` are overwritten from stored values (`:274-275`). `access_count` is `NOT NULL DEFAULT 0` (`okf_ddl.rs:27`), so the `i64` read is safe.
   - The shared builder is unchanged, so `areas rename` keeps its payload.
4. **Audit: PASS.** There is one row, `target` is `None`, and client/tool/operation are `ct-cli` / `wisdom_kind_set` / `write`. The `from` map is read inside the transaction before the UPDATE, covering exactly the eligible ids. That is correct for both retype and clear (tested at `kind_retag.rs` tests 186 and 263). The summary holds ids and slugs only.
5. **`updated_at` bump: PASS.** It is `max(now, MAX(updated_at)+1)` over the affected ids (`:176-187`), and one value is shared across the run (tested). The UPDATE sets only `okf_type` and `updated_at`.
6. **CLI: PASS, apart from finding 1.**
   - The slug check and the cap run before `resolve_brain_paths`.
   - The dry run opens READ_ONLY, and `migrate_brain_db` runs only under `--yes`.
   - The clap `ArgGroup(required, multiple=false)` enforces exactly one of `--kind` / `--clear` at parse time.
   - The `--yes` refusal path prints the full classification, labelled as an advisory re-classify after rollback.
   - No MCP or Tauri file is touched.
7. **Preserve, sso9, retire and forget paths: PASS.** The diffstat touches none of `commit.rs`, `connection.rs` or `wiki_forget.rs`.
8. **Tests: they mostly pin what they claim.**
   - The `RAISE(IGNORE)` trigger really does lower `changes()` (an ignored row is not counted), and the test asserts the column, outbox and audit are all rolled back.
   - The skew test seeds rows with `updated_at` far in the future.
   - The parity and usage-field tests use non-default stored values (555 and 7).
   - Gaps are in finding 3.

## Findings

1. **MINOR: `--json` output is broken on the `--yes` refusal path.**
   - **Where:** `tools/src/cmds.rs`, the `Err(e)` arm of `match run(&conn)`.
   - **Problem:** The all-or-nothing branch `println!`s plain `would-write` / `unchanged` / `refused` lines to stdout whatever `json` is set to, then returns `Err`. Under `--json --yes`, stdout is not JSON on exactly the path where a machine reader most needs the per-id reasons (spec §A).
   - **Fix:** When `json` is set, print `{"executed":false,"to":…,"would_write":…,"unchanged":…,"refused":[…]}` instead of the text lines, then exit 1. Add a CLI test that `--json --yes` with one bad id gives parseable stdout that lists the refused id.
2. **MINOR: an empty `--id` list is accepted.**
   - **Where:** the `KindCmd::Set` `ids` argument in `tools/src/bin/ct.rs`.
   - **Problem:** `ct wisdom kind set --kind rule --yes` with no ids opens a write transaction, commits nothing, prints "nothing to write: all 0 id(s) already hold the target" and exits 0. §A requires "the rows to tag", and the message is misleading.
   - **Fix:** Make the argument `#[arg(long = "id", required = true)]`, refuse an empty list inside `kind_retag`'s checks as well, and add a parse-refusal test.
3. **MINOR: two legs of test-plan item 2 are not pinned.**
   - **Problem:** `dry_run_is_default_and_does_not_mutate` (`tools/tests/ct_kind_set.rs:169`) runs against a brain that is already fully migrated, so it cannot catch a regression where the dry run starts calling `migrate_brain_db` again. Nothing tests the "too-old brain bails with an upgrade hint and does not migrate" leg. Also, `db_fingerprint` (`:346`) hashes only `brain.db`. The brain runs in WAL mode (`connection.rs:3128`), so detection depends on a checkpoint when the last connection closes.
   - **A related gap the missing test would expose:** on a brain with no entries table, `entry_recall_arms` now returns "probe returned no `id` column". That text does not contain "no such table" or "no such column", so the CLI shows a raw error instead of the upgrade hint.
   - **Fix:** Add a test that builds a brain at an old schema with a lower `user_version`, runs the dry run, and asserts three things: the upgrade hint appears, `user_version` is unchanged, and the file bytes are unchanged. Fingerprint `-wal` as well, or `PRAGMA wal_checkpoint` first. Widen the hint match to cover the `entry_recall_arms` "no `id` column" error.
4. **NIT: the dry-run logic is duplicated.** `cmds.rs` rebuilds the dry-run partition in its own code instead of calling `kind_retag(conn, ids, &target, false)`. The library's dry-run branch (`kind_retag.rs:111-121`) is then used only by tests, which invites the two to drift. Call the library.
5. **NIT: a doc comment is wrong about ordering.** `KindRetagReport::classifications` says "in the caller's id order" (`kind_retag.rs:47`). `classify` actually returns ids in SQL row order with missing ids appended (`wisdom_kind.rs:252-270`). Fix the comment or sort by input position.
6. **NIT: the executed summary is mislabelled.** After a committed run it reads "N would-write … (written)". Label the count "written" when the run executed.
7. **NIT: the payload loop does not count its rows.** It does not check that the rows pushed equal `written.len()`. This is safe because the count-checked UPDATE runs inside the same IMMEDIATE transaction, and it matches `areas_rename`. A `debug_assert` would cost nothing.

None of these block the ladder. Findings 1–3 should be fixed before the PR leaves draft.