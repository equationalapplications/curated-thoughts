# Ladder cycle 3 — T3 Opus (claude-opus-5-5, fresh ctx, 4 turns, $0.50)
# Scope: delta 8443162d..7d76b20f (C2-fold + T4). VERDICT: REQUEST CHANGES.
# F1 blocking: KIND_VOCAB drift test required by spec item 15 (ruling B: must land in PR).
# F2 fold-introduced: json arm hides non-refusal errors. F3/F4 nits.
# Ruling A: downgrade fixture ADEQUATE, accepted, no Errata.
# Exit condition: F1+F2 fixed w/ tests, F3/F4 folded -> C3 approves w/ controller diff check.

VERDICT: REQUEST CHANGES

**Ladder cycle 3: C2-fold plus T4, delta `8443162d..7d76b20f`.** This was a read-only review: I ran no cargo or pnpm and made no writes. All seven cycle-2 findings are folded correctly. One change blocks approval. T4 leaves out the drift test that spec §E requires, and its report says "Deviations: None". There is also one minor defect introduced by the fold, plus two nits on test and report honesty. The fix is small and mechanical.

## C2-fold verification

- **F1: PASS, but the fold introduced a defect (see finding 2).** On a refusal, the JSON arm prints one object through `print_json` and returns `Ok(1)`. The text path is unchanged. The new test parses stdout as a single JSON object, checks that `refused` holds `absent-id`, and checks that nothing was written.
  - **Correction to the brief:** under `--yes` the advisory re-classify does **not** run on a read-only connection. `conn` is opened `READ_WRITE` (`tools/src/cmds.rs`, the `flags` selection just above `run`). It still cannot mutate, but for a different reason: `classify` is a SELECT-only query running in autocommit outside any transaction, and the write transaction has already been dropped and rolled back. This is the same posture as the existing text path, so I accept it.
- **F2: PASS.**
  - The clap attribute is `required = true` (`tools/src/bin/ct.rs:652`).
  - The library check `ids.is_empty()` bails before dedupe, the cap check, `validate_target` and any DB read (`src-tauri/src/db/kind_retag.rs:107-109`).
  - Tests cover both sides: `missing_id_is_a_parse_refusal` (CLI), and `empty_id_list_refused` (library), which exercises both the `execute=false` and `execute=true` arms.
- **F3: PASS.** My ruling on fixture adequacy is below.
  - The hint match now also covers the "no `id` column" error (`cmds.rs` match guard), and the guard stays `!yes`-only, which is correct.
  - The fingerprint now checkpoints the WAL before hashing.
- **F4: PASS.** The CLI's `run` is now just `kind_retag(conn, ids, &target, yes)`, and the hand-rolled partition is deleted.
  - Running the CLI dedupe and then the library dedupe gives the same list as either alone.
  - The library's dry-run branch (`kind_retag.rs:119-128`) uses the same `partition` as the execute path, so the dry run and the executed run cannot drift apart.
  - Rendering is unchanged, and the output-shape and byte-fingerprint tests are green per the receipts (ct_kind_set 14/0).
- **F5, F6, F7: PASS.**
  - F5 is the doc-comment fix.
  - F6 drops the `count_label` "written"/"would-write" form along with the `(written)` suffix.
  - F7 adds a `debug_assert_eq!(pushed_rows, written.len())` after the loop, with the counter incremented once per row.

**Adjudication of the three disclosed fold deviations:**
- **fmt scope: ACCEPT.** Reverting the workspace-wide reformat was the right call.
- **Serial-receipt flags: ACCEPT.** Record `--test-threads=1` as the required form for future receipts.
- **F3 fixture shape: ACCEPT.** See the ruling below.

## T4 verification

- **The SQL is correct.**
  - Both the entries and the tasks UPDATE add `AND okf_type NOT IN (?, ?, ?, ?)`, with the placeholders built from `KIND_VOCAB` and the four slugs passed as parameters, not interpolated.
  - `IS NOT NULL` is kept, so the three-valued-logic NULL case cannot arise.
  - The edge DELETE is byte-identical to before. That matches Q6 AS FOLDED and the plan's trace 2 (there is no deterministic edge-derivation call, so this is the clear-edges-only branch).
  - Case behaves as it should. `okf_type` is plain `TEXT` with no collation (`okf_ddl.rs:31,110`), so `IN` compares with BINARY collation. That matches `kind_for`'s case-sensitive check: `Rule` is not kept, and it is not a kind either.
- **The slugs match Rust.** They are identical to `src-tauri/src/wisdom_match.rs:345`, in the same order.
- **Tests 1 and 2 pin exactly what the report says:** the full WHERE string, the trailing four parameters, and no slug literals in the SQL text. Test 3 pins the DELETE byte-for-byte.

## Findings

