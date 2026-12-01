# LEDGER — label-harvest implementation (transient; deleted in the PR cleanup commit)

Env: `CARGO_TARGET_DIR=/mnt/kv-work/ct-label-harvest/.cargo-shared-target`,
`CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`. Base `f6447752`.

## Escalations (plan E1-E3)

No controller ruling was on record at run start. Run 1 implements the plan's
proposed readings, unchanged, and flags them for the controller:

- E1: unparsable `--since` → exit 1, message names the value and `YYYY-MM-DD`, before the DB opens.
- E2: several `--id` values → every id checked before output; the first failing id in argument order sets exit code + message.
- E3: no vault path configured → guard step 5 passes; steps 1-4 still run.

## Environment notes

- Task 0: the tauri build script needs `src-tauri/binaries/curated-thoughts-mcp-x86_64-unknown-linux-gnu`. Created an empty placeholder (gitignored), as CI does (`.github/workflows/build.yml:196`).
- Task 0: lib baseline has 1 **environmental** failure, `db::ddl_compat::tests::rust_llm_wiki_ddl_matches_core_llm_wiki_package`. It reads `node_modules/@equationalapplications/core-llm-wiki/dist/index.js`, and this worktree has no `node_modules`. `pnpm install` was not run, to keep disk margin. It is not a code failure; it is excluded from the "green" judgement for lib.
- Task 0: whole-tree `cargo fmt --check` is already RED at base in both crates (rc=1). New files are kept `rustfmt`-clean.
- Disk after baseline: `/` 167G free, `/mnt/kv-work` 31G free (target dir ~8G).
- Task 2: host `TMPDIR` is `~/.hermes/cache/scratch`, inside the `~/.hermes` git tree, so the path-guard fail-loud check fired. Deviation: `clean_root()` tries the host temp dir, then `/tmp` on Unix, and fails loud only when neither is clean.
- Task 2: a sibling worktree (`ct-lane4-areas-cli`) builds into `/mnt/kv-work/build` (68G) concurrently. `/mnt/kv-work` free space is `df -h` 30G (30028 MiB) and shrinking from outside this run.
- Gate script: `tools-harvest`, `tools`, `clippy-tools` serial, plus a `rustfmt --check` of `tools/src/harvest.rs`; it refuses to run under 30G free on `/mnt/kv-work`.

## Tasks

