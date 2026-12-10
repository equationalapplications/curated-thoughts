# Plan — commit-side decision contract, skipped-item identity, stale-area sweep (#423 + #424 + #365)

**Status:** Draft (spec Reviewed 2026-12-10; Tier-3 Opus review runs before implementation per the Nov 19 2026 directive)
**Branch:** lane/423-424-365-commit-contract (the spec branch IS the implementation branch)

## Commits

Each commit: RED test first (verified failing), then the fix, then green run read from real output.

- **C1 — #423 decision-per-item bail.** RED: `resolve_proposal_stores_no_silent_rejections` family in `src-tauri/src/db/commit.rs` tests (subset resolve → error naming the missing id; both items pending; DB unchanged). Fix: completeness check INSIDE the `BEGIN IMMEDIATE` transaction (owner pin — immediately after `ImmediateTx::begin`, before any write; error without committing), NOT an unguarded pre-tx read. Caller sweep post-fix: the TS desk caller is already verified complete-set (`src/lib/tauri.ts` single invoke site fed by `buildDecisions`, which maps over ALL items — owner pin verified 2026-12-10, corroborated by CT kanban 2's origin/main check); fix any partial-set caller found in this commit.
- **C2 — #424 schema + identity write.** RED: event-carries-skipped-ids test. Fix: `skipped_item_ids TEXT` column via a numbered **V36 migration post-V35** in `connection.rs` (owner pin — V35 mirror pattern: body + stamp gated on `stamped >= 22`, stamp fires only when the fresh stamp equals the preceding tail 35 re-read just before stamping, body idempotent via `PRAGMA table_info` check); `schema_guard.rs` `llm_wiki_events` expectation gains the column with a dated CT-local comment (NOT the base package DDL — engine parity, `package_ddl_matches_rust`). Row shape `{"id","reason"}` objects (owner pin). Skipped-id vectors on `CommitContext`; `write_resolution_event` population.
- **C3 — #424 harvest inspection-only.** RED: pack-with-recorded-skip → inspection-only test in `tools/src/harvest.rs`; PLUS the legacy-fallback RED test (owner pin — event with `skipped_item_ids IS NULL` and a non-zero legacy skip count in the summary must also mark inspection-only; NULL never reads as zero skips). Fix: harvest reads the paired event's `skipped_item_ids`, marks inspection-only, pairs flagged item to recorded skip.
- **C4 — #365 rename-time payload sweep.** RED: pending-payload-swept / resolved-payload-untouched tests in `src-tauri/src/db/areas_rename.rs`, plus a payload byte-identity round-trip test (owner pin — every byte outside the matched top-level `area` key unchanged; serde_json builds order-preserving via indexmap, verified live by the test). Fix: sweep inside the rename transaction over the merge group, filtering on BOTH `curated_proposals.status = 'pending'` (join) AND `curated_proposal_items.status = 'pending'`. Outbox: intentionally none — proposal rows are local-only (spec §3.3 note).
- **C5 — cleanup.** Spec Status → Implemented; delete `plan.md` and `LEDGER.md`; `gh pr ready` per the ONE-PR lifecycle (HOLD for owner word per handoff).

## Per-commit tests

Run with `--manifest-path` (repo is not a workspace):

- C1/C2/C4: `cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils`
- C3: `cargo --manifest-path tools/Cargo.toml test --lib --features test-utils`
- Ship gates (owner pin, §5): BOTH lib suites green; the integration suite through `heavy-build.owner` — `cargo --manifest-path src-tauri/Cargo.toml test --tests --features test-utils -- --test-threads=1` (includes `mcp_write_integration`; NOT covered by `--lib`/CI lib gates — the #351 lesson); `cargo fmt --check` on touched files; no NEW clippy findings. No vitest (no TS caller changes).

## Risks

- The 3.1 bail changes `resolve_proposal_with` used by every resolve path — the caller census in spec §2 is the mitigation; any missed caller is a same-PR fix.
- The `llm_wiki_events` schema change must follow the V36/V35 mirror stamp predicate (fresh stamp == preceding tail, re-read before stamping) — a wrong order breaks fresh-DB init and dogfood monotonicity — covered by the existing migration test family and the schema-guard expectation update.
- The rename sweep serializes with acceptance only at the SQLite level (CLI vs app process). The sweep rides the rename's existing IMMEDIATE transaction; spec notes resolved proposals untouched. Residual race (resolve concurrent with rename) is accepted and noted in the ledger working notes — same exposure as today.
- Payload byte-identity (C4): serde_json's order-preserving Map comes from feature unification, not an explicit repo pin — the round-trip RED test verifies it live; if it fails, the surgical string-level replacement fallback (spec §3.3) applies.
