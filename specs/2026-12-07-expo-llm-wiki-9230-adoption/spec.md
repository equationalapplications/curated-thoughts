# Spec: expo-llm-wiki 9.23.0 adoption (OKF v0.3 columns + engine migration v20)

Status: Implemented (merged to main 2026-12-08 as PR #456, merge commit `beed4d68`).
Rev 6 (2026-12-07): folded Fable r2 (APPROVE WITH NITS — 0 BLOCKER /
0 MAJOR; T4 converged at 2 cycles): §6 restored the FULL tools suite
(ci.yml:127; drift target annotated as the mac-leg subset); bisect
disclosure corrected (TS suite green at both commits — const moves with
the bump; schema-shape diff is type+name only); MAX-tail assert cite
broadened to all sites; §5 deferral now carries tracking card t_5c3efdeb;
§6 item 7 resolved to "existing cases cover the no-op proof post-regen".
Rev 5 (2026-12-07): folded Fable r1 (REQUEST CHANGES — 0 BLOCKER /
2 MAJOR / 3 MINOR + 3 RESEARCH_REQUESTs, all premises verified in-tree /
engine-source by the controller before folding): V34 redesigned as a NEW
const (`OKF_V03_MIRROR_VERSION = 34`, `ENGINE9_MIRROR_VERSION` = 33
FROZEN — bump would break the ==33 / ==SSO9_RETYPE+1 pins and fresh-brain
stamping); §6 made CI-verbatim (full-suite form, engine_source_ref_gate,
tools drift); engine9-setup-compat stamp const ("19"→"20") + migrated
fixture regen assigned to their commits with corrected bisect disclosure;
§2.5 import surface completed (wiki.ts setup + ingestDocument);
§5 writer disposition for the new columns (reachable via
wiki.ingestDocument; Rust carry-through accepted-absent, scoped to the
deferred OKF v0.3 lane — owner-flagged).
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
   Position receipt: in BOTH tables the two columns are APPENDED as the
   final two columns (entries: after `derived_events`; tasks: after
   `okf_usage_window`) — Fable r1 RESEARCH_REQUEST 3, resolved against
   the v9.23.0 `setupDatabase` text 2026-12-07; `ddl_compat` enforces
   parity regardless.
   `migrations.ts` adds engine
   migration **v20** ("OKF v0.3"): PRAGMA-guarded
    `ALTER TABLE … ADD COLUMN` per table, idempotent, must run outside any
    explicit transaction, no indexes, no backfill (v10 pattern). The
    "outside any explicit transaction" rule is a JS-ENGINE constraint on
    how the engine's own migration runner works — it is NOT carried to
    CT's Rust mirror, which follows its own transactional V33 shape (see
    §3 item 2 and §7). The engine stamps `llm_wiki_meta.schema_version`
    to its last migration ("19" at 9.18.0, "20" at 9.23.0) on `setup()`
    — `src/__tests__/engine9-setup-compat.test.ts` asserts exactly this
    against the real dist, so that test's version const moves in commit 1
    (see §3 item 2). v20's PRAGMA guard no-ops when the columns already
    exist (idempotent by construction — verified against the v9.23.0
    source, Fable r1 RESEARCH_REQUEST 1).
