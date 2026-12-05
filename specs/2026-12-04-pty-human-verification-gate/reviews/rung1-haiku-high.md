## Findings

**MAJOR: the refusal message changes on a reachable path, breaking the byte-identical contract**

- **Where:** `tools/src/cmds.rs` ~L2449–2460 (the `if paths.db_path.exists()` block in the `!is_terminal()` branch). The `?` on `Connection::open` and on `log_agent_access_checked_with_summary` (`src-tauri/src/db/commit.rs` L96–101) propagates before the `anyhow::bail!` with the refusal text runs.
- **Failure scenario:** `brain.db` exists but has no `curated_agent_log` table. The `mcp_server.rs` comment (~L368–375) notes this happens: a brain last touched by an older build may lack later schema. The INSERT fails with "audit log insert failed for proposals_review_gate: no such table…". The operator sees that error instead of the pinned refusal text. A busy DB (the desktop app holding a write lock) fails the same way, since the open has no busy timeout. The gate still exits nonzero, so the human gate itself holds, but the spec's §7.3/§9.1 promise that the message stays byte-identical is broken.
- **Test gap:** `review_gate_refusal_writes_audit_row_and_keeps_message` only covers an initialized DB. Nothing covers an existing-but-unmigrated or locked file.
- **Fix:** Keep the refusal text as the operator-facing error no matter what the audit write does. Either log the audit error to stderr and still bail with the pinned message, or wrap it as `bail!("{REFUSAL}")` with the audit failure appended as context. If the owner wants the audit failure to be fatal, that is a spec decision and needs a ruling. Add a test for a `brain.db` file with no `curated_agent_log` table that asserts the pinned message.

**MINOR: `run_review_decision` panics on an unexpected decision**

- **Where:** `tools/src/cmds.rs`, `run_review_decision`, the `other => unreachable!(...)` arm.
- **Why it matters:** This is a `pub` function reachable from tests and any future caller. A bad string panics rather than returning `Err`.
- **Fix:** Return `anyhow::bail!("unknown review decision {other:?}")`.

**MINOR: process references in source comments**

- **Where:** `queue.rs` (~L519–524), `cmds.rs` (~L2437, L2445–2448), and the test doc comments.
- **Why it matters:** Comments cite "PR #441", "owner ruling", "owner-approved edge case 2", and "review note 2". These are review-process artifacts that go stale once the PR merges. The rule-level content (Q3 = No, app-only signing) belongs in the spec and the decision record.
- **Fix:** Keep the behavioral rationale and drop the PR and ruling references.

## Checked and clean

- `queue.rs` filter change: `reviewed_by != ?2` combined with `IS NULL` is NULL-safe. The retirers `= ?1` change matches the Q3 ruling. The new CLI-stays-listed test covers the flipped behavior.
- `ReviewOptions.audit`, `review_approve_with`, `review_reject_with`, and `ResolveAudit` all exist in `src-tauri/src`, so the plumbing compiles against the real surface.
- The embed profile is loaded only on the `y` path, which preserves the prior behavior.

**Verdict: REQUEST CHANGES** (the one MAJOR: the refusal message must stay byte-identical on the unmigrated-brain and locked-DB paths).

--- STATS: models=claude-haiku-5-5 turns=4 cost=$0.0092 cache: read=71025 write=31052 ratio=2.29
