# Implementation plan — `label-harvest`: `ct proposals harvest` and the harvested leave-out corpus

**Date:** 2026-12-01
**Status:** Draft
**Branch:** harvest/label-loop
**Spec:** `specs/2026-12-01-label-harvest/spec.md` (Rev 4, owner rulings §12 recorded)
**Priority:** P2 — lane-2 follow-up. Non-gating. No ingest, recall or injection behavior changes.

**Authority chain:** INTENT > spec > plan > brief. The spec is the contract. This plan only orders the work. When the spec does not answer a question, STOP and ask the controller. Never invent. Owner rulings OQ-1..OQ-5 are settled; never re-open them.

**Line numbers:** every `file:line` below is a stale anchor from base `e20480a6`. Re-locate by symbol before you edit.

---

## Environment (every task brief, verbatim)

- Build inside this worktree: `/mnt/kv-work/ct-label-harvest`. Never `cd` to the main checkout.
- One target directory, absolute, inside the worktree, on `/mnt/kv-work`:

  ```bash
  export CARGO_TARGET_DIR=/mnt/kv-work/ct-label-harvest/.cargo-shared-target
  export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
  ```

  The root `Cargo.toml` is a workspace (`src-tauri`, `tools`), so both manifests share this one directory. `.gitignore` already lists `.cargo-shared-target/`. Do not point at the main checkout's target directory: it lives on `/`, and two checkouts in one target directory thrash each other's builds. Do not let cargo fall back to `<worktree>/target/`.
- **Disk pre-flight (owner directive, msg 1577310892637556788).** Before every heavy build, both filesystems must show at least 30G free:

  ```bash
  df -h / /mnt/kv-work
  ```

  At base, `/mnt/kv-work` had 39G free. A fresh build takes tens of GB. If either filesystem is under 30G: STOP and report.
- On a linker `Bus error` (signal 7), `ENOSPC` or `os error 122`: the disk filled. STOP and report. Never delete a cache to unblock yourself.
- Rust gates run SERIAL, one cargo process at a time. Never run cargo in a parallel wave.
- Scratch brain only. Every test seeds a temp database. No step opens `~/.brain`. Never set `CT_ALLOW_LIVE_BRAIN`.
- Formatting: new and edited hunks are `rustfmt`-clean. Check at baseline whether whole-tree `cargo fmt --check` is already red. Never run whole-file `cargo fmt` on `synthesis.rs`.

## Gate recipes

| Name | Command |
|---|---|
| tools | `cargo test --manifest-path tools/Cargo.toml` |
| tools-harvest | `cargo test --manifest-path tools/Cargo.toml harvest` |
| lib | `cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils` |
| lib-harvest | `cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils leave_out_harvested` |
| replay-skip | `cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils leave_out_harvested_live_replay -- --ignored --nocapture` (no `CT_LIVE_LLM`) |
| replay-live | `CT_LIVE_LLM=1` + replay-skip command. Controller-executed only. |
| clippy-tools | `cargo clippy --manifest-path tools/Cargo.toml --all-targets -- -D warnings` |
| clippy-lib | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings` |
| gate-identity | `git diff e20480a6 -- src-tauri/tests/fixtures/leave_out/` is empty, and the body of `load_fixtures` (`synthesis.rs:6556-6630`) is byte-identical to base (spec §8.2 #27). |

The spec's `--lib` commands carry `--features test-utils` (spec §8.3). The brief's short form `test --lib` is the same gate; use the spec form. `pnpm lint` and `pnpm typecheck` apply only if a frontend file changes. This plan changes none.

## Escalations to settle before the named task

The spec is silent on three small points. Ask the controller. Each line gives the reading this plan proposes:

- **E1 (before Task 3).** An unparsable `--since` value. Proposed: exit 1, the message names the value and the `YYYY-MM-DD` form, before the database opens.
- **E2 (before Task 3).** Several `--id` values where more than one fails. Proposed: check every id before any output. The first failing id, in argument order, sets the exit code and the message.
- **E3 (before Task 2).** No vault path configured. Proposed: guard step 5 has nothing to refuse and passes; steps 1-4 still run.

---

## Task 0 — Baseline

- **Goal:** record a green baseline before any change.
- **Steps:** disk pre-flight. Run tools, lib, clippy-tools, clippy-lib. Record pass counts and wall time in `LEDGER.md`. Record whether `cargo fmt --check` is red at base.
- **Gate:** every suite green. If a suite is red at base, STOP and report. Do not fix unrelated failures.

## Tools crate — `ct proposals harvest`

All tests in Tasks 1-9 live in `#[cfg(test)] mod tests` of `tools/src/harvest.rs`, except the clap tests in Task 10. Each test seeds a scratch database through `tauri_app_lib::db::connection::migrate_brain_db` on a temp file (spec §8.1). Seed proposals through `tauri_app_lib::db::proposals::insert_proposal` and resolve them through `tauri_app_lib::db::commit::resolve_proposal` wherever the test needs a real status and a real resolution event. Raw SQL is allowed only for states the real API cannot reach (for example a `user_version` stamp, a dropped column, or a deleted source row); say so in a comment.

