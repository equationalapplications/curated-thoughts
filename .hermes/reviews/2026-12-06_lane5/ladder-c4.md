# Ladder cycle 4 — T3 Opus (claude-opus-5-5, fresh ctx, 15 turns, $0.92)
# Scope: delta 0582c7d0..aa13bef4 (T5). VERDICT: REQUEST CHANGES.
# F1 MAJOR: tier-0 ordering assertion vacuous (created_at tiebreak already orders peer first).
# F2: matrix row 11 wrong cite - areas-rename payload pin missing. F3: audit-failure forcing
# test REQUIRED (deviation rejected). F4: no-provider tokens miss in-repo model layer
# (allow-list preferred). F5/F6 optional nits.
# Deviations: serial receipt + no vitest + fmt accepted; green-by-construction accepted IN
# PRINCIPLE but fixtures must discriminate.
# To APPROVE in cycle 5: F1-F4 fixed. F5/F6 optional.

I've finished the checks and am writing up the verdict.

VERDICT: REQUEST CHANGES

Ladder cycle 4 covers delta `0582c7d0..aa13bef4`. It is test-only: +260 lines in 4 files. I checked that against `git diff --stat`. The no-provider and merge-skip pins hold, and so does the item-15 drift guard. But one new pin passes even if the retag does nothing. The matrix also points two items at tests that don't pin what the spec asks for. Each fix is small and stays inside test code.

## Findings

**1. MAJOR — the tier-0 ordering assertion passes even without the retag** (spec §Test plan item 3)
- **Where:** `tools/tests/ct_kind_set_reads.rs:67` (seeding the peer) and `:91-95` (the assertion).
- **Problem:** `seeded_fact_with_entity` stamps every fact with `created_at = 100` (`tools/tests/common/mod.rs:190`). The brief sorts by tier, then `created_at` newest first, then `id` ascending (`src-tauri/src/wisdom_brief.rs:101-112`). With equal tiers and equal timestamps, `"fact_repo"` already sorts ahead of `"fact_repo2"`. So `rule_pos < untyped_pos` holds whether or not the retag happened. The report says the ordering assertion "ran against real behavior", but it can't fail. Only the `kind: rule` check on the statement is real.
- **Fix:** make the untyped peer win the tiebreak when tiers are equal. Either give it a newer `created_at` (e.g. `UPDATE … SET created_at = 200 WHERE id='fact_repo2'`) or name it so it sorts first (e.g. `fact_a_untyped`). Before retagging, assert the peer comes first. That checks the fixture. Then assert the order flips after the retag.

**2. MINOR — matrix row 11 cites the wrong test for "areas rename payload unchanged"** (spec item 11, spec §B step 6)
- **Where:** report row 11 → `src-tauri/tests/areas_outbox.rs`.
- **Problem:** that file pins the area payload on the commit path and on bundle import. Nothing in it calls `areas rename`. `src-tauri/src/db/areas_rename.rs` mentions `access_count` only in its seed SQL (`:342-343`). No test anywhere reads the outbox payload `areas rename` produces. So nothing proves the retag-side override left the shared builder's null/0 alone for `areas rename`.
- **Fix:** add one test in the `areas_rename` tests. Seed a row with `last_accessed_at` and `access_count` set, rename its area, then assert the outbox payload still has `null` and `0`. It is green by construction, but it is the pin the spec asks for.

**3. MINOR — item 12's forced audit-insert failure has no test; I reject the deviation** (spec item 12)
- **Where:** report row 12 and the deviations list.
- **Problem:** item 10's test (`src-tauri/tests/kind_retag.rs:372-399`) fails the run at the changed-row-count check. The audit insert comes after the outbox push, so that test never reaches an audit failure. It doesn't prove the UPDATE and outbox rows roll back when the audit insert fails. The spec names this case explicitly, and the same file already uses the trigger technique that would force it.
- **Fix:** add `CREATE TRIGGER … BEFORE INSERT ON curated_agent_log BEGIN SELECT RAISE(ABORT,'forced'); END`. Then assert `kind_retag` returns an error, `okf_type` is unchanged, there are 0 outbox `Update`s and there are 0 audit rows.

**4. MINOR — the no-provider pin's banned tokens miss this repo's own model modules** (spec item 16, Q10)
- **Where:** `src-tauri/src/db/kind_retag.rs:372-382`.
- **Problem:** the list blocks generic vendor names (`reqwest`, `openai`, `anthropic`, …). It doesn't block the routes this crate actually uses to reach a model: `crate::librarian` (`src-tauri/src/librarian/`), `crate::embedder` (`src-tauri/src/embedder/`), `embed_scheme` and `embed_sweep`. Something like `use crate::librarian::…` or `crate::embedder::…` would get past it. The `#[cfg(test)]` cut itself is sound: it is the first occurrence in each file (`kind_retag.rs:354`, `wisdom_kind.rs:283`), so no production code is cut off.
- **Ruling:** not pure theatre, but not adequate. It catches someone adding a vendor client, not someone calling the in-repo model layer.
- **Fix (preferred):** switch to an allow-list. Collect every `crate::` path in the cut source and assert each one starts with `db::commit`, `db::outbox_format`, `db::proposals_review`, `db::connection`, `db::areas_rename` (doc link only), `wisdom_kind` or `wisdom_match`.
- **Fix (minimum):** add `crate::librarian`, `crate::embedder`, `librarian::` and `embedder::` to the banned list.

