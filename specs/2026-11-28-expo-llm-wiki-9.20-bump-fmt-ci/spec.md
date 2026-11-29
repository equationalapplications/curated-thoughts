# Spec: expo-llm-wiki 9.20.1 adoption + rustfmt CI gate

Status: Reviewed — APPROVED 2026-11-28 (Kurt, Discord msg 1576402727355944971).
Approved scope: tasks 1 and 2 below (bump + ledger-valve port) land on this
PR now. The tree-wide `cargo fmt` + CI `fmt --check` half is a fast-follow
PR that starts right after lane PRs #406–#409 merge, and its format commit
must add `.git-blame-ignore-revs` (owner ruling, same message).
Owner: Kurt VanDusen / Hermes Agent (Tessera)
Date: 2026-11-28
Owner directive (Kurt, Discord 2026-11-28): adopt the latest expo-llm-wiki
packages and patterns, and add rust formatting with fmt to CI, in one PR.
Prior lane: `specs/engine-9x-adoption/spec.md` (8.0.2 → 9.18.0, merged).
Authority check: checked against `INTENT.md` §12 ("The Rust side follows the
engine's words") on 2026-11-28. Task 3 mirrors the engine's prune-time
ledger valve verbatim in semantics; the one adaptation (whole-DB scope vs
the engine's per-entity scope) is disclosed in §5.

## 1. Problem

Curated Thoughts pins six first-party package lines at 9.18.0 while
expo-llm-wiki is at 9.20.1. Three engine releases (9.18.1, 9.19.0, 9.20.0,
9.20.1) landed on 2026-11-28. One engine fix closes a growth hole CT still
has: CT's Rust side never trims or confirms `llm_wiki_vector_removals`
ledger rows, so pending rows accumulate without bound in hookless brains.
The engine fixed this in 9.19.0 with a prune-time drain valve.

The repo also has no `cargo fmt` gate in CI. Whole-tree `cargo fmt --check`
is red on main today: 372 diff hunks in `src-tauri`, 124 in `tools`.

## 2. Evidence (verified 2026-11-28)

Anchors cite origin/main `c0959527` and expo-llm-wiki tag `v9.20.1`.

1. Pins live in four places: `package.json` pnpm overrides lines 8-9
   (`core-llm-wiki`, `core-okf`), `package.json` dependencies lines 50-53
   (`core-llm-wiki`, `react-llm-wiki`, `schema-org-llm-wiki`,
   `schema-software-org`), all `"9.18.0"`; and
   `src-tauri/src/db/schema_guard.rs:8`
   `PINNED_CORE_LLM_WIKI_VERSION: &str = "9.18.0"`.
2. Engine delta v9.18.0..v9.20.1 touches only
   `packages/core/src/{WikiMemory.ts, repositories/EntryRepository.ts,
   repositories/VectorRemovalRepository.ts, services/MaintenanceService.ts,
   services/SourceStoreService.ts, types.ts, utils/diagnostics.ts}` plus
   tests. Features: paged `listStoredSources` keyset variant and
   `hasStoredSource` point probe (9.20.0); prune-time pending-ledger valve,
   `trimPendingOverflow`, `vector_removals_backlog` and
   `vector_removals_trim_failed` diagnostic codes (9.19.0); source-store
   index/query fixes (9.18.1); wiki-memory precision fixes (9.20.1).
3. The engine DB layer is byte-unchanged in this range:
   `git diff --name-only v9.18.0..v9.20.1 -- packages/core/src/db/` is
   empty, and the `setupDatabase` bootstrap in `schema.ts` is unchanged.
   The verbatim DDL mirror (`LLM_WIKI_PACKAGE_DDL`), the schema-guard
   column sets, and the `ddl_compat` extractor need no changes.
4. CT's JS import surface is untouched by the delta. CT imports types and
   `createWiki` only (`src/lib/wikiAdapter.ts:2`, `src/lib/ontologySeed.ts:1`,
   `src/__tests__/engine9-setup-compat.test.ts:35-36`,
   `scripts/engine-setup-probe.mjs:28`). CT calls none of the new APIs
   (`listStoredSources`, `hasStoredSource`, `trimPendingOverflow` — grep
   zero hits in `src/` and `src-tauri/src/`).
5. The growth hole: CT mirrors the ledger and its triggers
   (`src-tauri/src/db/okf_ddl.rs:183-217`). The only
   `DELETE FROM llm_wiki_vector_removals` statements in `src-tauri/src/`
   are trigger bodies and test code. No Rust statement sets `confirmed_at`,
   and no prune path deletes pending rows. `run_wiki_prune`
   (`src-tauri/src/lib.rs:3030`) calls only `prune_old_librarian_inferred`.
6. The engine valve (commit `d8185687`, `MaintenanceService.ts`): at prune
   time, best-effort, hookless stores only — when the external index is
   NOT in use, trim pending rows beyond a 10 000-row cap in ≥5 000-row
   chunks (`trimPendingOverflow`, guarded inside its transaction by a
   re-check of `external_index_in_use`); when the external index IS in use
   and host-owned, emit a `vector_removals_backlog` diagnostic when pending
   count exceeds 500 and delete nothing; any failure emits
   `vector_removals_trim_failed` and is never rethrown. The valve runs as
   its own step outside every prunable/retention guard.
7. Age gates do not block this bump. `pnpm-workspace.yaml` excludes
   `@equationalapplications/*` from `minimumReleaseAge` (first-party rule,
   SOP amended 2026-11-24). `.github/workflows/dependency-release-age.yml`
   checks Cargo.lock and Python lockfiles only; the workflow header states
   the JS side is gated by `pnpm-workspace.yaml`. This PR changes no
   Cargo.lock entry.

## 3. Proposed change (one PR, four commits)

1. `chore(deps): adopt expo-llm-wiki 9.20.1` — bump the six dependency
   lines, the two pnpm overrides, and `PINNED_CORE_LLM_WIKI_VERSION` to
   9.20.1; regenerate `pnpm-lock.yaml`. Disclosed: `.releaserc.json`
   releases a patch on `chore(deps)`, so merging cuts CT 3.21.1.
2. `style(rust): apply cargo fmt to src-tauri and tools` — whole-tree
   `cargo fmt` on both crates. Formatting only; no hand edits ride in this
   commit.
3. `ci(rust): add cargo fmt --check gates` — add fmt check steps for both
   manifests to `.github/workflows/ci.yml` so the gate is green from the
   commit that formats the tree onward. `ci:` type releases nothing.
4. `fix(prune): port the engine's prune-time ledger valve` — trim the
   `llm_wiki_vector_removals` pending backlog inside `run_wiki_prune`,
   following the engine's semantics (evidence §2.6): trim only when the
   external index is not in use; cap 10 000, chunk 5 000; emit the backlog
   warning at 500 pending when the external index is in use; every failure
   logs and never fails the prune. RED-first tests cover: trim fires above
   the cap and stops at it; nothing is deleted while
   `external_index_in_use` is `1`; a prune with a healthy ledger is a
   no-op; prune still succeeds when the trim statement errors.

## 4. Files touched

- `package.json`, `pnpm-lock.yaml` (bump).
- `src-tauri/src/db/schema_guard.rs` (pin constant only).
- `src-tauri/src/lib.rs` (`run_wiki_prune` valve + unit tests).
- `.github/workflows/ci.yml` (fmt gates).
- All files `cargo fmt` reformats in `src-tauri/` and `tools/`.
- `specs/2026-11-28-expo-llm-wiki-9.20-bump-fmt-ci/` (this folder).

## 5. Rejected alternatives and disclosed adaptations

- Adopting the paged `listStoredSources` / `hasStoredSource` APIs: CT has
  no call sites. Adoption would be new feature work with no consumer.
  Rejected in this PR; no follow-up owed.
- Per-entity valve scope (the engine's shape): CT's prune is whole-DB, not
  per-entity. The port applies the same cap, chunk, and guards with no
  `entity_id` filter. This is the one semantic adaptation; INTENT §12
  still holds (same states, same verbs, same thresholds).
- Formatting only new hunks (the lane rule during the memory-sharpening
  epic): a CI `--check` gate needs a clean tree, so the gate would be
  permanently red. Rejected; the whole-tree format lands here instead.
  Known cost: the four open lane PRs (#406–#409) will need a rebase pass
  over the format commit; disclosed to the owner before merge.

## 6. Test plan

Gates on the PR head, in order, all exit codes read:

1. `pnpm install` (lockfile regen) then grep `pnpm-lock.yaml` for resolved
   9.20.1 on all six packages.
2. `pnpm test` (frontend suite, includes `engine9-setup-compat` against
   the real 9.20.1 engine) and `pnpm typecheck`.
3. `cargo fmt --check --manifest-path src-tauri/Cargo.toml` and
   `--manifest-path tools/Cargo.toml` — exit 0.
4. `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
   --features test-utils -- -D warnings` and the tools equivalent — exit 0,
   proving the format commit added no lint regressions.
5. `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils
   --lib` — zero failures, including the new valve tests and the
   `ddl_compat` mirror test against the installed 9.20.1 dist.
6. `cargo test --manifest-path tools/Cargo.toml` — zero failures.

## 7. Rollback

Revert the PR; the pin returns to 9.18.0 and the ledger valve disappears
with it. No schema or data migration exists in this PR, so a revert never
strands a brain file.
