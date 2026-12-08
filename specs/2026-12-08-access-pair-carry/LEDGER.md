# LEDGER — access-pair-carry (issue #459)

Receipts for [`plan.md`](plan.md) rev 2 against [`spec.md`](spec.md) rev 5.
Transient scaffolding that stays in-tree for this PR under the owner-directed
single-PR waiver (spec §4, §10 Errata).

## Build-location divergence (Step 0.1 controller adjudication, OQ1) — PENDING OWNER SIGN-OFF at PR time (spec §10 Rev 5; the sign-off is recorded in the PR body)

Every cargo invocation in this lane used
`CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts` (absolute),
with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`, and ran through
`~/.hermes/bin/heavy-build --need-mb 3500 --mem-high 4500 --mem-max 6000`.
This is a recorded divergence from the AGENTS.md
`<repo-root>/.cargo-shared-target/` line. The reason is warm-cache reuse on
the shared kv-work seat. It is a controller adjudication, NOT an owner
ruling — the waiver needs owner sign-off before merge (spec §10 Rev 5).
No `.cargo-shared-target/` was created in the worktree.

## T0 — Resource prelude

- `pgrep -af cargo`: no cargo process running.
- `heavy-build.owner`: was `RELEASED … PR #458`, now
  `CLAIMED 2026-12-08 CT lane #459 access-pair-carry (impl run)`.
- `df -h /mnt/kv-work`: 104G free before the first build. The seat
  `/mnt/kv-work/build/cargo/curated-thoughts` did not exist, so this was a
  cold build. Nothing was deleted.

Fresh-worktree prerequisites. Both are gitignored and neither is a design change:

1. Attempt 0 failed in the `curated-thoughts` build script with
   ``resource path `binaries/curated-thoughts-mcp-x86_64-unknown-linux-gnu` doesn't exist``.
   Fix: `touch src-tauri/binaries/curated-thoughts-mcp-x86_64-unknown-linux-gnu`
   (the same stub CI creates in `.github/workflows/build.yml:196`).
2. Attempt 1 had 8 lib failures: RED 1-7 plus
   `db::ddl_compat::tests::rust_llm_wiki_ddl_matches_core_llm_wiki_package`,
   which panicked with `failed to read …/node_modules/@equationalapplications/core-llm-wiki/dist/index.js … (run pnpm install)`.
   That is an environment failure, not a test or design failure. Fix: `pnpm install --frozen-lockfile`.
   Also, cargo stops at the first failing test binary, so attempt 1 never ran
   the integration binaries (GUARD A). From then on, every run added
   `--no-fail-fast`, a superset of the plan command.

## T0 — RED battery (Step 0.3, tests-only state)

Command: `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --no-fail-fast -- --test-threads=1`.
Result: 66 test binaries, **2832 passed, 7 failed, 3 ignored**. All 7
failures are in the lib binary (`2360 passed; 7 failed; 2 ignored`), and
every other binary passed.

| RED | Test | Failing assertion (first) |
|---|---|---|
| 1 | `db::areas_rename::tests::rename_payload_carries_stored_usage_fields` | `rename snapshot must carry the stored last_accessed_at` — `left: Null`, `right: Number(555)` |
| 2 | `db::drafts::tests::fact_row_outbox_payload_carries_stored_usage_fields` | `snapshot must carry the stored last_accessed_at` — `left: Null`, `right: Number(555)` |
| 3 | `db::restore_sync::tests::reasserted_payload_carries_stored_usage_fields` | `reasserted payload must carry the stored last_accessed_at, got: …` — `left: Null`, `right: Number(555)` |
| 4 | `db::bundle_apply::tests::bundle_import_payload_carries_parsed_usage_fields` | `bundle import Insert must carry the parsed last_accessed_at` — `left: Null`, `right: Number(555)` |
| 5 | `db::commit::tests::fact_update_metadata_payload_carries_stored_usage_fields` | `snapshot payload must carry the stored last_accessed_at` — `left: Null`, `right: Number(555)` |
| 6 | `db::wisdom::tests::update_wisdom_snapshot_carries_stored_usage_fields` | `wisdom snapshot must carry the stored last_accessed_at` — `left: Null`, `right: Number(555)` |
| 7 | `db::commit::tests::supersede_carries_old_row_usage_and_fresh_new_row_usage` | `old row's Update snapshot carries the stored last_accessed_at` — `left: Null`, `right: Number(555)` (its `Insert` half, `null`/`0`, passed first) |

Each RED test fails on its first assertion (`last_accessed_at`), so the
`access_count` assertion (base value `0`) is never reached on base. The full
payloads in the log show `"access_count":0`.

