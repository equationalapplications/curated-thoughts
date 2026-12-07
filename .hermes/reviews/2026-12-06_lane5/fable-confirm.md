# Fable confirmation verdict — 05f73d24...2c22f227 (delta fold + CodeRabbit fold)
# Model claude-fable-5-2, 46 turns, $3.15 (cap $4.80). VERDICT: REQUEST CHANGES.
# 0 BLOCKER. MAJOR 1: Errata engine-version claim FALSE (pin has been 9.20.1
# since bed8bfa4 2026-11-28, before the lane; 9.18.0 = stale main-checkout
# node_modules install). Controller re-traced BOTH halves on the worktree 9.20.1:
# (a) updateOkfType zero hits in dist/index.d.ts, only in testing-DS dts;
# (b) no deterministic edge-derivation export; resolveSystemOneEdges auto|llm;
# backfill prompt has the LLM proposing edges. Q6 premise HOLDS on 9.20.1.
# Findings 2-12 ride the fold.

# Review: Lane 5 fold of Fable delta + CodeRabbit outbox fix (`05f73d24...2c22f227`, branch `lane5-kind-tagging`)

The code and test changes are sound, but the new Errata text states a false fact about the engine version, and two record fixes claim more than they deliver.

This was a static review against the branch worktree at `2c22f227`. I ran no cargo or vitest, so the commit's "kind_retag 17/0" gate claim is unchecked. `gh` was denied, so I could not confirm issue #452 exists.

## BLOCKER

None.

## MAJOR

**1. The Errata's engine-version explanation is false, and the Q6 trace was never run on the shipped engine.**
- **Where:** `specs/2026-12-06-lane5-kind-tagging/spec.md:431-433` — "engine 9.18.0 (the pin when this lane's spec phase ran; the current pin is 9.20.1 — re-verify on bump)".
- **What git shows:** `package.json` has pinned 9.20.1 since `bed8bfa4` (2026-11-28). The lane's first spec draft is `5b2604c4` (2026-12-06). The pin was never 9.18.0 during this lane.
- **Where 9.18.0 came from:** the main checkout's `node_modules/@equationalapplications/core-llm-wiki/package.json` is a stale 9.18.0 install. The deleted plan says the trace ran "against main + engine 9.18.0". The lane worktree's install is 9.20.1.
- **Why it matters:** Fable delta finding 7 asked which version was actually traced; the fold answered with an invented reason. "Re-verify on bump" is already owed, because the bump predates the trace. The Q6 clear-edges-only branch rests on that trace.
- **Spot check:** on the worktree's 9.20.1, `updateOkfType` is still only an `EntryRepository` method in `dist/testing-DS_d9qmP.d.ts:2495`, and `EntryRepository` does not appear in `dist/index.d.ts`. I did not re-check the "no deterministic edge-derivation call" half.
- **Fix:** re-run both traces in the worktree (9.20.1) and record that. If not, say plainly that the trace ran on a stale 9.18.0 install while the pin was 9.20.1.

## MINOR

**2. The same bump-as-timestamp defect remains in `areas_rename`.**
- **Where:** `src-tauri/src/db/areas_rename.rs:196-207` (bump) and `:286-292` (outbox push using it).
- **Status:** it predates this lane, and the commit body says it is filed as #452 (unverified). Put the issue link in the PR body so the "major" is visibly tracked for the sibling.

