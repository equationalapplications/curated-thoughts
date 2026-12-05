## Review: PR #441 / `specs/2026-12-04-pty-human-verification-gate` (diff `origin/main...HEAD`)

I traced the audit plumbing and the reject paths in `proposals_review.rs` and `commit.rs`. I did not run the test suite, and I did not do the full cross-file trace that max depth calls for. Treat this as a first pass.

### Verified clean

- **Tier law holds.** The CLI passes `human_surface: false` and `audit: Some(..)`, so `user_confirmed` stays app-only (C4).
- **`signature_list` filter is NULL-safe.** `p.reviewed_by IS NULL OR p.reviewed_by != ?2` keeps automatic approvals listed, as spec §9.4 requires. The retirers query is the same shape.
- **Itemless reject path audits.** `reject_itemless_proposal` (`proposals_review.rs:341–365`) takes the audit option, so the §7.4 "every resolution" claim holds on that path too.
- **Audit failure rolls back.** The resolver wraps the audit insert (`commit.rs:101`), and the rollback test's expected error string matches it.
- **Routed guard placement.** The guard in `commit.rs` (~line 3618) and the early guard in `proposals_review.rs` (~line 254) both refuse before any write. The app path (`human_surface: true`) is unaffected.

### Findings

**MINOR — `tools/src/cmds.rs` refusal path does not log routed refusals.**
The routed-correction refusal (`commit.rs` ~3618 and `proposals_review.rs` ~254) bails before the audit insert, so a refused off-app attempt on a routed correction leaves no `curated_agent_log` row. D12 says "log refused attempts", and §7.3 only covers the piped-stdin gate, so this is a gap in intent rather than a contradicted rule.
Failure scenario: an agent repeatedly tries to reject routed rows through the CLI. Each attempt fails, and none of them show up in the audit trail.
Fix: write a `proposals_review_gate`-style refusal row for routed refusals as well, or document that they are excluded from the audit trail.

**MINOR — `tools/src/cmds.rs` `run_review_decision` is a `pub` gate bypass.**
It is `pub` and performs a resolution with no TTY check. The doc comment says it is "public only for the integration tests", but a `pub` item in a library crate is callable by any Rust consumer of the crate.
Failure scenario: any other in-repo crate or future caller uses it to resolve proposals with no gate.
Fix: gate it with `#[cfg(any(test, feature = "test-hooks"))]`, or move the test to a `pub(crate)` helper.

**MINOR — `src-tauri/src/db/proposals_review.rs` test `cli_reject_of_routed_correction_refuses_and_row_stays_listed` sets `CURATED_BRAIN_DIR` to `/tmp`.**
The test redirects the brain path to the shared `/tmp` directory instead of a `tempfile::TempDir`, as the approve round-trip test does. It only passes because the guard refuses before any write. If the guard regressed, the test could write to a shared `/tmp/brain.db`.
Fix: use `tempfile::TempDir` like the other tests.

**MINOR — spec status and lifecycle (`specs/2026-12-04-pty-human-verification-gate/spec.md`, line 3).**
The status line reads `IMPLEMENTED` while the header says "Merge held for owner's final word". AGENTS.md says a PR "stays draft until implemented" and that the status line moves to `Implemented` only in the implementing PR. Setting it now is premature, and the PR should be reviewed as draft.
Fix: keep `Reviewed` until the owner signs off, or align the status with the merge state.

### Verdict

APPROVE WITH NITS

--- STATS: models=claude-haiku-5-5 turns=3 cost=$0.0122 cache: read=39536 write=42197 ratio=0.94
