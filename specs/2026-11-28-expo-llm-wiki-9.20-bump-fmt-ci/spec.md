# Spec: expo-llm-wiki 9.20.1 adoption + rustfmt CI gate

Status: Implemented — merged 2026-11-28 Eastern, PR #411. (This status
line was corrected 2026-12-01 in PR #426, owner D7 class — the same-PR
cleanup was missed.) The §8 fast-follow half — whole-tree `cargo fmt`
(77 files) + `.git-blame-ignore-revs` + `ci.yml` fmt `--check` gates —
merged 2026-12-09 Eastern, PR #476 (format commit `253d810d`). Review trail: Tier-3 Opus plan review CONVERGED (2 cycles);
owner spec review folded (Kurt, Discord msg 1576425446537699482; note
review dates in this spec are UTC); CodeRabbit diff review Minor fixed
(2003921); final Opus full-diff review APPROVE WITH NITS (0 MAJOR,
0 MINOR; nits folded — this cleanup commit). The tree-wide
`cargo fmt` + CI `fmt --check` half is a fast-follow PR that starts
right after lane PRs #406–#409 merge, and its format commit must add
`.git-blame-ignore-revs` — which lands as its own tiny commit right
after the format commit (a commit cannot contain its own SHA). See §8.
Owner: Kurt VanDusen / Hermes Agent (Tessera)
Date: 2026-11-28
Owner directive (Kurt, Discord 2026-11-28): adopt the latest expo-llm-wiki
packages and patterns, and add rust formatting with fmt to CI, in one PR.
Prior lane: `specs/engine-9x-adoption/spec.md` (8.0.2 → 9.18.0, merged).
Authority check: checked against `INTENT.md` §12 ("The Rust side follows the
engine's words") on 2026-11-28. Commit 2 mirrors the engine's prune-time
ledger valve verbatim in semantics; the two adaptations (whole-DB scope vs
the engine's per-entity scope; the backlog warning not gated on
`owner === 'host'`, because CT is always the host) are disclosed in §5.

## 1. Problem

Curated Thoughts pins six first-party package lines at 9.18.0 while
expo-llm-wiki is at 9.20.1. Four engine releases (9.18.1, 9.19.0, 9.20.0,
9.20.1) landed on 2026-11-28. One engine fix closes a growth hole CT still
has: CT's Rust side never trims or confirms `llm_wiki_vector_removals`
ledger rows, so pending rows accumulate without bound in hookless brains.
The engine fixed this in 9.19.0 with a prune-time drain valve.

The repo also has no `cargo fmt` gate in CI. Whole-tree `cargo fmt --check`
is red on main today: 372 diff hunks in `src-tauri`, 124 in `tools`
(496 files total). The gate is part of the deferred fast-follow (§8), so
this PR never runs `cargo fmt --check` against the still-red tree.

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
8. Lockstep releases (owner cleanup 3, verified 2026-11-29 via
   `npm view`): `@equationalapplications/core-llm-wiki`, `core-okf`,
   `react-llm-wiki`, `schema-org-llm-wiki`, and `schema-software-org` all
   publish `9.20.1` in lockstep, so the `core-okf` pnpm override moves to
   9.20.1 alongside `core-llm-wiki`.

## 3. Proposed change (this PR: two commits)

1. `chore(deps): adopt expo-llm-wiki 9.20.1` — bump the six dependency
   lines, the two pnpm overrides (core-llm-wiki AND core-okf — lockstep
   verified, evidence §2.8), and `PINNED_CORE_LLM_WIKI_VERSION` to
   9.20.1; regenerate `pnpm-lock.yaml`. Disclosed: `.releaserc.json`
   releases a patch on `chore(deps)`, so merging cuts CT 3.21.1.
2. `fix(prune): port the engine's prune-time ledger valve` — trim the
   `llm_wiki_vector_removals` pending backlog inside `run_wiki_prune`,
   following the engine's semantics (evidence §2.6), with these pins:
   - Oldest-first FIFO trim order, matching
     `trimPendingOverflow`: the cap boundary is the pending row at
     `ORDER BY seq DESC LIMIT 1 OFFSET 10000` (newest row just past the
     cap), the chunk boundary is the pending row at
     `ORDER BY seq ASC LIMIT 1 OFFSET 4999`, cutoff = MIN of the two;
     the DELETE removes pending rows at or below the cutoff, so the
     oldest pending rows go first. Bound per prune pass (owner review
     2026-11-29, Discord msg 1576425446537699482, verified against
     `d8185687`: the valve calls `trimPendingOverflow` ONCE per prune and
     that call runs ONE cutoff-bounded DELETE — there is no loop). For
     N < 10 000 pending rows the cap row does not exist and the valve
     trims nothing. With 10 000 ≤ N ≤ 15 000, one pass reaches the
     10 000 cap: the cutoff is the seq of the cap boundary row (defined
     by the OFFSET probes above — a seq VALUE, not a row count), and it
     deletes N − 10 000 ≤ 5 000 rows (a COUNT, equal to the cutoff's seq
     only when pending seqs are contiguous). With N > 15 000 each
     prune trims exactly 5 000 (cutoff = chunk boundary), converging to
     the cap after ⌈(N − 10 000) / 5 000⌉ passes. "The newest 10 000
     survive" holds at convergence, not necessarily after one pass.
   - No cap row → no trim (the engine's `if (!capRow) return 0`).
   - The external-index marker is re-checked INSIDE the trim transaction:
     the DELETE carries `AND NOT EXISTS (SELECT 1 FROM llm_wiki_meta
     WHERE key = 'external_index_in_use' AND value = '1')`, and the
     probes plus the DELETE share one transaction.
   - Warn path: when the external index is in use, the backlog warning
     fires above 500 pending rows and stays quiet at 500 or fewer; only
     the exact marker value `'1'` blocks the trim (absent or `'0'`
     trims).
   - Pending-only everywhere (owner review 2026-11-29): `confirmed_at
     IS NULL` appears explicitly on BOTH seq boundary queries, on the
     >500 warn count, and on the DELETE — confirmed rows are never
     counted, never boundary rows, and never deleted, exactly as in the
     engine SQL.
   - Every failure logs and never fails the prune; the valve runs as its
     own best-effort step, outside the librarian prune's result path.
   - Unit tests assert: the oldest pending rows are removed while the
     newest 10 000 survive at convergence; nothing is deleted while
     `external_index_in_use` is `1`; the warning fires above 500 and
     stays quiet at or below 500; a healthy ledger is a no-op; and a
     real unit test proves the prune still SUCCEEDS when the trim step
     errors (an injected-trim seam on the extracted prune-steps fn —
     the trim error is logged as `vector_removals_trim_failed` while the
     librarian prune's result still propagates normally).
   RED-first: pins written before the implementation, failing output
   captured, then implement, then green.

## 4. Files touched

- `package.json`, `pnpm-lock.yaml` (bump).
- `src-tauri/src/db/schema_guard.rs` (pin constant only).
- `src-tauri/src/lib.rs` (`run_wiki_prune` valve + unit tests).
- `specs/2026-11-28-expo-llm-wiki-9.20-bump-fmt-ci/` (this folder).

## 5. Rejected alternatives and disclosed adaptations

- Adopting the paged `listStoredSources` / `hasStoredSource` APIs: CT has
  no call sites. Adoption would be new feature work with no consumer.
  Rejected in this PR; no follow-up owed.
- Per-entity valve scope (the engine's shape): CT's prune is whole-DB, not
  per-entity. The port applies the same cap, chunk, and guards with no
  `entity_id` filter. Adaptation 1; INTENT §12 still holds (same states,
  same verbs, same thresholds).
- Owner-gated warning (the engine warns only when `owner === 'host'`):
  CT's Rust prune is the host by construction, so the warning fires
  whenever the external index is in use and pending rows exceed 500.
  Adaptation 2, disclosed here and in the commit body.
- Formatting only new hunks (the lane rule during the memory-sharpening
  epic): a CI `--check` gate needs a clean tree, so the gate would be
  permanently red. Rejected; the whole-tree format goes to the deferred
  fast-follow (§8), keeping the four open lane PRs (#406–#409) free of
  496-file conflicts mid-flight.

## 6. Test plan

Gates on the PR head, in order, all exit codes read:

1. `pnpm install` (lockfile regen) then grep `pnpm-lock.yaml` for resolved
   9.20.1 on all six packages.
2. `pnpm test` (frontend suite, includes `engine9-setup-compat` against
   the real 9.20.1 engine) and `pnpm typecheck`.
3. `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
   --features test-utils -- -D warnings` and the tools equivalent — exit 0.
4. `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils
   --lib` — zero failures, including the new valve tests and the
   `ddl_compat` mirror test against the installed 9.20.1 dist.
5. `cargo test --manifest-path tools/Cargo.toml` — zero failures.

## 7. Rollback

Revert the PR; the pin returns to 9.18.0 and the ledger valve disappears
with it. No schema or data migration exists in this PR, so a revert never
strands a brain file.

## 8. Deferred to fast-follow PR (post #406–#409 merge)

Owner ruling `1, 3`: the fmt half starts right after the active lane PRs
merge. Scope of that PR, moved out of this one:

- `style(rust): apply cargo fmt to src-tauri and tools` — whole-tree
  `cargo fmt` on both crates (formatting only, no hand edits).
- `.git-blame-ignore-revs` lands as its own tiny commit IMMEDIATELY AFTER
  the format commit (owner review 2026-11-29): a commit cannot contain
  its own SHA, so the ignore-file commit references the format commit's
  SHA and must follow it.
- `ci(rust): add cargo fmt --check gates` — fmt check steps for both
  manifests in `.github/workflows/ci.yml`, green from the format commit
  onward (`ci:` type releases nothing).
- Files that therefore do NOT change in this PR:
  `.github/workflows/ci.yml` and every whole-tree reformat file in
  `src-tauri/` and `tools/`.
- The §6 gate this PR deliberately omits: `cargo fmt --check` on the
  whole tree — it fails on main's existing 496 unformatted files and is
  meaningless before the fast-follow lands.
