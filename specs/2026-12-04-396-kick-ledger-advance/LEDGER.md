# LEDGER — #396 watcher-lane kick ledger advance

Two disciplines: (1) log every paid dispatch the moment it returns; (2) log
every controller-side verification with its evidence.

| # | When (ET) | What | Spend | Result |
|---|---|---|---|---|
| 0 | 12-04 19:35-20:00 | Controller recon: issues, rulings, code reads (no agents) | $0 | Ground truth pinned; see spec cites |
| 1 | 12-04 20:0x | Spec + draft PR #439 (controller-authored) | $0 | PR open, gates held |
| 2 | 12-04 20:44 | Plan-review round 1, Opus rail (opus-review --doc, cap $1.00) | $0.6374 | REQUEST CHANGES: M1 any-Ok-implies-success wrong (skip paths); M2 no wiring test; M3 full-scan cost claim false; M4 crash window understated; m1-m6 |
| 3 | 12-04 20:44 | Plan-review round 1, GLM rail (delegate child, watched) | (GLM) | REQUEST CHANGES: F1 orphan worker-lane test; F2 weak D2 pin; F6 missing e2e gate; minors (stub-first RED, byte-identical wording, T5.2 driver) |
| 4 | 12-04 20:5x | Controller verification of load-bearing round-1 claims | $0 | All confirmed live: skip-path Ok exits (mod.rs:322/334/345/352/441; synthesis.rs:2006/2130); is_doc_clean :256; watermark gate short-circuit :1769-1786; no pipeline.rs arm tests; PipelineWorker harness real; no generation-stub env; flip-test ranges :4018-4142/:4144+/:4318 |
| 5 | 12-04 20:5x | T0 clippy base pre-flight, attempt 1 (fresh worktree) | $0 | FAIL exit 101 — missing gitignored sidecar resource (binaries/…mcp…gnu); NOT a lint result |
| 6 | 12-04 20:5x-21:1x | T0 clippy base pre-flight, 4 attempts — RESOLVED | $0 | a1: missing gitignored sidecar resource (fixed: `touch` placeholder, build.yml:196). a2: controller flag error. a3: missing `--features test-utils`. **a4 (canonical CI command, ci.yml:102): CLEAN, exit 0, 1m25s.** T0 verdict: base is `-D warnings`-clean; T4 gate is strict |
| 7 | 12-04 21:0x | Spec rev 2 + plan rev 2 committed (fold: watermark-governed D1/D2, D5 kick-side self-heal, filtered select, worker-level test, corrected gates/ranges, ROADMAP done-mark task, WIP-commit fallback) | $0 | round-2 review next |
| 8 | 12-04 21:1x | Plan-review round 2, Opus rail (opus-review --doc, cap $1.00) | $0.6025 | REQUEST CHANGES: M1 active_model source unspecified; M2 D5 check-then-write race remains + self-heal claim has no mechanism (create_new append-only); m1-m4 (cites, wiring-test seeding, stale-hash edge) |
| 9 | 12-04 21:1x | Plan-review round 2, GLM rail (delegate child, watched) | (GLM) | APPROVE WITH NITS: N1 model threading (= Opus M1); N2 missing-doc-row must degrade to queued_watcher never Err; N3 healing wording (= Opus M2). Rev-2 fold verified exerciseable |
| 10 | 12-04 21:2x | Controller verification of round-2 cites | $0 | active_generation_model synthesis.rs:276/:303-306 deterministic fallback; create_new(true) :1185-1190; lock-holding test :4446; all confirmed |
| 11 | 12-04 21:2x | Spec rev 3 + plan rev 3 committed (atomic D5, active_model param, degrade-not-Err, corrected cites, hardened wiring test) | $0 | round-3 convergence check next |
| 12 | 12-04 21:3x | Plan-review round 3, Opus rail (opus-review --doc, cap $0.80) | $0.5398 | REQUEST CHANGES: M1 plan omits spec-required tests (§7.4, §7.5×4); M2 INSERT…SELECT breaks fallback rule + canonical-key misses symlinked rows; m1 root-None skip; m2 one let-binding; m3 spec cites stale (:4436); m4 pick commit strategy |
| 13 | 12-04 21:3x | ~~Plan-review round 3, GLM rail~~ VOID | $0 (zai) | **VOID — Tier-2 GLM review tier is SUSPENDED (Kurt 2026-10-28, conserve zai plan; controller error dispatching it).** Not a ladder rung. (Its content had corroborated Opus M2; no fold relied on GLM-only findings) |
| 14 | 12-04 21:4x | Spec rev 4 + plan rev 4 committed (D5 = BEGIN IMMEDIATE + Rust read + always-write; T2 test-first; let-binding; root-None skip; cites; own-commit decision) | $0 | round-4 convergence check next |
| 15 | 12-04 21:5x | Plan-review round 4, Opus rail (opus-review --doc, cap $0.60) | $0.4392 | REQUEST CHANGES: M1 model/doc_key bindings don't exist at the D5 site (post-return, gate-owned) → hoist; M2 key-form ambiguity → any-matching-row probe via deposit_root_forms→deposit_doc_key_forms; m1 BEGIN-busy fallback; m2 second stale comment db/wisdom.rs:1396-1397; m3 binding placement |
| 16 | ~~12-04 21:5x~~ | ~~Plan-review round 4, GLM rail~~ VOID | $0 (zai) | VOID — suspended tier; see row 13 |
| 17 | 12-04 22:0x | Spec rev 5 + plan rev 5 committed (hoist, any-row probe, two-tier busy fallback, inline, both stale comments, placement) | $0 | round-5 convergence check next |
| 18 | 12-04 22:1x | Plan-review round 5, Opus rail ONLY (opus-review --doc, cap $0.50; GLM tier suspended) | $0.3732 | REQUEST CHANGES: M1 hoisting the fallible key derivation changes contention-path behavior (early Err vs queued_watcher) → hoist only model + root forms, D5 derives keys in-branch with degrade; m1 legacy-row clean reads → §9 known gap; m2 T3 joins wiring commit; m3 budget from constants :600-601 |
| 19 | 12-04 22:2x | Spec rev 6 + plan rev 6 committed (narrowed hoist, in-branch derivation + degrade, uncanonicalizable-root test, constants-derived budget, commit grouping, §9 legacy-row gap) | $0 | round-6 convergence check (Opus-only) next |
| 20 | 12-04 22:2x | Plan-review round 6, Opus rail ONLY (opus-review --doc, cap $0.40) | $0.3590 | REQUEST CHANGES: M1 stored-vs-stored probe fooled by overwritten deposit (failure arm can't repair ingested rows) → hash bytes on disk; M2 never-Err overpromises (DB open + final write still Err) → scope the rule; m1 stale plan header; m2 :783 deleted + root forms in-branch; m3 ~15s serial test budget; m4 verify remaining cites |
| 21 | 12-04 22:3x | Spec rev 7 + plan rev 7 committed (disk-hash probe; edges RETIRED; never-Err scoped; header refreshed; runtime note; cite verification step) | $0 | round-7 convergence check (Opus-only) next |
| 22 | 12-04 22:4x | Plan-review round 7, Opus rail ONLY (opus-review --doc, cap $0.35; review stopped at plan L120, follow-up owed) | $0.3164 | REQUEST CHANGES: M1 hash function unnamed (is_doc_clean = strict equality; wrong digest silently no-ops D5) → name hash_bytes (pipeline/mod.rs:943); m1 worker wrapper still stored-vs-stored → symmetry switch; m2 per-case tempdirs (libtest parallel); m3 shadowing grep; nit wording |
| 23 | 12-04 22:5x | Spec rev 8 + plan rev 8 committed (hash_bytes named; worker-side symmetry; per-case tempdirs; shadowing grep; header) | $0 | round-8 convergence check (Opus-only, FULL plan pass) next |
| 24 | 12-04 23:0x | Plan-review round 8, Opus rail ONLY (opus-review --doc, cap $0.60, FULL pass w/ pipeline context) | $0.4874 | REQUEST CHANGES: MAJOR-1 KICK_SERIAL (:608) serializes all kick calls — parallel lock-held claim false, 7×2.5s; → extract standalone probe+write fn + 1 lock-held case. MINOR-1 hoist unneeded (branch always returns); MINOR-2 D5 gate/exemption question → no gate, supersession gap documented; MINOR-3 hasher cite → hasher.rs:3 |
| 25 | 12-04 23:1x | Spec rev 9 + plan rev 9 committed (standalone probe+write fn; 1 lock-held case; no hoist; no-gate adjudication; cites) | $0 | round-9 convergence check (Opus-only, full pass) next |
| 26 | 12-04 23:2x | Plan-review round 9, Opus rail ONLY (opus-review --doc, cap $0.60) | $0.4186 | **APPROVE WITH NITS — CONVERGED.** No BLOCKER, no MAJOR. 6 nits folded (rev 10): lane asymmetry documented in §9; wiring-test proof via no-provider config; symbolic budget + sleep-count; binding position between :336-:337; cite :4445; header paren |
| 27 | 12-04 23:3x | Spec rev 10 + plan rev 10 committed — PLAN CONVERGED under Tier-3 Opus (9 rounds, Opus spend ≈ $3.90) | $0 | Dispatch implementer (Claude Code print-mode Sonnet, watched) |
| 32 | 12-05 01:0x | Review ladder T1.5+T3 CONCLUDED: SOR unavailable (Jev 401, flagged to Kurt for key reissue; non-binding); rung1 haiku-high RC (2 MAJOR test gaps) → fix cce00bf0 → full-scope re-run minors → assertion fix; rung2 sonnet-xhigh APPROVE WITH NITS ($0.3502) → fix 38d059a3; rung3 haiku-max RC (Cargo.lock MAJOR VOIDED with three-dot receipt — two-dot artifact, sonnet diagnosed same; probe-error stderr minor folded) | ≈$0.08 | tier 1.5 concluded |
| 33 | 12-05 01:1x | **T3 Opus full-range review: APPROVE WITH NITS ($0.7881).** No BLOCKER/MAJOR in code. Nits folded: stale rev-6 spec paragraph deleted; integration-gate results recorded (pipeline 8/8, pipeline_config 2/2, librarian_evidence_e2e 1/1, mcp_write_integration 17/17, all w/ test-utils); derivation-failure stderr note added (code); hasher cite by-name; plan header rev 10 | $0.7881 | lane total Opus ≈ $4.69; two-machine benchmark + T6 closeout next |
| 28 | 12-04 23:5x | Implementer dispatch #1 FAILED to start (claude CLI: variadic --allowedTools swallowed the prompt positional; IMPL_EXIT=0 but nothing ran). Lesson: pass the prompt on STDIN | $0 | Re-dispatch #2 with stdin |
| 29 | 12-04 23:58 | Implementer run 2 (Sonnet low, stdin prompt, watched) | (Anthropic) | DONE: 3 commits (58eef4d4 T1 helper+tests, bda029c9 D5 function, d69e42af wiring+docs); 5 tests RED→GREEN; failure-flip contract untouched; escalations: wisdom.rs comment not in spec §6 (controller applied it — plan T3 sanctioned), stray 40G target/ from controller's clippy runs (removed after lsof), 5 lib-test failures ( controller-verified PRE-EXISTING at base: identical set, 2266 passed/5 failed at 9e07a07b) |
| 30 | 12-05 00:1x | Controller: wisdom.rs:1396-1397 comment fix committed; base-suite classification via detached worktree (2 false starts: worktree-add outside repo, missing sidecar placeholder — both fixed); kanban 2 collision (its CARGO_TARGET_DIR pointed at my target/) → board-coordinated, drained, killed orphan, REMOVED 41G target (kv-work 75G free) | $0 | T4 gates dispatched |
| 31 | 12-05 00:4x | T4 gates, attempt 1: clippy canonical CLEAN (9m59s); lib suite 2272 passed / 4 failed — SAME pre-existing set (one flake passed this run, confirming flake not regression). Integration run broke: gate command omitted --features test-utils for --test targets (E0432 helpers/mod.rs) — plan §Environment-facts + spec §7.7 corrected; attempt 2 in flight | $0 | integration targets pending |

**CONTROLLER CORRECTION (2026-12-04 ~22:05, Kurt flag):** the Tier-2 GLM
review tier has been SUSPENDED since 2026-10-28 (Kurt, conserve zai plan
usage; `immutable-source-files/agents/services/zai-coding-plan-policy.md`,
INDEX 2026-10-28 row). All GLM review-rail dispatches today (rounds 1-4
plus the stopped round-5 child) were controller error — zai spend on
review. Their verdicts are NOT ladder rungs. Convergence for this plan is
governed by the Opus rail alone (rounds 1-5), which is the sanctioned
binding reviewer under the ruling; SoR + T1.5 Haiku rungs remain sanctioned
(Anthropic, not zai) for the code diff after implementation. Lesson for the
session record: the suspension covers REVIEW, not just implementation —
check the zai plan policy before any GLM dispatch, including rails I
invent beyond the standard ladder.

## Working notes

- (fill as tasks run)
