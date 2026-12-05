## Review: `origin/main...HEAD` (PTY Human Verification Gate, #327 item 2)

I traced this statically and did not run any builds or tests.

### BLOCKER

**1. A CLI reject still removes routed corrections from "Your corrections"**
`src-tauri/src/db/queue.rs:598` (routed-row query); claims at `queue.rs:519-525`, `tools/src/cmds.rs:2445-2447` and spec §7.1

The decoupling only changes the committed-fact queries. Pending routed rows are still selected with `p.status = 'pending' AND p.reasoning LIKE 'route/%'`.

**Failure scenario:**
1. An attributed correction targets a human-tier fact. `precedence.rs` routes it (`Route`/`HumanTarget`), and it appears in "Your corrections".
2. A PTY-driving agent runs `ct proposals review` and presses `n`.
3. `review_reject_with` calls `resolve_proposal` with `human_surface: false`. The off-app guard at `commit.rs:3617` only checks *accepted* `fact_update`/`fact_archive` items, so the reject goes through.
4. The status becomes `rejected` and the row leaves the list. Per your own §7.6 item 2, there is no un-reject.

Approving these rows off-app is already refused, so reject is the way an agent can silence them. These are the most sensitive corrections, the ones against facts a person vouched for. The ruling accepted Option D on condition that CLI review could no longer clear the signing list, and that condition is not met. The behaviour predates this diff, but the diff says it is closed.

**Fix:**
- When `!human_surface`, refuse *any* decision, reject included, on a pending proposal with `model = PRECEDENCE_MODEL` and `reasoning LIKE 'route/%'`. Do the check inside the resolver transaction, with the same "only in the desktop app" message.
- Add a test: CLI `n` on a routed proposal errors, the proposal stays pending, and it is still in `signature_list`.
- If the owner wants CLI rejects to remain possible, take that back to them and correct the claims in the spec and comments.

### MAJOR

**2. The earlier contradiction-precedence spec still requires the old behaviour**
`specs/2026-12-03-contradiction-precedence/spec.md:846-850`

W6.3 still says "Owner guardrail 2a: the CLI human stamp counts too… recognized alongside `desktop-ui`." This diff reverses that in code but leaves the text in place. Under this repo's rule that specs win on detail, two specs now contradict each other, and someone following W6.3 could restore the coupling.

**Fix:** amend W6.3 in this PR, marking guardrail 2a as superseded and citing the new ruling.

### MINOR

**3. Audit rows are deleted after 90 days**
`src-tauri/src/db/connection.rs:968-972`

The spec (§7.4, §7.6) relies on `curated_agent_log` to make a queue drain "visible and auditable after the fact", but rows older than 90 days are pruned when the database is opened. `reviewed_by` and the proposal status survive; refused-attempt records do not. State the retention limit in §7.6, or exempt these tool names from pruning if the owner wants them kept.

**4. A third stale tier comment**
`src-tauri/src/db/proposals_review.rs:3-5`

The module doc still says accepted entries stamp `user_confirmed`, which is the error §7.5 sets out to fix (§2.5 found only two). It also still mentions MCP review tools and `ct approve`. Separately, `review_approve_with_profile` no longer has a production caller, although its docs say the CLI uses it.

**5. The spec says auto-approved rows are excluded; the code lists them**
`specs/2026-12-04-pty-human-verification-gate/spec.md:446` and `:470`

Both lines say auto-approved rows stay excluded. The query keeps `reviewed_by IS NULL`, and the new code comment says those rows "stay listed". Correct the spec.

**6. The promised rollback test is missing**
Spec §9.5, line 472

No test in the diff forces the audit insert to fail during a resolution, and my search found no existing one. Add one: drop `curated_agent_log`, call `run_review_decision`, and assert the proposal is still `pending` with no facts written. Also assert `entity_id = proposal_id` in the new audit-row test, since that is what links a row to its decision.

**7. Before merge: spec status**
`spec.md:3`

The status is still `REVIEWED` / "Implementation proceeding". `AGENTS.md` requires `Implemented` before the PR leaves draft. Check whether the roadmap done mark is also due in the cleanup commit.

**Verdict: REQUEST CHANGES**

--- STATS: models=claude-sonnet-5-5 turns=15 cost=$0.5008 cache: read=632949 write=83220 ratio=7.61
