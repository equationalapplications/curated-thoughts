# Fable T4 verdict — whole-PR review of PR #450 at bd4689e6
# Model claude-fable-5-2, effort high (pin), 38 turns, $4.34 (cap $8.00)
# VERDICT: REQUEST CHANGES. 0 BLOCKER / 1 MAJOR / 11 MINOR+nits.
# F12 DECLINED by controller: wisdom-areas spec.md:626 edit is lane-4 commit 7c09aefe
# (owner-confirmed §13 errata, predates Lane 5) — not a Lane 5 edit to move.
# Fence: .hermes/reviews/2026-12-06_lane5/ladder-fence.md (main checkout).

# Review: PR #450 (Lane 5 kind-tagging, `lane5-kind-tagging` @ bd4689e6)

No blockers; one MAJOR (a spec-mandated test is missing) and a set of minors, mostly record and test-honesty issues. The write path itself is sound.

This was a read-only review against the branch worktree. I did not run cargo or pnpm, and `gh` was denied, so PR #409's body and PR #450's draft state are unchecked.

## BLOCKER

None.

## MAJOR

**1. Spec test-plan item 15's rollback case has no test.**
- **Where:** `specs/2026-12-06-lane5-kind-tagging/spec.md:342` requires "A rollback case (a failing backfill) asserts the same outcome." `src/__tests__/clearTierTypedData.test.ts:57-156` has four behaviour tests plus the drift guard, and none makes `runOntologyBackfill` fail.
- **Existing coverage does not fill it:** the rollback test at `src/__tests__/applyOntologyChange.test.ts:114-135` fails `setOntologyManifest`, not the backfill, and asserts only which manifests were re-applied.
- **Why it matters:** nothing pins that the catch block in `src/lib/wiki.ts:208` leaves kind rows typed and edges cleared. A later "fix" that re-clears on rollback would silently erase operator kinds.
- **Why MAJOR:** this is the same class ladder cycle 3 ruled blocking (ruling B: a spec-stated test cannot be waived without an owner-approved Errata). The Errata at `spec.md:394-427` does not waive it.
- **Fix:** add a test where the backfill rejects mid-switch, then assert the `rule` row survives, the edge `DELETE` was issued, and the rollback issues no further `SET okf_type = NULL`. Alternatively get an owner-approved Errata entry.

## MINOR

**2. Spec status line is still `Reviewed` after the cleanup commit.**
- **Where:** `spec.md:3`. HEAD is "chore(spec): delete lane 5 implementation plan (transient, delivered)" and the folder holds only `spec.md`.
- **Rule:** AGENTS.md lifecycle (`Draft` → `Reviewed` → `Implemented`, with the status landing in the same PR as the cleanup).
- **Fix:** set the status to `Implemented` in this PR.

**3. The spec still points at the deleted plan for results it never records.**
- **Where:** `spec.md:12` ("One branch stays open"), `:164` ("The plan records the trace result"), `:263` ("not yet traced").
- **Problem:** the Q6 edge trace selected the fallback (clear-edges-only), but that is recorded only in a commit message and a code comment. AGENTS.md puts in-flight decisions in the spec folder, and the plan is gone.
- **Fix:** add Errata entries for the Q6 trace result and the `updateOkfType` trace.

**4. The CONTRIBUTING Rule 12 exception misstates the ruling.**
- **Where:** `CONTRIBUTING.md:235-240`.
- **Rationale conflict:** it says `updateOkfType` "is not publicly exported/reachable from CT". `spec.md:44` says the engine "exposes exactly one `okf_type` write", and Q3's grounds are that the engine has no retype or clear and the Rust CLI cannot call it. Two records in one PR disagree.
- **Missing bound:** the entry omits "set, retype and clear, strictly bounded to `KIND_VOCAB`", which is the limit the owner ruled. This section carries INTENT authority, so as written it reads as a blanket licence to write `okf_type`.
- **Fix:** restate the entry with the three operations, the vocabulary bound, and grounds that match the spec.

**5. Under `--yes`, the refusal report comes from a second classify after rollback.**
- **Where:** `tools/src/cmds.rs:2910-2911` (JSON) and `:2937` (text).
- **Problem:** the printed per-id reasons are not the classification that refused the run. A concurrent writer (for example `ct watch`) can make them differ, including `"refused": []` with exit 1.
- **Related:** the branch is selected by matching the literal "all-or-nothing" in the error text.
- **Fix:** carry the in-transaction classification out of `kind_retag` in a typed error or a non-executed report, and render that.

