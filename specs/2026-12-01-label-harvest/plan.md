# Implementation plan — `label-harvest`: `ct proposals harvest` and the harvested leave-out corpus

**Date:** 2026-12-01
**Status:** Draft
**Branch:** harvest/label-loop
**Spec:** `specs/2026-12-01-label-harvest/spec.md` (Rev 4, owner rulings §12 recorded)
**Priority:** P2 — lane-2 follow-up. Non-gating. No ingest, recall or injection behavior changes.

**Authority chain:** INTENT > spec > plan > brief. The spec is the contract. This plan only orders the work. When the spec does not answer a question, STOP and ask the controller. Never invent. Owner rulings OQ-1..OQ-5 are settled; never re-open them.

**Line numbers:** every `file:line` below is a stale anchor from base `e20480a6`. Re-locate by symbol before you edit.

## Revision history

- **Rev 1 (2026-12-01).** First draft.
- **Rev 2 (2026-12-01).** Folds the T1.5 Sonnet plan review (`.superpowers/harvest/sonnet-p1-verdict.md`, REQUEST CHANGES):
  - **sonnet-p1 research answer** — the owner's pre-flight text is quoted, and the plan reconciles it with the AGENTS.md cache-filesystem rule (Environment).
  - **sonnet-p1-MAJOR-1** — the Task 14 factory returns only the owned base completer. The retry and arm wrappers are locals inside the shared closure body.
  - **sonnet-p1-MAJOR-2** — new raw-SQL-for-time exception. The pairing and `--since` tests pin timestamps (seeding rules, Tasks 3 and 7).
  - **sonnet-p1-MAJOR-3** — controller ruling, option 2. No synthetic fixture and no seed test are committed. Task 15 proves the loop with temp-dir corpora inside tests. Task 16 checks against the spec §10 files exactly.
  - **sonnet-p1-MINOR-1** — deleted-source seeding order (Task 4).
  - **sonnet-p1-MINOR-2** — the Task 13 stub test runs inside `with_scratch_brain`.
  - **sonnet-p1-MINOR-3** — seed-helper notes: create the file first, a real `curated_entities` row, an explicit proposal kind (Tasks 3 and 15).
  - **sonnet-p1-MINOR-4** — the controller owns the spec status flips (Tasks 0 and 16).
  - **sonnet-p1-MINOR-5** — the `--list`/`--out` halves of #16, #32 and #33 are scheduled in Task 9. #18 calls `build_pack` directly.
  - **sonnet-p1-MINOR-6** — `gate-identity` is diff-based, not tied to a line range.
  - **sonnet-p1-MINOR-7** — `Pack` is defined in Task 8. The row-level `reject_reason` test moves to Task 3.
  - **sonnet-p1-MINOR-8** — `desktop-ui` is a pinned literal.
  - **sonnet-p1-MINOR-9** — the unverifiable-flag over-count is noted for the owner's promotion review (Task 6, README).
  - **sonnet-p1-MINOR-10** — journal key, `raw` value and per-run truncation (Task 13).

---

## Environment (every task brief, verbatim)

- Build inside this worktree: `/mnt/kv-work/ct-label-harvest`. Never `cd` to the main checkout.
- One target directory, absolute, inside the worktree, on `/mnt/kv-work`:

  ```bash
  export CARGO_TARGET_DIR=/mnt/kv-work/ct-label-harvest/.cargo-shared-target
  export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
  ```

  The root `Cargo.toml` is a workspace (`src-tauri`, `tools`), so both manifests share this one directory. `.gitignore` already lists `.cargo-shared-target/`. Do not point at the main checkout's target directory: it lives on `/`, and two checkouts in one target directory thrash each other's builds. Do not let cargo fall back to `<worktree>/target/`.
- **Disk pre-flight (owner directive, Discord msg 1577310892637556788, verbatim):** "run a quick disk pre-flight check (`/` and `/mnt/kv-work` >= 30G free, respecting active sibling worktrees on `t_49005a62`) before kicking off Rust builds in implementation." Before every heavy build, both filesystems must show at least 30G free:

  ```bash
  df -h / /mnt/kv-work
  ```

  At base, `/mnt/kv-work` had 39G free. A fresh build takes tens of GB, and active sibling worktrees on `t_49005a62` share the volume. If either filesystem is under 30G: STOP and report.