**3. The outbox-timestamp decision is not in the spec record.**
- **Where:** `src-tauri/src/db/kind_retag.rs:227-235`; spec `:61`, `:240` and `:338` are silent on the outbox `created_at`.
- **Problem:** every other delivery-time delta has an Errata line; this one lives only in a code comment and a commit body.
- **Fix:** add one Errata entry (wall-clock enqueue timestamp, bump is the row token only, sibling tracked in #452).

**4. The `outbox/mod.rs:89` citation is wrong in both new comments.**
- **Where:** `kind_retag.rs:229` and the doc comment of `outbox_created_at_stays_wall_clock_not_the_updated_at_bump` in `src-tauri/tests/kind_retag.rs`.
- **Actual:** the drain `ORDER BY created_at ASC, rowid ASC` is at `src-tauri/src/outbox/mod.rs:113`; line 89 is table-name validation. The stale number was copied from `restore_sync.rs:473`.
- **Checked correct:** `commit.rs:636-643` and `restore_sync.rs:472-476`.

**5. The `fable-t4.md` correction claims a mirror that does not exist.**
- **Where:** `.hermes/reviews/2026-12-06_lane5/fable-t4.md:88-91`.
- **Problem:** it says the fence's "content is mirrored in this archive's header". The header (`:1-6`) holds only a path pointer. `ladder-fence.md` is still untracked on main and absent from the branch, so Fable delta finding 11 is not resolved.
- **Fix:** commit `ladder-fence.md` into the branch archive, or drop the mirror claim.
- **Also:** the correction is glued to the verdict line with no blank line, so it renders as part of the verdict paragraph.

**6. The rollback mock still does not catch "any" re-clear.**
- **Where:** `src/__tests__/clearTierTypedData.test.ts:214-223`.
- **Problem:** a `clear` event is logged only for two exact SQL shapes. A third shape (for example, no `IS NOT NULL` guard) is neither logged nor applied. Fable delta finding 2 asked to count any `SET okf_type = NULL` after the failure.
- **Fix:** log the event on `sql.includes('SET okf_type = NULL')` and keep the regexes for row mutation only. The 20 duplicated mock lines could become a shared helper.

**7. The `would_write` decision is recorded but not pinned, and its reason is weak.**
- **Where:** `spec.md:441-442`; `tools/src/cmds.rs:2951`.
- **Problem:** no test asserts the key on a committed `--json` run; `tools/tests/ct_kind_set.rs:372-398` covers only the refusal object. "Reader stability" is an odd ground for a verb this PR introduces, since no prior readers exist.
- **Fix:** add one assertion for `executed: true` plus `would_write`, and word the reason as "one key for both modes".

**8. (nit) `wiki.ts:120` still says the tags "are not manifest-derived".** The docstring above (`src/lib/wiki.ts:87-88`, `:93-94`) says the engine backfill may write them and calls them the manifest's kind node types. This is the residual half of Fable delta finding 5. Also, "post-switch backfill" (`:91-92`) does not run on a switch to `off`.

**9. (nit) `ladder-c3.md` was rewritten in place.** The range fix is factually right (`8443162d` is the C2-fold commit, so `8443162d..` excluded it). But `:2` and `:10` now alter the reviewer's own text silently, while `fable-t4.md` got an appended correction. Use the same convention.

**10. (nit) The spec body still contradicts itself.** `spec.md:12` says the branch "stays open" and `:263` says "not yet traced", each now followed by "recorded in Errata", under status `Implemented`.

**11. (nit) `2c22f227` mixes three concerns.** It carries the outbox fix, a hint-text change to the out-of-lane `wisdom_areas_rename_cmd` (`tools/src/cmds.rs:2766`), and an archive edit. The commit body discloses all three.

**12. (nit) `kind_retag.rs:235-236` reads the clock twice and shadows `now_ms`.** The parenthetical comment exists only to explain the shadowing. One read plus a `bump_ms` name would remove it.

## Checked and found correct

- **Outbox fix:** `outbox_now_ms` is read before the shadowing binding and passed at `kind_retag.rs:344`. The payload's `updated_at` still carries the bump, re-read from the row.
- **Ordering test:** it fails on pre-fix code (`created_at` would be 4102444800001), and 4102444800000 is 2100-01-01 UTC.
- **BLOB test:** `x'2A'` survives TEXT affinity, the `typeof` guard runs first, and pre-F6 code would panic at `.expect`.
- **Integer/real test:** the four-column table satisfies `classify`. `entry_recall_arms` degrades the missing arms, the forgotten subqueries reference only `e.id`, and neither row trips the container rule.
- **Vitest fixes:** `beforeEach` matches the sibling at `:58-62`, and the `expect(value, message)` form is now correct.
- **Hint text:** `ct ingest` does require `--yes` (`tools/src/bin/ct.rs:75`, `:765`), and no test pins the old string.
- **Record fixes:** finding-number references (delta F1, F3, F6, F11) match the archived verdict. The Errata now defers Rule 12 grounds to Q3, consistent with `CONTRIBUTING.md:235-244`.

**Verdict: REQUEST CHANGES** — correct the false engine-version statement and re-run the Q6 trace on the pinned 9.20.1 (finding 1); findings 2–12 can ride the same fold.