**6. A non-TEXT `okf_type` cell aborts the whole run with a raw rusqlite error.**
- **Where:** `src-tauri/src/wisdom_kind.rs:239` and `src-tauri/src/db/kind_retag.rs:177` read the cell as `Option<String>`.
- **Problem:** C5 says a row holding anything else is "refused and listed". Recall already guards this hazard with `okf_type_text` (`src-tauri/src/wisdom_match.rs:569`).
- **Impact:** it fails closed, so no data is harmed. I did not confirm such cells exist in a real brain.
- **Fix:** read the cell as a `Value` and refuse non-TEXT as a foreign type.

**7. A committed run still prints `would-write`.**
- **Where:** `tools/src/cmds.rs:2973` (per-id text line) and `:2960` (JSON key `would_write` alongside `executed: true`).
- **Problem:** cycle-2 F6 fixed only the summary line. `tools/tests/ct_kind_set.rs:254` now pins the mislabel.
- **Fix:** label by `report.executed`.

**8. Three tests claim more than they check.**
- `src-tauri/tests/kind_retag.rs:278` asserts the audit summary lacks `"Body f1"`, but the fixture's body is the id itself (`:33`), so that string never exists. Seed a distinctive body and assert on it.
- `tools/tests/ct_kind_set.rs:172,192` still use the un-checkpointed `db_fingerprint()` (`:507`) that cycle-2 F3 flagged; only the old-schema test moved to `db_fingerprint_with_wal()`. It also does not count outbox or audit rows.
- `tools/tests/ct_kind_set.rs:62-73` says "60 flags naming 50 distinct ids" but pushes one id 60 times.

**9. (nit) Module declaration out of order.** `src-tauri/src/lib.rs:47` puts `pub mod wisdom_kind;` between `walk_vault` and `watcher` in an otherwise sorted list. rustfmt's default module reordering should move it; I did not run rustfmt.

**10. (nit) Two comments in `src/lib/wiki.ts` are inaccurate.**
- `:87-88` says the kind slugs are "not written by ontology classification". The spec's own root cause says the engine's LLM backfill writes them under `schema-software-org`.
- `:102` still says the function nulls `okf_type` "on every live entry/task".

**11. (nit) Errata cites the wrong review.** `spec.md:407` credits "ladder cycle-3" with approving refusal precedence. That ruling is in `t1-review-r1.md` (controller item 4); `ladder-c3.md` does not discuss it.

**12. (nit) Out-of-lane edit with a claim I could not verify.** `specs/2026-11-28-wisdom-areas-cli/spec.md:626` flips §13 to "owner-CONFIRMED 2026-12-01", citing the PR #409 body and a vault handoff file. Neither is in the repo. Confirm the citation, or move the edit to its own PR.

## Checked and found correct

- **Transaction:** `BEGIN IMMEDIATE` is taken before any read, and every exit path rolls back on drop.
- **Shared SQL:** the superseded, `valid_to` and forgotten flags are built from the shared constants, and the flag expressions cannot yield NULL.
- **Shape flags:** each flag requires every column its clause reads (`wisdom_match.rs:489-497`).
- **Outbox and audit:** the payload SELECT matches `areas_rename`'s column order, with the usage override applied at the call site only.
- **Frontend:** the `NOT IN` uses parameters, not interpolated slugs, and the drift guard parses the real Rust constant.
- **Busy test:** `migrate_brain_db` tolerates locks, so the test reaches the gated JSON arm.
- **Roadmap:** `docs/ROADMAP.md` has no Lane 5 step, so no done mark is owed.

**Verdict: REQUEST CHANGES** — add the item-15 rollback test (or an owner-approved Errata waiver) and fold the status-line and record fixes (2–4); the rest can ride the same fold.

CORRECTION (Fable delta F11): the fence file cited above as "main checkout" is
the MAIN checkout's untracked `.hermes/reviews/2026-12-06_lane5/ladder-fence.md`
(untracked there, absent from the branch); its content is mirrored in this
archive's header.
