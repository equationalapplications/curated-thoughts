# fresh-brain scheme activation (issue #414) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A read-write host that opens a brain runs the existing fail-closed `activate_instr1` check when the read scheme is still `raw`, so fresh, cleared, and restored brains on calibrated profiles recall again without a manual command (Direction D, owner-ruled).

**Architecture:** One public `activate_instr1_on_open` in `embed_scheme.rs` (ordered steps: readonly guard → scheme resolve → profile load → floor check → unlocked `EXISTS` probe → locked `activate_instr1`). Three shared hook helpers in `db/connection.rs` run it at exactly three hook points: H1 `AppDb::open_with_config` (split so non-host callers bypass), H2 `migrate_and_activate_brain_db` (sidecar + `wisdom_ctx`), H3 `ct watch` startup. No marker: the condition is brain state, re-evaluated at every hooked open. Every non-`Activated` outcome writes nothing.

**Tech Stack:** Rust, `src-tauri/` and `tools/` standalone crates, SQLite via rusqlite, `ct` CLI, MCP sidecar. No new dependencies.

**Spec:** `specs/2026-12-01-fresh-brain-scheme-activation/spec.md` (Status: Reviewed, r6 — the binding authority; on conflict the spec wins; every test U1–U16 / I1–I10 is fully defined there).

## Global Constraints

