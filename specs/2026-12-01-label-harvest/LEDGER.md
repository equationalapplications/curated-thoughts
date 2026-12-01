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
| 15 | tools; lib; replay-skip; clippy-tools; clippy-lib; gate-identity; rustfmt | RED: tools e2e 1/1 failing + lib e2e 1/1 failing (stubbed test-only helpers), then tools 454/0 (+1: `harvest_e2e_pack_drafts_valid_fixture`); lib 2053 pass / 1 fail (env-only `ddl_compat`) / 2 ignored (+1: `leave_out_harvested_e2e_temp_corpus`); replay-skip 1/0, prints the skip line (committed corpus is README-only); clippy-tools clean; clippy-lib clean; gate-identity OK (0 / 0, one appended hunk); `harvest.rs` + new `synthesis.rs` hunk rustfmt-clean. Nothing synthetic committed: no `hv_*` dir. | 127+96 s tools RED/GREEN + 56+52 s lib RED/GREEN + 420 s tools + 218 s lib + 1 s replay-skip + 35 s clippy-tools + 41 s clippy-lib (`CARGO_INCREMENTAL=0`) | (see git log: task 15) |
| 16 | disk pre-flight; tools; lib; replay-skip; clippy-tools; clippy-lib; gate-identity; files check; independent review; post-session sweep | tools 454/0 (baseline 394, +60 = new harvest tests only); lib 2053 pass / 1 fail (env-only `ddl_compat`, same as baseline) / 2 ignored (baseline 2045/1/1: +8 new tests, +1 ignored live replay); replay-skip 1/0 with the skip line; clippy-tools clean (+ `harvest.rs` rustfmt OK); clippy-lib clean; gate-identity OK (0 `leave_out/` lines, 0 `-` lines in `synthesis.rs`, one appended hunk at 8568, far below `load_fixtures`). Files check: `git diff e20480a6 --name-only` minus the spec folder = exactly the 5 spec §10 files; no `hv_*` dir; no schema/`commit.rs`/`proposals_api.rs`/`proposals_review.rs`/`leave_out/`/`wisdom_gate*`/frontend change. Review: APPROVE WITH NITS (see Task 16 notes). Sweep: `.cargo-shared-target` 8.5G, no stray `target/` dir; `/` 169920 MiB, `/mnt/kv-work` 30877 MiB free. | 297 s tools + 218 s lib + 1 s replay-skip + ~1 s each clippy (cached: no source change since Task 15's gated run) | (see git log: task 16) |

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
- Task 15 (in flight): RED tools side = `harvest_e2e_pack_drafts_valid_fixture` FAILS at the stubbed test-only draft helper `e2e_draft_fixture` (`todo!`, 127 s build) after steps 1-6 already pass (`--list` paired/`y`, `--out` 0600 pack); GREEN 1/0 (96 s). RED lib side = `leave_out_harvested_e2e_temp_corpus` FAILS at the stubbed `write_e2e_corpus` (56 s); GREEN lib-harvest 8/0/1 ignored (52 s). Both e2e tests prove existing code, so RED is the stubbed test-only helper. The tools e2e seeds its trigger `documents.hash` as a content sha256 (real-ingest shape) rather than through `seed_doc`, whose `dochash:<path>` value would put a source path into the drafted `doc_hashes`. `harvest.rs` stays whole-file rustfmt-clean. Full tools gate on the final Task 15 tree: 454/0 (+1), 420 s. The first lib-gate attempt was killed externally (exit 137, `agent_close`; not disk); resumed by controller order 2-resume-2 at 30905 MiB free.
- Task 11 GREEN (filtered): lib-harvest 2/0; new hunk rustfmt-clean; gate-identity: 0 `leave_out/` diff lines, 0 `-` lines in `synthesis.rs`, one hunk appended at the end of `mod leave_out_extraction` (far below `load_fixtures`).

## Task 16 notes (whole-branch)

- Independent review (opus-reviewer, read-only, no cargo) of `git diff e20480a6..HEAD` over the 5 §10 files: **APPROVE WITH NITS, nothing blocking**. Verified: read-only open + snapshot + name-only schema gate; §6.2 guard before the DB opens; 0700/0600 + `create_new` + pre-check; §4.1 exit codes; pack semantics; `--list` leaks nothing; lib-side allow-list, journal isolation, one `with_scratch_brain` closure, `CT_ALLOW_LIVE_BRAIN` never set; `synthesis.rs` purely additive.
- Review findings NOT folded (Task 16 is gates + cleanup; each needs a controller ruling or a follow-up commit):
  - **S1 (should-fix, controller ruling needed):** `harvest.rs` `run` reads the vault root with `get_vault_path().ok().flatten()`, so a config that exists but fails to load skips guard step 5 (Task 9's recorded extension of the E3 reading). Proposed: fail closed (exit 1, name the rule) when the config file exists but `get_vault_path()` errs. Step 4 still refuses when the vault is a git repo.
  - **S2 (should-fix, controller ruling needed):** `load_one_harvested` accepts an empty / whitespace-only key phrase: it normalizes to `""`, trivially passes rule 3, and `phrases_hit` then always hits. Proposed: assert every normalized phrase is non-empty (names fixture + label). The spec's rule 2 does not say so explicitly.
  - **N1 (nit, Task 10):** in `tools/src/bin/ct.rs` the new `proposals_harvest` fn sits between `proposals_list` and that fn's doc comment, so the list doc comment now heads `proposals_harvest`. Cosmetic; move the two doc lines back.
  - **N2 (nit):** duplicate label ids inside one fixture are not rejected; they would collapse under the journal's last-line-per-key rule. Not a spec rule.
  - **N3 (nit, perf):** `wiki_bodies(conn)` reloads every `llm_wiki_entries` body per pack; load once per run.
  - Note: the schema gate runs before the snapshot opens (harmless; its result does not depend on the snapshot).
- Controller work left (plan Task 16): flip the spec status to `Implemented`; delete `plan.md` + `LEDGER.md` in the PR's cleanup commit; no INTENT.md edit. Live replay has nothing to score until the first owner-approved fixture lands.

## Run 3 — review-finding fold (controller FIX ORDER, 2026-12-01)

Controller rulings (finding-disposition SOP): all five Task 16 review findings adjudicated REAL, disposition **FIX IN LANE**, one commit per finding, RED-first where a behavior changes:

- **R1 (= S1):** `--out` guard step 5 fails closed: when the config file EXISTS but `VaultConfig::get_vault_path()` errs, exit 1; the refusal names the rule (vault root unreadable; cannot verify the pack is outside it). No config file keeps the recorded E3 reading (steps 1-4 run, step 5 skips).
- **R2 (= S2):** `load_one_harvested` rejects an empty or whitespace-only key phrase after normalization (names fixture + label).
- **R3 (= N1):** `ct.rs`: the `proposals_list` doc comment moves back onto `proposals_list`.
- **R4 (= N2):** the loader rejects duplicate label ids within one fixture (names fixture + the duplicated id).
- **R5 (= N3):** `wiki_bodies` loads once per run, not once per pack; no behavior change; existing tests unchanged.

| R | Commit | RED | Gate (targeted) | Result | Wall |
|---|---|---|---|---|---|
| R1 | (see git log: R1) | `out_refuses_when_config_exists_but_vault_unreadable` FAILS at `expect_err` (corrupt config accepted by the lenient read) | tools-harvest | 61/0 (58 lib + 3 bin; +1). New `GuardRule::VaultUnreadable` (rule name `outside-vault`; message "vault root unreadable; cannot verify the pack is outside it", names the config file). `guard_vault_root`: `Err` + file exists → refuse; `Err` + no file / `Ok(None)` → E3 skip. The test also proves exit 1, nothing written, DB bytes identical, and the absent-config E3 path exits 0. | 106 s RED + 58 s GREEN |
| R2 | (see git log: R2) | `leave_out_harvested_loader_rejects_empty_phrase` FAILS (a whitespace-only phrase loads; no keep label, so rule 5 cannot mask it) | lib-harvest; gate-identity | 9/0/1 ignored (+1); identity OK (0 / 0, one appended hunk); hunk rustfmt-clean. Assert sits first in the per-phrase loop: "harvested fixture {name} label {id}: empty or whitespace-only key phrase". | 48 s RED + 47 s GREEN |
| R4 | (see git log: R4) | `leave_out_harvested_loader_rejects_duplicate_label_ids` FAILS (two `L7` labels load) | lib-harvest; gate-identity | 10/0/1 ignored (+1); identity OK (0 / 0, one appended hunk); hunk rustfmt-clean. Uniqueness check runs before the per-label rules: "harvested fixture {name}: duplicate label id {id}". | 45 s RED + 45 s GREEN |
| R3 | (see git log: R3) | none possible: a doc-comment move has no behavior to fail (stated deviation from RED-first) | tools-harvest | 61/0 (58 lib + 3 bin `ct`), unchanged. The two `proposals_list` doc lines sit back on `proposals_list`; vs `e20480a6` they are now unchanged context. The 2 `ct.rs` rustfmt diffs (lines 1028, 1335) are the base ones recorded in Task 10; the moved lines add none. | 180 s |
| R5 | (see git log: R5) | none: no behavior change by order; existing tests stay unchanged and green (stated deviation from RED-first) | tools-harvest | 61/0 (58 lib + 3 bin), unchanged, no test edited (diff hunks all above `mod tests`). `build_pack` stays (loads bodies itself, so every existing test call is untouched) and delegates to new `build_pack_with(conn, row, &wiki)`; `run` loads `wiki_bodies` once inside the snapshot, after scope selection, and passes it to every pack. | 150 s |
| R-final | (see git log: R-final) | — | full battery on the final tree (`f84ec3e7` code): tools; lib; replay-skip; clippy-tools; clippy-lib; gate-identity; rustfmt; files check; sweep | tools 455/0 (+1 vs Task 16: R1); lib 2055 pass / 1 fail (env-only `ddl_compat`) / 2 ignored (+2 vs Task 16: R2, R4); replay-skip 1/0 with the skip line; clippy-tools clean, `harvest.rs` rustfmt OK; clippy-lib clean; gate-identity OK (0 `leave_out/` lines, 0 `-` lines in `synthesis.rs`, one appended hunk at 8568, nothing inside `load_fixtures`); new `synthesis.rs` hunk rustfmt-clean; `ct.rs` rustfmt shows only the 2 base diffs (verified identical on `e20480a6`). Files: exactly the 5 spec §10 files; corpus = `README.md` only. Sweep: `.cargo-shared-target` 8.5G, no stray `target/`; `/` 169919 MiB, `/mnt/kv-work` 30877 MiB free. | 297 s tools + 221 s lib + 0 s replay-skip + 38 s + 43 s clippy (`CARGO_INCREMENTAL=0`) |

## Run 4 — T1.5 ladder batch fold (controller FIX ORDER, 2026-12-01; range e20480a6..0ebf56d2)

Controller dispositions: R6-R16 adjudicated REAL, **FIX IN LANE**, one commit per finding, RED-first where a test can fail. DEFERRED TO OWNER (not implemented; merge ask): E1-E3 readings ratification; the `doc_hashes` §6 acknowledgment sentence; sonnet-m2 event-trace promotable check for partials.

- R6 (MAJOR): reconcile pairs on the redirect chain of the stored `entity_id` (tools-side walk mirroring `merge_duplicates::resolve_redirect_chain`; no tauri-lib visibility change).
- R7: `parse_count` is UTF-8 safe.
- R8: `replay_in_scratch` truncates the harvest journal before building the completer.
- R9: null-reviewer `--id` message depends on status.
- R10: `schema_gate` splits a missing object from a failed lookup.
- R11: `DESKTOP_REVIEWER` drift guard against `src-tauri/src/proposals_api.rs`.
- R12: the loader panics on unexpected corpus entries (only `hv_*` dirs and `README.md`).
- R13: `HARVESTED.json` `name` equals the directory; `decision` is validated.
- R14: pack writes go through a sibling temp file + rename.
- R15: the e2e test's `PermissionsExt` import is `cfg(unix)`-gated.
- R16: an agent-tier review pack is not promotable (`agent_tier_review`).

Implementer notes on spec conflicts (authority: spec > fix order):
- **R14 — partial, rest DEFERRED TO OWNER.** Spec §4.4 ("If one exists, the command writes nothing and exits 1"), §4.1 exit table and §8.1 #12 (`out_existing_pack_writes_nothing`) require refusal when a target pack exists. "Reruns overwrite cleanly / stale file at the target path is replaced" contradicts them, so it is NOT implemented. Implemented: the spec-compatible half — each pack is written to a sibling temp file (0600) and renamed into place, so a crash mid-write never leaves a truncated pack under the final name; a stale temp file from a crashed run is replaced. The existing-pack refusal stays.
- **R9 — implemented with the spec phrase kept.** Spec §4.1 pins the null-reviewer message text "auto-approved, no reviewer". Per §1.2 every NULL `reviewed_by` comes from an auto-approve path (Librarian, desktop explicit auto-approve); a `rejected` status there means every item was rejected at commit. The messages therefore name the status and keep the spec phrase verbatim: partial → "was auto-approved, no reviewer (status partial)"; rejected → "was rejected with no reviewer recorded (auto-approved, no reviewer; status rejected)".
- **R16 — implemented; spec §4.3 needs an owner amendment.** Spec §4.1 rules that a fixture built from an agent-tier review must not be promoted, but §4.3 enumerates exactly four `not_promotable_reason` values. `agent_tier_review` is a fifth value, checked FIRST. The exported row carries `reviewed_by`; agent tier = non-null and not `desktop-ui` (the scope never exports NULL). Merge ask: amend §4.3's list and order.

| R | Commit | RED | Gate (targeted) | Result | Wall |
|---|---|---|---|---|---|
| R7 | (see git log: R7) | `parse_count_is_utf8_safe` PANICS at the byte slice (`Zoë3 …`) | tools-harvest | 62/0 (59 lib + 3 bin; +1). `parse_count` finds the last non-digit with `char_indices().rev()` and steps `c.len_utf8()`. | 88 s RED + 148 s GREEN |
| R9 | (see git log: R9) | `scope_id_errors_map_to_exit_contract` tightened to require status wording; FAILS on the single message | tools-harvest | 62/0, unchanged count. Messages keep the spec §4.1 phrase verbatim (see run 4 conflict note). | 79 s RED + 141 s GREEN |
| R10 | (see git log: R10) | `harvest_schema_gate_lookup_failure_is_not_missing` FAILS (a garbage-bytes brain.db reports `Missing`) | tools-harvest | 63/0 (60 lib + 3 bin; +1). New `SchemaGateError { Missing(MissingObject), Lookup { target, error } }`; lookups `map_err` to `Lookup` (message names the target + SQLite error, e.g. "file is not a database", no migrate remedy); the existing missing-object tests now match the `Missing` arm. `run` still exits 1. | 91 s RED + 143 s + 143 s GREEN (first GREEN failed on my own message wording "never migrates"; reworded) |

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
