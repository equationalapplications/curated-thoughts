# LEDGER — tidyups-296-297-367-486 (PR #492)

Transient scaffolding; deleted by the cleanup commit before `gh pr ready`
(pr-spec-driven step 11). Controller: Tessera (CT kanban 1). Branch:
`lane/296-297-367-486-tidyups`. Spec: `spec.md` (Reviewed v1, 3299e96d).
Plan: `plan.md` (v1, T0-T10 + T8b).

## Baseline (base tree 279a6dba, docs-only vs 16562d2c)

- prereqs: pnpm install RC=0 (3.4s), pnpm build RC=0 (2.4s), dist/index.html
  OK, sidecar stub created.
- BASE_FMT_CHECK_ROOT_RC=0; BASE_FMT_CHECK_TAURI_RC=0.
- BASE_LIB_TAURI_RC=0 — **2434 passed / 0 failed / 2 ignored** (318.19s).
- BASE_TOOLS_FULL_RC=0.
- Floor breach (26707M) killed the chain before clippy: shared cache had
  grown 26G→59G (40G hashed test executables in debug/deps + 7.9G
  debug/incremental; root cause: profile-debug exports omitted from the
  first baseline script). Pruned per the owner's standing directive
  (deps executables + incremental; rlibs/rmeta/fingerprints preserved);
  drive 67G free, write probe OK; kanban announcement posted (00:50 EST).
  All subsequent gate scripts carry CARGO_PROFILE_DEV_DEBUG=0 +
  CARGO_PROFILE_TEST_DEBUG=0.
- clippy legs + tsc + vitest: BASE_CLIPPY_TAURI_RC=0,
  BASE_CLIPPY_TOOLS_RC=0, BASE_TSC_RC=0, BASE_VITEST_RC=0 — vitest
  baseline **106 files / 715 passed + 1 skipped**. Baseline GREEN (8/8
  legs).

## Run record

- 2026-12-12 T1 ACCEPTED. Commit 2cb5a1f5 (test +33/-0, index.css +1/-1,
  byte-exact vs plan T1). Controller gates: targeted vitest 19 passed,
  a11y 8 passed. Independent review session (Opus, $0.36):
  VERDICT APPROVE, 2 NITs (plan-level design notes, no change requested),
  findings at task-T1-review-findings.md. Visual check deferred to
  controller/owner (plan T1) — pending.

- 2026-12-12 T2 ACCEPTED. Commit a56a47bd (4 ++--, exactly 2+2/-2 per
 file vs plan T2). Controller gates: targeted vitest 22 passed. Channel
 deviation (sanctioned): plan T2 steps 4-5 run controller-side — the
 100-run stability loop ran here (pass=100 fail=0, 807 s, 6 spinners,
 nproc=4, trap-guarded, zero survivor PIDs) and its result is written
 into spec §9 errata by docs commit (next commit). Independent review
 session (Opus, $0.33): VERDICT APPROVE, 2 NITs, findings at
 task-T2-review-findings.md. Root cause of the blocked mkdir+echo in
 the child run: compound-command grant shape — child adapted via Write
 tool; briefs should pre-split any compound setup commands.

- 2026-12-12 T4 ACCEPTED. Commit b4599c6d (cmds.rs 22+/2- inside
  :2713-2790, tests 47+). Split-channel RED/GREEN: controller RED
  (malformed test FAILED as predicted, EXIT=101), child phase 2 (lenient
  block, fmt, region; $0.32 across both passes), controller GREEN (7
  passed / 0 failed). Independent review (Opus, $0.45): VERDICT APPROVE,
  2 NITs (rustfmt wrapping only; stderr diagnostics on degraded sibling
  blocks noted-for-completeness — spec §3.4 records the missing-file
  change explicitly). Findings at task-T4-review-findings.md.

- 2026-12-12 T7 ACCEPTED. Commit 75076f16 (3 pinning tests + 4 site
  comments, 46 insertions, zero behavior change). Controller GREEN: 5
  passed (3 new by name + 2 existing checkout_root tests). Independent
  review (Opus, $0.32): VERDICT APPROVE, 1 NIT (comment stacking at two
  sites — noted only). Findings at task-T7-review-findings.md.

- 2026-12-12 T5 ACCEPTED. Commit ea4e1cc8 (areas_rename.rs 279+/113-,
  seam split per plan table; public signature kept; BATCH_PURGE_CHUNK
  reused, no second constant). Split-channel RED (too many SQL
  variables, EXIT=101 — 20 passed/1 failed) / phase-2 resume ($0.32+)
  / GREEN (focused 23 passed / 0 failed, all 3 new tests by name).
  Independent review (Opus, $0.41): VERDICT APPROVE, 3 NITs — NIT 1
  (weak dedup assertions) discharged by controller commit 1ed79a25
  (full no-double-capture pin: 3 renamed rows + 3 outbox Updates;
  focused gate 23 passed re-run); NITs 2-3 noted-for-completeness.
  Findings at task-T5-review-findings.md.

