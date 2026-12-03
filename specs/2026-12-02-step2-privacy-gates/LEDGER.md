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
| T1 #397 readiness refactor | done | `a09209e1` | GLM dispatch 1/1, no fix rounds, no deviations. RED: E0425/E0432 compile (t1_red.log). GREEN: targeted 4/0; full lib **2130/0/2** (367s, warm, heavy-build). 3 files, +191/−82. Verified controller-side vs primary state. Unpushed (pre-push reviewer pending) |
| T2 #363 build gate | done | `0940c5f2` | GLM dispatch 1/1, no fix rounds. 2 deviations, both premise-verified controller-side: (1) plan's literal `unwrap_err()` needs `Debug` on `GenerationProvider` (no derive at inference/mod.rs:22) → match/panic! extraction, semantics unchanged; (2) RED as plan-acceptable E0432 compile error. GREEN: targeted 4/0; full lib **2130/0/2** (367s). 2 files, +102. Gate string `privacy-mode-strict: external generation is disabled` present (:164/:253) + `initialize_provider_headless` (:229) |
| T3 #363 set_privacy_mode transitions | done | `2f326477` | GLM dispatch 1/1, no fix rounds. Keyring safety VERIFIED controller-side in tree: test file's sole `KeyringPairingTokenStore` mention is a safety comment (uses only FakeTokenStore); keyring enters only at :4872 + :5606; inner (:5403) forwards injected store; both helper uses take it. 3 deviations all premise-verified (line shift :5562→:5606 from own inserts; unit-struct fake; +1 additive fail-closed test). Targeted 11/0 (4 T2 + 7 new incl. §6.4 seam); full lib **2131/0/2** (371s) |
| T4 #363 generate_text gate | done | `8d7dee26` | GLM dispatch 1/1, no fix rounds. 2 deviations, both premise-verified (inner gate uses is_external && !allows_external_generation — semantically identical to call_refused per plan's own Step 3 sketch; test-only PrivacyMode import). route_info NOT re-derived (only removal is the clone-under-lock move). Targeted 15/0; full lib **2132/0/2** |
| T4 fix r1 (controller-side mechanical fold) | done | `b55dd841` | clippy dead-code: gate now calls `call_refused(&guard, mode)` per plan interface, decision+route from the SAME lock snapshot; mode read moved before lock (Sidecar path pays one lenient raw-config read — traded for snapshot consistency). |
| Lane verification (gates) | done | — | Full lib **2132/0/2** (378s, heavy-build, serial). Integration battery: provider_privacy_gates 15 + provider_rollback 12 + panel_api_key 4 + areas_carrier 4, all ok. clippy --all-targets -D warnings CLEAN (run r2 after fix r1; r1 caught the dead-code). git clean; sweeps: 0 stale `llm_generation_privacy_blocked`, refusal string byte-identical ×3. Disk dip 27G→34G recovered (pruned 7G shared incremental cache; sibling cards notified). |
| Independent reviewer (pre-push) | done | — | **APPROVE WITH NITS** ($0.68/$1.50, opus medium, turns=11, session 8a138700-f72e-4059-bd85-d5c766d77225). 0 blockers/majors, 5 minors. Positively verified: keyring safety (no test path reaches `delete()`), config-path agreement, no sidecar leaks, #397 single-load, single-snapshot gate. JSON: `~/.hermes/cache/scratch/ct-step2-impl-review-r1.json` (24h prune) |
| Review fold r1 (controller-side, 1 fix round of the ≤2 cap) | done | `d7872c9f` | All 5 minors folded: (3) brain_dir fully injected into bridge-start helper (+wrapper +both callers; seam now fully injected — the r6-declined nit, re-raised by reviewer, folded); (4) test sidecar port via portpicker (no hard-coded 45999); (1,2) doc notes: startup gate's deliberate keyring-aware read + spurious-but-safe refusal window; (5) rustfmt cosmetics. First cut had `brain_dir` vs `&brain_dir` type error caught by gate r3, amended. Declined: wisdom_deposit matches! dedup (cosmetic churn, reviewer optional) |
| Lane verification FINAL (post-fold gates r4) | done | — | Full lib **2132/0/2** (365s, heavy-build, serial); integration battery 35/0 (15+12+4+4); clippy `-D warnings` clean; sweeps 0 stale symbols, refusal string byte-identical ×3; git clean. Lane implementation COMPLETE — ready-flip proposed to owner (merge HELD) |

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