GUARDs on the tests-only state, all `ok`:

- GUARD A `outbox_payload_carries_stored_usage_fields` (`tests/kind_retag.rs`, unedited)
- GUARD B `db::commit::tests::commit_fact_add_payload_carries_fresh_usage_fields`
- GUARD C `db::tasks::tests::set_task_status_okf_v03_snapshot_carries_engine_written` and `db::tasks::tests::create_task_okf_v03_insert_payload_explicit_null`
- GUARD D `db::tasks::tests::task_payloads_carry_no_usage_keys` (create Insert, status Update, archive Update)
- GUARD E `db::restore_sync::tests::reasserted_task_payload_has_v03_keys_and_no_usage_keys`

Logs (gitignored): `.superpowers/sdd/access-pair-carry/red-battery*.log`.

## T1-T9 — Production edits

These follow plan T1-T9 exactly:

- T1: the `OkfV03Cols` struct gains the usage pair, and its builder reads it
  through getters.
- T5: the S6 SELECT order changes and `from_row(r, 24)` becomes
  `from_row(r, 22)`. The override is deleted and `let mut payload` becomes `let payload`.
- T7: `from_bundle_profile` is used at the two binds and the payload argument.
- T9: the three task emitters now use `from_task_row`.

I5 check: `#[allow(clippy::too_many_arguments)]` is still present above the
struct and above `wiki_fact_outbox_payload`. After the edits these sit at
`commit.rs:1363` and `commit.rs:1468`. None of the rewritten comments contains
the literal `OkfV03Cols::`.

## T10 — GREEN gates

1. Clippy: `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings`
   gave **0 warnings, 0 errors, exit 0** (`heavy-build: SUCCESS`).
2. Serial suite: `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --no-fail-fast -- --test-threads=1`
   gave 66 test binaries, **2839 passed, 0 failed, 3 ignored** (exit 0,
   `heavy-build: SUCCESS`). That is 2832 + 7: RED 1-7 now pass, and every
   GUARD A-E still passes.
3. Constructor audit: `rg 'OkfV03Cols::' src-tauri/src` with every
   `#[cfg(test)] mod` block excluded. The excluded blocks are `commit.rs`
   `mod tests` and `mod source_ref_grounded_tests`, and `bundle_apply.rs`
   `mod tests` at `:1280`. The `#[cfg(test)] use` at `bundle_apply.rs:21`
   is not a module and was not used as a cut point.
   Result: **14 / 3 / 6 / 3 = 26**, and every survivor matches its site:

   | Constructor | Count | Survivors (post-edit lines) | Site |
   |---|---|---|---|
   | `absent_at_writer` | 14 | `commit.rs:2036,2037,2095` | `commit_fact_add` |
   | | | `commit.rs:2490,2491` | `supersede_with_new_row` new-row bind |
   | | | `commit.rs:2680,2681,2711` | `commit_task_add` |
   | | | `tasks.rs:111,112,149` | `create_task` |
   | | | `bundle_apply.rs:660,661,688` | bundle task import |
   | `from_bundle_profile` | 3 | `bundle_apply.rs:538,539,575` | bundle fact import only |
   | `from_row` | 6 | `drafts.rs:72` (S3), `commit.rs:2193` (S4), `wisdom.rs:449` (S5), `kind_retag.rs:305` (S6), `areas_rename.rs:263` (S7), `restore_sync.rs:690` (S9) | fact snapshot emitters |
   | `from_task_row` | 3 | `tasks.rs:205` (`set_task_status`), `tasks.rs:306` (`archive_task`), `restore_sync.rs:808` (`reassert_tasks`) | task emitters only |

4. Remote-only gate, "Outbox Postgres integration tests" (`ci.yml`,
   `--lib outbox`): **PASS** at head `0aba78ff` — full CI run green,
   all 8 checks, rust-ubuntu included (run 48111526792). The gate
   cannot be reproduced locally (no Postgres service in the lane
   workspace); the remote CI run is the receipt. The final PR head must
   show green CI BEFORE MERGE; that final-head run ID is recorded in
   the PR body, not here (receipts in this file are not amended after
   the gates).

## Post-session sweep

- `du -sh /mnt/kv-work/build/cargo/curated-thoughts`: 9.8G after the gates.
  It is kept as the warm seat for sibling lanes (ruling 3 preservation
  discipline), and nothing was deleted.
- `df -h /mnt/kv-work`: 94G free.
- No stray `target/` dir exists in the worktree, and no `.cargo-shared-target/` exists.
- `heavy-build.owner` was released with the `RELEASED … gates done` line.
