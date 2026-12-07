# Spec: expo-llm-wiki 9.23.0 adoption (OKF v0.3 columns + engine migration v20)

Status: Draft — awaiting owner spec review.
Rev 4 (2026-12-07): Opus delta r3 APPROVE WITH NITS — 2 mechanical nits
folded controller-side (leftover :1450 cite → :1451; §4 connection.rs
entry no longer lists the stamp-test edit, which is schema_guard.rs's
plan-phase pin). 0 BLOCKER / 0 MAJOR — Opus phase converged at 3 cycles.
Rev 3 (2026-12-07): folded Opus delta r2 (REQUEST CHANGES — 1 MAJOR + 1
NIT, both premise-verified in-tree: §7 rewritten as two rollback planes —
full git revert is the CI-green source rollback, JS-pins-only revert
STRUCK as non-viable (ddl_compat drift); stamp test cite corrected to
schema_guard.rs:416-428, const to connection.rs:1451).
Rev 2 (2026-12-07): folded Opus review r1 (REQUEST CHANGES — 2 MAJOR,
5 MINOR, all verified in-tree and folded: §7 rollback rewritten on the
guard's exact-match behavior + ungated mirror; §3 Rust step pinned to the
V33/V24 transactional shape as new slot V34; prefixed table names; no
`expo-llm-wiki` pin; ddl_compat.rs + stamp literals in §4; bisect
disclosure; provenance-comment note).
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
lockstep release is 9.23.0. Unlike the 9.20.1 range, the engine DB layer CHANGED in v9.20.1..v9.23.0: migration v20 adds two nullable TEXT columns
(`stale_after_raw`, `okf_extra`) to the `entries` and `tasks` tables
(`llm_wiki_entries`/`llm_wiki_tasks` under CT's prefixed mirror DDL), and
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

1. Pins: `package.json` pnpm overrides (`core-llm-wiki`, `core-okf`,
   `package.json`:8-9), `package.json` dependencies (`core-llm-wiki`,
   `react-llm-wiki`, `schema-org-llm-wiki`, `schema-software-org`,
   `package.json`:50-53) all `"9.20.1"`
   (there is NO `expo-llm-wiki` entry in `package.json` — verified);
   `src-tauri/src/db/schema_guard.rs:8`
   `PINNED_CORE_LLM_WIKI_VERSION = "9.20.1"`. Provenance comments citing
   the 9.20.1 dist (`commit.rs` supersede mirror, `lib.rs`
   `trimPendingOverflow` port) STAY UNCHANGED — per the adoption
   reference, historical "mirror taken from vX" comments are provenance,
   not missed pins.
2. Engine delta `git diff --name-only v9.20.1..v9.23.0 --
   packages/core/src/db/` → `migrations.ts`, `okf-trust-writes.ts`,
   `schema.ts`. `schema.ts` diff: +`stale_after_raw TEXT`, +`okf_extra
   TEXT` on both tables (the engine's `entries` and `tasks`;
   `llm_wiki_entries`/`llm_wiki_tasks` under CT's prefixed mirror DDL).
   `migrations.ts` adds engine
   migration **v20** ("OKF v0.3"): PRAGMA-guarded
    `ALTER TABLE … ADD COLUMN` per table, idempotent, must run outside any
    explicit transaction, no indexes, no backfill (v10 pattern). The
    "outside any explicit transaction" rule is a JS-ENGINE constraint on
    how the engine's own migration runner works — it is NOT carried to
    CT's Rust mirror, which follows its own transactional V33 shape (see
    §3 item 2 and §7).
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
   engine migration 13). This PR adds the NEXT mirror slot (V34, see §3);
   the exact const/stamp mechanics (`ENGINE9_MIRROR_VERSION` literal at
   `connection.rs:1451`, currently 33) are pinned in the plan phase.
8. `ddl_compat` reads the INSTALLED engine dist (node_modules) — the test
   passes only after `pnpm install` places 9.23.0, which is why the JS bump
   and the Rust mirror must land in one PR.

## 3. Proposed change (one PR, two commits)

1. `chore(deps): adopt expo-llm-wiki 9.23.0` — bump the dependency lines +
   both pnpm overrides + `PINNED_CORE_LLM_WIKI_VERSION` to 9.23.0;
   regenerate `pnpm-lock.yaml`.
