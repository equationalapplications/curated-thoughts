# LEDGER — Ledger-honesty Wave A (PR #496, specs/2026-12-12-ledger-honesty-waveA)

Status: rows are filled at implementation time. Nothing in this file is a
claim of work done until it carries a SHA or a real tool output.

## Cycle / rungs log

| # | Date | Task / rung | Result | Evidence (SHA, command, exit code) |
|---|------|-------------|--------|-------------------------------------|
| 1 | 2026-12-14 | Task 0 (anchor re-verify + pinned-test locate + stimulus check) | DONE — zero anchor drift | Lane rebased onto post-#495 main `1ce34b76` (merge verified in history), tip `d3dcfb37`, force-pushed + `git ls-remote` readback. Task 0 Step 1 greps: every symbol resolves EXACTLY at its pinned line (wisdom_deposit.rs `:298/:339/:361/:786/:901/:1057/:1275`; synthesis.rs `:1103/:1415/:1483/:1645`; pipeline/mod.rs `:275/:329/:1396`). Step 3: missing-file `.md` stimulus passes all four early `return Ok(())` gates (extension, wiki-path, supersede, none-tier) and reaches `std::fs::read(read_path)?` at `pipeline/mod.rs:1002` — no stimulus adjustment |
| 2 | 2026-12-14 | Baseline gate battery at tip `73120282` (post-#495 rebase) | GREEN — all six stages exit 0 | Package-scoped clean per owner staleness rule (284 files/792.3MiB src + 1 file/73.0MiB tools). Lib: 2464 passed / 0 failed / 2 ignored (320.42s). Tools: lib 151 passed + ct 6 + curated_thoughts_mcp 1, all exit 0 (70.40s). FMT_SRC/TOOLS_EXIT=0, CLIPPY_SRC_EXIT=0 (1m04s), CLIPPY_TOOLS_EXIT=0 (43.97s). Env: CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts, zero CARGO_PROFILE_* overrides, heavy-build.owner claimed (TTL 12:00 EST). Logs: .superpowers/sdd/waveA/baseline-*.log |
| 3 | 2026-12-14 | Task 1 — WI-A (#479) full TDD cycle | DONE — GREEN | RED receipt: tests-only tree, `wi_a_` gate exit 101, 7 compile errors (4× E0425 `apply_staged_watcher_outcome` + `Result<()>` mismatch) — the plan's documented RED (.superpowers/sdd/waveA/red-gate.log). Implementation commit `9424b0b1` (3 files: wisdom_deposit.rs, db/connection.rs, #477 spec errata). GREEN: `wi_a_` 9 passed/0 failed; `v37_` 2/0 (after fixture fix); `ledger442_` 19/0; fmt check 0; clippy `-D warnings` 0. Controller fixups: `010bea07` (v37 upgrade test fixture → rooted V22-settled brain, v29 precedent — the plan's snippet omitted the V35/V36 tail predicate that its own prose mandates; plan-verbatim stamp would have broken the deferral invariant tests) + errata renumber (17)→(20) (collision); `839bc153` (rustfmt wrapping + `cloned_ref_to_slice_refs` on the plan's verbatim no-match arms). Step 6 code-search PASS: zero `"kick": "started"` literals; 8 `kick_decision` refs. Deviations 2 (guards-before-gate, r1 m8) and 4 (test-i name) accepted. Sonnet channel: phase A $0.7098, phase B $1.4064 (total $2.1162) — session d3f76eed |
| 4 | 2026-12-14 | Task 2 — WI-B (#481) full TDD cycle | DONE — GREEN | RED receipt: `wi_b_` gate exit 101, 3× E0308 (2-tuple vs 3-tuple destructure) — the plan's documented compile RED (.superpowers/sdd/waveA/red-gate-2.log). Implementation commit `2bdc8d5f` (synthesis.rs 3-tuple validate_llm_output + reported_drops routing, 4-tuple parse_and_validate, run path journals reported drops with predicate UNCHANGED, both sites rewired; wisdom_deposit.rs test destructures; #477 spec §7.2 amendment). Phase-B child could not commit (runner grant-parsing defect, fixed controller-side: line-separated grants file) — controller performed its exact pending commit. GREEN: `wi_b_` 4/0 (incl. e2e designed-empty), `synth331_` 16/0, fmt 0, clippy 0. Controller fixup `5c7906fc`: `ParsedSynthesisOutput` alias (clippy type_complexity, no #[allow]) + rustfmt wrapping. Spend: phase A $0.3419, phase B $0.5721 (total $0.9140) — see Spend section |
| 5 | 2026-12-14 | Task 3 — WI-C (#482) full TDD cycle | DONE — GREEN | RED receipt: `wi_c_` gate exit 101, 3× E0425 missing `persist_failure_and_read_back` — documented compile RED (.superpowers/sdd/waveA/red-gate-3.log). Implementation commit `5eb044b7` (helper extracted after read_kick_state; run_kick_with outer Err arm → persist + read-back, reporting the read state per owner ruling a; doc comment updated; Errata (5) clarification appended). GREEN: `wi_c_` 3/0 (after fixture fix), `kick_` 26/0 regression set, fmt 0, clippy 0. Controller fixup `b79d8b2e`: wi_c fixtures simulate a rooted V22-settled brain (v29 precedent — the plan's r1 M8 assumption that open_in_memory creates the V25 table contradicts the ladder's V22-deferral invariant; the table does not exist rootless) + rustfmt wrapping. Spend: phase A $0.2330, phase B $0.3685 (total $0.6015) |
| 6 | 2026-12-14 | Task 4 — WI-D (#483) full TDD cycle | DONE — GREEN | RED receipt: `wi_d_` gate exit 101, 0 passed/4 failed at runtime (assertion-level RED — the tests compile pre-impl; the plan's documented failing state). Implementation commit `8e91797b` (`mark_watcher_lane_no_ingest_host` after `mark_watcher_lane_synthesis_failed`; config gate inside the catch_unwind closure after the #480 embed_recovery guard, before the generate_summary match, supersession exempt via `is_supersession_deposit` widened pub(crate) in librarian/mod.rs; #477 spec D2 amendment line). The child correctly judged the two §7.3.8-pinned tests need NO edits (neither exercises the worker with no host; the race test already expects no_ingest_host). GREEN: `wi_d_` 4/0 (after fixture fix), `ledger442_` 19/0, fmt 0, clippy 0. Controller fixup `99715162`: wi_d fixtures seed kick rows via a rooted V22-settled brain — 3rd occurrence of the rootless-deferral fixture pattern. Spend: phase A $0.3761, phase B $0.5760 (total $0.9521) |
| 7 | 2026-12-14 | Task 5 — WI-E (#484) full TDD cycle | DONE — GREEN | RED receipt: `wi_e_` gate exit 101, single E0433 missing `pipeline::test_only` seam — the plan's documented compile RED (.superpowers/sdd/waveA/red-gate-5b.log; first RED run also caught a phase-A placement defect the controller fixed: the block was authored in confirmations_gate_tests instead of watchdog_integration_tests, leaving sync_channel/Heartbeat out of scope — relocated controller-side before phase B). Implementation commit `fd5b02a1` (ingest-Err mark after write_error_log, panic-arm mark with neutral worker_panic: reason, cfg(test)-only pipeline::test_only seam + panic-injection check, V35 comment + mcp_server :332 wording) — child could not commit (grant wall again on resume; controller performed its exact pending commit). GREEN: `wi_e_` 4/0 (after fixture fix), `ledger442_` 19/0, fmt 0, clippy 0. Controller fixup `09517102`: wi_e fixtures seed via rooted V22-settled brain — 4th occurrence of the rootless-deferral fixture pattern. Spend: phase A $0.2977, phase B $0.5346 (total $0.8323) |
| 8 | 2026-12-14 | Whole-branch review rung (owner-directed) | APPROVE WITH NITS — converged r1 | Opus medium, $1.9291, verdict `reviews/t3-opus-whole-branch-r1-verdict.md` (in-repo archive). 0 BLOCKER / 0 MAJOR / 2 MINOR / 5 NIT. All 7 adjudicated VALID and folded (reviewer's own suggested fixes) in `ae4c3c31` ($0.3778): MINOR 1 stage-vs-seed stranding window closed with post-INSERT re-probe through the guarded flip; MINOR 2 dispatcher source-text pin `wi_a_dispatcher_sites_route_through_kick_decision` added + dead if/else removed; NITs: AGENTS_DEPOSIT_PREFIX reuse, redundant inner staging_eligible dropped (param removed), v37 test placement, V35 comment alignment, test_only take semantics. Fold gates GREEN (`wi_a_` 10/0 incl. the new pin, clippy 0, fmt 0) |
| 9 | 2026-12-14 | Task 6 — full §4 gate battery + consistency sweep | GREEN at tip `3e038885` | cargo check 0; lib (`test-utils,mcp-server`) 2494 passed / 0 failed / 2 ignored (348.96s final run — first battery run caught 2 pre-existing pins the V37 work must satisfy: `v35_reopen_is_noop` tail assert (plan Task 1 Step 3's tail-pin update, missed by the v35-named grep) → moved to V37, and `every_brain_table_has_an_explicit_switch_disposition` (repo spec §2 S6) → the new table gained its SWEPT disposition + sweep DELETE, commit `e3ddaff2`); tests target 0 failed (first run caught the 3 §7.3.8 integration pins in tests/pipeline.rs still encoding the pre-WI-D no-host row — spec WI-D Tests (d) mandated their update: D2 pin renamed `deposit_watcher_lane_no_host_routes_no_ingest_host_d2`, untyped-error + wisdom:false pins re-stimulated with configured hosts preserving OQ-2-A and D4 coverage, commit `3e038885`, $0.2721); fmt 0; clippy src+tools 0; frontend vitest 0. Consistency sweep: all four #477 amendment lines verified in place (Errata (5) clarification inline at the (5) item, Errata (20) at :543, WI-B at :1107, WI-D at :372); spec status flipped PRE-DRAFT → Reviewed (Task 6 Step 6). CodeQL: CI-owned — verify on CI after owner merge word. Total Sonnet implementer spend this session: $5.4161 + Opus review $1.9291 + folds $0.3778 + pins $0.2721 |
| 10 | 2026-12-14 | CI regression fix — rust-macos 3 failing pipeline tests (post-ready, pre-3-3-cycle) | FIXED — RED→GREEN | LIVE finding: CI workflow FAILED on every branch push (e703ebec et al.); rust-macos `--test pipeline` 3 failures (ledger442_worker_case_a :839, cadence442_same_bytes :1190, two_lane_all_dropped :1463) — rows land `ingested` where the all-dropped predicate must land `failed`; main green on macOS = branch regression. Root cause: `source_path_candidates` (librarian/mod.rs) relativized only via raw `strip_prefix` against the CANONICALIZED vault root — macOS TempDir spellings (/var vs /private/var symlink) defeat the match, the V25 `immutable-source-files/agents → synthesize` rule is never found, `get_folder_mode` degrades to default `summarize`, and WI-B's mode gate then classifies the unknown-target drop as designed-empty (`reported_drops`) instead of failure. Product fix (the lane made the mode load-bearing): canonical-spelling relativization added alongside the raw spelling. RED-first: new `get_folder_mode_matches_v25_rules_for_non_canonical_absolute_paths` (symlink repro, deterministic on Linux) FAILED pre-fix `(summarize,false)`; GREEN post-fix. Commit `aabfd5c8` (2 files, +80). Gates: pipeline target 20 passed / 0 failed; fmt src+tools 0; clippy `-D warnings` src+tools 0; heavy-build wrapper, shared warm cache, zero profile overrides |
| 11 | 2026-12-14 | T4 Fable r1 (3-3 cycle, T3 r1 satisfied per owner) — verdict + folds | REQUEST CHANGES → folds in `4cf8f96f`; delta r2 next | Fable-high whole-branch range gate, $3.4610 / 28 turns, verdict JSON `reviews/t4-fable-c1.json` (in-repo archive; ledgered in `~/.local/state/fable-review/ledger.jsonl`). 0 BLOCKER / 1 MAJOR / 4 MINOR / 5 NIT. M1 (verified REAL pre-fold: gate admits PrivacyBlocked; `mark_watcher_lane_no_ingest_host` wrote error=NULL; flip's UPDATE admits `no_ingest_host` rows → the seeded `blocked_by_privacy_mode` cause was erased, incl. via staging): `mark_watcher_lane_no_ingest_host` now takes the readiness and carries `kick_error_marker(readiness)`; call site binds readiness ONCE (B1 single-read rule); RED receipt: test `wi_d_watcher_privacy_blocked_keeps_the_privacy_marker` failed pre-fix `(no_ingest_host, None)`, GREEN post-fix. m1: gate-early-return now journals the skip (stderr) + spec Errata (21) — owner ack owed; m2: spec Errata (22) — owner ack owed; m4: spec.md stale "pre-draft" line removed, Errata (23) records the aabfd5c8 post-review change; nits 1 (raw-spelling dedupe), 2 (reaper mtime-token comment — semantics verified at wisdom_deposit.rs :1156-1162 `outcome_ms < mtime`), 3 (supersession reply comment — reply contract unchanged), 5 (new `v37_never_stamps_past_a_deferred_v22` exercises the stamp gate) folded; nit 4 REJECTED with evidence (source-text pin + kick_decision unit test + both lanes' integration tests). Post-fold gates: lib suite 0 failed, pipeline target 20/0, fmt src+tools 0, clippy src+tools `-D warnings` 0. CI rust-macos GREEN at `56c0abf7` (pre-fold fix head) |
| 12 | 2026-12-14 | T4 Fable r2 delta (fold-verification over `4cf8f96f`+`65539347`) — verdict + folds | REQUEST CHANGES → ALL findings folded in the T4-r2 fold commit; delta r3 next (final T4 cycle before the cap) | Fable-high range delta 56c0abf7...65539347, $2.1168 / 12 turns, verdict `reviews/t4-fable-c2.json`. 0 BLOCKER / 1 MAJOR / 3 MINOR / 5 NIT. **M1 verified REAL — controller defect, not reviewer error:** the r1 nit-5 test (`v37_never_stamps_past_a_deferred_v22`) was clobbered when the controller restored 4 files from a backup taken BEFORE that patch landed (the restore raced the fold session); the r1 GREEN-1 filter string was also invalid (`"wi_d_ or v37_ or get_folder_mode"` is not a cargo filter), which is why the loss went unnoticed. Re-landed verbatim. m1: STAGING half of the privacy-marker carry now pinned — new `wi_a_staged_privacy_blocked_outcome_keeps_the_marker` (stage → seed → apply asserts the marker end-to-end); the reviewer's alternative "do not stage non-outcomes" REJECTED with reason (dropping the stage would LOSE the non-outcome; carrying the marker through it preserves the cause). m2: spec status line corrected (m3 DEFERRED stated; battery receipt clarified). m3: ALL LEDGER scratch paths repointed to `reviews/…`; plan-dispositions.md pointers fixed + r4 dispositions appended. Nits: Errata (21) predecessor cite fixed (`3e038885`); skip log now prints the actual readiness variant (`{readiness:?}`); test doc label deduped ("(T4 r1 M1)"); row 11 SHA backfilled (`4cf8f96f`); the 4 plan `.json` envelopes dropped (verdict .md files are the record; cost/turn fields live in the Spend section), t4-fable-c1.json KEPT as the verdict of record. Full battery RE-RUN at the fold head (two production commits since the last full run): lib suite + ALL integration targets + fmt + clippy — receipts in the fold commit message |

## Spend

| Date | What | Cost | Notes |
|------|------|------|-------|
| 2026-12-14 | T4 Fable r1 whole-branch gate (waveA-t4-r1) | $3.4610 | 28 turns; verdict REQUEST CHANGES (1 MAJOR + 4 minors + 5 nits); verdict JSON archived in-repo `reviews/t4-fable-c1.json` |
| 2026-12-14 | T4 Fable r2 delta over the r1 folds (waveA-t4-r2) | $2.1168 | 12 turns; verdict REQUEST CHANGES (1 MAJOR + 3 minors + 5 nits) — ALL folded in the T4-r2 fold commit; verdict JSON `reviews/t4-fable-c2.json` |
| 2026-12-13 | Tier-3 Opus r1 plan review (waveA-opus-plan-r1) | $1.4086 | 22 turns; verdict REQUEST CHANGES; verdict file `reviews/plan-waveA-opus-plan-r1.md` (in-repo archive) |
| 2026-12-13 | Tier-3 Opus r2 delta plan review (waveA-opus-plan-r2) | $0.7831 | 6 turns; verdict REQUEST CHANGES — 4 findings + 1 nit; verdict file `reviews/plan-waveA-opus-plan-r2.md`. Cycle spend to date: $2.1917 of ~$8 ceiling |
| 2026-12-13 | Tier-3 Opus r3 delta plan review (waveA-opus-plan-r3) | $0.7430 | 26 turns; verdict REQUEST CHANGES — 1 finding (M1 call-site rewrite drops remove_file cleanup, kick handle, truthful reply label) + 1 nit (canonical path in test (e)); verdict `reviews/plan-waveA-opus-plan-r3.md`. All r2 folds CONFIRMED. Cycle spend to date: $2.9347 |

## Findings adjudication

r1 Tier-3 Opus review (verdict REQUEST CHANGES). The controller verified
every load-bearing claim against the live tree at `b46757e6` — all 18
findings are VALID; all are folded into plan.md in this pass (uncommitted).

| # | Finding | Source | Adjudication | Disposition |
|---|---------|--------|--------------|-------------|
| B1 | WI-A table inside the V25 migration block — every real brain (past V25) never gets it; tests hide the bug because `with_brain` builds fresh DBs | Opus r1 | VALID (controller-verified: V25 block `connection.rs:834-841`; latest migration V36; V36 tail pinned at `:4275`/`:8861`/`:8989`) | Folded — plan Task 1 Step 3 now adds a NEW V37 migration (own body + stamp, V35/V36 pattern), updates the three V36-tail pins, adds a V36→V37 upgrade test and the on-open reaper; "fresh-brain base DDL" framing removed from the anchor table |
| B2 | Staging table fills with never-consumed rows (non-deposit files, tracked/final deposits, no-host traffic) | Opus r1 | VALID (controller-verified) | Folded — `stage_pending_watcher_outcome` now guards (i) no kick-state row for ANY key form (any state) and (ii) deposit lane only (root-stripped, `immutable-source-files/agents/`), plus a bounded on-open 7-day reaper; new tests: ordinary note stages nothing, tracked deposit stages nothing |
| M1 | Applied outcome does not stop the second kick (`spawn_kick_if` still runs; kick success write unguarded at `:1231`) | Opus r1 | VALID (call sites `:1682`/`:1998`) | Folded — `apply_staged_watcher_outcome` returns `Ok(bool)` (applied-terminal); `audit_and_seed_kick` threads it up; both dispatchers skip `spawn_kick_if` when final; new end-to-end test `wi_a_seed_applies_staged_outcome_and_dispatcher_skips_second_kick` (r2-1 reshaped it to the seed-level direct call) |
| M2 | Staging vs apply key spellings differ (symlinked root) | Opus r1 | VALID (key-forms doc `:780-784` warns it) | Folded — apply builds ALL key forms via `deposit_doc_key_forms(deposit_root_forms(vault), kick_rel)` and matches `WHERE path IN (SELECT value FROM json_each(?1))`; new symlinked-vault test |
| M3 | `audit_and_seed_kick` edit does not compile (`with_rw` needs `Send + 'static`; `vault: &Path` cannot be captured) | Opus r1 | VALID (`tool_dispatch.rs:1010-1013`) | Folded — `let vault_owned = vault.to_path_buf();` before the closure. Controller adjudication: apply errors are BEST-EFFORT (log + continue seed; never abort the deposit; worst case degrades to fresh-kick behavior) — encoded in Step 5 |
| M4 | WI-D supersession exemption never matches (absolute worker path vs vault-relative `SUPERSESSIONS_PREFIX`) | Opus r1 | VALID (`librarian/mod.rs:219-222` strips root first) | Folded — gate uses `crate::librarian::is_supersession_deposit(&conn, &path)` (visibility widened to `pub(crate)` if private); new no-host supersession test (e) |
| M5 | WI-B split covers only ONE of the two unknown-target branches | Opus r1 | VALID (second branch `synthesis.rs:1150-1156` has no mode check) | Folded — mode-eligibility check runs BEFORE both branches; new test (a′) `wi_b_unknown_target_without_area_designed_empty_reports_without_failing` |
| M6 | Empty comment-only tests; `#[ignore]` WI-D(b); WI-E(c) untestable as written; false "no design decisions remain" claim | Opus r1 | VALID | Folded — ALL bodies written in full real code, zero comment-only tests: WI-D(b) un-ignored with the real config.json shape (see Working notes), WI-D parity (c) written in full via `EmbedProfile::default()` + `run_kick_with`, WI-E(c) uses a new `cfg(test)` seam (`pipeline::test_only::arm_ingest_panic`; no panic-on-ingest hook exists — verified) with observable-state assertions (row `failed`/`worker_panic:`, join survives, queue drains), (c′) ledger-failure body in full, "no design decisions remain" removed |
| M7 | Build dir conflicts with checked-in AGENTS.md; Task 0 `cd` target wrong | Opus r1 | VALID | Folded — plan Global Constraints now cite the OWNER-DIRECTED rule (Kurt, Discord msg 1581846457256910889, 2026-12-13: point `CARGO_TARGET_DIR` at the shared warm cache), superseding AGENTS.md's `<repo-root>/.cargo-shared-target` rule pending its amendment by PR #495; path `/mnt/kv-work/build/cargo/curated-thoughts` kept; Task 0 states implementation runs in the lane worktree `/mnt/kv-work/ct-wavea-spec` (review seats are ephemeral) |
| M8 | WI-C tests call nonexistent `initialize_schema`; mid-thought note | Opus r1 | VALID (`open_in_memory()` at `connection.rs:3600`; no `initialize_schema`) | Folded — all three WI-C tests use `crate::db::connection::open_in_memory().unwrap()`; the mid-thought note is deleted |
| m1 | `git add specs/` commits untracked LEDGER/plan, contradicting the plan's own rule | Opus r1 | VALID | Folded — Global Constraints commit-hygiene rule added; every commit step names ONLY the files its steps modify (both spec paths verified: `specs/2026-12-12-ledger-honesty-waveA/spec.md`, `specs/2026-12-08-synthesis-ledger-honesty/spec.md` = the #477 spec) |
| m2 | `chmod 000` stimulus fails when tests run as root | Opus r1 | VALID | Folded — WI-E(a) uses a MISSING-FILE stimulus (`std::fs::remove_file` before the worker runs); deterministic for every user including root; no euid skip needed (stated in the plan) |
| m3 | Panic-arm reason prefix `ingest_failed: panic:` names the wrong cause | Opus r1 | VALID (arm covers both legs) | Folded — reason prefix is `worker_panic:`; test (c) asserts it |
| m4 | WI-D gate also silently skips ordinary notes (today: errors.log) | Opus r1 | VALID | Folded — Task 4 states the scope explicitly: deposit lanes get `no_ingest_host` rows; ordinary notes skip synthesis silently with NO errors.log line — intended behavior change |
| m5 | Task 0 pinned-test grep misses `wisdom_deposit.rs` | Opus r1 | VALID | Folded — both greps cover `wisdom_deposit.rs` AND `pipeline/mod.rs` |
| m6 | No spec status moves (PRE-DRAFT → Draft/Reviewed/Implemented) and no docs/ROADMAP.md done-mark | Opus r1 | VALID (AGENTS.md §Lifecycle) | Folded — Task 6 Steps 6-7 added: status flips at PR open / review convergence / merge (citing the event), ROADMAP done-mark at merge follow-up |
| m7 | Spec §8 says WI-E arms are in `wisdom_deposit.rs` (they are in `pipeline/mod.rs`) | Opus r1 | VALID (spec-side) | NOT folded here — controller owns spec.md and has already corrected it (do-not-touch instruction honored) |
| m8 | WI-A staging adds a documents-query cost to ordinary-note synthesis | Opus r1 | VALID; controller ACCEPTS the cost | Folded — honest design note added to Task 1; wording corrected per r2 nit: ordinary notes pay NOTHING (the B2 lane check returns before any DB read); deposit-lane docs pay the kick-state no-row lookup across key forms |

## r2 delta review (2026-12-13, Opus medium, $0.7831/6 turns, REQUEST CHANGES)

Delta review of the r1 fold. All findings controller-adjudicated VALID
(claims grep-verified: dispatch `deposit_exists` bail `wisdom_deposit.rs:1579-1580`;
beside-db config read `librarian/mod.rs:190-207` (`brain_paths_for(db.parent()).config_path`
→ `VaultConfig::vault_root`); `ingest_counted` → `fetch_add(1)` before the leg
`pipeline/mod.rs:319-321`; ingest early `return Ok(())` arms `:968-999`) and
folded CONTROLLER-SIDE:

| # | Finding | Disposition |
|---|---------|-------------|
| r2-1 | Test (h) cannot pass: dispatch refuses an existing target (`deposit_exists` bail) and would write the file after staging (mtime > outcome_ms → token rule drops the row as stale) | Test (h) reshaped to the seed-level direct call `audit_and_seed_kick` (+ skip decision via the returned `applied` flag), renamed `wi_a_seed_applies_staged_outcome_and_dispatcher_skips_second_kick`; window ordering documented |
| r2-2 | Test (e) stays RED: `is_supersession_deposit` needs the vault root from the config.json BESIDE the connection's brain.db; test wrote none | Test (e) now writes `tmp/config.json` `{"vault_path": <canonical vault>}` beside `tmp/brain.db` |
| r2-2b | WI-D(b) config placement ambiguous (brain_tmp vs beside db_path) | Resolved by reading `llm_generation_configured` (`get_brain_dir_inner()` = CURATED_BRAIN_DIR env): `brain_tmp/config.json` is CORRECT for (b); clarifying comment added |
| r2-3 | WI-E(c) asserts `pending == 0` but seeds `AtomicUsize::new(1)`; `ingest_counted` increments before the leg | Seed changed to `new(0)` with the mechanism documented |
| r2-4 | Unverified risk: the missing-file stimulus may hit an ingest early `return Ok(())` instead of the `Err` arm | New Task 0 Step 3: verify the stimulus reaches the `Err` arm before trusting the RED expectation; adjust if not |
| nit | m8 note said ordinary notes pay "one cheap kick-state SELECT"; actually nothing (lane check returns first); deposit-lane docs pay the key-form scan | m8 note wording corrected in plan.md |

## r3 delta review (2026-12-13, Opus medium, $0.7430/26 turns, REQUEST CHANGES)

All r2 dispositions CONFIRMED by the reviewer. Two findings, folded
controller-side:

| # | Finding | Disposition |
|---|---------|-------------|
| r3-1 | The M1 call-site edit (Task 1 Step 5.5) was incomplete: (a) a literal `.await?` drops the `remove_file(&validated)` seed-failure cleanup (`:1664-1670`) — deposit file leaks, retry wedges at `deposit_exists` (`:1579-1580`); (b) the kick handle is dropped (`Ok((reply, handle))` at `:1698`/`:2007`); (c) the reply label lies (`kick_label` `"started"` whenever usable `:1683`; supersession hard-codes `"kick": "started"` `:2005` — but no kick spawned when a staged terminal outcome applied). Plus: no test covered the real call sites; spec §3.1 does not say which reply label applies | Folded: Task 1 Step 5 rewritten in full (cleanup arm + `let handle = if applied_final { None } else { spawn_kick_if(..) }`); skip-and-label decision extracted into a pure `spawn_decision` helper with unit test (i); **(c) is an OWNER RULING STOP GATE** — the §6.8.5 reply-contract value for "seed applied a staged terminal outcome" is asked 2026-12-13 (recommended: `"skipped"`); spec §3.1 amendment follows the ruling |
| nit | Test (e) sends the uncanonicalized `vault.join(rel)`; `source_path_candidates` strips a CANONICALIZED root (`librarian/mod.rs:208-210`) — RED on symlinked temp-dir hosts | Test (e) now sends `vault_canon.join(rel)` |
| slip | m8 note said the reaper bounds the `deposit_kick_state` lookup; the reaper only prunes `deposit_pending_watcher_outcome` | Wording corrected |

## Owner ruling (2026-12-13, Kurt VanDusen, Discord msg `1581867429640806502`)

r3-1(c) reply-contract question: **`KICK_LABEL_APPLIED_TERMINAL = "skipped"`**.
The reply's `kick` field reports kick-SPAWN action (`started | no_ingest_host |
skipped`); `wisdom_deposit_status` reports ledger row state
(`ingested`/`failed`/`skipped`). Both call sites (`:1682`, `:1998`) must route
through `spawn_decision`. Folded into spec §3.1 (design item 5 + test (e))
and plan Task 1 Step 5 (const + resolved STOP gate). Ruling also carries the
gate advance: r4 APPROVE = plan approval + implementation GO once PR #495
merges and the lane rebases onto post-#495 main.

## r4 delta review (2026-12-13, Opus medium, $0.3956/8 turns, APPROVE WITH NITS)

Verdict file `reviews/plan-waveA-opus-plan-r4.md` (in-repo archive). Reviewer
CONFIRMED every r1/r2/r3 disposition fixed; all r3-fold sub-claims verified
against live code. Three nits, ALL folded controller-side (fixes 1-2
required, 3 optional — taken):

| # | Finding | Disposition |
|---|---------|-------------|
| r4-1 | Test (i) asserted `(Some(_), "no_ingest_host")` for `usable=false`, but `spawn_kick_if` returns `None` when `!generation_configured` (`:1391-1393`) — could never pass | Test (i) rewritten: `kick_decision(false,false)` → `(true, "no_ingest_host")` (spawn flag true; the None comes from `spawn_kick_if` itself) |
| r4-2 | `spawn_decision` wasn't pure (called `spawn_kick_if` → tokio runtime; `Ctx` type wrong; `kick_label_for` nonexistent) | Replaced with PURE `kick_decision(applied_final, usable) -> (bool, &'static str)` mirroring the `:1683` ternary; call-site wiring inline (`let handle = if do_spawn { spawn_kick_if(..) } else { None }`); plain `#[test]` |
| r4-3 (nit) | Nothing asserted the supersession site stopped hard-coding `"kick": "started"` (`:2005`) | Task 1 Step 6 gained the code-search check (zero `"kick": "started"` literals; ≥3 `kick_decision` matches) |

**PLAN REVIEW CYCLE COMPLETE.** Round spend: $1.4086 + $0.7831 + $0.7430 +
$0.3956 = **$3.3303** of the ~$8 ceiling. Findings trajectory: 18 → 4 → 1 →
0 blockers (nits only at r4). Per the owner's gate advance (msg
`1581867429640806502`): r4 APPROVE WITH NITS with trivial folds = plan
approval + implementation GO once PR #495 merges and the lane rebases onto
post-#495 main. Implementation remains cargo-held until then.

## Fold commit

- The r1 fold itself: plan.md + LEDGER.md revised in the lane worktree
  `/mnt/kv-work/ct-wavea-spec` (branch `lane/bundle2-waveA-spec`), left
  UNCOMMITTED per the drafting-pass rule (no SHA yet — fill at commit time).

## Working notes

( accumulating findings that affect later tasks — re-check before every dispatch )

- RESOLVED (was open): Task 3's schema-init entry point is
  `crate::db::connection::open_in_memory()` (`connection.rs:3600`) — it
  returns an already-initialized connection. `initialize_schema` does not
  exist. Task 3 Step 1 already uses it; no LEDGER lookup needed at
  implementation time.
- RESOLVED (was open): WI-D(b) configured-provider config.json shape,
  mirrored from the repo's own configured-provider tests — sources:
  `wisdom_deposit.rs:3358` (`strict_privacy_blocked_deposit_seeds_privacy_marker_in_kick_error`),
  `librarian/synthesis.rs:13178`/`:8586`. Shape: `config.json` beside
  brain.db (brain-dir `config.json`, via
  `retrieval::brain_paths_for(brain_dir).config_path`) containing
  `{"vault_path": <vault>, "generation": {"provider": "external",
  "external_url": "http://127.0.0.1:1/v1", "api_key": "FAKE-KEY-NOT-REAL",
  "model_name": "m"}, "privacy": {"mode": "connected", "chosen": true}}`.
  Strict privacy would block BEFORE the attempt (lands `no_ingest_host`)
  — use `connected`. Task 4 test (b) is written with this shape; no
  implementation-time grep needed.
- Task 0 must record the names of the two §7.3.8-pinned watcher no-host tests
  here; Task 4 Step 5 updates them by name.
- Any anchor drift found in Task 0 Step 1 is recorded here with the new
  line numbers before Task 1 starts.
- r1 B1 note for Task 0: also re-verify the V36 tail pins
  (`connection.rs:4275`, `:8861`, `:8989`) and that V37 is still the next
  free version at the implementation base.
