# LEDGER — fresh-brain scheme activation (#414)

One checkbox per plan task. Evidence link per tick. "What's in flight": Tasks 1–9 of `plan.md`, serial (cargo discipline). Lane: `lane-414-fresh-brain-scheme`, worktree `/mnt/kv-work/ct-414-scheme`. Spec: Reviewed r6 (T4 gate CLOSED). Plan phase: authored 2026-12-01, pending owner approval (phase boundary).

- [x] Task 1 — `has_unstamped_entries` EXISTS probe + U15 — **b7d322dd** (only `src-tauri/src/embed_sweep.rs`; controller gates: filtered 6 passed FILTERED_EXIT=0, full lib FULL_EXIT=0 → `.superpowers/sdd/plan/logs/t1-gate-*.log`; T1.5 ladder rung1 AWN $0.004 → rung2 APPROVE $0.14 → rung3 AWN $0.005, no fix commits; findings adjudicated FP-by-plan-order/declined-with-reason — `.superpowers/sdd/plan/t15-rung*.log`)
- [x] Task 2 — `OpenActivation` + `activate_instr1_on_open` + U1–U14, U16 — **830a55f9** + fold **e02f8aae** (U10 root-skip, T1.5 rung-1 finding; +6 lines; only `src-tauri/src/embed_scheme.rs`; controller gates on amended head: filtered 14 passed FILTERED_EXIT=0, full 2061 passed FULL_EXIT=0 → `.superpowers/sdd/plan/logs/t2fold-gate-*.log`; T1.5 rung1 AWN $0.01 → rung2 AWN $0.47 → rung3 AWN $0.011, $0.50 total, dispositions: FP-by-plan-order ×2, TRADE-OFF-per-spec-rule ×2, declined-with-reason ×1 — `.superpowers/sdd/plan/t15-rung*.log`); implementer $0.54 + resume fold $0.09
- [ ] Task 3 — hook helpers + H1 split + non-host reroutes + I10 — evidence: (log `.hermes/plan1/i10.log`, commit SHA)
- [ ] Task 4 — H2 `migrate_and_activate_brain_db` (sidecar + `wisdom_ctx`) + I8 — evidence: (log `.hermes/plan1/h2-check.log`, commit SHA)
- [ ] Task 5 — H3 `ct watch` startup — evidence: (log `.hermes/plan1/h3-check.log`, commit SHA)
- [ ] Task 6 — integration tests I1–I10 + green-suite sweep — evidence: (log `.hermes/plan1/i-suite.log`, commit SHA)
- [ ] Task 7 — M2 fallout audit + fixture fixes + full serial heavy-build gates — evidence: (audit grep output + gate logs, commit SHA)
- [ ] Task 8 — `docs/config-reference.md` operator contract rewrite — evidence: (commit SHA)
- [ ] Task 9 — acceptance repro + independent review + follow-up issue + push + draft PR — evidence: (transcript path, PR number)

## Working notes

- Plan authored 2026-12-01 by Tessera (thread 1576792477128589464) from spec r6 (Reviewed). Plan review ladder CLOSED 2026-12-01: Opus r1 REQUEST CHANGES ($0.71) → r2 delta REQUEST CHANGES ($0.53, 9/10 folds CONFIRMED) → r3 delta APPROVE WITH NITS ($0.39, all folds CONFIRMED, no regressions); final nit folded controller-side → plan r4 Reviewed. Ladder spend $1.63, every rung under its $4 cap. NEXT: owner plan approval (phase boundary), then implementation via subagents.