3. `okf-trust-writes.ts` delta (#510 line): corrupt okf_verified/okf_sources
   elements are now DROPPED from stored history with a per-call
   `okf_verified_corrupt_dropped` diagnostic on a per-call DiagnosticBuffer
   (flushed only after the write's transaction resolves).
4. Lockstep verified 2026-12-07 via `npm view`: `core-llm-wiki`,
   `core-okf`, `react-llm-wiki`, `schema-org-llm-wiki`,
   `schema-software-org`, `expo-llm-wiki`, `core-llm-tools` all publish
   `9.23.0`. The `core-llm-wiki`/`core-okf` override pair moves together.
5. CT's JS import surface is untouched by the delta features: CT imports
   `createWiki` + types only — `src/lib/wiki.ts:1` (`createWiki` from
   `react-llm-wiki`; runtime `setup()` at :539/:548-552/:605-606 is the
   call site that triggers engine schema v20 on a real brain;
   `ingestDocumentByPath` at :352-364 routes document ingest through the
   engine — see §5 for the writer disposition this creates),
   `src/lib/ontology.ts:5` (type imports), `src/lib/wikiAdapter.ts`,
   `src/lib/ontologySeed.ts`, `src/__tests__/engine9-setup-compat.test.ts`,
   `scripts/engine-setup-probe.mjs`. Zero call sites for the NEW engine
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
   engine migration 13). This PR adds a NEW mirror slot 34 under a NEW
   const (see §3 item 2 — Fable r1 M1: `ENGINE9_MIRROR_VERSION` = 33 at
   `connection.rs:1451` is FROZEN; released builds already stamp 33 and
   tests pin both `== 33` and `== SSO9_RETYPE_VERSION + 1`); the exact
   const/apply/stamp mechanics are pinned in the plan phase against the
   §3 item 2 design.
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
   positions (final two columns of each table — see §2 item 2);
   schema-guard column sets gain the same; a NEW mirror step
   **V34** lands under a NEW const `OKF_V03_MIRROR_VERSION = 34` with its
   own column table and apply fn (V33/V24 shape: lock-free snapshot; only
   when something is missing, `BEGIN IMMEDIATE`, re-inspect under the
   lock — the concurrent desktop/`--mcp` open race — apply, `COMMIT`;
   stamp written gated on `MAX(version) >= 22`, on every open once
   stamped), called immediately after `apply_engine9_mirror`
   (`connection.rs:878`). **`ENGINE9_MIRROR_VERSION` = 33
   (`connection.rs:1451`) stays FROZEN** (Fable r1 M1): released builds
   already stamp 33 (V27 renumber precedent, `connection.rs:831-833`; the
   const's own doc scopes "bump this const" to a pre-merge renumber,
   `connection.rs:1445-1450`), and tests pin `== 33` and
   `== SSO9_RETYPE_VERSION + 1` (`connection.rs:8026-8028`) — bumping
   either breaks fresh-brain stamping (a fresh brain would never carry
   33, which `schema_guard.rs:416-430` requires) or, under a separate
   const, the `MAX(version) == ENGINE9_MIRROR_VERSION` tail asserts
   (`connection.rs:3855`, `:5888-5895`, and siblings). Existing-test edits IN THIS
   COMMIT: re-point ALL `MAX(version) == ENGINE9_MIRROR_VERSION` tail
   asserts to the new const (grep-located; more sites than any two
   cites — Fable r2 N2), add a slot
   sibling assert (`OKF_V03_MIRROR_VERSION == 33 + 1`), extend the
   fresh-brain stamp literals to 31–34
   (`schema_guard.rs:416-428`), regenerate
   `src-tauri/src/db/testdata/ct-engine9-migrated.llm_wiki.schema.sql`
   with `CT_REGEN_FIXTURES=1` (the V34 ALTERs change the migrated-fixture
   dump; drift gate `engine9_migrated_schema_fixture_is_current`,
   `connection.rs:8627-8642`). **The engine's "outside any explicit
   transaction" rule is a JS-engine constraint and is NOT carried to the
   Rust side** — CT's Rust mirror runs INSIDE the `BEGIN IMMEDIATE`
   transaction (copying the engine's transactionless form would reopen
   the duplicate-column race the V33 shape exists to close — Opus review
   r1 M2). `ddl_compat` asserts parity against the installed
   9.23.0 dist (existing test; no edit expected — verified in plan).
   RED-first: the guard/ddl pins are written against 9.23.0 dist before
   the mirror lands. JS-side test assignment (commit 1, Fable r1 M2):
   `src/__tests__/engine9-setup-compat.test.ts` pins the engine's
   last-migration stamp as `ENGINE_9_18_0_SCHEMA_VERSION = "19"`
   (:50) and asserts it at :156/:163/:316 after the real `setup()` —
   9.23.0 stamps "20", so the const/assertions move in commit 1.
   Bisect disclosure (corrected per Fable r2 N1): commit 1 alone leaves
   `ddl_compat` red until commit 2 lands (bump + mirror move together);
   the stamp const moves WITH the bump in commit 1, so the TS suite
   stays green at BOTH commits (the suite's schema-shape diff compares
   type+name only — `schemaObjects` — so the column adds cannot redden
   it, and the migrated-fixture drift gate regen ships inside commit 2
   itself).
   Disclosed release consequence: `.releaserc.json` cuts a release on
   merge (patch on `chore(deps)`; the `feat(db)` commit makes it a minor
   — CT next minor; `draftRelease: true` at `.releaserc.json:98` — the
   release cuts as a DRAFT release).

## 4. Files touched

`package.json`, `pnpm-lock.yaml`, `src-tauri/src/db/schema_guard.rs`
(column sets + the fresh-brain stamp literals at :416-428, extended to
31–34 in commit 2),
`src-tauri/src/db/okf_ddl.rs`, `src-tauri/src/db/connection.rs` (V34
mirror step under `OKF_V03_MIRROR_VERSION` + existing-test edits: MAX-tail
assert re-points + slot sibling assert + migration tests),
`src-tauri/src/db/testdata/ct-engine9-migrated.llm_wiki.schema.sql`
(regenerated with `CT_REGEN_FIXTURES=1` in commit 2 — drift gate
`engine9_migrated_schema_fixture_is_current`),
`src/__tests__/engine9-setup-compat.test.ts` (commit 1: engine
last-migration stamp const/assertions "19" → "20"),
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
- **Writer disposition for the new columns (Fable r1 m3, escalated on
  resolved RESEARCH_REQUEST 2)**: the 9.23.0 engine's ordinary
  Entry/Task repository upserts carry `stale_after_raw`/`okf_extra`
  (engine `EntryRepository.ts:381/442/625/656`, `TaskRepository.ts`),
  and those upserts ARE reachable from CT — `wiki.ingestDocument`
  (`src/lib/wiki.ts:364`). A document whose frontmatter carries an
  unparseable `stale_after` or keys the 9.23.0 parser does not map can
  populate them on ingest; otherwise they stay NULL. CT's Rust
  row-rebuilding paths use explicit column lists (supersede mirror in
  `commit.rs`, `restore_sync.rs`, `bundle_io.rs`, `bundle_apply.rs`,
  `tasks.rs`, `entities.rs`) and neither read nor carry the two columns —
  an engine-written value would be silently dropped by a later Rust
  rewrite of the same row. ACCEPTED for this PR (storage-only adoption;
  the guard-clean goal needs presence, not carry-through), explicitly
  disclosed here; carrying the columns through Rust writers + reading
  them in Rust readers is tracked on kanban card **`t_5c3efdeb`**
  ("OKF v0.3 fast-follow: carry stale_after_raw/okf_extra through CT
  Rust row-rebuilding writers", curated-thoughts board), which this
  finding triggered as a real fast-follow alongside the deferred OKF
  v0.3 exporter/importer lane.
- **Porting the engine's corrupt-drop trust-write diagnostics** (#510):
  pattern adoption is a separate decision per
  `references/engine-version-adoption.md` — port only if CT's Rust
  okf-trust write path actually shares the hole (accepts corrupt elements
  silently). Plan phase greps the hole and cites engine lines; if present,
  it becomes a fast-follow lane, not this PR.
- **Export-continue filters (#522)**: zero CT call sites; no adoption work.

## 6. Test plan (CI-verbatim, on the PR head, in order)

Commands copied verbatim from `.github/workflows/ci.yml` (Fable r1 m1 —
the prior list was not CI-exact: no `--lib` variant, and it omitted the
engine-bump gate):

1. `pnpm install` regen (CI form: `pnpm install --frozen-lockfile`,
   `ci.yml:60`); grep `pnpm-lock.yaml`: no `9.20.1` resolution
   remains on the six lines; overrides + importers at 9.23.0.
2. `pnpm test` (includes `engine9-setup-compat` against the REAL 9.23.0
   dist) and `pnpm typecheck`, then `pnpm build` (CI frontend job runs the
   full build).
3. `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
   --features test-utils -- -D warnings` and
   `cargo clippy --manifest-path tools/Cargo.toml --all-targets
   -- -D warnings` (both manifests, `ci.yml:102/:109`), shared
   `CARGO_TARGET_DIR`.
4. FULL src-tauri suite, CI form (`ci.yml:112`) — NOT a `--lib` run:
   `cargo test --manifest-path src-tauri/Cargo.toml --features
   test-utils,mcp-server -- --test-threads=1` — includes the new
   V34-migration tests, `ddl_compat` vs installed 9.23.0 dist, the
   migrated-fixture drift gate (post-regen), the stamp-literal and
   MAX-tail assert updates.
5. Engine-bump gate (the gate that exists for THIS change class,
   `ci.yml:138-139`): `cargo test --manifest-path src-tauri/Cargo.toml
   --features test-utils,mcp-server --test engine_source_ref_gate
   -- --ignored --test-threads=1`.
6. FULL tools suite (Linux CI leg, `ci.yml:127`): `cargo test
   --manifest-path tools/Cargo.toml -- --test-threads=1` — the crate is
   exposed to this change (its tests hand-roll `llm_wiki_entries`/
   `llm_wiki_tasks` DDL and schema-guard references). The
   `--test drift -- --test-threads=1` target (`ci.yml:201`) is the
   macOS leg's deliberately reduced subset, not a substitute.
7. Desktop-order no-op proof (Fable r2 N4 resolution): already covered
   by the existing `engine9-setup-compat` cases (:150/:159 run `setup()`
   over the Rust-chain schema and assert the stamp) once commit 2's
   fixture regen places the v20 columns in the migrated fixture — no new
   case required; the implementer verifies both cases green at commit 2.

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