| Task | Gate command(s) | Result | Wall time | Commit |
|---|---|---|---|---|
| 0 | tools; lib; clippy-tools; clippy-lib; `cargo fmt --check` | tools 394/0. lib 2045 pass / 1 fail (env, see notes) / 1 ignored. clippy-tools clean. clippy-lib clean. fmt RED at base. | ~20 min (fresh build) | 0c6d22a9 |
| 1 | tools-harvest; tools; clippy-tools | tools-harvest 6/0; tools 400/0 (+6); clippy clean | 487 s gates | (see git log: task 1) |
| 2 | tools-harvest; tools; clippy-tools | RED 7/7 failing (stub `todo!`), then tools-harvest 13/0; tools 407/0 (+7); clippy clean | 488 s gates | (see git log: task 2) |
| 3 | tools-harvest; tools; clippy-tools | RED 9/9 (stub), then tools-harvest 22/0; tools 416/0 (+9); clippy clean. Seed helpers built: `brain`, `seed_doc`, `seed_entity`, `fact`, `seed_proposal`, `resolve`/`resolve_with_reason`, `pin_resolved`. Nit 4 applied: the NULL-reviewer `rejected` row is a reject-all resolve with `reviewed_by = None`. The NULL `partial` comes from the real auto-approve path (one fact unanchored at commit). | 546 s gates | (see git log: task 3) |
| 4 | tools-harvest; tools; clippy-tools; rustfmt --check harvest.rs | RED/GREEN phase written by run 1 before external kill (see interruption note); gates run by the CONTROLLER: tools-harvest 25/0 (+3: `pack_sources_one_trigger_two_evidence_in_order`, `pack_deleted_source_has_no_chunks`, `pack_chunks_in_position_order`); tools full 419/0 (+3); clippy clean; rustfmt clean. | gates by controller (~8 min) | (see git log: task 4) |
| 5 | tools-harvest; tools; clippy-tools; rustfmt --check harvest.rs | RED 6/6 failing (stub `todo!`), then tools-harvest 31/0 (+6); tools 425/0 (+6); clippy clean; rustfmt clean | 688 s gates (run 1c) | (see git log: task 5) |
| 6 | tools-harvest; tools; clippy-tools; rustfmt --check harvest.rs | RED 6/6 failing (stub `todo!`), then tools-harvest 37/0 (+6); tools 431/0 (+6); clippy clean; rustfmt clean | 471 s gates | (see git log: task 6) |
| 7 | tools-harvest; tools; clippy-tools; rustfmt --check harvest.rs | RED 6/6 failing (stub `todo!`; run 1c before the disk stop), then after the controller resume: tools-harvest 43/0 (+6); tools 437/0 (+6); clippy clean; rustfmt clean | 450 s gates | (see git log: task 7) |
| 8 | tools-harvest; tools; clippy-tools; rustfmt --check harvest.rs | RED 6/6 failing (stub `todo!`: 5 new + #18 moved to `build_pack`), then tools-harvest 48/0 (+5); tools 442/0 (+5); clippy clean; rustfmt clean | 467 s gates | (see git log: task 8) |
| 9 | tools-harvest; tools; clippy-tools; rustfmt --check harvest.rs | RED 8/8 failing (stub `todo!`), then tools-harvest 56/0 (+8); tools 450/0 (+8); clippy clean; rustfmt clean | 494 s gates | (see git log: task 9) |
| 10 | tools; clippy-tools; then lib ONCE | RED: clap tests fail to compile (no `Harvest` variant), then the 3 `ct` clap tests pass; tools 453/0 (+3; tools-harvest filter 59/0); clippy clean; harvest.rs rustfmt clean, `ct.rs` new hunks rustfmt-clean (2 diffs at base remain, untouched). lib: 2045 pass / 1 fail / 1 ignored, identical to the Task 0 baseline (the env-only `ddl_compat` failure, no `node_modules`). Smoke on a scratch brain: OK (see notes). | 346 s tools gates + 211 s lib | (see git log: task 10) |
| 11 | lib-harvest; lib; clippy-lib; gate-identity; rustfmt (new hunk) | RED 2/2 failing (`todo!` stub), then lib-harvest 2/0; lib 2047 pass / 1 fail (env-only `ddl_compat`, as baseline) / 1 ignored (+2 vs Task 10's 2045); clippy-lib clean; gate-identity OK (0 `leave_out/` lines, 0 `-` lines, one appended hunk); new hunk rustfmt-clean | 67 s RED + 22 s GREEN + 263 s lib + 45 s clippy (lib/clippy with `CARGO_INCREMENTAL=0` after resume) | (see git log: task 11) |
| 12 | lib-harvest; lib; clippy-lib; gate-identity; rustfmt (new hunk) | RED 1/1 failing (lint stub returns `Ok`), then lib-harvest 3/0; lib 2048 pass / 1 fail (env-only `ddl_compat`) / 1 ignored (+1); clippy-lib clean; gate-identity OK (0 / 0, one appended hunk); new hunk rustfmt-clean. Email scan uses the existing `regex` dependency; JSON-escaped backslashes are folded so `C:\Users\` is caught in `labels.json`; the message names fixture, file and rule, never the matched text. | 52 s RED + 53 s GREEN + 217 s lib + 43 s clippy | (see git log: task 12) |
| 13 | lib-harvest; lib; clippy-lib; gate-identity; rustfmt (new hunk) | RED 1/1 failing (`todo!` core), then lib-harvest 4/0; lib 2049 pass / 1 fail (env-only `ddl_compat`) / 1 ignored (+1); clippy-lib clean; gate-identity OK (0 / 0, one appended hunk); new hunk rustfmt-clean | 49 s RED + 52 s GREEN + 57 s + 212 s lib + 50 s clippy | (see git log: task 13) |
| 14 | lib-harvest; lib; replay-skip; clippy-lib; gate-identity; rustfmt (new hunk) | RED 3/3 failing (`todo!` entry + closure body), then lib-harvest 7/0/1 ignored; lib 2052 pass / 1 fail (env-only `ddl_compat`) / 2 ignored (+3 tests, +1 ignored live replay); replay-skip: 1/0, prints the `CT_LIVE_LLM not set` skip line and `harvested replay skipped ...`; clippy-lib clean; gate-identity OK (0 / 0, one appended hunk); new hunk rustfmt-clean | 45 s RED + 46 s GREEN + 219 s lib + 1 s replay-skip + 41 s clippy | (see git log: task 14) |

## Run 1c notes (continuation, Tasks 5-10)

- Task 5: item order is `rowid` (stored insert order); the spec names none. An invalid `payload`, `edited_payload` or `evidence` column gives the typed `InvalidItemJson` error naming the item id. The corrupt-payload test uses raw SQL, commented: the real API always stores serialized JSON, so the state is unreachable through it.
- Gate script `/tmp/ct-harvest-run2/gate.sh` (same pre-flight floor as the controller's script). The foreground tool cap is 600 s, so a full tools gate runs in the background and is awaited in the foreground; still one cargo process at a time.
- Task 6 deviation (raw SQL): `system_duplicate_uses_effective_body` writes `edited_payload` on a rejected item with raw SQL, commented. The commit saves `edited_payload` only for an applied item, so the real API cannot reach a rejected item with one; the plan's general rule ("only for states the real API cannot reach, and a comment must say so") covers it, but the plan's enumerated list does not name it. Flagged for the controller. **Controller ruling (resume order): ACCEPTED, the commented raw-SQL rule covers it.**
- Task 6: the known over-count (empty stored hash + live `chunk_id` flagged unverifiable) is stated in the `classify_items` doc comment; the README half lands in Task 11.

## Stop note (run 1c, 2026-12-01 ~11:05 EST): disk floor

Run 1c stopped cleanly at the Task 6 boundary (4c2a8e83, pushed). Before the Task 7 GREEN run, the pre-flight showed `/mnt/kv-work` at 30638 MiB free (floor 30720 MiB); a recheck gave the same value. `/` had 169984 MiB free. No cargo process was running. `.cargo-shared-target` is 9.1G, `debug/incremental` 3194 MiB; free space fell about 2.7G between the Task 6 gate (33336 MiB) and the stop. Part of that drop is likely this run's incremental cache; the sibling `/mnt/kv-work/build` is 66G. Per AGENTS.md no cache was deleted; that is the controller's call. To resume: free space, run `/tmp/ct-harvest-run2/gate.sh red reconcile_ unverifiable_counts` (GREEN), then the full tools gate, then commit as `feat(harvest): task 7 — reconciliation against the resolution event`. Tasks 8-10 not started.

**Resumed** by controller order: the controller cleared this lane's `debug/incremental` cache; `/mnt/kv-work` showed 33450 MiB free at resume.
- Task 7: reconciliation `paired` with a repeated or uncountable phrase sets that count to `None` and the pack unreconciled. The repeated-phrase test reaches the state through a real event, by putting the phrase twice in the entity name, which the summary embeds.
- Task 8: `promotable_false_when_zero_sources` deletes the only source document AFTER the resolve through the real `delete_document`, so no deleted-sources row exists: zero sources (plan: `insert_proposal` refuses zero sources).
- Task 9: the vault root for guard step 5 is read as `ct.rs` reads it (`get_vault_path().ok().flatten()`): an unreadable config, like an unconfigured one, leaves step 5 nothing to refuse (E3 reading); steps 1-4 still run. `--list` prints `-` for a NULL `resolved_at` (unreachable for a resolved proposal). A proposal id that is not a plain file name is refused before any write. Packs are pretty-printed JSON, created with `create_new` (0600 on Unix); `DIR` is created only when absent (0700 on Unix).
- Disk: `/mnt/kv-work` fell from 33450 MiB at resume to 31295 MiB after the Task 9 gates (the incremental cache rebuilding).
- Task 10: `ProposalsCmd::Harvest` is verbatim spec §4.1 (adds `use clap::ArgGroup` and `use std::path::PathBuf`). Dispatch: `--since` is parsed first (E1: exit 1, names the value and `YYYY-MM-DD`), then `cli_common::resolve()`, then `harvest::run` with locked stdout. `resolve()` only stats `brain.db` and opens nothing, so the guard still runs before the database opens.
- Task 10 smoke (scratch `CURATED_BRAIN_DIR` under `/tmp`, migrated through `ct wisdom status`): `--list` exits 2 on the empty brain; `--out` exits 2 and writes nothing; `--out ./packs-smoke` inside the worktree exits 1 and names `/mnt/kv-work/ct-label-harvest` + `.git` (nothing created); `--since 2026-13-01` exits 1. An unmigrated brain exits 1 naming `curated_proposals`. Scratch dirs removed.

## Run 2 notes (Tasks 11-16)

- Gate script `/tmp/ct-harvest-run3/gate.sh` (modes `libf <filter>`, `lib`, `clippy-lib`, `replay-skip`, `identity`, `tools`, `toolsf`, `clippy-tools`); same 30720 MiB floor on `/` and `/mnt/kv-work` before every cargo call; unsets `CT_LIVE_LLM` and `CT_ALLOW_LIVE_BRAIN`. rustfmt for `synthesis.rs` is checked by scanning `rustfmt --check` diff locations for lines inside the new hunk only (no whole-file `cargo fmt`).
- Task 11 RED: `leave_out_harvested_fixtures_are_well_formed` + `leave_out_harvested_loader_rejects_bad_corpora` both FAIL on a `todo!` stub (67 s build). Test style for #23: `catch_unwind` in one test, all 12 cases (11 plan cases, containment split into its two directions). `labels.json` is parsed without `deny_unknown_fields` (the spec names it only for `HARVESTED.json`).
- Task 13: `replay_harvested_core` journals `arm: "b"`, `run: 1`, `fixture` = `key` = `<name>#<label id>`, `raw` = the fixture's captured output (fresh `RawCaptureCompleter` per fixture, so `""` on a provider error). `errors` in the tally counts labels whose fixture errored; an errored fixture's labels still count in the keep/leave-out denominators. `harvest_journal()` reads `CT_HARVEST_JOURNAL`, never `Journal::from_env()`. The #25 test runs two passes (scoring stub; then a stub failing on fixture 1) under `temp_env` with `CT_GATE_JOURNAL` pointed at a fresh temp path, which must not exist afterwards.
- rustfmt for the new hunk: `/tmp/ct-harvest-run3/fmt_hunk.py` wraps only the appended block in two `mod` levels, runs `rustfmt` on that temp file and splices it back. The rest of `synthesis.rs` is never formatted; the full-file `rustfmt --check` diff scan shows nothing at or after line 8560.
- Task 14, reviewer nit 2 (controller-approved): the plan's wording is fixed as **direct call**. Test #21 makes a direct call to `replay_in_scratch` (skipping only the env check) with a stub factory and a no-op sleep; the doc comments use "direct call", never "test twin". `run_harvested_replay` and `replay_in_scratch` take the plan's exact `impl FnOnce() -> Result<Box<dyn LlmCompleter>, String>`; the factory returns only the owned base completer, and `RetryingCompleter` + `ArmCompleter { arm: Arm::NewRules }` are locals inside the one `with_scratch_brain` closure. `replay_in_scratch` takes the sleep fn as a parameter (the entry passes the gate's `thread::sleep`, tests pass a no-op), as the plan's "no-op sleep" requires. With zero fixtures the entry prints "no harvested fixtures" and returns `Ok(None)` without calling the factory.
- Task 14 deviation (additive test): `leave_out_harvested_replay_truncates_journal_per_run` proves the per-run journal truncation (plan Task 13 last bullet), which no planned test covers. #21 also sets `CURATED_BRAIN_CONFIG`/`CURATED_BRAIN_DB` to unset, so the sentinel `CURATED_BRAIN_DIR` is the only override in play.
- Task 11 GREEN (filtered): lib-harvest 2/0; new hunk rustfmt-clean; gate-identity: 0 `leave_out/` diff lines, 0 `-` lines in `synthesis.rs`, one hunk appended at the end of `mod leave_out_extraction` (far below `load_fixtures`).

## Stop note (run 2, 2026-12-01): disk floor — RESOLVED

Run 2 stopped before the Task 11 full gates. The pre-flight before the full `lib` gate showed `/mnt/kv-work` at **30630 MiB** free (floor 30720 MiB); a recheck gave the same value. `/` had 169978 MiB free. No cargo/rustc process was running. `.cargo-shared-target` is 8866 MiB. `/mnt/kv-work` was 31294 MiB at run start; the ~660 MiB drop is this run's two `synthesis.rs` lib-test rebuilds. Per AGENTS.md no cache was deleted.

State: last green task boundary is **Task 10** (`f7d7ccbe`, pushed). Task 11 RED+GREEN code is in the working tree, **uncommitted** (it has not passed the full Task 11 gate): `src-tauri/src/librarian/synthesis.rs` (additive hunk at the end of `mod leave_out_extraction`) and `src-tauri/tests/fixtures/leave_out_harvested/README.md` (new). To resume after freeing space: `gate.sh lib`, `gate.sh clippy-lib`, `gate.sh identity`, then commit as `feat(harvest): task 11 — harvested loader, validation, corpus directory, README`. Tasks 12-16 not started.

**Resumed** by controller order: the lane incremental cache was cleared again (`/mnt/kv-work` 33445 MiB free at resume), and `CARGO_INCREMENTAL=0` is set for every build (also pinned in `gate.sh`), so later wall times are longer and disk stays flat. Controller rulings: the 12-case `catch_unwind` #23, `labels.json` without `deny_unknown_fields`, and nit 2 = **direct call** (Task 14) are ACCEPTED.

## Interruption note (controller, 2026-12-01 ~10:00 EST)

Run 1 was killed mid-Task-4 by `agent_close` SIGTERM when the previous session
closed (`~/.hermes/logs/process-results/proc_bc753113c783.json`, exit -15) —
NOT disk-full; its `--out` JSON and stderr stayed 0 bytes. Task 4's RED/GREEN
work survived in the working tree uncommitted; the controller verified the
gates directly and committed. Controller commit message form kept per plan.
