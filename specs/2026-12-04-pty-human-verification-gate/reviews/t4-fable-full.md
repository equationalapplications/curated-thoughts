<!-- verbatim opus-review wrapper output (T4 Fable, effort high), range origin/main...HEAD (seat clone, merge-base diff), fence attached, cost $2.5802 / 9 turns, head 4cacba8f. PROCESS NOTE: opened with --range; the SOP letter says the T4 phase opener is a full --pr review — deviation disclosed, same head + identical merge-base diff. -->

## Review: `origin/main...HEAD` (PR #441, PTY gate #327/D12)

Static review with Read/Grep only; I did not run cargo or any tests.

### BLOCKER
None.

### MAJOR

**1. The lifecycle closeout is not in the range, so HEAD is not mergeable under AGENTS.md.**
- `specs/2026-12-04-pty-human-verification-gate/spec.md:3` reads `IMPLEMENTED` (AGENTS.md uses `Implemented`) and still carries in-flight text ("Merge held…; review ladder in flight").
- `docs/ROADMAP.md` has no dated done mark for #327 (the only mentions are `:135-144` and `:316`).
- `specs/2026-12-04-pty-human-verification-gate/reviews/ledger.md:15` still holds forward-looking scaffolding ("Next per convergence plan: T3 … merge HELD").

AGENTS.md requires all three in the same-PR cleanup commit, "never written after a merge". The ledger already tracks this as deferred to Step 8, so this is a merge gate rather than a code defect.

### MINOR

**2. The signing list clears on a label, not on the human surface, and the masquerade fix covers only one entry point.**
- **Where:** `src-tauri/src/db/queue.rs:529-542` excludes any proposal with `reviewed_by = 'desktop-ui'`. The CodeRabbit fix filters that label only in `os_account()` (`proposals_review.rs:74-90`).
- **Failure scenario:** `review_approve(conn, pid, "desktop-ui")` succeeds off-app at agent tier, which an existing test pins (`proposals_review.rs:~837-850`). `approve_proposal_shim` also stamps `DESKTOP_REVIEWER` with no `human_surface` (`review_shim.rs:~211-223`). Either path leaves an agent-tier fact that drops out of "Your corrections" unsigned, contradicting the `queue.rs:519-525` comment.
- **Reachability:** latent. The shims have no live callers, and the CLI now goes through `os_account()`.
- **Fix:** in the resolver, refuse or normalise the reserved label when `!human_surface` and update the test at `:850`. Otherwise name the residual in spec §7.6, whose sweep claims every `DESKTOP_REVIEWER` consumer was checked.

**3. The CLI queue still offers routed corrections it can never decide.**
`pending_review_queue` filters on status only (`proposals_review.rs:~458`), and the card (`tools/src/cmds.rs:2588+`) does not mark routed rows. Every session, a human on headless SSH presses `y` or `n`, gets `ROUTED_REFUSAL`, and moves on. Tag the card "app-only" or skip these rows with a one-line notice.

**4. Operator-facing text overclaims the audit.**
- `tools/src/bin/ct.rs:291-296` (the `--help` text) says "Refusals and resolutions log to `curated_agent_log`".
- `tools/src/cmds.rs:~2446-2448` says "Every refusal and every resolution below writes a … row".

The gate row is best-effort, it is skipped when no DB exists, and routed refusals write nothing (spec §7.6 item 5). Reword both to match.

**5. The spec contradicts itself in three places.**
- §12 says hardening `os_account()` is "not this lane", but §8 lists the reserved-label filter as shipped, and no §7 clause specifies it.
- §10 says "All residual effects are visible and auditable after §7.4", but §7.6 items 4 and 5 name a 90-day prune and unlogged routed refusals.
- C3 says refused attempts "must be logged", but §7.3 as amended makes the log best-effort.

**6. `README.md:72` is stale against this PR.**
It says "proposal decisions are human-only, in the app and `ct proposals review`". The PR's position is that CLI approvals are agent tier, are not a person's confirmation, and that routed corrections are app-only.

**7. Nit: `os_account()` applies the filter after `find_map`.**
`proposals_review.rs:82-89`: with `USER=desktop-ui` and a valid `USERNAME`, it returns `None` and falls back to `cli-operator` instead of trying `USERNAME`. Move the reserved-label test inside the `find_map` closure.

**8. Nit: wrong citation in two comments.**
`queue.rs:589-595` and `proposals_review.rs:~148-151` say the lowercase `route` verdict comes from `supersession.rs`. It is defined at `librarian/precedence.rs:67`.

**9. Nit: a test claims "exactly" but does not check it.**
`tools/tests/ct_proposals.rs`, `review_gate_refusal_writes_audit_row_and_keeps_message`: `query_row` passes with one or more rows. Add a `COUNT(*) = 1` assertion.

### Verified clean
- **Resolver guard.** `commit.rs:3619-3633` sits inside the `ImmediateTx` (`:3587`) before any write. `!auto_approve` exempts only the automatic paths.
- **Callers.** The only production paths with `human_surface: false` and `auto_approve: false` are `review_approve_with` and `review_reject_with` (`proposals_review.rs:212`, `:320`). The app passes `human_surface: true` (`proposals_api.rs:90`, `:169`, `:233`). The `human_surface: true` in `tools/src/harvest.rs` is test-only.
- **Item-less path.** The early guard runs after the pending check and before `reject_itemless_proposal`, and has its own test.
- **`signature_list` queries.** Both are NULL-safe, and the routed query requires `p.model` as well as `route/%`, so it matches `is_routed_correction`.
- **Audit plumbing.** The writer's argument order matches the call in `cmds.rs`. Resolution rows ride the transaction, and the rollback test's error string matches `commit.rs:101`.
- **App visibility.** `db/events.rs:113-118` puts `curated_agent_log` rows on the app's activity timeline, so gate refusals and CLI resolutions show up there. This supports the "visible after the fact" claim.
- **Refusal path.** It never creates a brain, because the `exists()` check precedes the open. Rung 1's "no busy timeout" concern does not hold if rusqlite's default 5-second busy timeout applies, as I recall it does; I did not confirm that against the pinned version.
- **Sibling spec.** Nothing else in the contradiction-precedence spec (`:203-212`, `:410-416`, W6 criteria and tests) still says the CLI counts as a confirmation.
- **Test scaffolding.** `temp-env`, `tempfile`, `rusqlite` and the helper functions the new tests use all exist in `tools`.

**Verdict: APPROVE WITH NITS — no code blockers; do not merge until the Step-8 cleanup commit (item 1) lands, and fold items 2–6 or record them as accepted.**

--- STATS: models=claude-fable-5-2 turns=9 cost=$2.5802 ---