- Branch `lane-414-fresh-brain-scheme`, worktree `/mnt/kv-work/ct-414-scheme`, docs-only history ahead of `origin/main` (bb46486f), UNPUSHED. Push + `gh pr create --draft` happen ONLY at Task 9, after implementation + independent review converge.
- **Fail-closed law:** every non-`Activated` outcome writes nothing — no meta key, no row, no lock beyond step 6's `BEGIN IMMEDIATE`. NO MARKER exists (owner constraint 1): the only row the whole lane may write is `wisdom_active_scheme = 'instr1'` through `activate_instr1`.
- `activate_instr1_locked` stays private and unchanged. `activate_instr1` (public) is reused, not copied (spec §1 Decision).
- Files that must NOT change: `db/queries.rs` (`clear_vault_tables` + meta-keep test), the V27 body in `connection.rs`, `WISDOM_GATE_FLOORS`, the doctor, every reader SQL statement, `CHANGELOG.md` (semantic-release generates it).
- Read-only openers and scheme-admin commands never call the hook (spec §2 "must NOT run" list). The step-1 `SkippedReadOnly` guard is the only protection for the 0444-file `migrate_brain_db` path — it must come before any scheme read.
- Steady state takes no write lock and, once `instr1`, reads no config (spec §9.1 table). Tests U7/U11 pin this.
- Cargo is SERIAL machine-wide. Before ANY cargo run: `df -h /mnt/kv-work` must be ≥ 30G (floor is `-ge 30`), and check the `heavy-build.owner` flock per `heavy-build-resource-coordination.md`. Full suite gates run ONLY through `~/.hermes/bin/heavy-build` (systemd-oomd kills raw background cargo; proven exit -9). Proven form: `heavy-build --need-mb 3500 --mem-high 4500 --mem-max 6000 -- bash -c 'export CARGO_TARGET_DIR=/mnt/kv-work/ct-414-scheme/.cargo-shared-target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0; cargo test ... -j 2 -- --test-threads=1'`.
- The repo is NOT a cargo workspace — always `--manifest-path` on the `test` subcommand (this machine's cargo rejects the global form): `cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils` (src-tauri), `cargo test --manifest-path tools/Cargo.toml` (tools — FULL test, all targets; the tools crate has no features and no lib-test gate). Never `-p`.
- Commits are conventional. **Per spec §10 (spec.md:778), every behavior commit uses type `fix(scheme):`** — Tasks 1–5 below. Task 3 (hook wiring, the first host-visible behavior change) is the release-note carrier. Spec-and-code in separate commits; never `git add -A` (`.hermes/spec1/`, `.hermes/step0/`, `.hermes/plan1/`, `specs/2026-12-01-fresh-brain-scheme-activation/.hermes/` are scratch). Every commit step names explicit `git add` paths followed by `git status --short`.
- All tests use scratch brains (INTENT item 5). Never the live brain. Unit/integration tests are offline (floors are static rows; open-time activation embeds nothing).
- Sibling lanes today: Lane 4 (#409) and label-harvest (#418) own `/mnt/kv-work/ct-356` and `/mnt/kv-work/ct-label-harvest` — do not touch. Axon probe HOLD in force (macbook-01); #415 stays parked.

---

### Task 1: The unlocked probe `has_unstamped_entries` (spec §1.1, test U15)

**Files:**
- Modify: `src-tauri/src/embed_sweep.rs` (beside `count_unstamped_entries`, `:279-287`; test module at `:391`)
- Test: `src-tauri/src/embed_sweep.rs` (`#[cfg(test)]` module)

**Interfaces:** Produces: `pub fn has_unstamped_entries(conn: &Connection) -> Result<bool>` — consumed by Task 2 step 5. The WHERE predicate must be byte-identical in intent to `count_unstamped_entries` (`deleted_at IS NULL AND embedding_blob IS NOT NULL AND embed_scheme != WRITE_SCHEME`).

- [x] **Step 1: Write the failing test U15** — for each fixture (empty; `instr1` only; NULL-blob `raw`; soft-deleted `raw`; live `raw`; live `some_future_scheme`): assert `has_unstamped_entries(conn)? == (count_unstamped_entries(conn)? > 0)`. `seed_with_blob` is private to the `embed_scheme.rs` test module (`:912-924`), so write a local copy of that helper in the `embed_sweep.rs` test module; use `open_in_memory`.
- [x] **Step 2: Run** `cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils unstamped 2>&1 | tee .hermes/plan1/u15.log` — FAIL (function not defined).
- [x] **Step 3: Implement** — the single `SELECT EXISTS(SELECT 1 FROM llm_wiki_entries WHERE deleted_at IS NULL AND embedding_blob IS NOT NULL AND embed_scheme != ?1)` statement with `?1 = WRITE_SCHEME`, exactly as spec §1.1 shows. The statement names `embed_scheme`, so the reader inventory test (`embed_scheme.rs:663`) stays green.
- [x] **Step 4: Run** — PASS. **Step 5: Commit** `git add src-tauri/src/embed_sweep.rs && git status --short && git commit -m "fix(scheme): unstamped-row EXISTS probe beside count_unstamped_entries (issue #414)"`.

### Task 2: `OpenActivation` + `activate_instr1_on_open` (spec §1, tests U1–U14, U16)

**Files:**
- Modify: `src-tauri/src/embed_scheme.rs` (next to `activate_instr1`, `:240-264`; `activate_instr1_locked` `:267-281` stays private and untouched)
- Test: `src-tauri/src/embed_scheme.rs` test module

**Interfaces:** Produces: `pub enum OpenActivation` with exactly the ten variants of spec §1 (`Activated { gate_key: String }`, `SkippedReadOnly`, `SkippedPreV27`, `SkippedSchemeUnreadable`, `SkippedAlreadyInstr1`, `SkippedProfileUnavailable`, `SkippedProfileUncalibrated { gate_key: String }`, `SkippedUnstampedRows`, `AlreadyActive`, `Refused { outstanding: usize }`) and `pub fn activate_instr1_on_open(conn: &Connection, load_profile: impl FnOnce() -> anyhow::Result<EmbedProfile>, stub: Option<&str>) -> anyhow::Result<OpenActivation>` — consumed by Task 3's `activate_scheme_on_open_with`.

- [x] **Step 1: Write the failing tests U1–U14 and U16** per the spec's Test plan §Unit tests, verbatim in content: step order, outcome, gate key, and the "meta unchanged" assertion (full `llm_wiki_meta` row set identical before/after) on every refusal case (U3, U5, U6, U8, U10, U13 refusal leg, U14 twin). U7 asserts the `load_profile` closure flag stays false. U11 follows `activate_holds_the_write_lock_from_count_through_flip` (`embed_scheme.rs:993-1019`): second connection holds `BEGIN IMMEDIATE`, `busy_timeout(0)`; `Ok(Skipped…)` for the three no-lock rows, `Err` + meta unchanged + `is_autocommit()` true for the flip-eligible row. U10 covers both `SQLITE_OPEN_READ_ONLY` and the 0444 + `SQLITE_OPEN_READ_WRITE` production path; restore write access and assert meta unchanged. "Calibrated" = external 4b profile with `stub = None`; "uncalibrated" = `local:nomic-embed-code` with `stub = None`.
- [x] **Step 2: Run** `cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils open_activation 2>&1 | tee .hermes/plan1/u-core.log` — FAIL.
- [x] **Step 3: Implement** `activate_instr1_on_open` with the spec's exact step order (§1 steps 1–6). Step 2 resolves the scheme in the three sub-steps (2a `ddl_compat::existing_columns` → `SkippedPreV27`; 2b raw `Option<String>` meta read, same query as `read_scheme` `:119-125`, missing key = `raw`; 2c `Scheme::parse` — parse failure only is `SkippedSchemeUnreadable`; I/O errors from 2a/2b propagate as `Err`). Steps 1–5 take no write lock; only step 6 (`activate_instr1(conn, WRITE_SCHEME)`) takes `BEGIN IMMEDIATE`. The caller must be in autocommit. `Activated` carries the step-4 gate key.
- [x] **Step 4: Run** the full `--lib` suite (`... test --lib --features test-utils 2>&1 | tee .hermes/plan1/u-full.log`) — PASS, U12's pre-existing `activate_*` tests (`:935-1034`) unchanged and green.
- [x] **Step 5: Commit** `git add src-tauri/src/embed_scheme.rs && git status --short && git commit -m "fix(scheme): fail-closed open-time activation check activate_instr1_on_open (issue #414)"`.

### Task 3: I10 first (RED), then hook helpers + H1 split + non-host reroutes (spec §2 H1, test I10)

**Files:**
- Modify: `src-tauri/src/db/connection.rs` (`AppDb::open_with_config` `:3034-3074`, add the two helpers; `AppDb::open` `:3025-3028` rerouted), `src-tauri/src/lib.rs` (`release_global_db_lock` stub swap `:975-976`; `#[cfg(test)]` tests module — I10 lives HERE because `release_global_db_lock` (`lib.rs:961`) is private and only reachable from the lib tests module)
- Modify: `tools/src/bin/semantic_search_bench.rs` (`:187`, `:353`), `tools/src/bin/semantic_search_profile.rs` (`:40`), `tools/src/bin/bulk_reindex.rs` (`:91`)

**Interfaces:** Consumes: Task 2's `activate_instr1_on_open`. Produces: `pub fn activate_scheme_on_open_with(conn: &Connection, load_profile: impl FnOnce() -> anyhow::Result<EmbedProfile>, stub: Option<&str>) -> anyhow::Result<OpenActivation>` (pure — reads no process state; writes the §10 log line for its outcome) and `pub fn activate_scheme_on_open(conn: &Connection, config_path: &Path) -> OpenActivationReport` (alias `anyhow::Result<OpenActivation>`; the ONLY place reading process globals: `|| retrieval::load_embed_profile(config_path)` + `embedder::active_embed_stub().as_deref()`). Both later tasks (H2, H3) call `activate_scheme_on_open`.

- [x] **Step 1: Write the failing I10 test** in the `lib.rs` `#[cfg(test)]` tests module, with test function names prefixed `i10_` (e.g. `i10_stub_swap_stays_raw`, `i10_inventory_without_activation`) so the filter below can never silently match zero tests: (a) drive `release_global_db_lock`'s stub-swap open shape (`open_with_config_without_activation` on an empty temporary database) with a calibrated config — assert the stub's read scheme stays `raw` and meta unchanged (RED: `open_with_config_without_activation` does not exist yet); (b) a source-level inventory check in the style of the existing inventory tests asserting `release_global_db_lock` and the three bins call `open_with_config_without_activation`, not `open_with_config`. Then RUN it RED: `cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils i10 2>&1 | tee .hermes/plan1/i10-red.log` — FAIL (compile error: the fn does not exist).
- [x] **Step 2: Implement** the two helpers in `connection.rs` first (compiles without H1 changing), per the spec's §2 signatures and §10 logging (unconditional `eprintln!`: one line on `Activated`, one warning on `Err`; `SkippedSchemeUnreadable` warns once per process — a `OnceLock`/`AtomicBool` flag; nothing for other outcomes). The helper never fails the open.
- [x] **Step 3: Split H1** — move today's `open_with_config` body unchanged into `pub fn open_with_config_without_activation` (**synchronous** — today's `open_with_config` is `pub fn` at connection.rs:3034 and `release_global_db_lock` calls it without `.await` at lib.rs:975, so the split must keep it sync); `open_with_config` calls it, then calls `activate_scheme_on_open` before returning (preserves the order pinned by `open_with_config_runs_migrate_then_ensure_then_okf_migration_in_order`). Reroute the non-host callers: `AppDb::open` (`:3025-3028`), the `release_global_db_lock` stub swap (`lib.rs:975-976`), and the three bench/maintenance bins → `open_with_config_without_activation`. Leave test callers on `open_with_config`.
- [x] **Step 4: Run** `cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils 2>&1 | tee .hermes/plan1/i10.log` — I10 PASS (I10a went RED in Step 1, GREEN here), full `--lib` suite green after the split; then `cargo check --manifest-path tools/Cargo.toml 2>&1 | tee .hermes/plan1/h1-tools-check.log` — PASS (this task edits three `tools/` bins; the tools crate must compile before the commit).
- [x] **Step 5: Commit** `git add src-tauri/src/db/connection.rs src-tauri/src/lib.rs tools/src/bin/semantic_search_bench.rs tools/src/bin/semantic_search_profile.rs tools/src/bin/bulk_reindex.rs && git status --short && git commit -m "fix(scheme): open-time activation hooks — H1 split + non-host reroutes (issue #414)"` — **this hook-wiring commit is the semantic-release-note carrier.**

### Task 4: H2 — `migrate_and_activate_brain_db` + sidecar + `wisdom_ctx` (spec §2 H2, test I8)

**Files:**
- Modify: `src-tauri/src/db/connection.rs` (add `pub fn migrate_and_activate_brain_db(db_path: &Path, config_path: &Path)`; `migrate_brain_db` `:3111-3138` keeps signature and behavior), `src-tauri/src/mcp_server.rs` (`migrate_brain_for_mcp` `:350-352` takes `p.config_path` as a new argument, called at `:377`), `tools/src/bin/ct.rs` (`wisdom_ctx` `:636`; profile load moves above the migrate call per `ct.rs:645`)
- Test: `src-tauri/tests/scheme_open_activation.rs` (NEW file, created in this task — **I8's only home is here, written in this task**; Task 6 extends the file)

**Interfaces:** Consumes: Task 3's `activate_scheme_on_open`. Produces: `migrate_and_activate_brain_db` — runs the `migrate_brain_db` body; when `migrate_open_db` returns `Ok`, calls the helper on the same read-write connection. Implementer MAY pass the already-loaded profile to `activate_scheme_on_open_with` instead of reloading config (identical behavior; spec §2 H2 allows both).

- [x] **Step 1: Write the failing test I8** (create `src-tauri/tests/scheme_open_activation.rs`): on a flip-eligible brain, `migrate_and_activate_brain_db` flips it; on a twin, plain `migrate_brain_db` does not.
- [x] **Step 2: Run** `cargo test --manifest-path src-tauri/Cargo.toml --test scheme_open_activation 2>&1 | tee .hermes/plan1/i8.log` — FAIL (function not defined).
- [x] **Step 3: Implement** — new fn mirroring the `migrate_brain_db` body + helper call on the `Ok` path; switch `migrate_brain_for_mcp` and `wisdom_ctx` to it. `wisdom_ctx` mirrors the sidecar open sequence (`ct.rs:620-622`) — both must run the same steps.
- [x] **Step 4: Run** `cargo test --manifest-path src-tauri/Cargo.toml --test scheme_open_activation 2>&1 | tee .hermes/plan1/i8-green.log` — I8 PASS (RED in Step 2, GREEN here); then `cargo check --manifest-path src-tauri/Cargo.toml 2>&1 | tee .hermes/plan1/h2-check.log` and the `--lib` suite — PASS; then `cargo check --manifest-path tools/Cargo.toml 2>&1 | tee .hermes/plan1/h2-tools-check.log` — PASS (`ct.rs` changed in this task).
- [x] **Step 5: Commit** `git add src-tauri/src/db/connection.rs src-tauri/src/mcp_server.rs tools/src/bin/ct.rs src-tauri/tests/scheme_open_activation.rs && git status --short && git commit -m "fix(scheme): H2 — sidecar startup and wisdom_ctx activate on open (issue #414)"`.

### Task 5: H3 — `ct watch` startup (spec §2 H3)

**Files:**
- Modify: `tools/src/cmds.rs` (after the probe migration succeeds, `:1960-1962`)

**Interfaces:** Consumes: Task 3's `activate_scheme_on_open`. The probe connection comes from `write::open_rw` (`tools/src/write.rs:69-71`, 5-second busy timeout already set before the helper runs) and is bound to the local variable `probe` (`cmds.rs:1960`). Config path: `brain.config_path` (the `BrainPaths` field; `tools/src/paths.rs` `resolve_brain_paths()`).

- [x] **Step 1: Implement** — call `activate_scheme_on_open(&probe, &brain.config_path)` after the probe migration succeeds; ignore the returned value. One-line change.
- [x] **Step 2: Run** `cargo check --manifest-path tools/Cargo.toml 2>&1 | tee .hermes/plan1/h3-check.log` — PASS.
- [x] **Step 3: Commit** `git add tools/src/cmds.rs && git status --short && git commit -m "fix(scheme): H3 — ct watch startup activates on open (issue #414)"`.

### Task 6: Integration tests — brain/config-file coverage of H1, H2, and the constraint surfaces (spec §Integration tests)

**Files:**
- Modify: `src-tauri/tests/scheme_open_activation.rs` (created in Task 4 for I8; this task adds I1, I4, I6, I7, I9)
- Modify: `src-tauri/src/lib.rs` (tests module — I2, I3 ONLY here; I10 already landed in Task 3: `switch_reopen_paths` is `pub(crate)` at `lib.rs:2157`, invisible from `tests/`)
- Modify: `tools/tests/ct_wisdom_scheme.rs` (I5; the doctor leg calls `tauri_app_lib::doctor::run_doctor`, reachable from tools tests per spec Files-touched table)

**Interfaces:** Consumes: Tasks 1–5. Integration tests write a temporary `config.json` and open the brain through the real hook points.

- [x] **Step 1: I1** — fresh external-4b brain (config `qwen/qwen3-embedding-4b`, `CURATED_EMBED_STUB=constant8`, `temp_env`-scoped per leg): (a) open through `AppDb::open_with_config` → scheme `instr1`; write one fact via the production fact writer statement (`db/commit.rs:1737-1751`); `ct wisdom match` path opens and delivers. (b) pre-fix populated variant via `open_app_db` (no hook) → gate closes; then open through H1 → flips, gate delivers. (c) activity leg (r6-m2): entry point `two_stage_pre_embed_check` (`wisdom_match.rs:1802`) with `QueryKind::Activity`, assert projected cell 2 + `TwoStageEmbedPlan::None` (offline), external profile so keys come from the profile; gate reports `gate_uncalibrated`, delivers nothing.
- [x] **Step 2: I2, I3** (in `lib.rs` tests module) — I2 has TWO legs, on the spec I2 fixture (spec.md:1042-1046: brain with **live `raw` rows** + calibrated profile): first open through H1 and assert the read scheme stays `raw` (`SkippedUnstampedRows`; the live rows block the flip), meta unchanged; then `clear_vault_tables` and `switch_reopen_paths` → `instr1`, meta count still the same four rows. I3: `.bak` restore of a pre-fix populated brain via the `restore_sync` stage helpers (`lib.rs:2303-2330`) → reopen flips, gate delivers, `brain.db.bak` bytes unchanged (INTENT rule 11).
- [x] **Step 3: I4, I6** — deliberately-`raw` brain and uncalibrated-profile brain (config with no `embed_profile` key, no stub): open through H1 and H2; meta and rows unchanged after each (no marker).
- [x] **Step 4: I7** — activated brain, second connection holding `BEGIN IMMEDIATE`, `busy_timeout(0)`, `activate_scheme_on_open_with` returns `Ok(SkippedAlreadyInstr1)`; second connection's transaction still commits.
- [x] **Step 5: I9** — V27+ flip-eligible brain file at mode 0444 through `migrate_and_activate_brain_db`; accept BOTH valid paths (migrate `Ok` → `SkippedReadOnly`, or migrate `Err` → helper never runs); assert only: no panic, no flip, meta unchanged after restoring write access. Skip when running as root.
- [x] **Step 6: I5** (`tools/tests/ct_wisdom_scheme.rs`) — flip-eligible brain, calibrated config: `ct wisdom match`, `ct wisdom brief`, `ct wisdom scheme status`, and `run_doctor` each leave the scheme `raw`; then `ct wisdom pending` (H2 via `wisdom_ctx`) flips it to `instr1`.
- [x] **Step 7: Run** both crates' new/changed tests, then the suites that must stay green (spec §Suites): `scheme_sweep_tests.rs`, existing `ct_wisdom_scheme.rs` cases, `clear_vault_tables` test, `restore_sync` tests, `wisdom_floor_state` tests, both inventory tests, and the waiver-kept INTENT item-4 suites. Log to `.hermes/plan1/i-suite.log`.
- [x] **Step 8: Commit** `git add src-tauri/tests/scheme_open_activation.rs src-tauri/src/lib.rs tools/tests/ct_wisdom_scheme.rs && git status --short && git commit -m "test(scheme): integration coverage I1-I7, I9 for open-time activation (issue #414)"` (I8 landed in Task 4, I10 in Task 3).

### Task 7: M2 test-fallout audit + fixture fixes + full serial gates (spec §Files touched "Known test fallout", r5-M2)

**Files:**
- Modify: `tools/tests/ct_wisdom_match.rs` (confirmed: fixture at `:452-459`, asserts at `:67-68`, `:87-88`), `tools/tests/common/mod.rs` (`:27`, `:68` shared fixtures), and every file the audit names (probable: `cli_wisdom_two_stage.rs`, `ct_status.rs`, `activity_helper_parity.rs`, `ct_watch_e2e.rs`, `ct_write_cmds.rs`)

**Interfaces:** Consumes: Tasks 3–6 (hooks live). Deterministic failure mode: `stub:constant8:instr1` has a production floor (`wisdom_match.rs:94`), so any test that sets `CURATED_EMBED_STUB=constant8` and opens an empty brain through a hooked host flips at fixture time.

- [x] **Step 1: Audit** — (1) `grep -rn 'open_with_config(' src-tauri tools` covering `tools/tests/**` incl. `common/`; (2) every test spawning a hooked `ct` command with the stub set; (3) run both suites serially and collect every failure. The implementer produces the FULL list — never trust the spec's probable list as complete.
- [x] **Step 2: Fix per the spec's resolution classes** — `raw`-behavior tests seed/stamp explicitly AFTER the open or use `open_with_config_without_activation`; working-brain tests assert the `instr1` outcome production now gives; activation tests call `activate_scheme_on_open_with` with explicit loader + stub, never environment. FORBIDDEN: weakening production activation to make a test pass.
- [x] **Step 3: Full gates through heavy-build** (floor + flock checks first): src-tauri `--lib` + all test targets, and tools tests, both with `-- --test-threads=1`, exit codes read explicitly (`; echo EXIT=$?`). A clean serial run alone is NOT sufficient audit evidence — the grep audit + the runs together are.
- [x] **Step 4: Commit** `git add <explicit fallout paths from the audit> && git status --short && git commit -m "test(scheme): M2 fallout audit — fixtures assert post-flip state (issue #414)"` (never `-A`; scratch dirs stay out).

### Task 8: `docs/config-reference.md` operator contract rewrite (spec §10)

**Files:**
- Modify: `docs/config-reference.md` (section "Wisdom gate floors and `activate_instr1`", `:120-130`)

- [ ] **Step 1: Rewrite** the section to state all seven facts of spec §10 verbatim in substance: (1) auto-activation at the first read-write open by the listed hosts on calibrated profiles; (2) unstamped-rows brains keep the E7 contract (sweep, then manual activate); (3) uncalibrated profiles keep the E7 contract, gate still abstains — and manual activation makes MCP `wiki_search` return rows (spec §10 fact 3's second sentence); (4) rollback = #265 mechanism 4 AMENDED order (install rollback build without hooks → sweep under `raw` → set read scheme `raw`; hand SQL forbidden); (5) missing facts after an upgrade → `ct wisdom scheme status` then `ct wisdom scheme sweep`; (6) re-evaluation only at a hooked open — restart the host or run a hooked command after profile changes/sweeps; (7) the flip makes the message gate deliver — the activity gate still abstains (`gate_uncalibrated`) until `:activity:instr1` floors exist.
- [ ] **Step 2: Consistency sweep** — grep the doc for the old E7 sentence context; it stays true for uncalibrated profiles, unstamped brains, never-opened brains, and the activity gate on every profile. Verify no other doc section contradicts the new order.
- [ ] **Step 3: Commit** `git add docs/config-reference.md && git status --short && git commit -m "docs(scheme): operator contract for open-time instr1 activation (issue #414)"`.

### Task 9: Acceptance repro + PR assembly + push (controller-owned)

**Files:**
- Scratch: `/mnt/kv-work/scratch/tmp/ct414-accept/` (fresh brain; external 4b profile; `privacy.mode = "ephemeral"`; NEVER the live brain)

- [ ] **Step 1: Acceptance check** — build this branch and re-run the investigation repro (spec §Acceptance check): all five transcript checklist boxes (status `raw` before / `instr1` after first hooked open; message gate delivers on the fact's own wording; activity `--path` probe `gate_uncalibrated` with no entries; the one stderr activation line). Record the transcript for the PR body.
- [ ] **Step 2: Independent review cycle** (Kurt Aug 29 2026 directive) — dispatch an INDEPENDENT reviewer over the full branch diff vs spec/plan; re-run suites from real output; `git status --short` for remnants; adjudicate every deviation; fix with new commits until clean.
- [ ] **Step 3: File the follow-up issue** for `:activity:instr1` + `:instr1:two-stage:*` floor rows (out-of-scope item, r5-M1).
- [ ] **Step 4: Push + open the DRAFT PR** — `git push origin lane-414-fresh-brain-scheme` (verify remote tip read-back) and `gh pr create --draft`. Body MUST record: waiver verbatim rationale + the 26-case superset note; the activity-gate silent→abstaining consequence (fail-safe per E9, not a regression); OQ1 default-install silence until #415; the follow-up issue link; the acceptance transcript. No CodeRabbit re-request, ever.
- [ ] **Step 5: Lane closeout prep** — status flip to `Implemented` + plan/LEDGER deletion happen LATER in the same-PR cleanup commit (Step-8 of the flow), after bot review + CI green; NOT in this task.

---

## Self-review notes (controller, at authoring time)

- Spec coverage: §1/§1.1 → Task 1–2; §2 H1 → Task 3, H2 → Task 4, H3 → Task 5, "must NOT run" list → Task 3 Step 3 reroutes + I5/I10; §3/§3.1 → no-marker behavior asserted by U3/U5/U13/U14/I2/I4 + docs Task 8; §4 → U10/I9; §5 → U5/U6/U16/I6; §6 table → outcome assertions across U/I tests; §7 invariant → nothing to build (raw stays; no writer of `raw` exists — asserted by U13 refusal leg); §8 → I1(c) + Task 8 fact 7 + PR body; §9 → U4, I2, I3, §9.1 → U7/U11/I7; §10 → logging in Task 3 Step 2 + Task 8; §10 commit-type law → all behavior commits `fix(scheme):`, Task 3 carries the release note; §11 → waiver record lives in the PR body (Task 9).
- Every U/I test ID 1–16 / 1–10 has exactly one home: U1–U16 → Tasks 1–2; I10 → Task 3 (lib.rs tests module); I8 → Task 4 (creates `scheme_open_activation.rs`); I1/I2/I3/I4/I6/I7/I9/I5 → Task 6.
- Type consistency: `OpenActivationReport` alias, helper signatures, and variant fields match spec §1/§2 exactly.

## Revision history

- r1 (31c04f4f): initial 9-task plan from spec r6.
- r2 (647bd615): folded Opus plan-review r1 (REQUEST CHANGES) — 2 MAJOR + 4 MINOR + 4 NIT, all adjudicated REAL: commit types `feat(scheme):` → `fix(scheme):` per spec §10, release-note carrier = Task 3 hook-wiring commit; I10 moved from `tests/scheme_open_activation.rs` to the `lib.rs` tests module (private `release_global_db_lock`, `lib.rs:961`); Task 3 reordered I10-RED → helpers → H1 split (compile-safe, honest RED/GREEN); explicit `git add` + `git status --short` added to every commit step (Tasks 4–8); I2 first leg restored (H1 open stays `raw`); Task 8 fact 3 restored "manual activation makes MCP `wiki_search` return rows"; `scheme_open_activation.rs` Create moved to Task 4 (I8's single home); `&probe_conn` → `&probe`; `seed_with_blob` local-copy note; `paths.rs` pin → `BrainPaths` field.
- r3 (7338f64c): folded Opus plan-review r2 delta (REQUEST CHANGES; 9/10 r1 folds CONFIRMED) — 1 MAJOR + 3 MINOR + 1 NIT, all adjudicated REAL: I2 first-leg fixture corrected to the spec fixture (live `raw` rows — a zero-row calibrated brain is flip-eligible and would flip); `open_with_config_without_activation` is `pub fn` (sync), not `async` (callers at lib.rs:975 do not `.await`); Task 3 Step 1 gained an explicit RED run + `i10-red.log`; Tasks 3 and 4 gained `cargo check --manifest-path tools/Cargo.toml` (both edit `tools/` bins); Task 4 Step 4 re-runs `--test scheme_open_activation` for I8's GREEN; Task 6 commit message → "I1-I7, I9".
- r4 (this rev, FINAL): Opus plan-review r3 delta = **APPROVE WITH NITS** ($0.39; all 5 r2 folds CONFIRMED, no regressions) — **plan-review ladder CLOSED**. Sole nit folded controller-side ($0, wording-level): I10 test function names must be prefixed `i10_` so the `i10` filter can never silently match zero tests after GREEN. Plan status: Reviewed; awaiting owner approval at the phase boundary before implementation (Kurt reviews at each phase boundary).
