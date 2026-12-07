# Spec: expo-llm-wiki 9.23.0 adoption (OKF v0.3 columns + engine migration v20)

Status: Draft — awaiting owner spec review.
Owner: Kurt VanDusen / Hermes Agent (Tessera)
Date: 2026-12-07
Owner directive (Kurt, Discord msg 1579557760650186876): every EA repo runs
the latest version of the llm-wiki family; first-party packages are always
age-gate exempt. Repo-internal authority: `INTENT.md` §12 ("The Rust side
follows the engine's words"). Prior lanes: `specs/engine-9x-adoption/`
(8.0.2 → 9.18.0) and `specs/2026-11-28-expo-llm-wiki-9.20-bump-fmt-ci/`
(9.18.0 → 9.20.1, PR #411 — that one was bump-only because the engine DB
layer was byte-unchanged in its range; THIS one is not).

## 1. Problem

CT pins six first-party package lines at 9.20.1 while the family's latest
lockstep release is 9.23.0. Unlike the 9.20.1 range, the engine DB layer
CHANGED in v9.20.1..v9.23.0: migration v20 adds two nullable TEXT columns
(`stale_after_raw`, `okf_extra`) to `entries` and `tasks`, and
`setupDatabase`'s CREATE TABLE statements gain the same columns. The moment
CT's JS side runs the 9.23.0 engine against a real brain, that brain
migrates to engine schema v20 — so the Rust DDL mirror, the schema-guard
column sets, the Rust migration mirror, and the `ddl_compat` test MUST move
in the same change, or the schema guard rejects every brain file the engine
has touched. This is the heavy-case pattern from
`references/engine-version-adoption.md`.

## 2. Evidence (verified 2026-12-07)

Anchors cite origin/main `5a3b7ebb` (CT) and expo-llm-wiki tags
`v9.20.1`/`v9.23.0`.

1. Pins: `package.json` pnpm overrides (`core-llm-wiki`, `core-okf`),
   `package.json` dependencies (`core-llm-wiki`, `react-llm-wiki`,
   `schema-org-llm-wiki`, `schema-software-org`, plus `expo-llm-wiki` in
   the workspace importer where present) all `"9.20.1"`;
   `src-tauri/src/db/schema_guard.rs:8`
   `PINNED_CORE_LLM_WIKI_VERSION = "9.20.1"`.
2. Engine delta `git diff --name-only v9.20.1..v9.23.0 --
   packages/core/src/db/` → `migrations.ts`, `okf-trust-writes.ts`,
   `schema.ts`. `schema.ts` diff: +`stale_after_raw TEXT`, +`okf_extra
   TEXT` on both `entries` and `tasks`. `migrations.ts` adds engine
   migration **v20** ("OKF v0.3"): PRAGMA-guarded
   `ALTER TABLE … ADD COLUMN` per table, idempotent, must run outside any
   explicit transaction, no indexes, no backfill (v10 pattern).
3. `okf-trust-writes.ts` delta (#510 line): corrupt okf_verified/okf_sources
   elements are now DROPPED from stored history with a per-call
   `okf_verified_corrupt_dropped` diagnostic on a per-call DiagnosticBuffer
   (flushed only after the write's transaction resolves).
4. Lockstep verified 2026-12-07 via `npm view`: `core-llm-wiki`,
   `core-okf`, `react-llm-wiki`, `schema-org-llm-wiki`,
   `schema-software-org`, `expo-llm-wiki`, `core-llm-tools` all publish
   `9.23.0`. The `core-llm-wiki`/`core-okf` override pair moves together.
5. CT's JS import surface is untouched by the delta features: CT imports
   `createWiki` + types only (`src/lib/wikiAdapter.ts`,
   `src/lib/ontologySeed.ts`, `src/__tests__/engine9-setup-compat.test.ts`,
   `scripts/engine-setup-probe.mjs`). Zero call sites for the new engine
   APIs (export-continue filters #522, `pushDroppedDiagnostic` surface) in
   `src/` and `src-tauri/src/` — grep-verified 2026-12-07.
6. Age gates do not block: `pnpm-workspace.yaml`
   `minimumReleaseAgeExclude: '@equationalapplications/*'` (first-party
   rule; owner directive 2026-12-07 makes latest the REQUIRED target);
   `.github/workflows/dependency-release-age.yml` checks Cargo.lock and
   Python lockfiles only. This PR changes no Cargo.lock entry.
7. Rust mirrors affected: `LLM_WIKI_PACKAGE_DDL`
   (`src-tauri/src/db/okf_ddl.rs`) entries/tasks CREATE TABLE statements;
   schema-guard column sets (`schema_guard.rs` — entries set already has
   `stale_after` and `okf_usage_window`; the NEW columns are
   `stale_after_raw` and `okf_extra` — distinct names, additive only);
   Rust-side migration list in `src-tauri/src/db/connection.rs` (existing
   pattern: `migration_vN_adds_engine_migration_M_columns`, e.g. v24 ==
   engine migration 13). Exact next-Rust-version mapping is a plan-phase
   pin verified against `connection.rs` before implementation.
8. `ddl_compat` reads the INSTALLED engine dist (node_modules) — the test
   passes only after `pnpm install` places 9.23.0, which is why the JS bump
   and the Rust mirror must land in one PR.

## 3. Proposed change (one PR, two commits)

1. `chore(deps): adopt expo-llm-wiki 9.23.0` — bump the dependency lines +
   both pnpm overrides + `PINNED_CORE_LLM_WIKI_VERSION` to 9.23.0;
   regenerate `pnpm-lock.yaml`.
2. `feat(db): mirror engine migration v20 (OKF v0.3 columns)` —
   `LLM_WIKI_PACKAGE_DDL` entries/tasks gain `stale_after_raw TEXT` +
   `okf_extra TEXT` in the engine's exact positions; schema-guard column
   sets gain the same; a new Rust migration mirrors v20's semantics
   (PRAGMA-guarded idempotent adds on both tables, outside any explicit
   transaction, no index, no backfill); `ddl_compat` test asserts parity
   against the installed 9.23.0 dist. RED-first: the guard/ddl pins are
   written against 9.23.0 dist before the mirror lands.
   Disclosed release consequence: `.releaserc.json` cuts a release on
   merge (patch on `chore(deps)`; the `feat(db)` commit makes it a minor
   — CT next minor).

## 4. Files touched

`package.json`, `pnpm-lock.yaml`, `src-tauri/src/db/schema_guard.rs`,
`src-tauri/src/db/okf_ddl.rs`, `src-tauri/src/db/connection.rs` (migration
+ tests), `specs/2026-12-07-expo-llm-wiki-9230-adoption/` (this folder).

## 5. Rejected / deferred (separate decisions, not this PR)

- **OKF v0.3 profile for CT's exporter/importer**: CT's OKF bundle
  read/write is RUST-side (`okf_export_bundle_cmd`, profiles
  `llm-wiki/1|2`; bundle_apply synthesizes v0.1→v0.2 fallbacks). Adopting a
  v0.3 writer/parser is a standalone feature lane with its own spec; this
  PR adopts only the STORAGE columns so brains opened by the 9.23.0 engine
  remain guard-clean. CT's export default stays `llm-wiki/2`.
- **Porting the engine's corrupt-drop trust-write diagnostics** (#510):
  pattern adoption is a separate decision per
  `references/engine-version-adoption.md` — port only if CT's Rust
  okf-trust write path actually shares the hole (accepts corrupt elements
  silently). Plan phase greps the hole and cites engine lines; if present,
  it becomes a fast-follow lane, not this PR.
- **Export-continue filters (#522)**: zero CT call sites; no adoption work.

## 6. Test plan (CI-exact, on the PR head, in order)

1. `pnpm install` regen; grep `pnpm-lock.yaml`: no `9.20.1` resolution
   remains on the six lines; overrides + importers at 9.23.0.
2. `pnpm test` (includes `engine9-setup-compat` against the REAL 9.23.0
   dist) and `pnpm typecheck`, then `pnpm build` (CI frontend job runs the
   full build).
3. `cargo clippy` both manifests, CI form (`--features test-utils` for
   src-tauri, `-D warnings`), shared `CARGO_TARGET_DIR`.
4. `cargo test --features test-utils --lib` (src-tauri) — including the
   new v20-migration tests and `ddl_compat` vs installed 9.23.0 dist.
5. `cargo test` (tools crate) — zero failures.

## 7. Rollback

Revert the PR: pin returns to 9.20.1. Stranded-brain risk: a brain that
already ran under the 9.23.0 engine carries the v20 columns; the 9.20.1
guard would reject it. Mitigation: this PR ships mirror+guard support, so
reverting only the CT side (not re-opening brains in a newer engine app)
stays safe; a full rollback after v20 migration requires the additive-column
drop path documented in the plan (columns are nullable, no indexes — safe to
leave in place under an older guard ONLY if the guard tolerates extra
columns; verify guard behavior in plan phase and record the verdict here).