- 2026-12-12 T6 ACCEPTED. Commit 21d44729 (areas spec §9.2 signature
  amended + inserted sentence + new §20 Errata; wisdom_match.rs two doc
  lines → one). Child self-committed/pushed ($0.19). Controller verify:
  all five plan-T6 checks pass (status line unchanged, candidate lines
  removed, doc line above pub fn band_predicate_where). Docs-only task;
  no gates per plan.

- 2026-12-12 T8 ACCEPTED. Commit 32876de5 (refusal block in
  wisdom_deposit_cmd after require_yes, hunk anchor :901 inside the body
  region; + new test file with 3 refusal pins). Split-channel RED (3
  failed, EXIT=101) / phase-2 resume / GREEN (3 passed, EXIT=0) — clap
  passes empty/padded args through, the body refuses them (plan's T8
  risk note resolved empirically). Independent review (Opus, $0.34):
  VERDICT APPROVE, 2 NITs — NIT 1 (trailing-space case untested) NOTE:
  discharged by controller commit 14b33de3 (focused gate 4 passed); NIT
  2 (no positive control) out of plan scope, recorded not built (the
  guard never rebinds, clean values reach absolute unchanged — reviewer
  verified by reading). Findings at task-T8-review-findings.md.

- 2026-12-12 T8b ACCEPTED (controller-direct per owner ruling — no child,
  no extra review round). Commit 713f59b2 (gate_drops derived via
  usize::from(gate_dropped_committed == 0) + relabeled print, 8+/3-).
  GREEN: EXIT=0, 3 passed, print exactly
  `candidate-gate drops: 1 (derived: bait committed 0 rows)`.
  PLAN DEFECT D8 (execution-time): plan T8b's verify command omitted
  `--features test-utils` — bare `--test areas_write_path` fails E0432
  on the gated helpers (tauri::test / make_test_app); controller reran
  with the feature per the canonical core-gates form. The T10 battery's
  commands already carry the feature.

- 2026-12-12 T10 COMPLETE: all 16 battery legs RC=0 (details in spec §9
  errata). Commit pending: WI-B full-suite result recorded in spec §9.
  Files-diff matches spec §4 exactly (21 files). Whole-branch review
  queued next.

- 2026-12-12 T9 ACCEPTED. Commit 0f95c911 (ROADMAP two Outside-steps
  bullets + three done lines dated 2026-12-14 + two #465 corrections;
  working-memory status line, one physical line). Controller verify: all
  six plan checks pass (count=2, numstat 1/1, stale phrase 0, push
  readback clean). Merge day 2026-12-14 to be confirmed with the owner
  before gh pr ready.

- 2026-12-12 T3 ACCEPTED (code, gates, review). Review (Opus, $0.47):
  VERDICT APPROVE, 4 NITs — NITs 1-2 (weak schedule pins) discharged by
  controller test hardening commit 7efaf838 (gap-table test +
  last-attempt edge; focused gate 31 passed / 0 failed); NITs 3-4 are
  manual-check guidance (single errors.log line on the early-Err path;
  no-vault-configured still spends all five attempts — bounded, noted).
  Remaining T3 item: controller manual lock-contention check (spec §5.2)
  — scheduled after code tasks T4-T8b, needs test vault + app launch.
 Channel note: the approval layer denies compound heavy-build commands
 from implementer sessions (4 permission_denied events in the first
 pass) — ALL heavy-build gate duty moved controller-side; the child
 resumed in-session (95c64d79) for code-only work (steps 3-9, 11 turns,
 $0.32; first pass 12 turns $0.22). RED receipt: EXIT=101 on the five
 missing symbols (t3-red-receipt.log). Controller GREEN: EXIT=0, 30
 passed / 0 failed (5 new watcher_rearm_tests + all verdict tests),
 22.59s. Region check: all hunk anchors 177/180/223/245/326 within
 126-341. fmt write+check clean. Commit 5477d399 pushed (223+/1-,
 lib.rs only). Manual lock-contention check (spec §5.2) deferred —
 controller-side, needs test vault + app launch. Independent Opus
 review dispatched (cap $4).

- 2026-12-12 lane open: owner approved spec + plan (ruling record = PR
   comment 7645299015). Approval fold commit 3299e96d: spec Reviewed/v1,
  §3.10 WI-D item 8 added (test-only derive, owner ruling; item-8 surface
  check passed — no heal/reconcile/synthesis imports), plan T8b inserted,
  T9 ROADMAP quote reduced to two bullets, E2/E3 rulings recorded in
  spec §9.

## Deviations from plan

- (none yet)

## Carry-forwards

- (none yet)
