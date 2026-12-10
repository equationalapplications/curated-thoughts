# Plan — commit-side decision contract, skipped-item identity, stale-area sweep (#423 + #424 + #365)

**Status:** Draft (awaiting owner plan approval; Tier-3 Opus review runs before implementation per the Nov 19 2026 directive)
**Branch:** lane/423-424-365-commit-contract (the spec branch IS the implementation branch)

## Commits

Each commit: RED test first (verified failing), then the fix, then green run read from real output.

- **C1 — #423 decision-per-item bail.** RED: `resolve_proposal_stores_no_silent_rejections` family in `src-tauri/src/db/commit.rs` tests (subset resolve → error naming the missing id; both items pending; DB unchanged). Fix: pre-transaction completeness check in `resolve_proposal_with`. Sweep callers again post-fix (`resolve_proposal_cmd` desk frontend path, MCP decide tool path); fix any partial-set caller found in this commit.
- **C2 — #424 schema + identity write.** RED: event-carries-skipped-ids test. Fix: `skipped_item_ids` column via schema-guard migration; skipped-id vectors on `CommitContext`; `write_resolution_event` population.
- **C3 — #424 harvest inspection-only.** RED: pack-with-recorded-skip → inspection-only test in `tools/src/harvest.rs`. Fix: harvest reads the paired event's `skipped_item_ids`, marks inspection-only, pairs flagged item to recorded skip.
- **C4 — #365 rename-time payload sweep.** RED: pending-payload-swept / resolved-payload-untouched tests in `src-tauri/src/db/areas_rename.rs`. Fix: sweep inside the rename transaction over the merge group.
- **C5 — cleanup.** Spec Status → Implemented; delete `plan.md` and `LEDGER.md`; `gh pr ready` per the ONE-PR lifecycle.

## Per-commit tests

Run with `--manifest-path` (repo is not a workspace):

- C1/C2/C4: `cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils`
- C3: `cargo --manifest-path tools/Cargo.toml test --lib --features test-utils`
- Ship gate: both suites green; `cargo fmt --check` on touched files; no NEW clippy findings.

## Risks

- The 3.1 bail changes `resolve_proposal_with` used by every resolve path — the caller census in spec §2 is the mitigation; any missed caller is a same-PR fix.
- The `llm_wiki_events` schema change must follow the schema-guard pattern; a wrong migration order breaks fresh-DB init — covered by the existing migration test family.
- The rename sweep serializes with acceptance only at the SQLite level (CLI vs app process). The sweep rides the rename's existing IMMEDIATE transaction; spec notes resolved proposals untouched. Residual race (resolve concurrent with rename) is accepted and noted in the ledger working notes — same exposure as today.