**5. NIT — item 5 checks confirmation records against an empty table** (spec item 5)
- **Where:** `src-tauri/tests/kind_retag.rs`, the new test's `queue_denials` assertion (about lines 174-178).
- **Problem:** the test asserts `COUNT(*) = 0` but never seeds a row. It would catch a retag inserting a denial, but not one deleting or changing an existing one. The attestation check also compares counts only, not contents.
- **Fix:** seed one `queue_denials` row for `f1`. Snapshot both tables' full rows (`SELECT * … ORDER BY 1`) and compare before and after.

**6. NIT — no forgotten row is pushed through the write path** (spec item 7)
- **Where:** report row 7.
- **Problem:** `would_write_set_excludes_refused_and_unchanged` (`src-tauri/src/wisdom_kind.rs:940-979`) only checks classification, and its refused row is soft-deleted, not forgotten. The claim "forgotten ⇒ no outbox" holds by combining three pins: `forgotten_rows_are_refused_with_no_carve_out`, then any refusal refuses the whole run (item 8, tested with `absent-id`), then a refused run writes nothing. The reasoning is sound, but no test sends a forgotten row through `kind_retag`.
- **Fix (optional):** add a variant of `one_refused_id_refuses_the_whole_run` whose refused id is a forgotten-event `user_stated` row, run with dry=false and with `--yes`, and assert 0 outbox rows.

## Spot-check table

| Item | Named test | Asserts what the item demands? |
|---|---|---|
| 3 (read chain, tier 0) | `ct_kind_set_reads::retagged_null_row_surfaces_kind_rule_in_recall_and_brief_tier0` | **Partly.** `kind: rule` is checked in recall and in the brief. The tier-0 ordering assertion can't fail (F1). |
| 4 | `ct_kind_set_reads::retagged_lesson_row_surfaces_trap_kind` | **Yes.** `lesson` is seeded, retagged to `trap` through the CLI, and both read paths check `trap`. |
| 5 | `retag_leaves_every_other_column_and_derived_rows_untouched` | **Yes for the six columns** on a `user_confirmed` row. Weak on attestations and denials (F5). |
| 7 | `would_write_set_excludes_refused_and_unchanged` | **Indirectly.** It checks classification only, and no forgotten row is seeded. The claim holds by combining tests (F6). |
| 10 | `changed_count_mismatch_rolls_everything_back` | **Yes.** A `RAISE(IGNORE)` trigger forces the mismatch. It asserts the error, both rows untouched, 0 outbox rows and 0 audit rows. |
| 11 (areas payload unchanged) | `src-tauri/tests/areas_outbox.rs` | **No.** That file pins different code paths (F2). The retag parity tests in the same row are fine. |
| 12 (audit-failure rollback) | mechanism plus the item-10 test | **No.** Item 10 fails before the audit insert runs (F3). |
| 14 (Q9) | `commit.rs::fact_update_preserves_existing_okf_type` plus the generic typed-row retag | **Yes.** The update writes a new row id carrying `rule`, and the verb can retype typed rows. Reading Q9 this way is acceptable. A test that updates a fact and then retags the new id would be tighter, but I don't require it. |
| 15 (incl. drift guard) | `clearTierTypedData.test.ts:162-173` | **Yes.** It parses the Rust `KIND_VOCAB` with a regex, asserts it found more than 0 slugs, and compares order with `toEqual`. A real guard. |
| Two-machine bundle skip | `bundle_apply::merge_skip_preserves_a_local_retag` | **Yes.** `sample_bundle()` holds exactly one fact, `fact_1` (`bundle_apply.rs:1366`), so the second import really re-sends the same id. It asserts 1 skipped, 0 added and that `trap` survives. |

## Checks on the four new pins

1. **`ct_kind_set_reads.rs`:** a repo-band peer is seeded (`hub-1`, no area). The `kind` checks are real; the ordering check is not (F1).
2. **Untouched columns:** all six columns are compared on a `user_confirmed` row. Attestations are compared by count only, and denials against an empty table (F5).
3. **Merge-skip:** real. It re-imports the same id, the counts are right, and the local `trap` survives.
4. **No-provider:** the test-block cut is correct, but the banned tokens miss the in-repo model layer (F4).

## Deviation rulings

| Deviation | Ruling |
|---|---|
| Item 12 covered by mechanism plus the item-10 test | **Rejected.** Item 10 never reaches the audit insert, and a forcing test is cheap with the trigger already in that file (F3). |
| Serial receipt reran only the known flaky tests | **Accepted.** It matches the T1–T4 pattern; the 3 parallel failures are the known flaky tests and all 9 pass serially. |
| All four pins green by construction | **Accepted in principle.** But green by construction must still be able to fail, and F1 shows one can't. For each fold, add a check that the fixture discriminates (e.g. assert the order before the retag). |
| No vitest run | **Accepted.** The delta touches no frontend files (verified with `git diff --stat`). |
| fmt checked on new hunks only | **Accepted.** The older formatting drift is outside this lane. |

## To get APPROVE in cycle 5

F1, F2, F3 and F4 must be fixed. F5 and F6 are optional.