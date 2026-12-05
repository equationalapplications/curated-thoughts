<!-- verbatim opus-review wrapper output (T3), range origin/main...HEAD, fence: reviews context attached, cost $1.1466 / 29 turns, head 30dc3719 -->

## Review: `origin/main...HEAD` (PR #441, PTY gate #327/D12)

I traced this statically with Read/Grep and did not run cargo. I checked the resolver guard's placement and every caller, the `signature_list` queries, the item-less reject path, the audit plumbing (`commit.rs:88-103`, `:3882-3890`), the test helpers and dev-deps, the ROADMAP status rules, and the earlier contradiction-precedence spec.

### BLOCKER
None.

### MAJOR
None.

### MINOR

**1. An item-less routed row now has no way to be cleared, and the refusal sends the user somewhere that can't help.**
`src-tauri/src/db/proposals_review.rs:251-274`. The early-path guard refuses CLI rejects of item-less routed rows. But:
- The resolver bails on empty items (`commit.rs:3495-3496`, "proposal has no items"), so the app's `resolve_proposal_cmd` can't clear one either.
- The routed query in `signature_list` INNER JOINs `curated_proposal_items` (`queue.rs:591-598`), so such a row never shows up in "Your corrections" to be signed.

The `reject_itemless_proposal` path exists because these rows were "permanently un-approvable AND un-rejectable through any surface" (PR #201 finding 3). This guard brings that state back for the routed subset, and its message points to the app. The risk is small: routed proposals came after the insert-time item guard, so the shape is probably impossible in practice, and the guard itself has no test. Two options:
- Let item-less routed rows fall through to the reject cleanup. Nothing is lost, because there is no item to sign.
- Or keep the guard, add a test, and record that the row is permanently stuck in §7.6.

**2. A stale contract doc on `ResolveOptions::audit` contradicts the new behavior.**
`src-tauri/src/db/commit.rs:56-60` still says `audit` is `None` on "the desk, the CLI, the librarian". It names `ct wisdom areas rename` as the SOLE exception. The CLI review now passes `Some(ResolveAudit)` on both decision paths. Spec §7.4 quotes this doc as its starting point, so the doc should have been updated in the same change. In the same spirit, the `ResolveAudit.tool` example at `:72` still uses the removed `curated_proposal_decide`.

**3. The `review_approve_with_profile` docs are still stale, and the function is now dead.**
- `proposals_review.rs:20` still says "[`review_approve_with_profile`] embeds inline (the CLI…)".
- `:141-144` says "The CLI review loop passes `Some(..)`".
- Grep finds no remaining caller.

The ledger says rung 2's "module doc de-staled" note was folded, but only the top paragraph was fixed. Either delete the function or re-point the docs at `review_approve_with` / `run_review_decision`.

**4. The spec's §7.4 and §8 don't match what shipped.**
- `spec.md:386` says approve goes "via `review_approve_with_profile`". The code calls `review_approve_with` through `run_review_decision` (`cmds.rs:2385-2416`).
- §8 "Files touched" (`spec.md:461-475`) leaves out the `commit.rs` resolver guard, both `proposals_review.rs` changes (routed early guard, `os_account` reserved-label filter) and the new `pub run_review_decision`.

Under "specs win on detail", §8 should list what shipped.

**5. The routed predicate and refusal text are copied in three places.**
- `commit.rs:3627-3643` and `proposals_review.rs:259-274` repeat the same query, `starts_with("route/")` check and refusal string.
- `queue.rs:598` uses SQL `LIKE 'route/%'`. SQLite `LIKE` ignores ASCII case, unlike `starts_with`. Verdict strings are lowercase today (`precedence.rs:67`), so nothing diverges yet.

Extract one `is_routed_correction(conn, id)` helper and one refusal const so the three definitions of "routed" can't drift apart.

**6. A test promised by the spec doesn't check what §9.1 says it checks.**
`tools/tests/ct_proposals.rs:504-531`. `review_gate_refusal_message_survives_unmigrated_brain` checks the byte-identical refusal. It never checks that the audit failure is "disclosed on stderr instead", which spec §9.1 promises. Add `stderr.contains("refused-attempt audit row not written")`. Also, nothing tests the item-less routed guard from item 1.

**7. The lifecycle closeout is incomplete for a status already marked IMPLEMENTED.**
- `spec.md:3` reads `IMPLEMENTED`. AGENTS.md uses `Implemented`, which is how the sibling spec writes it (`contradiction-precedence/spec.md`). The line also carries in-flight text ("Merge held…; review ladder in flight") that will be stale once merged.
- `docs/ROADMAP.md` step 2 absorbs #327, but there is no per-issue line like `#327 — Done — merged YYYY-MM-DD, PR #441, spec …`, which `:114` and `:118` have for their issues. "How status works" requires that line in the cleanup commit.
- `reviews/ledger.md:14` is in-flight scaffolding ("Next per convergence plan: T3 … merge HELD"). AGENTS.md treats ledgers as transient and deletes them in the cleanup commit. Archiving it with the verbatim reviewer outputs and their cost/STATS lines would leave stale forecasts in a permanent spec folder.

Decide in the cleanup commit whether `reviews/` is kept as decision history (and if so, strip the forward-looking lines) or deleted with the LEDGER.

**8. Nit: resolved rows get the wrong refusal message.**
In the resolver, the routed guard runs before the pending check. A CLI decision on a routed proposal that is already resolved gets the routed refusal, not "not pending". The loop treats both as skip-and-move-on, so this is cosmetic.

### Verified clean
- **Guard placement.** The resolver guard sits inside the `ImmediateTx`, before any write. `!auto_approve` exempts only the auto paths. `approve_by_rule` never touches `route` verdicts (`supersession.rs:167`), and the app's auto path is a Tauri command (`proposals_api.rs:85-96`).
- **No existing test breaks.** The W2 tests and `review_refuses_fact_update_on_human_target` assert only `contains("app")` / `contains("desktop app")`, which the new message satisfies.
- **`signature_list` decoupling.** Both queries are NULL-safe, and only rows stamped exactly `desktop-ui` clear the list.
- **`os_account()` reserved-label filter.** It's correct, and the test uses `temp_env` (a declared dev-dep).
- **Refusal path.** It never creates a brain and keeps the message byte-identical. The audit failure is non-fatal and printed on stderr.
- **Resolution audit row.** It's written inside the transaction with `entity_id = Some(proposal_id)`, which `commit.rs:3887` confirms. The rollback test's `"audit log insert failed"` string matches `commit.rs:101`.
- **W6.3 supersession.** It's recorded, and no other passage of the earlier spec still claims the CLI counts as a confirmation.

**Verdict: APPROVE WITH NITS.** No correctness blockers. Before merge, fix the stale `ResolveOptions` and `review_approve_with_profile` docs and the spec §8 drift, and settle item 1 and the cleanup-commit items (ROADMAP line, status casing, `reviews/` disposition).

--- STATS: models=claude-opus-5-5 turns=29 cost=$1.1466 ---