- **The two disk rules agree.** AGENTS.md says to check the filesystem that holds the build cache. The single target directory lives on `/mnt/kv-work`, so the `/mnt/kv-work` check is that check. The `/` check is the owner's added rule.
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
| gate-identity | `git diff e20480a6 -- src-tauri/tests/fixtures/leave_out/` is empty. `git diff -U0 e20480a6 -- src-tauri/src/librarian/synthesis.rs` shows only added lines: no `-` line, and no hunk inside `fn load_fixtures` (find the fn by symbol). Spec §8.2 #27. |

The spec's `--lib` commands carry `--features test-utils` (spec §8.3). The brief's short form `test --lib` is the same gate; use the spec form. `pnpm lint` and `pnpm typecheck` apply only if a frontend file changes. This plan changes none.

## Escalations to settle before the named task

The spec is silent on three small points. Ask the controller. Each line gives the reading this plan proposes:

- **E1 (before Task 3).** An unparsable `--since` value. Proposed: exit 1, the message names the value and the `YYYY-MM-DD` form, before the database opens.
- **E2 (before Task 3).** Several `--id` values where more than one fails. Proposed: check every id before any output. The first failing id, in argument order, sets the exit code and the message.
- **E3 (before Task 2).** No vault path configured. Proposed: guard step 5 has nothing to refuse and passes; steps 1-4 still run.

---

## Task 0 — Baseline

- **Goal:** record a green baseline before any change.
- **Precondition (controller):** the controller flips the spec status `Draft` → `Reviewed` once this plan is approved, before Task 1. Spec status flips are controller work. No implementation task edits `spec.md`.
- **Steps:** disk pre-flight. Run tools, lib, clippy-tools, clippy-lib. Record pass counts and wall time in `LEDGER.md`. Record whether `cargo fmt --check` is red at base.
- **Gate:** every suite green. If a suite is red at base, STOP and report. Do not fix unrelated failures.

## Tools crate — `ct proposals harvest`

All tests in Tasks 1-9 live in `#[cfg(test)] mod tests` of `tools/src/harvest.rs`, except the clap tests in Task 10. Each test seeds a scratch database through `tauri_app_lib::db::connection::migrate_brain_db` on a temp file (spec §8.1). Seed proposals through `tauri_app_lib::db::proposals::insert_proposal` and resolve them through `tauri_app_lib::db::commit::resolve_proposal` wherever the test needs a real status and a real resolution event. Raw SQL is allowed only for states the real API cannot reach, and a comment must say so. The allowed states:
- a `user_version` stamp;
- a dropped column or table;
- the two `--since` and ordering states in Task 3: `resolved_at` at exactly 00:00:00 UTC and at 23:59:59 the day before, and equal `resolved_at` across several ids.

**Raw SQL for time.** `resolve_proposal` takes its clock from `now_timestamps()` (`commit.rs:731-736`, `pub(crate)`), so a test cannot inject time. After a real resolve, a test may pin time with `UPDATE curated_proposals SET resolved_at = ?` and `UPDATE llm_wiki_events SET created_at = ?`. It may also `INSERT` an extra event row to build a pairing state. These are the only post-resolve writes allowed. Every pairing test pins its timestamps this way, so no assertion depends on the wall clock.

