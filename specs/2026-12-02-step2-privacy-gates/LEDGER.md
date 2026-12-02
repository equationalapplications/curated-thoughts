# LEDGER — Step 2 privacy gates lane (PR #434)

## Status board

| Task | State | Commit | Notes |
|---|---|---|---|
| Spec rev 1 (kickoff) | done | `582c7095` | Draft → owner review |
| Spec rev 2 (owner conditions 1–4 folded) | done | `f19bc081` | Status → Reviewed |
| Plan rev 1 | done | `1986c9db` | Opus r1: REQUEST CHANGES ($0.85) |
| Plan rev 2 (13 findings folded) | done | `77e4b00f` | Dispositions: `plan-review-r1-dispositions.md` |
| Opus delta round 2 | done | — | REQUEST CHANGES ($0.71): 1 regression, 2 minors, 1 spec-deviation |
| Plan rev 3 (r2 findings 1-4 folded; §6.4 seam test restored) | done | (this commit) | Dispositions: `plan-review-r2-dispositions.md` |
| Opus delta round 3 | done | — | REQUEST CHANGES ($0.58): seam-test compile/isolation, 1 leftover |
| Plan rev 4 (r3 findings folded: runtime-generic seam, env isolation) | done | (this commit) | Dispositions: `plan-review-r3-dispositions.md` |
| Opus delta round 4 | done | — | REQUEST CHANGES ($0.61): BLOCKER real-keyring-token deletion + test-mechanics majors |
| Plan rev 5 (r4 findings folded: injected token store, sync-guarded test, local states, pub result) | done | (this commit) | Dispositions: `plan-review-r4-dispositions.md` |
| Opus delta round 5 (FINAL) | done | — | REQUEST CHANGES ($0.53): 3 mechanical (bridge-state visibility, token-store threading ×2 uses, mode assert type) |
| Plan rev 6 (r5 findings folded — all 5 rounds' findings closed) | done | (this commit) | Dispositions: `plan-review-r5-dispositions.md`. Cycle: 5 rounds, $3.28/$8 |
| Confirmation delta round 6 | done | — | **APPROVE WITH NITS** ($0.45, opus medium, turns=10): 1 minor (caller-list wording regression in changed text), 1 optional nit (declined), 5.3 reminder fold. Dispositions: `plan-review-r6-dispositions.md`. Cycle closed: 6 rounds, $3.73/$8 |
| Plan rev 7 (r6 folds: :512/:5562 pass keyring, :5380 forwards injected store) | done | (this commit) | Plan APPROVED — dispatch T1→T5 next |
| T1 #397 readiness refactor | pending | — | |
| T2 #363 build gate | pending | — | plan Task 2 |
| T3 #363 set_privacy_mode transitions | pending | — | plan Task 3 |
| T4 #363 generate_text gate | pending | — | plan Task 4 |
| Lane verification + independent review | pending | — | plan Task 5 |

## Authority chain

- Spec: owner-approved conditional, 2026-12-02 (Discord msgs
  `1577804297901580451` + `1577804306399100940`). Conditions folded in rev 2.
- Plan → implementation: owner directive in the same ruling — "proceed to
  plan -> implementation under your announced spend caps". This explicitly
  authorizes implementation without a separate plan-approval stop; the
  internal Opus plan-review cycle (Nov 19 2026 directive) still runs to
  convergence before the first implementer dispatch.
- Merge: HELD for Kurt.

## Spend caps (announced before each delegating step)

- Opus plan review: ≤ 3 review rounds, converge to APPROVE/nits.
- Per-task GLM implementer: 1 dispatch + ≤ 2 fix rounds.
- Independent reviewer (pre-push): 1 dispatch + ≤ 2 fix rounds.

## Ledger disciplines

1. **Every deviation from spec/plan gets a row here** — task, deviation,
   why, owner-visible or adjudicated-by-orchestrator. No silent drift.
2. **Every verification claim links real output** — command + counts +
   log path. No "tests pass" without the numbers.

## Working notes

- Baseline (2026-12-02, `c4308c50`, serial, heavy-build): lib gate
  **2126 passed / 0 failed / 2 ignored**, exit 0, 373s. Old log pruned;
  numbers are the record.
- Fresh-worktree prereqs already done in `/mnt/kv-work/ct-step2-privacy`:
  sidecar placeholder binary + `pnpm install`. Redo only if worktree is
  rebuilt.
- Machine is shared (sibling lanes #414, #425): every cargo run through
  `heavy-build` flock; `-j 2 -- --test-threads=1` for the lib gate.
- Verified facts for implementers live in spec §2/§4 (file:line pins) —
  dispatch briefs should point at the spec, not re-derive.