2. `feat(db): mirror engine migration v20 (OKF v0.3 columns)` —
   `LLM_WIKI_PACKAGE_DDL` `llm_wiki_entries`/`llm_wiki_tasks` gain
   `stale_after_raw TEXT` + `okf_extra TEXT` in the engine's exact
   positions; schema-guard column sets gain the same; a NEW Rust mirror
   step **V34** (next slot after the 9.18.0 mirror step, whose const
   `ENGINE9_MIRROR_VERSION` = 33 at `connection.rs:1451` bumps to 34)
   adds the two columns following the V33/V24 shape: lock-free snapshot;
   only when something is missing, `BEGIN IMMEDIATE`, re-inspect under
   the lock (the concurrent desktop/`--mcp` open race), apply, `COMMIT`;
   stamp written gated on `MAX(version) >= 22`, on every open once
   stamped. **The engine's "outside any explicit transaction" rule is a
   JS-engine constraint and is NOT carried to the Rust side** — CT's
   Rust mirror runs INSIDE the `BEGIN IMMEDIATE` transaction (copying
   the engine's transactionless form would reopen the duplicate-column
   race the V33 shape exists to close — Opus review r1 M2).
   `ENGINE9_MIRROR_VERSION` (connection.rs:1451) bump and the
   fresh-brain schema-guard test's literal stamp pins — which live in
   `schema_guard.rs:416-428` (`WHERE version IN (31, 32, 33)` + a
   matching loop; the `connection.rs:1449-1450` note only POINTS at
   them) — are checked against V34 in the plan phase: the test asserts
   31/32/33 EXIST, so an additive V34 may need no edit there; extending
   it to 34 is a plan-phase pin. `ddl_compat` asserts parity against the
   installed
   9.23.0 dist (existing test; no edit expected — verified in plan).
   RED-first: the guard/ddl pins are written against 9.23.0 dist before
   the mirror lands. Bisect disclosure: commit 1 alone leaves `ddl_compat`
   red until commit 2 lands (the bump moves `PINNED_CORE_LLM_WIKI_VERSION`
   and the dist together) — acceptable PR-internal sequencing; the two
   commits push as one PR head.
   Disclosed release consequence: `.releaserc.json` cuts a release on
   merge (patch on `chore(deps)`; the `feat(db)` commit makes it a minor
   — CT next minor).

## 4. Files touched

`package.json`, `pnpm-lock.yaml`, `src-tauri/src/db/schema_guard.rs`
(column sets + the stamp-literal fresh-brain test at :416-428 — extend
to 34 is a plan-phase pin),
`src-tauri/src/db/okf_ddl.rs`, `src-tauri/src/db/connection.rs` (V34
mirror step + `ENGINE9_MIRROR_VERSION` bump + migration tests),
`src-tauri/src/db/ddl_compat.rs` (NO code edit expected — the existing
parity test re-pins against the installed 9.23.0 dist once the bump
lands; plan phase verifies),
`specs/2026-12-07-expo-llm-wiki-9230-adoption/` (this folder).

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

Two failure planes, both verified in-tree 2026-12-07 (Opus review r1 M1 +
r2 finding 1):

**Binary plane (users running an older build):** the schema guard is an
EXACT-match check — it fails on missing AND on extra columns
(`schema_guard.rs`: `actual == expected` with a separate
`unexpected columns` arm; test `verify_fails_on_extra_column` pins it) —
and the Rust mirror step is ungated on every open (V33/V24 pattern), so
every brain CT opens after this PR ships receives the v20 columns. A
brain opened post-merge and then reopened under a pre-merge build is
REFUSED ("unexpected columns [okf_extra, stale_after_raw]"). No change
inside this PR can lift that for already-migrated brains; recovery is
the guard's own message path: reopen in a build carrying this PR
("upgrade Curated Thoughts") or restore from backup.

**Source plane (reverting on main):**
- A FULL git revert (JS pins + guard + mirror + DDL all back to the
  9.20.1 shape) IS a CI-green source state — `ddl_compat` compares the
  Rust mirror against the installed dist, and both sides return to the
  9.20.1 shape together — but it re-arms the binary-plane refusal above
  for any brain already migrated.
- A JS-pins-ONLY revert is NOT a viable source state (supersedes Rev 2's
  rollback option (a), introduced by the r1 M1 fold): `ddl_compat`
  fails on the v20-shaped mirror vs the installed 9.20.1 dist
  ("DDL drift — update okf_ddl.rs or pin package version"), and
  `PINNED_CORE_LLM_WIKI_VERSION` either drifts from the installed dist
  or misstates the schema the guard enforces. Not CI-green; struck.
- A forward fix (a guard tolerating these two specific columns) is a
  separate code-change PR, never a plan-phase afterthought.

No guard-behavior verification is deferred to the plan phase: the
exact-match behavior is verified above and this section is the recorded
verdict.