Build the seed helpers once, in Task 3, and reuse them. The helpers take an explicit `reviewed_by` and `human_surface`, so tests can stamp `desktop-ui`, an account name, a tier name, or NULL.

### Task 1 — Module, read-only open, schema gate

- **Files:** `tools/src/harvest.rs` (new), `tools/src/lib.rs` (`pub mod harvest;`).
- **RED:**
  - `harvest_open_sets_busy_timeout_and_keeps_bytes` — open through the harvest opener; `PRAGMA busy_timeout` is 5000; the file bytes and `PRAGMA user_version` are identical before and after (first half of spec §8.1 #10).
  - `harvest_schema_gate_names_missing_reviewed_by` — a database whose `curated_proposals` lacks `reviewed_by` fails; the error names `curated_proposals.reviewed_by`; bytes identical (#11).
  - `harvest_schema_gate_names_missing_deleted_sources` — same for the table `curated_proposal_deleted_sources` (#11).
  - `harvest_schema_gate_names_missing_chunks_content_hash` — same for `chunks.content_hash`.
  - `harvest_schema_gate_names_missing_wiki_tables` — same for `llm_wiki_entries` and `llm_wiki_events` (r3-MINOR-3).
  - `harvest_schema_gate_ignores_user_version_stamp` — a full schema with a wrong `user_version` passes; a missing object with a current `user_version` fails (#11, r2-m3).
- **GREEN:**
  - `fn open_snapshot(db_path) -> Result<Connection>`: call `open_brain_readonly` (the same call `cli_common::open_ro` makes, `tools/src/write.rs:48-50`), then `conn.busy_timeout(Duration::from_secs(5))` (spec §4.2, r2-m1). Never call `migrate_brain_db` or any schema function outside tests.
  - `fn schema_gate(&Connection) -> Result<(), MissingObject>`: checks by name only, through `sqlite_master` and `pragma_table_info`. Never reads `user_version` or `schema_version`. The error message names the object and says "open the app once to migrate".
  - All later reads run in one `BEGIN DEFERRED` snapshot (precedent `tools/src/bin/export_okf_bundle.rs:81`). Add the snapshot wrapper here; Task 9 uses it.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 2 — `--out` path guard

- **Files:** `tools/src/harvest.rs`.
- **RED (spec §8.1 #9):** `path_guard_refuses_git_dir_ancestor`, `path_guard_refuses_git_file_ancestor` (a worktree-style `.git` file), `path_guard_refuses_symlink_into_git_tree`, `path_guard_refuses_inside_vault_root`, `path_guard_refuses_dotdot_tail`, `path_guard_accepts_plain_temp_dir`, `path_guard_message_names_rule_and_ancestor`. Build every tree under a fresh `tempfile::TempDir`. Before asserting acceptance, confirm the temp root itself has no `.git` ancestor; if the host temp dir sits inside a git tree, the test fails loud with that reason.
- **GREEN:** a pure `fn check_out_dir(dir: &Path, cwd: &Path, vault_root: Option<&Path>) -> Result<PathBuf, GuardRefusal>` with the five steps of spec §6.2, in order:
  1. Make `dir` absolute against `cwd`.
  2. Refuse a `..` component in the not-yet-existing tail.
  3. Canonicalize the nearest existing ancestor.
  4. Walk to the root; refuse on any `.git` entry, file or directory.
  5. Refuse when inside the canonical vault root.
- The refusal names the rule and the offending ancestor. For rule 4 it also names the workaround: a directory outside every git tree, for example under `/tmp` or on another volume (spec §6.2 "Dotfiles home"). No flag disables the guard.
- The caller (Task 10) reads the vault root with `VaultConfig::new(config_path).get_vault_path()` and canonicalizes it, as `tools/src/bin/ct.rs:645-651` does. That read is config only; the database stays closed. E3 settles the unconfigured case.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 3 — Scope query and filters

- **Files:** `tools/src/harvest.rs`.
- **RED:**
  - `scope_excludes_approved_pending_superseded` (#4).
  - `scope_default_is_desktop_ui_only` and `scope_include_agent_reviews_widens_to_non_null` (#33, first half): three `rejected` proposals stamped `desktop-ui`, `alice`, `tessera`.
  - `scope_never_includes_null_reviewer` (#16, first half): one `partial` and one `rejected` proposal with `reviewed_by` NULL, from the auto-approve path.
  - `scope_since_keeps_utc_midnight_and_later` (#7): one proposal at 23:59:59 the day before, one at exactly 00:00:00 UTC.
  - `scope_orders_by_resolved_at_then_id`.
  - `scope_id_errors_map_to_exit_contract` (#6, #16, #33): unknown id → 2; `approved` → 1, message names the status; NULL `reviewed_by` → 1, message "auto-approved, no reviewer"; `alice` without the flag → 1, message names `--include-agent-reviews`.
  - `scope_empty_result_is_exit_2`.
- **GREEN:**
  - `struct Filter { ids: Vec<String>, since: Option<NaiveDate>, include_agent_reviews: bool }`.
  - `fn select_scope(&Connection, &Filter) -> Result<Vec<ProposalRow>, ScopeExit>`.
  - Default predicate: `status IN ('rejected','partial') AND reviewed_by = 'desktop-ui'`. With the flag: `reviewed_by IS NOT NULL`. Order: `resolved_at ASC, id ASC` (spec §4.1).
  - `--since` compares against `resolved_at >= <date 00:00:00 UTC epoch seconds>`. E1 settles the parse failure.
  - `--id` validation runs before any output. E2 settles the multi-id case.
  - `ScopeExit` carries the exit code and the message. The rows carry `id, status, created_at, resolved_at, reviewed_by, reject_reason, entity_id`.
- Seed helpers built here: `seed_doc(conn, path, chunks)`, `seed_proposal(conn, spec)`, `resolve(conn, id, decisions, reviewed_by, human_surface, auto_approve)`.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 4 — Sources, chunks, `doc_hashes`

- **Files:** `tools/src/harvest.rs`.
- **RED:**
  - `pack_sources_one_trigger_two_evidence_in_order` (#1): `sources.len() == 3`, `doc_hashes.len() == 3`, live trigger first, then live evidence by `doc_id`, then deleted by `deleted_at`.
  - `pack_deleted_source_has_no_chunks` (#2, first half): `deleted: true`, `doc_id: None`, empty `chunks`, hash from `curated_proposal_deleted_sources.doc_hash`. Seed the deletion through the real document-delete path that writes the deleted-sources row; find it by grepping `curated_proposal_deleted_sources` in `src-tauri/src/db/`. Fall back to raw SQL only if no public path exists, and say so.
  - `pack_chunks_in_position_order`.
  - `pack_empty_reject_reason_is_none` (#5).
- **GREEN:** the `Pack`, `HarvestedSource`, `HarvestedChunk` structs exactly as spec §4.3, `#[derive(Serialize)]`, plus `fn build_sources(&Connection, proposal_id) -> Result<Vec<HarvestedSource>>`. `doc_hashes` is derived from `sources` in the same order.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 5 — Items, evidence resolution, `evidence_current`

- **Files:** `tools/src/harvest.rs`.
- **RED:**
  - `evidence_resolution_trigger_evidence_empty_unmatched` (#19): four entries give `trigger`, `evidence`, unresolved, unresolved.
  - `evidence_resolution_empty_hash_never_matches_empty_chunk_hash` (#19, r2-m5): a source chunk with `content_hash = ''` and an entry with `''` stay unresolved.
  - `evidence_resolution_never_uses_chunk_id`: an entry whose `chunk_id` points at a live chunk but whose hash matches nothing stays unresolved.
  - `evidence_current_false_after_chunk_hash_change` (#14).
  - `evidence_current_none_when_all_hashes_empty`.
  - `item_payload_invalid_json_errors_with_item_id` (spec §7): the error names the item id; Task 10 maps it to exit 1.
- **GREEN:** `HarvestedItem` and `EvidenceResolution` as spec §4.3. `payload`, `edited_payload` and `evidence` are copied verbatim as `serde_json::Value`. Resolution compares non-empty hashes against the live sources' chunks in pack source order; the first match wins. `evidence_current` follows spec §4.3. `system_flag` and `label_class` stay `None` in this task.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 6 — `system_flag` and `label_class`

- **Files:** `tools/src/harvest.rs`.
- **RED:**
  - `label_class_partial_keep_leave_out_and_none` (#3): accepted fact item → `keep`; reviewer-rejected fact item with no flag → `leave_out`; `edge_add` → `None`.
  - `system_duplicate_matches_whitespace_variant` (#15): rejected `fact_add` whose body equals an `llm_wiki_entries` body up to whitespace → `system_duplicate`, `None`. A sibling with a new body keeps `leave_out`.
  - `system_duplicate_uses_effective_body` (r3-MINOR-5): `edited_payload.body` wins over `payload.body` when present.
  - `system_unanchored_when_no_hash_matches` (#17).
  - `system_unanchored_unverifiable_when_all_hashes_empty` (#32, first half): also when the item has no evidence.
  - `accept_all_partial_has_zero_leave_out` (#18): resolve through `review_approve` (`src-tauri/src/db/proposals_review.rs:119`) with every item accepted; one `fact_add` duplicates a live fact. Zero `leave_out` candidates.
- **GREEN:**
  - Flags apply only to a `rejected` `fact_add`, in this order: `system_duplicate`, then the unanchored pair.
  - `normalize_fact_body`: trim and collapse whitespace. It re-implements the private rule at `src-tauri/src/db/commit.rs:2165-2169`. A comment names that source line, so a drift is findable.
  - `system_duplicate` matches every `llm_wiki_entries` row in the brain, live or not (spec §4.3, deliberately wider than the commit).
  - `label_class` as spec §4.3. Leave the "unreconciled" override for Task 7.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 7 — Reconciliation against the resolution event (r3-MAJOR-1)

- **Files:** `tools/src/harvest.rs`.
- **RED.** Every test seeds through the real `resolve_proposal`, so the real event exists:
  - `reconcile_rewritten_fact_is_unreconciled` (#28).
  - `reconcile_edited_into_duplicate_is_unreconciled` (#29).
  - `reconcile_reanchored_is_unreconciled` (#30).
  - `reconcile_pairing_outcomes` (#31): `paired` with parsed counts; `ambiguous` with two events in one second; `missing` with an `entity_id` and no event; `none_by_design` with a NULL `entity_id` and `reconciled: true`; an `approved_at_agent_tier` row in the same second never pairs.
  - `reconcile_repeated_phrase_is_unreconciled`: a summary where one count phrase occurs twice.
  - `unverifiable_counts_toward_flagged_unanchored` (#32, second half).
- **GREEN:**
  - `struct Reconciliation` as spec §4.3.
  - Pairing query: `entity_id = ?`, `event_type IN ('approved','rejected')`, `created_at BETWEEN resolved_at*1000 AND resolved_at*1000+999`.
  - Count parser: read "N duplicate fact(s) skipped" and "N unanchored fact(s) skipped" from the summary. Pin the phrase text with a comment naming `commit.rs:2807-2818`. An absent phrase is 0; a repeated phrase is unreconciled.
  - Count check: unreconciled when `flagged_duplicates < event_duplicates` or `flagged_unanchored < event_unanchored`.
  - Effect: in an unreconciled pack, every rejected `fact_add` and `fact_update` item gets `label_class = None`.
- **Seeding note for #28-#30:** the later mutation (a `fact_update`, a new chunk with the same hash) runs after the resolution, through the real commit or ingest path where one exists. #29 edits the item through `ItemDecision`'s edited payload before resolution.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 8 — `promotable` and `not_promotable_reason`

- **Files:** `tools/src/harvest.rs`.
- **RED:**
  - `promotable_false_when_trigger_deleted` (#2, second half): `no_live_trigger`.
  - `promotable_false_when_zero_sources`: `no_live_trigger` (spec §7). If `insert_proposal` refuses zero sources (`src-tauri/src/db/proposals.rs:270`), reach the state by deleting the only source document.
  - `promotable_requires_trigger_evidence` (#20): only label in an evidence source → `false`, `no_trigger_evidence`; add a label resolving into the trigger → `true`.
  - `promotable_false_when_no_fact_items`: `no_fact_items`.
  - `promotable_reason_order_is_fixed`: a pack failing several conditions reports the first in spec order: `unreconciled_commit_rejects`, `no_live_trigger`, `no_fact_items`, `no_trigger_evidence`.
- **GREEN:** `fn build_pack(&Connection, &ProposalRow) -> Result<Pack>` assembles Tasks 4-7 and sets `promotable` per spec §4.3.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 9 — `--list` and `--out` output, orchestrator

- **Files:** `tools/src/harvest.rs`.
- **RED:**
  - `list_line_has_thirteen_tab_fields`: the columns of spec §4.4, in order. `resolved_at` in RFC 3339 UTC. Reviewer kind `desktop` or `other`.
  - `list_output_leaks_no_path_text_reason_or_reviewer` (#13): stdout holds no source path, no chunk text, no reason text, no `reviewed_by` value.
  - `out_writes_one_pack_per_proposal_with_modes` (Unix): `DIR` mode `0700` when created, each pack `0600`, file name `<proposal_id>.json`, `pack_version: 1`.
  - `out_existing_pack_writes_nothing` (#12): exit 1; no other pack is written.
  - `harvest_list_and_out_keep_db_bytes_identical` (#10, second half): bytes and `user_version` identical after `--list` and after `--out`.
- **GREEN:**
  - `pub struct HarvestOpts { mode: Mode, filter: Filter }`, where `Mode` is `List` or `Out(PathBuf)`.
  - `pub fn run(opts, db_path, config_path, cwd, out: &mut dyn Write) -> Result<i32>`. Order:
    1. Run the path guard (`--out` only).
    2. Open the snapshot.
    3. Run the schema gate.
    4. Select the scope.
    5. Build every pack.
    6. Pre-check every target file.
    7. Write the files, or print the list.
  - Output goes through `out` so tests capture it. Errors print to stderr.
  - `--out` prints one line per pack: `id`, file name, `promotable`.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 10 — CLI plumbing in `ct`

- **Files:** `tools/src/bin/ct.rs`.
- **RED** (in the existing `#[cfg(test)]` module, `ct.rs:1489`, beside the `Ct::try_parse_from` tests):
  - `harvest_requires_exactly_one_of_list_out` (#8): `--list --out X` refused; neither flag refused.
  - `harvest_id_conflicts_with_since` (#8).
  - `harvest_id_is_repeatable_and_agent_flag_combines`: `--list --id a --id b --include-agent-reviews` parses.
- **GREEN:** add `ProposalsCmd::Harvest` exactly as spec §4.1, including the doc comments. Dispatch at `ct.rs:864-868`: `cli_common::resolve()` gives the brain paths; build `HarvestOpts`; call `harvest::run` with stdout; return its exit code. The guard runs before `resolve()` opens anything, so a refused `--out` never touches the database.
- **Smoke (manual, scratch brain):** `CURATED_BRAIN_DIR=<scratch> ct proposals harvest --list` exits 2 on an empty brain. `--out` inside this worktree exits 1 and names `.git`.
- **Gate:** tools, clippy-tools. Then lib once, to prove the workspace still builds together.

## Lib crate — the harvested corpus and the replay

All code in Tasks 11-14 lives inside `mod leave_out_extraction` in `src-tauri/src/librarian/synthesis.rs` (spec §10). Do not change `load_fixtures`, the gate tests, `Journal`, `with_scratch_brain` or `run_one`. Run gate-identity after each task.

### Task 11 — Harvested loader, validation, corpus directory, README

- **Files:** `synthesis.rs` (mod only); `src-tauri/tests/fixtures/leave_out_harvested/README.md` (new).
- **RED:**
  - `leave_out_harvested_fixtures_are_well_formed` (#22): loads the committed corpus and enforces spec §5.3. Passes with zero fixtures.
  - `leave_out_harvested_loader_rejects_bad_corpora` (#23): one temp corpus per case, each case asserts the panic message names the fixture (and the label where one applies):
    - sha256 mismatch
    - unknown key `doc_path`
    - `source: "harvested:prop_1"`
    - `redacted: false`
    - empty `doc_hashes`
    - a phrase not in the body
    - five phrases
    - duplicate phrases after normalization
    - cross-class containment, both directions
    - zero leave-out labels
    - a bad `class`
  - Use `std::panic::catch_unwind` or one `#[should_panic(expected = ...)]` test per case. Pick one style and keep it.
- **GREEN:**
  - `HarvestedMeta` with `#[serde(deny_unknown_fields)]` and the eight keys of spec §5.2. `source` must equal `"harvested"`.
  - `HarvestedLabels`, `HarvestedLabel { id, class, key_phrases }`, `HarvestedFixture { name, body, labels }`.
  - `fn load_harvested(dir: &Path) -> Vec<HarvestedFixture>`: reads every `hv_*` subdirectory in name order and skips `README.md`. It checks the §5.3 rules, using the module's existing `normalize` (`synthesis.rs:6517`) and `sha2` import.
- **README.md:** the authoring path (spec §5.4, steps 1-9) and the privacy rules (spec §6.2-§6.4):
  - Packs never enter git.
  - The `--out` guard and its dotfiles-home effect.
  - Scrub by hand; the lint is a backstop only.
  - The `HARVESTED.json` allow-list; `source` is exactly `"harvested"`; no `proposal_id` in any committed file.
  - Author only from packs harvested without `--include-agent-reviews`.
  - An agent may draft; the owner reviews every promotion diff before any fixture commits.
  - The replay command (spec §8.3) and the journal env var.
- **Gate:** lib-harvest, lib, clippy-lib, gate-identity.

### Task 12 — Privacy lint

- **Files:** `synthesis.rs` (mod only).
- **RED:** `leave_out_harvested_lint_rejects_home_paths_and_emails` (#24): `/home/`, `/Users/`, `C:\Users\` and an email address, each in `doc.md` and in `labels.json`. A clean body passes.
- **GREEN:** `fn lint_harvested(name, doc, labels_json) -> Result<(), String>`. Use plain string scans. For the email check, use a small hand-rolled scan, or the `regex` crate only if `src-tauri` already depends on it. Add no new dependency. Call the lint from `load_harvested`, so #22 enforces it on the committed corpus.
- **Gate:** lib-harvest, lib, clippy-lib, gate-identity.

### Task 13 — Replay core and harvest journal

- **Files:** `synthesis.rs` (mod only).
- **RED:** `leave_out_harvested_replay_core_scores_with_stub` (#25): two temp fixtures and a deterministic stub completer that emits known fact bodies. The test asserts:
  - Per-label results.
  - Per-fixture and total counts: keep hits / keep labels, leave-out restatements / leave-out labels, errors.
  - One journal line per label, with `fixture` = `<name>#<label id>`, in the file named by `CT_HARVEST_JOURNAL`.
  - The `CT_GATE_JOURNAL` path, set through `temp_env` to a fresh temp file path, does not exist after the run.
  - A failing stub gives `error` for that fixture's labels; the run continues; nothing panics.
- **GREEN:**
  - `fn replay_harvested_core(fixtures: &[HarvestedFixture], completer: &dyn LlmCompleter, journal: &Journal, watermark_model: &str) -> HarvestedReport`.
  - Each fixture runs in a fresh `open_in_memory()` connection. Build a gate `Fixture { name, path: format!("harvested/{name}.md"), body, key_phrases: vec![] }` and call the existing `run_one`.
  - Score each label with `phrases_hit` over that fixture's bodies.
  - The journal is `Journal::new(path)`, where `path` is `CT_HARVEST_JOURNAL`, else `<temp>/ct-harvest-journal.jsonl`. Reuse `JournalLine` with `arm: "b"`, `run: 1`, and the gate's result vocabulary. Never call `Journal::from_env()`, which reads `CT_GATE_JOURNAL`.
  - No resume, no reuse.
- **Gate:** lib-harvest, lib, clippy-lib, gate-identity.

### Task 14 — Scratch-brain replay entry and the live test

- **Files:** `synthesis.rs` (mod only).
- **RED:**
  - `leave_out_harvested_replay_never_touches_live_brain` (#21):
    1. Write a sentinel dir with `config.json` and `brain.db`.
    2. Set `CURATED_BRAIN_DIR` to it with `temp_env::with_vars`. That is the mechanism `with_scratch_brain` uses, so both overrides serialize under one lock.
    3. Call the replay entry with a stub completer factory on one temp fixture.
    4. Inside the factory, assert `resolve_brain_paths().config_path` differs from the sentinel and lies under the scratch dir.
    5. After the run, assert the sentinel files are byte-identical and `CT_ALLOW_LIVE_BRAIN` is unset.

    `temp_env` uses a re-entrant lock, so the nested call inside `with_scratch_brain` does not deadlock; the test itself proves this.
  - `leave_out_harvested_live_replay_skips_without_gate_env` (#26): through the entry seam, as `leave_out_extraction_harness_skips_without_gate_env` does (`synthesis.rs:7630`).
- **GREEN:**
  - `fn run_harvested_replay(make_completer: impl FnOnce() -> Result<Box<dyn LlmCompleter + '_>, String>) -> Result<Option<HarvestedReport>, String>`:
    - Without `CT_LIVE_LLM=1`, it returns `Ok(None)` and builds nothing.
    - With zero fixtures, it prints "no harvested fixtures" and returns.
    - Otherwise it wraps the factory call and `replay_harvested_core` in one `with_scratch_brain` closure, as the gate does (`synthesis.rs:7443-7452`).
  - Test #21 calls a twin entry that skips the env check. Both entries share the closure body, so the stub path proves the live path's wiring.
  - `#[test] #[ignore = "harvested replay: runs only with CT_LIVE_LLM=1 (controller-executed; report only)"] fn leave_out_harvested_live_replay()`:
    - The factory builds `build_llm_completer(PINNED_GATE_MODEL)`, wraps it in `RetryingCompleter`, then `ArmCompleter { arm: Arm::NewRules }`.
    - The test prints the report. It asserts no rate.
    - A skip returns without failing.
  - Never set `CT_ALLOW_LIVE_BRAIN`.
- **Gate:** lib-harvest, lib, replay-skip (must print the skip line and pass), clippy-lib, gate-identity.

## End-to-end proof

### Task 15 — One synthetic self-harvested fixture, `hv_001`

The fixture is synthetic. It is not the first real fixture, which spec §11 leaves out of scope. Its text is invented by the implementer and holds no brain content. It still follows the full authoring path, so the loop is proven once from end to end.

- **Files:**
  - `tools/src/harvest.rs`: one `#[ignore]` seed test (see step 1).
  - `src-tauri/tests/fixtures/leave_out_harvested/hv_001/{doc.md,labels.json,HARVESTED.json}`.
  - `README.md`: one line stating that `hv_001` is the synthetic end-to-end proof.

  The seed test is a plan-level helper, not a spec item. Name it in the review brief.
- **Steps:**
  1. **Scratch brain.** Add `#[test] #[ignore] fn harvest_e2e_seed_scratch_brain()`:
     - It reads an absolute `CT_HARVEST_E2E_BRAIN` dir and refuses one inside any git tree, using the Task 2 guard.
     - It writes `brain.db` via `migrate_brain_db` and a minimal `config.json` with no vault path.
     - It seeds one trigger document of four to six invented paragraphs, with real chunk hashes. Use no names, no emails, no paths.
     - It inserts a proposal with an `entity_id` and at least three fact items whose evidence hashes resolve into the trigger.
     - It resolves the proposal through `resolve_proposal` with `reviewed_by = "desktop-ui"` and `human_surface: true`, accepting one item and rejecting two. The result is `partial`, with a paired event.

     Run it once: `CT_HARVEST_E2E_BRAIN=/tmp/hv-e2e-brain cargo test --manifest-path tools/Cargo.toml harvest_e2e_seed_scratch_brain -- --ignored`.
  2. **Harvest.**
     - `CURATED_BRAIN_DIR=/tmp/hv-e2e-brain ct proposals harvest --list` shows one line with `promotable` `y` and reconciliation `paired`.
     - `... --out /tmp/hv-e2e-packs --id <id>` writes one `0600` pack.
     - `--out` inside the worktree exits 1.
  3. **Author** per spec §5.4:
     - Build `doc.md` from the trigger chunks in `position` order.
     - Scrub. The text is already synthetic, but run the steps anyway.
     - Write `labels.json` with at least one `leave_out` label (rejected items, `role: trigger`) and one `keep` label.
     - Write `HARVESTED.json`: `name: "hv_001"`, `source: "harvested"`, `decision: "partial"`, `doc_hashes` copied from the pack, `redacted: true`, today's date, and both sha256 values.
     - No `proposal_id` anywhere.
  4. **Prove.**
     - lib-harvest is green with one fixture; #22 now runs the rules and the lint on real files.
     - replay-skip passes.
     - Record in the LEDGER `grep -rn "prop\|/tmp\|/home" src-tauri/tests/fixtures/leave_out_harvested/`, with zero hits outside README prose.
  5. **STOP for owner review.** Do not commit `hv_001/`. The controller shows the owner the full diff of `doc.md`, `labels.json` and `HARVESTED.json` (spec §6.4, OQ-4). Commit only after the owner approves. Then delete `/tmp/hv-e2e-brain` and `/tmp/hv-e2e-packs`.
  6. **Live replay (controller).** After approval the controller runs replay-live once, with the external gate profile injected as the gate run does (`CT_GATE_GENERATION_JSON`). The report goes in the LEDGER. No number gates anything.
- **Gate:** tools, lib, replay-skip, clippy-tools, clippy-lib, gate-identity.

## Final

### Task 16 — Whole-branch gates and cleanup

- Disk pre-flight. Run tools, lib, replay-skip, clippy-tools, clippy-lib and gate-identity, serially. Record counts against the Task 0 baseline. The delta is new tests only.
- `git diff e20480a6 --stat` touches only the spec §10 files plus `hv_001/`. No change to the schema, `commit.rs`, `proposals_api.rs`, `proposals_review.rs`, `leave_out/`, any `wisdom_gate*` fixture, or any frontend file.
- Whole-branch independent review on the full diff.
- Flip the spec status to `Implemented`. Delete `plan.md` and `LEDGER.md` in the same PR's cleanup commit (AGENTS.md lifecycle). Make no INTENT.md edit.
- **Post-session sweep:** `du -sh /mnt/kv-work/ct-label-harvest/.cargo-shared-target`. Confirm no stray `target/` directory exists in the worktree; remove one only after `lsof +D` shows no open handles. Confirm `/tmp/hv-e2e-*` is gone.

## Out of scope (spec §3.2, §10, §11)

- Retrieval fixtures (option b) and any `wisdom_gate*` change.
- A real harvested fixture from the live brain.
- Evidence-source text in a fixture body.
- Replay arms (a) and (c), repeat runs, and journal resume or reuse.
- Any schema change, any change to the rejection or resolution flow (`commit.rs`, `proposals_api.rs`, `proposals_review.rs`), and a stored `human_surface` flag.
- Making any synthesis item public, and any `tests/` integration target for the replay.
- Any change to `leave_out/`, its `MANIFEST.json`, `load_fixtures` or the gate tests.