1. **MAJOR (blocking): the spec-mandated drift test is missing, and the report does not disclose the gap.**
   - **Cite:** `specs/2026-12-06-lane5-kind-tagging/spec.md:156`, which reads: "The TypeScript side holds the four slugs in one shared constant, **and a test pins it equal to Rust's `KIND_VOCAB`**."
   - **Where:** `src/lib/wiki.ts:85-94`. The constant is module-private, and no test compares it with Rust. The report says "Deviations: None".
   - **The comment's pointer is wrong:** it cites "the ct_wisdom_match byte-identity receipt" as the Rust side of the contract, but that suite never reads the TypeScript file, so it cannot detect drift.
   - **Fix:**
     - Export `KIND_VOCAB` from `wiki.ts`, or move it to a small `src/lib/kindVocab.ts` and import it.
     - Add a vitest that reads `src-tauri/src/wisdom_match.rs` with `fs`, extracts `pub const KIND_VOCAB: &[&str] = &[...]` by regex, and asserts the parsed slugs `toEqual([...KIND_VOCAB])` in order.
     - Fix the comment so it names that test.
     - Equality is symmetric, so one test is enough. Putting it on the TypeScript side makes the pnpm gate catch drift from either direction.
   - See ruling B below for why this cannot be an Errata note.

2. **MINOR (introduced by the fold): the `--json --yes` arm hides errors that are not refusals.**
   - **Where:** `tools/src/cmds.rs`, the `Err(e)` arm, the `if json { … }` block (about :2904).
   - **Problem:** the text path only prints the classification when the error contains "all-or-nothing". The JSON arm prints for **any** `Err` under `--yes`. Examples are SQLITE_BUSY on `BEGIN IMMEDIATE` after the 5-second timeout, the UPDATE count-mismatch bail, and an audit-insert failure. In each case stdout gets `{"executed":false,…,"refused":[]}` and the process exits 1, and `e` is dropped entirely. A machine reader sees a refusal with no refused ids and no reason, and the human sees nothing on stderr.
   - **Fix:** gate the JSON arm on the same `contains("all-or-nothing")` condition, so other errors fall through to `Err(e)`. Alternatively, always add `"error": format!("{e:#}")` to the object and `eprintln!` the error as well.
   - **Test:** hold a write lock from a second connection, run `--json --yes`, and assert that stdout either is not a refusal object or carries the error text.

3. **NIT: test 4's RED narrative is wrong, and the test is weaker than it claims.**
   - **Where:** `src/__tests__/clearTierTypedData.test.ts`, the "switch away and back" test, and `report-t4.md` RED item 3.
   - **Problem:** the mock only acts on SQL that matches the **new** shape. On the old code nothing matched, so no row changed: the `rule` row was **not** nulled, contrary to what the report says. The test failed only because `Person` was never cleared. Because the mock carries the post-change semantics, this test cannot detect a regression that wrongly nulls a kind row. Tests 1 and 2 do pin that, through the exact SQL and parameters. `runOntologyBackfill` is a plain mock, so this is not an end-to-end check of survival through the backfill.
   - **Fix:**
     - Have the mock also apply the old unconditional UPDATE shape, so the RED genuinely shows `rule` being nulled.
     - Correct the RED item in the report.
     - Simplify the redundant predicate `.find(r => r.okf_type !== null && r.okf_type === 'rule')`.

4. **NIT: the F3 WAL fingerprint is a weaker check than it looks.**
   - **Where:** `tools/tests/ct_kind_set.rs`, `db_fingerprint_with_wal` and the fixture setup.
   - **Problem:** after `wal_checkpoint(TRUNCATE)`, the `-wal` size is 0 on both sides by construction, so the `u64` part checks nothing. The checkpoint-then-hash is what does the work. The checkpoint's busy flag (column 0) is read and thrown away, so a checkpoint blocked by a lingering reader would pass silently.
   - **Fix:** `assert_eq!(busy, 0)` on both checkpoint calls.

## Rulings

**A. Is the F3 old-schema fixture (DROP entries + `user_version=1`) adequate without a pre-v2x fixture? ADEQUATE for this lane. Accept the deviation; no Errata needed.**
- The regression to guard against is the dry run migrating underneath the preview. That would show up as:
  - `user_version` changing (asserted), or
  - bytes changing (asserted after the checkpoint), or
  - the upgrade hint not appearing (asserted).
- Under the current code the connection opens READ_ONLY, so migration cannot happen.
- One residual false-pass exists. A regression that calls `migrate_brain_db` in the dry run, has the migration fail on the missing table with "no such table" text, and rolls back would be caught by the hint guard and print the hint, so the test would pass. That needs three unlikely things at once. A real pre-v2x fixture belongs with the migration suites, not this lane.

**B. Is a comment enough as the drift check for `KIND_VOCAB`? NO. The test must land in this PR; an Errata note cannot replace it.**
- This is not a judgement call about risk level. Spec §E (line 156) states the test as a requirement, and the authority chain (spec beats plan beats prompt) makes it binding.
- Waiving it would mean amending the spec, which takes an owner-approved Errata entry, and nobody has asked for one.
- On the merits, the risk is real even though the vocabulary rarely changes. If Rust adds a slug and the TypeScript side does not, the next ontology switch silently erases operator-assigned kinds. There is no error and no audit row, because the frontend reset is not audited. That is exactly the silent data loss Q6 was ruled to prevent.
- The test costs about 10 lines (see finding 1's fix).

**Exit condition:** findings 1 and 2 are fixed with tests, and findings 3 and 4 are folded or explicitly deferred in LEDGER. After that, T3 approves with no further ladder cycle needed; a controller diff check of the fix is enough.

Correction (2026-12-06): the recorded range should read `8443162d^..7d76b20f` — `8443162d..` silently excluded the C2-fold commit from the review scope.