Build the seed helpers once, in Task 3, and reuse them. The helpers take an explicit `reviewed_by` and `human_surface`, so tests can stamp `desktop-ui`, an account name, a tier name, or NULL. Seed-helper rules:
- `migrate_brain_db` returns early when `brain.db` does not exist (`connection.rs:3112-3116`). Create the file first with `Connection::open`, then migrate.
- A proposal's `entity_id` must name a row in `curated_entities`. Seed the entity first.
- Set the proposal `kind` explicitly. Use the value synthesis writes for a fact proposal; find it by symbol at the `NewProposal` construction in `synthesis.rs`.
- The seed connection runs `PRAGMA foreign_keys = ON`, so `ON DELETE CASCADE` fires.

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
  - `scope_since_keeps_utc_midnight_and_later` (#7): one proposal at 23:59:59 the day before, one at exactly 00:00:00 UTC. Pin both with raw SQL for time.
  - `scope_orders_by_resolved_at_then_id`: two proposals share a pinned `resolved_at`, a third is earlier.
  - `scope_empty_reject_reason_is_none` (#5): an empty `reject_reason` reads as `None` on the row. `Pack` copies the row value in Task 8.
  - `scope_id_errors_map_to_exit_contract` (#6, #16, #33): unknown id → 2; `approved` → 1, message names the status; NULL `reviewed_by` → 1, message "auto-approved, no reviewer"; `alice` without the flag → 1, message names `--include-agent-reviews`.
  - `scope_empty_result_is_exit_2`.
- **GREEN:**
  - `struct Filter { ids: Vec<String>, since: Option<NaiveDate>, include_agent_reviews: bool }`.
  - `fn select_scope(&Connection, &Filter) -> Result<Vec<ProposalRow>, ScopeExit>`.
  - Default predicate: `status IN ('rejected','partial') AND reviewed_by = 'desktop-ui'`. With the flag: `reviewed_by IS NOT NULL`. Order: `resolved_at ASC, id ASC` (spec §4.1).
  - `const DESKTOP_REVIEWER: &str = "desktop-ui";` is a hard-coded literal. The source constant sits in the private `mod proposals_api` (`src-tauri/src/lib.rs:33`), so it cannot be imported. A comment names `src-tauri/src/proposals_api.rs:21`, so a rename is findable.
  - `--since` compares against `resolved_at >= <date 00:00:00 UTC epoch seconds>`. E1 settles the parse failure.
  - `--id` validation runs before any output. E2 settles the multi-id case.
  - `ScopeExit` carries the exit code and the message. The rows carry `id, status, created_at, resolved_at, reviewed_by, reject_reason, entity_id`.
- Seed helpers built here: `seed_doc(conn, path, chunks)`, `seed_proposal(conn, spec)`, `resolve(conn, id, decisions, reviewed_by, human_surface, auto_approve)`.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 4 — Sources, chunks, `doc_hashes`

- **Files:** `tools/src/harvest.rs`.
- **RED:**
  - `pack_sources_one_trigger_two_evidence_in_order` (#1): `sources.len() == 3`, `doc_hashes.len() == 3`, live trigger first, then live evidence by `doc_id`, then deleted by `deleted_at`.
  - `pack_deleted_source_has_no_chunks` (#2, first half): `deleted: true`, `doc_id: None`, empty `chunks`, hash from `curated_proposal_deleted_sources.doc_hash`. Seed the deletion through the real `delete_document` (`src-tauri/src/db/queries.rs:162-165`), in this order:
    1. Insert the proposal.
    2. Call `delete_document` inside a transaction while the proposal is still `pending`. It records the deleted-sources row only for pending proposals (`queries.rs:135-144`).
    3. Resolve with `auto_approve = false`. With `auto_approve = true`, `resolve_proposal` bails with `SourceVanished` (`commit.rs:3166-3177`).

    Deleting after the resolve leaves no row.
  - `pack_chunks_in_position_order`.
- **GREEN:** the `HarvestedSource` and `HarvestedChunk` structs exactly as spec §4.3, `#[derive(Serialize)]`, plus `fn build_sources(&Connection, proposal_id) -> Result<Vec<HarvestedSource>>`. Tests assert on `build_sources` output. `doc_hashes` comes from `sources` in the same order. `Pack` waits for Task 8, when every type it names exists.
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
  - `accept_all_partial_has_zero_leave_out` (#18): resolve through `review_approve` (`src-tauri/src/db/proposals_review.rs:119`) with every item accepted; one `fact_add` duplicates a live fact. Zero `leave_out` candidates. `review_approve` stamps an OS account, which the default scope excludes. The test therefore calls the item builder directly, not the scoped `run`; in Task 8 it moves to `build_pack`.
- **GREEN:**
  - Flags apply only to a `rejected` `fact_add`, in this order: `system_duplicate`, then the unanchored pair.
  - `normalize_fact_body`: trim and collapse whitespace. It re-implements the private rule at `src-tauri/src/db/commit.rs:2165-2169`. A comment names that source line, so a drift is findable.
  - `system_duplicate` matches every `llm_wiki_entries` row in the brain, live or not (spec §4.3, deliberately wider than the commit).
  - `label_class` as spec §4.3. Leave the "unreconciled" override for Task 7.
  - **Known over-count (for the owner's promotion review).** At commit, `evidence_json_with_hashes` backfills an empty hash from the chunk row by `chunk_id` before the anchor check (`commit.rs:1229-1249`). An entry with an empty stored hash and a live `chunk_id` was therefore anchored at commit, but the harvest flags it `system_unanchored_unverifiable`. That inflates `flagged_unanchored` and widens the spec §11 count-masking window. Such rows are rare (spec §4.3). Implement the spec rule as written. A code comment and the README (Task 11) state the effect.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 7 — Reconciliation against the resolution event (r3-MAJOR-1)

- **Files:** `tools/src/harvest.rs`.
- **RED.** Every test seeds through the real `resolve_proposal`, so the real event exists:
  - `reconcile_rewritten_fact_is_unreconciled` (#28).
  - `reconcile_edited_into_duplicate_is_unreconciled` (#29).
  - `reconcile_reanchored_is_unreconciled` (#30).
  - `reconcile_pairing_outcomes` (#31). Each case pins time with raw SQL:
    - `paired`: one real resolve, with the proposal's `resolved_at` and its event's `created_at` pinned to T and T*1000+500. The counts are parsed.
    - `ambiguous`: as `paired`, plus one `INSERT`ed `approved` event for the same entity at T*1000+900.
    - `missing`: a proposal with an `entity_id` whose event is moved to (T+10)*1000.
    - `none_by_design`: a NULL `entity_id`, with `reconciled: true`.
    - An `approved_at_agent_tier` row `INSERT`ed at T*1000+500 never pairs.
  - `reconcile_repeated_phrase_is_unreconciled`: a summary where one count phrase occurs twice.
  - `unverifiable_counts_toward_flagged_unanchored` (#32, second half).
- **GREEN:**
  - `struct Reconciliation` as spec §4.3.
  - Pairing query: `entity_id = ?`, `event_type IN ('approved','rejected')`, `created_at BETWEEN resolved_at*1000 AND resolved_at*1000+999`.
  - Count parser: read "N duplicate fact(s) skipped" and "N unanchored fact(s) skipped" from the summary. Pin the phrase text with a comment naming `commit.rs:2807-2818`. An absent phrase is 0; a repeated phrase is unreconciled.
  - Count check: unreconciled when `flagged_duplicates < event_duplicates` or `flagged_unanchored < event_unanchored`.
  - Effect: in an unreconciled pack, every rejected `fact_add` and `fact_update` item gets `label_class = None`.
- **Seeding note for #28-#30:**
  - The later mutation (a `fact_update`, a new chunk with the same hash) runs after the resolution, through the real commit or ingest path where one exists. #29 edits the item through `ItemDecision`'s edited payload before resolution.
  - After each real resolve, pin that proposal's `resolved_at` and its event's `created_at` to a distinct second: T for the proposal under test, T+10 for any later proposal on the same entity. Otherwise #28's second resolve can land an `approved` event in the first proposal's window and turn `paired` into `ambiguous`. Assert `paired` with `event_duplicates = 1` (#28, #29) or `event_unanchored = 1` (#30) before the unreconciled outcome.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 8 — `promotable` and `not_promotable_reason`

- **Files:** `tools/src/harvest.rs`.
- **RED:**
  - `promotable_false_when_trigger_deleted` (#2, second half): `no_live_trigger`.
  - `promotable_false_when_zero_sources`: `no_live_trigger` (spec §7). If `insert_proposal` refuses zero sources (`src-tauri/src/db/proposals.rs:270`), reach the state by deleting the only source document.
  - `promotable_requires_trigger_evidence` (#20): only label in an evidence source → `false`, `no_trigger_evidence`; add a label resolving into the trigger → `true`.
  - `promotable_false_when_no_fact_items`: `no_fact_items`.
  - `promotable_reason_order_is_fixed`: a pack failing several conditions reports the first in spec order: `unreconciled_commit_rejects`, `no_live_trigger`, `no_fact_items`, `no_trigger_evidence`.
- **GREEN:** the `Pack` struct exactly as spec §4.3, `#[derive(Serialize)]`. Every type it names now exists. `fn build_pack(&Connection, &ProposalRow) -> Result<Pack>` assembles Tasks 3-7 and sets `promotable` per spec §4.3. Move the #18 test from the item builder to `build_pack`.
- **Gate:** tools-harvest, tools, clippy-tools.

### Task 9 — `--list` and `--out` output, orchestrator

- **Files:** `tools/src/harvest.rs`.
- **RED:**
  - `list_line_has_thirteen_tab_fields`: the columns of spec §4.4, in order. `resolved_at` in RFC 3339 UTC. Reviewer kind `desktop` or `other`.
  - `list_output_leaks_no_path_text_reason_or_reviewer` (#13): stdout holds no source path, no chunk text, no reason text, no `reviewed_by` value.
  - `out_writes_one_pack_per_proposal_with_modes` (Unix): `DIR` mode `0700` when created, each pack `0600`, file name `<proposal_id>.json`, `pack_version: 1`.
  - `out_existing_pack_writes_nothing` (#12): exit 1; no other pack is written.
  - `harvest_list_and_out_keep_db_bytes_identical` (#10, second half): bytes and `user_version` identical after `--list` and after `--out`.
  - `list_and_out_omit_null_reviewer_proposals` (#16, second half): the NULL-reviewer `partial` and `rejected` proposals appear in neither `--list` output nor any `--out` pack.
  - `list_unverifiable_column_counts_items` (#32, second half): the unverifiable column shows the count of `system_unanchored_unverifiable` items.
  - `list_include_agent_reviews_shows_other_kind` (#33, second half): with `--include-agent-reviews`, `--list` shows all three proposals; the `alice` and `tessera` lines carry reviewer kind `other` and no account name. The default `--list` shows only the `desktop-ui` line.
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
  - The known over-count: an empty stored hash with a live `chunk_id` is flagged unverifiable although the commit anchored it (Task 6). The reviewer should treat count-matched reconciliation as a check on counts, not on items.
- **Gate:** lib-harvest, lib, clippy-lib, gate-identity.

### Task 12 — Privacy lint

- **Files:** `synthesis.rs` (mod only).
- **RED:** `leave_out_harvested_lint_rejects_home_paths_and_emails` (#24): `/home/`, `/Users/`, `C:\Users\` and an email address, each in `doc.md` and in `labels.json`. A clean body passes.
- **GREEN:** `fn lint_harvested(name, doc, labels_json) -> Result<(), String>`. Use plain string scans. For the email check, use a small hand-rolled scan, or the `regex` crate only if `src-tauri` already depends on it. Add no new dependency. Call the lint from `load_harvested`, so #22 enforces it on the committed corpus.
- **Gate:** lib-harvest, lib, clippy-lib, gate-identity.

### Task 13 — Replay core and harvest journal

- **Files:** `synthesis.rs` (mod only).
- **RED:** `leave_out_harvested_replay_core_scores_with_stub` (#25): two temp fixtures and a deterministic stub completer that emits known fact bodies. The whole test body runs inside `with_scratch_brain`, as the existing stub tests do (`synthesis.rs:7757`, `:7834`, `:7946`). `run_one` passes `auto_approve = true`, which resolves brain paths, and outside the closure the test-build guard panics on the live `~/.brain`. The test asserts:
  - Per-label results.
  - Per-fixture and total counts: keep hits / keep labels, leave-out restatements / leave-out labels, errors.
  - One journal line per label, with `fixture` = `<name>#<label id>`, in the file named by `CT_HARVEST_JOURNAL`.
  - The `CT_GATE_JOURNAL` path, set through `temp_env` to a fresh temp file path, does not exist after the run.
  - A failing stub gives `error` for that fixture's labels; the run continues; nothing panics.
- **GREEN:**
  - `fn replay_harvested_core(fixtures: &[HarvestedFixture], completer: &dyn LlmCompleter, journal: &Journal, watermark_model: &str) -> HarvestedReport`.
  - Each fixture runs in a fresh `open_in_memory()` connection. Build a gate `Fixture { name, path: format!("harvested/{name}.md"), body, key_phrases: vec![] }` and call the existing `run_one`.
  - Score each label with `phrases_hit` over that fixture's bodies.
  - The journal is `Journal::new(path)`, where `path` is `CT_HARVEST_JOURNAL`, else `<temp>/ct-harvest-journal.jsonl`. Never call `Journal::from_env()`, which reads `CT_GATE_JOURNAL`.
  - Reuse `JournalLine` with:
    - `arm: "b"`, `run: 1`, and the gate's result vocabulary.
    - `fixture` and `key` both `<name>#<label id>`. A per-fixture key would collapse labels under the gate's last-line-per-key rule.
    - `raw` set to the fixture's captured completer output, or `""` when nothing was captured (for example on an error).
  - No resume, no reuse. The replay entry (Task 14) truncates the journal file at the start of each run, so the file holds exactly one run. The core only appends.
- **Gate:** lib-harvest, lib, clippy-lib, gate-identity.

### Task 14 — Scratch-brain replay entry and the live test

- **Files:** `synthesis.rs` (mod only).
- **RED:**
  - `leave_out_harvested_replay_never_touches_live_brain` (#21):
    1. Write a sentinel dir with `config.json` and `brain.db`.
    2. Set `CURATED_BRAIN_DIR` to it with `temp_env::with_vars`. That is the mechanism `with_scratch_brain` uses, so both overrides serialize under one lock.
    3. Call the test twin of the replay entry with a stub factory on one temp fixture. The factory returns an owned `Box<dyn LlmCompleter>`. The stub runs through the same `RetryingCompleter` and `ArmCompleter` locals as the live path.
    4. Inside the factory, which runs inside the shared closure, assert `resolve_brain_paths().config_path` differs from the sentinel and lies under the scratch dir.
    5. After the run, assert the sentinel files are byte-identical and `CT_ALLOW_LIVE_BRAIN` is unset.

    `temp_env` uses a re-entrant lock, so the nested call inside `with_scratch_brain` does not deadlock; the test itself proves this.
  - `leave_out_harvested_live_replay_skips_without_gate_env` (#26): through the entry seam, as `leave_out_extraction_harness_skips_without_gate_env` does (`synthesis.rs:7630`).
- **GREEN:**
  - **The factory returns only the owned base completer.** Both wrappers borrow their inner completer (`RetryingCompleter<'a>` at `synthesis.rs:6821-6827`, `ArmCompleter<'a>` at `:6681-6684`). A factory therefore cannot return them.
  - `fn run_harvested_replay(make_completer: impl FnOnce() -> Result<Box<dyn LlmCompleter>, String>) -> Result<Option<HarvestedReport>, String>`:
    - Without `CT_LIVE_LLM=1`, it returns `Ok(None)` and builds nothing.
    - With zero fixtures, it prints "no harvested fixtures" and returns.
    - Otherwise it calls `fn replay_in_scratch(fixtures, make_completer)`, the shared closure body.
  - `replay_in_scratch` runs everything inside one `with_scratch_brain` closure, as the gate does (`synthesis.rs:7443-7452`):
    1. `let inner = make_completer()?;`
    2. `let sleep = ...;` the gate's sleep fn.
    3. `let retry = RetryingCompleter::with_sleep(&*inner, &sleep);`
    4. `let completer = ArmCompleter { inner: &retry, arm: Arm::NewRules };`
    5. Truncate the journal and call `replay_harvested_core(fixtures, &completer, &journal, PINNED_GATE_MODEL)`.
  - Test #21 calls `replay_in_scratch` directly, skipping the env check, with a stub factory and a no-op sleep. The stub takes the same wrapper path as the live completer, so the test proves the live path's wiring.
  - `#[test] #[ignore = "harvested replay: runs only with CT_LIVE_LLM=1 (controller-executed; report only)"] fn leave_out_harvested_live_replay()`:
    - The factory is `|| build_llm_completer(PINNED_GATE_MODEL).map_err(|e| format!("completer build failed: {e:#}"))?.ok_or_else(|| "no generation provider configured (or strict privacy mode blocks the external arm) ...".to_string())`. It maps `None` to `Err(String)`, as the gate does (`synthesis.rs:7444-7452`).
    - The test prints the report. It asserts no rate.
    - A skip returns without failing.
  - Never set `CT_ALLOW_LIVE_BRAIN`.
- **Gate:** lib-harvest, lib, replay-skip (must print the skip line and pass), clippy-lib, gate-identity.

## End-to-end proof

### Task 15 — End-to-end loop on temp-dir corpora (nothing synthetic committed)

Controller ruling (sonnet-p1-MAJOR-3, option 2): no fixture and no seed test are committed. The committed corpus stays empty: `README.md` only. The loop is proven inside two normal-suite tests, one per crate, because the harvest lives in `tools` and the loader and replay live in the private lib test module. Spec §5.2 is the contract both sides check against. All text is invented in-test and holds no brain content.

- **Files:** `tools/src/harvest.rs` (test module only); `synthesis.rs` (mod only). Both are spec §10 files.
- **RED/GREEN, tools side.** `harvest_e2e_pack_drafts_valid_fixture`:
  1. Seed a scratch brain. Use the Task 3 seed helpers and their rules: create the file, migrate, seed a `curated_entities` row, set an explicit `kind`.
  2. Seed one trigger document of four to six invented paragraphs, with real chunk hashes.
  3. Insert one proposal with that `entity_id` and at least three fact items whose evidence hashes resolve into the trigger.
  4. Resolve through `resolve_proposal` with `reviewed_by = "desktop-ui"`, `human_surface: true` and `auto_approve: false`. Accept one item and reject two. Pin the timestamps with raw SQL for time.
  5. Call `harvest::run` in list mode. It prints one line with `promotable` `y` and reconciliation `paired`.
  6. Call `harvest::run` in `--out` mode to a fresh temp dir outside any git tree. It writes one `0600` pack.
  7. Draft `hv_001/` in a second temp dir with a test-only helper that follows spec §5.4 steps 3, 5 and 7:
     - `doc.md` from the trigger chunks in `position` order;
     - labels from items with a `label_class`, no `system_flag`, and trigger evidence;
     - `HARVESTED.json` with the eight allow-listed keys, `source: "harvested"`, `doc_hashes` from the pack, and both sha256 values.
  8. Assert:
     - every phrase is a substring of normalized `doc.md`;
     - at least one `leave_out` label and one `keep` label exist;
     - the sha256 values match;
     - the key set is exactly the allow-list;
     - none of the three files holds the `proposal_id`, a source path, or `desktop-ui`.
  9. Everything lives under temp dirs and is dropped at test end.
- **RED/GREEN, lib side.** `leave_out_harvested_e2e_temp_corpus`. The whole body runs inside `with_scratch_brain`:
  1. Build a temp corpus holding one `hv_001/` with the same shape the tools helper writes.
  2. `load_harvested` loads it, and the lint passes.
  3. `replay_harvested_core` runs it with a stub completer that restates the leave-out phrase and keeps the keep phrase. The report shows 1/1 keep hits and 1/1 leave-out restatements.
  4. One harvest-journal line per label. The gate journal path is untouched.
- **Gate:** tools, lib, replay-skip (the committed corpus is empty, so it prints the skip or "no harvested fixtures" line), clippy-tools, clippy-lib, gate-identity.

## Final

### Task 16 — Whole-branch gates and cleanup

- Disk pre-flight. Run tools, lib, replay-skip, clippy-tools, clippy-lib and gate-identity, serially. Record counts against the Task 0 baseline. The delta is new tests only.
- **Files check.** The implementation commits, `git diff e20480a6 --name-only` minus the controller's spec-folder files, list exactly the spec §10 files and nothing else:
  - `tools/src/harvest.rs`
  - `tools/src/lib.rs`
  - `tools/src/bin/ct.rs`
  - `src-tauri/src/librarian/synthesis.rs`
  - `src-tauri/tests/fixtures/leave_out_harvested/README.md`

  No `hv_*` directory. No change to the schema, `commit.rs`, `proposals_api.rs`, `proposals_review.rs`, `leave_out/`, any `wisdom_gate*` fixture, or any frontend file.
- Whole-branch independent review on the full diff.
- **Controller work, not implementation:**
  - flip the spec status `Reviewed` → `Implemented`;
  - delete `plan.md` and `LEDGER.md` in the same PR's cleanup commit (AGENTS.md lifecycle).

  Make no INTENT.md edit.
- **Post-session sweep:** `du -sh /mnt/kv-work/ct-label-harvest/.cargo-shared-target`. Confirm no stray `target/` directory exists in the worktree; remove one only after `lsof +D` shows no open handles.
- **Live replay:** replay-live has nothing to score until the first real fixture lands. That fixture needs its own owner-approved promotion PR (spec §11).

## Out of scope (spec §3.2, §10, §11)

- Retrieval fixtures (option b) and any `wisdom_gate*` change.
- A real harvested fixture from the live brain.
- Evidence-source text in a fixture body.
- Replay arms (a) and (c), repeat runs, and journal resume or reuse.
- Any schema change, any change to the rejection or resolution flow (`commit.rs`, `proposals_api.rs`, `proposals_review.rs`), and a stored `human_surface` flag.
- Making any synthesis item public, and any `tests/` integration target for the replay.
- Any change to `leave_out/`, its `MANIFEST.json`, `load_fixtures` or the gate tests.
