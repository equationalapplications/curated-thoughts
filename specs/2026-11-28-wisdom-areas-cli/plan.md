# Implementation plan — wisdom-areas-cli (Lane 4, PR #409)

**Authority chain:** spec > plan > briefs. The spec (`spec.md`, rev 2, owner-approved 2026-11-28) binds on every conflict. Owner rulings Decisions 1–5 (2026-11-28, recorded verbatim in the PR #409 comment) are SETTLED; never re-open them. When neither spec nor ruling answers: STOP and escalate to the controller — never invent.

**Worktree:** `~/code/github/equationalapplications/ct-lane4-areas-cli` (branch `lane4-wisdom-areas-cli`, base `c0959527` v3.21.0). Spec rev 2 at that base. Line numbers below are verified against this worktree on 2026-11-28 but are stale anchors — re-locate by symbol every time.

**Execution:** TDD, RED-first, one task in flight. Implementer = GLM-5.3-flash delegate children (owner directive 2026-11-28, session-scoped). Per-task independent Opus review (fresh context, deciding seat); whole-branch Opus review before ready-flip. Conventional commits, never force-push, `git push origin HEAD:lane4-wisdom-areas-cli` + origin readback.

**Environment (every brief, verbatim):** `CARGO_TARGET_DIR=<abs repo root>/.cargo-shared-target` (absolute), `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`; pre-flight `df -h` ≥ 30G; Rust gates strictly SERIAL machine-wide (cargo is owned by the controller session — never run a second cargo); disk <30G / ENOSPC / linker Bus error = STOP and report, never delete caches; scratch HOME + scratch brain, never the live brain; never run `migrate_brain_db` on the live brain from a test.

**Gate recipes (repo conventions — re-verify counts at baseline):**
- Canonical lib: `cargo test --lib` (two result lines; judge delta on `-p curated-thoughts --lib` only).
- Tools suites: `cargo test -p curated-thoughts-tools`.
- Byte-identity gate: `cargo test -p curated-thoughts-tools --test ct_wisdom_match` — must stay green after EVERY task (this lane touches no match SQL; the gate proves it).
- CI lint mirror: `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings` (also run the tools manifest when `tools/` is touched: `cargo clippy -p curated-thoughts-tools --all-targets -- -D warnings`).
- `cargo check --tests --features test-utils` (plain form fails: test helpers are feature-gated).
- Whole-tree `cargo fmt --check` is RED at baseline (rustfmt drift) — new/edited hunks fmt-clean; never whole-file `cargo fmt`.

**Verified symbol sites (true sites in this worktree; spec line numbers corrected here):**
- `tools/src/bin/ct.rs`: `WisdomCmd::Areas` group ~`:500-503`; `AreasCmd` enum `:508`; dispatch arm `WisdomCmd::Areas` ~`:955-958`; `main` turns clap parse errors into exit 1 (`:748-751`, help exits 0); unplanned `anyhow` from `run` exits 1 (`:755-761`); `run` contract 0 ok / 1 error / 2 no results.
- `tools/src/cmds.rs`: `wisdom_areas_rename_cmd` `:2062`; unconfigured refusal `:2095`; schema-too-old refusal `:2111`; missing-`brain.db` bail ~`:2066-2071`; dry-run-no-migrate pattern ~`:2073-2085`; pre-V30 dry-run precedent test `areas_rename_dry_run_on_pre_v30_db_writes_nothing` in this file's `mod tests`.
- `src-tauri/src/config/hub_resolver.rs`: `parse_areas_file` `:80`; `load_areas_file` `:193` (errors "areas file not found" on missing path); `checkout_root` `:199` (PRIVATE today); `live_survivor` `:230`; `configured_survivors` `:259`; `detect_collision` `:271`; `match_area` `:562` (PRIVATE today).
- `src-tauri/src/db/areas_rename.rs`: unknown-hub bail listing configured keys `:91-96`; collision bail `:115`; dead-hub refusal `:120`; `in_placeholders` + `params_from_iter` precedent `:153`, `:164`.
- `src-tauri/src/db/entities.rs`: `cluster_ids` `:371`.
- `src-tauri/src/config/mod.rs`: `canonicalize_lenient` `:1296`; `BrainConfig::write` `:2377` (exists — decision 5's write path); fail-closed `WisdomConfig::from_value` duplicate-directory / relative-path drops ~`:1240-1256`.
- `tools/src/paths.rs`: `print_json` `:27` (re-exported through `cli_common`).
- **Exit codes already in use (verified):** house `run` 0/1/2; `ct watch` (`tools/src/cmds.rs` ~`:1270-1300`) returns `Ok(0)` clean, `Ok(2)` vault-lock, `Ok(3)` brain DB unopenable/bad schema, `Ok(4)` notify init; clap usage errors exit 1. See CONTROLLER CHECK 1.

---

## Task 1 — Foundation: hub_resolver visibility + `ignore` dependency (no behavior change)

- **Goal (spec §8):** make `checkout_root` (`hub_resolver.rs:199`) and `match_area` (`:562`) `pub(crate)` — VISIBILITY-ONLY, no behavior change. Add the `ignore` crate to `src-tauri/Cargo.toml` (gitignore-honoring walk for `check`; budgeted the way the parent spec budgeted `globset`). `walkdir` is already a workspace dep (`src-tauri/Cargo.toml:45`); `ignore` is NOT present today (verified) — add it to the workspace `Cargo.toml` + the src-tauri manifest per house style.
- **RED:** none (no behavior to test). Add a one-line compile-touch: a `#[cfg(test)]` use of `checkout_root` from inside the crate confirming the new visibility compiles, or fold this into Task 2's first tests. Keep the diff minimal.
- **Gates:** lib + clippy + ct_wisdom_match + `cargo check`. Expected delta: no production behavior change.

## Task 2 — `areas_set.rs`: candidate validation + refusals (spec §4.3.1–4.3.2, §6)

- **Goal:** NEW `src-tauri/src/db/areas_set.rs` + `mod.rs` declaration. Validation order: resolve hub first (exact `wisdom.areas_paths` key, reuse `configured_survivors` / `detect_collision` / `live_survivor` — the `areas_rename.rs:81-96` unknown-hub text reworded "set refused"), then validate the full candidate BEFORE any write. Validation: YAML through `parse_areas_file` (`hub_resolver.rs:80` — string names, non-empty names, string patterns, every pattern a valid glob); duplicate keys refused by serde_yaml itself; case-only near-duplicate names (`Deploy` + `deploy`) refuse loudly (§6.5 NOCASE collision; file defines the spelling). No new validation vocabulary, no new resolution logic.
- **RED (lib unit tests in `areas_set.rs` `mod tests`, the `areas_rename.rs` layout):** valid candidate passes; duplicate YAML key fed to `parse_areas_file` errors (spec §9 set-13 — pins the serde_yaml behavior); case-only near-dup refuses; invalid glob refuses; unknown hub refuses with all configured keys listed; unconfigured/empty `wisdom.areas_paths` refuses with the rename text form (`cmds.rs:2095` precedent); missing `brain.db` refuses with the "run ingest first" form (spec §6.8).
- **Gates:** lib + clippy + ct_wisdom_match.

## Task 3 — `areas_set.rs`: preview, atomic write, `--force`, decision-5 registration (spec §4.3.3–4.3.7, §12.5)

- **Goal:** dry-run default (`--yes` executes; a dry run writes NOTHING and never touches the db). Existing-file branching tests file EXISTENCE first (`load_areas_file`'s "areas file not found" is NOT the existence signal, spec §6.3): existing without `--force` refuses; `--yes --force` replaces the whole file via write-to-temp + rename (atomic-write failure leaves the old file intact). `--stdin` input writes the stdin bytes VERBATIM after validation (comments survive; no re-render); inline `--area`/`--pattern` input renders canonically preserving first-match-wins file order. Overlap (§4.3.2): legal, but print one warning line per overlap detected — same walk form as check finding (a); overlap is not an error. Decision-5 registration (SETTLED ruling): when an explicit path flag (`--file <abs-path>`) is provided for an unregistered hub, `set` registers `wisdom.areas_paths[<hub>] = <absolute path>` through `BrainConfig::write` (`config/mod.rs:2377`) — dry-run preview by default, `--yes` executes; if the key already exists and matches, no config write; an unregistered hub with NO path flag refuses (never infer a path).
- **RED (unit tests):** dry-run preview output (hub, target path, area names with pattern counts, would-overwrite flag, registration preview when due) writes nothing; `--yes` on new file writes parseable bytes + one summary line; `--yes --force` replaces bytes verbatim preserving comments (fixture carries a comment); atomic-write failure (unwritable temp target) leaves old file intact; unregistered hub refuses without `--file`; `--file` registers through `BrainConfig::write` only on `--yes` (dry-run leaves `config.json` untouched — assert bytes); key-already-matches performs no config write; malformed config-write failure leaves areas file written but reports the config error honestly (state the partial-success semantics in the report).
- **CONTROLLER RESOLUTIONS (2026-11-28, recorded for the ledger):** (1) Exit-code collision with `ct watch`'s `Ok(3)`: ACCEPTED — exit codes are scoped per subcommand; Decision 4 is owner-settled with the exact mapping for `check`, and the plan pins the collision note here. (2) The `--file <abs-path>` flag: SETTLED by Decision 5's own wording — the ruling names the flag; Task 3/4 implement it verbatim; no owner re-ask. (3) Partial-success when the areas file is written but the decision-5 config write fails: report the config error honestly, do NOT roll back the areas file (a refusal-before-write leaves bytes untouched; a mid-write failure is reported, per the spec's write discipline) — state it in the task report.
- **Gates:** lib + clippy + ct_wisdom_match.

## Task 4 — `ct wisdom areas set`: clap variant, dispatch, thin shell + contract tests (spec §4, §9 ct_areas_set 1–13)

- **Goal:** `AreasCmd::Set` variant beside `Rename` (`ct.rs:508`) with `--hub`, `--stdin`, `--force`, `--yes`, `--json`, `--file <abs-path>`; repeatable `--area`/`--pattern` pairs (each `--pattern` binds to the most recent `--area`; `--stdin` and inline `--area` mutually exclusive). Dispatch: nested `match cmd` inside the `WisdomCmd::Areas` arm (~`:955-958`, the `Scheme` shape). NEW `wisdom_areas_set_cmd` in `tools/src/cmds.rs` in the `wisdom_areas_rename_cmd` (`:2062`) thin-shell pattern: open brain read-only-unless-`--yes`... note `set` writes NO brain state at all — it opens the db (read-only is sufficient; `set` never migrates) only for the collision/dead-hub guards. `--json` prints the preview/result via `print_json` (`paths.rs:27`).
- **RED (`tools/tests/ct_areas_set.rs`, the `ct_areas_rename.rs:1-13` layout, `common::run_ct`/`with_seeded_brain`):** all 13 spec §9 set cases — happy `--stdin --yes`; unknown hub; unconfigured; existing without `--force` (nothing written); `--force --yes` verbatim replace preserving comments; duplicate keys refuse; case near-dup refuses; invalid glob refuses; dry-run default writes nothing; `--stdin`+`--area` mutual exclusion; missing parent directory refuses naming the directory; missing `brain.db` "run ingest first"; (the dup-key unit pin lives in Task 2). Add: `--file` registration contract (unregistered hub + `--file` + `--yes` writes config key; without `--yes` nothing written; without `--file` refusal).
- **Gates:** tools + lib + clippy (both manifests) + ct_wisdom_match.

## Task 5 — `areas_check.rs`: the walk, findings (a) + (b) (spec §5.1a–5.1b, §8)

- **Goal:** NEW `src-tauri/src/db/areas_check.rs` + `mod.rs` declaration. Walk roots at `canonicalize_lenient(checkout_root)` (`config/mod.rs:1296`; checkout root = parent dir of the areas file, `hub_resolver.rs:199`) so a symlinked configured path agrees between (a) and matching (`match_area` strips the same form, `:564-566` region). Honors `.gitignore` via the `ignore` crate (Task 1 dep); ALWAYS hard-skips `.git/`, `.cargo-shared-target/`, `node_modules/`, `target/`, and the areas file itself; capped — past the cap stop and set `truncated: true`, never unbounded. Each path matches RELATIVE to the root. Finding (a): files matching NO area pattern. Finding (b): per-pattern compiled GlobSets from `AreasFile.areas` in file order (matching, not resolution — no `match_area` reuse here; it answers per-path); a pattern matching only ignored/skipped files is dead.
- **RED (unit tests):** uncovered file reported with relative path; covered file not reported; gitignored dir not uncovered; hard-skipped `target/` not uncovered; areas file itself not uncovered; dead pattern reported per area; pattern matching only a skipped file is dead; `truncated` marker set under a small synthetic cap; overlap does not un-cover a file matched by two areas (first-match-wins still assigns it).
- **Gates:** lib + clippy + ct_wisdom_match.

## Task 6 — `areas_check.rs`: finding (c), report structs, exit-code mapping (spec §5.1c, §5.3–5.4, §6)

- **Goal:** finding (c) runs `SELECT area, COUNT(*) FROM llm_wiki_entries WHERE entity_id IN (<group>) AND area IS NOT NULL GROUP BY area` over the hub's merge group (`cluster_ids`, `entities.rs:371`; bind through `in_placeholders` + `params_from_iter`, the `areas_rename.rs:153/:164` precedent); counts include soft-deleted rows (no `deleted_at` filter — the remedy `areas rename` rewrites all rows, `areas_rename.rs:150-153`). Compare is EXACT byte-equal (§6.6 / SCOPED `e.area = :band` / rename `WHERE area = ?1`); a case-only mismatch is labeled as such in the finding. Report structs `Serialize` for `--json` (spec §5.3 shape: `hub`, `file`, `clean`, `uncovered_files`, `dead_patterns`, `unknown_stored_areas`; plus `error` for refusal output). Exit-code mapping inside the command: every refusal (unconfigured + surfaced drop diagnostic, unknown hub, unloadable file, schema too old, collision, dead hub, missing `brain.db`, config load failure) is CAUGHT and returns `Ok(1)` with its own JSON error object on stdout in JSON mode — never `Err` to the dispatcher; findings → `Ok(3)`; clean → `Ok(0)`. Pre-V30: refuse with the upgrade hint, never migrate, open the db READ-ONLY (`cmds.rs:2073-2085` + `areas_rename_dry_run_on_pre_v30_db_writes_nothing` precedents). Loud-failure rule (§5.4): unloadable areas file refuses, never a false clean.
- **RED (unit tests):** stored unknown area counted with row count; `Deploy`-vs-`deploy` IS a finding and labeled case-only; soft-deleted rows counted; clean hub exits 0 with `clean: true`; unloadable file refuses exit 1 (not clean); pre-V30 db refuses with the upgrade hint and the db file's bytes untouched; refusal JSON object shape; exit mapping function clean/findings/refusal → 0/3/1.
- **Gates:** lib + clippy + ct_wisdom_match.

## Task 7 — `ct wisdom areas check`: clap variant, dispatch, thin shell + contract tests (spec §5, §9 ct_areas_check 1–12)

- **Goal:** `AreasCmd::Check` variant (`--hub`, `--json` — the first `json` flag in `AreasCmd`); dispatch nested in the same `WisdomCmd::Areas` arm; NEW `wisdom_areas_check_cmd` thin shell that catches its own refusals and returns `Ok(1)`/`Ok(3)`/`Ok(0)` itself. Text mode typed blocks per §5.3 (one block per class, summary line `check: N finding(s)`); JSON mode one object via `print_json`. Read-only everywhere: no write, no `--yes`.
- **RED (`tools/tests/ct_areas_check.rs`):** all 12 spec §9 check cases — clean happy path exit 0 with `check: 0 finding(s)`; finding (a) exit 3; finding (b) exit 3; finding (c) exact-compare + case-only label, exit 3; gitignored + hard-skipped dirs produce no findings and the walk terminates; unconfigured refusal exit 1 with parseable error output; unknown hub exit 1; unloadable file exit 1 never false clean; pre-V30 exit 1 with hint and no migration; `--json` shape parse incl. `clean` and `error` keys; collision exit 1; missing `brain.db` exit 1 with its own JSON error object on stdout (never the dispatcher's stderr-only path). Add: clap usage error (missing `--hub`) exits 1 with NOTHING on stdout — pins the §5.3 "stdout-without-parseable-JSON at exit 1 = usage/infra" contract.
- **Gates:** tools + lib + clippy (both manifests) + ct_wisdom_match.

## Task 8 — Docs, closeout prep

- **Ruling recording:** the PR body records owner Decisions 1–5 (esp. Decision 5's `--file` registration semantics as actually shipped). No INTENT edit.
- **CHANGELOG + version bump** per repo convention; expect conflicts with sibling lanes at merge (accepted).
- **Cleanup commit in THIS PR:** delete `plan.md` and `LEDGER.md` from `specs/2026-11-28-wisdom-areas-cli/` (never a separate cleanup PR).
- **Scope note restated:** the parent-spec misconfiguration sweep and hub-less deposit sweep count are NOT delivered here; CTI #97 must record the deferral (spec §1) — the PR body restates it.
- Then: whole-branch independent Opus review; CodeRabbit sweep at ready-flip; CI green; merge ask to the owner. (Lane merges after CT Lane 2.)

---

## Standing brief rules for every task

- Brief carries: spec-authority pointer, symbol-site re-lookup duty (line cites are stale anchors), the environment block verbatim, exact gate commands, RED-first requirement with revert grants, push form + origin readback duty, report path pinned INSIDE the gitignored SDD dir (`.superpowers/sdd/lane4-wisdom-areas-cli/task-N-report.md`), incremental report writes, push at green BEFORE report prose.
- Controller re-runs every gate at acceptance (children's green claims are claims); counts judged against the ledger baseline + task delta.
- Ledger: `.superpowers/sdd/lane4-wisdom-areas-cli/progress.md` (crash-resume, append-only) + `specs/2026-11-28-wisdom-areas-cli/LEDGER.md` (committed, row per task).
- Off-lane findings: issue comment, not a fix (scope discipline). Task order is 1→8; Tasks 5–6 may start only after Task 1 (the `ignore` dep and visibility) lands.
