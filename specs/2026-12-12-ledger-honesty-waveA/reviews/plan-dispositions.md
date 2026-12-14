# Cumulative dispositions — Tier-3 plan review cycle, Wave A (PR #496)

In-repo archive note (T4 r2 m3): all verdict files live in THIS directory —
`plan-waveA-opus-plan-r1.md` (r1, $1.4086, REQUEST CHANGES, 18 findings),
`plan-waveA-opus-plan-r2.md` (r2 delta, $0.7831, REQUEST CHANGES, 4+1 nit),
`plan-waveA-opus-plan-r3.md` (r3 delta, $0.7430, REQUEST CHANGES, 1+1+1),
`plan-waveA-opus-plan-r4.md` (r4 delta, $0.3956, APPROVE WITH NITS).
The plan's reviewed working copy (`waveA-plan-review.md`, grew 1278 → 2177
lines across the folds) was NOT archived — it is a scratch review artifact;
the plan under review lives at `specs/2026-12-12-ledger-honesty-waveA/plan.md`
and every r4-required fix is receipted in LEDGER.md's r4 section.
Spec: `specs/2026-12-12-ledger-honesty-waveA/spec.md`.

## r4 dispositions (the two REQUIRED fixes, both applied)

r4 verdict: APPROVE WITH NITS — "Apply fixes 1 and 2, which are required; 3 is
optional." All three were folded controller-side (dispositions copied from
LEDGER.md's r4 section; plan commit `d3dcfb37` — T4 r3 M1: the previously
cited `4659377e` was the PRE-REBASE plan commit, unreachable from any ref
after the lane's rebases):

1. **Test (i) asserted the impossible `(Some(_), "no_ingest_host")` for
   `usable=false`** (`spawn_kick_if` returns `None` when
   `!generation_configured`, `:1391-1393`). ACTUAL FOLD (per LEDGER r4-1):
   test (i) rewritten to `kick_decision(false, false)` →
   `(true, "no_ingest_host")` — the spawn flag is TRUE; the `None` handle
   comes from `spawn_kick_if` itself.
2. **The "pure" helper wasn't pure** (`spawn_decision` called
   `spawn_kick_if` → tokio runtime; `Ctx` type wrong; `kick_label_for`
   nonexistent). ACTUAL FOLD (per LEDGER r4-2): replaced with PURE
   `kick_decision(applied_final, usable) -> (bool, &'static str)` mirroring
   the `:1683` ternary; call-site wiring inline
   (`let handle = if do_spawn { spawn_kick_if(..) } else { None }`); plain
   `#[test]`.
3. (optional, taken) **Nothing asserted the supersession site stopped
   hard-coding `"kick": "started"`** (`:2005`). ACTUAL FOLD (per LEDGER
   r4-3): Task 1 Step 6 gained the code-search check (zero
   `"kick": "started"` literals; ≥3 `kick_decision` matches).

---

## r1 (18 findings, ALL adjudicated VALID after controller grep-verification, all folded by author subagent)

B1 V37 migration+upgrade test; B2 stage guards (no-row-any-key-form +
deposit-lane-only) + 7-day on-open reaper + 2 no-stage tests; M1
apply->Result<bool> threaded to both spawn_kick_if sites + skip-when-terminal;
M2 all-key-form matching (json_each, prod-precedent wisdom_match.rs:1718) +
symlink test; M3 vault.to_path_buf() clone + apply errors BEST-EFFORT
(controller ruling); M4 gate reuses is_supersession_deposit; M5 mode check
hoisted before BOTH unknown-target branches + (a') test; M6 all 25 test bodies
full real code (automated zero-empty scan), WI-D(b) un-ignored with real
config shape, WI-E(c) cfg(test) panic seam + observable-state asserts; M7
build path OWNER-DIRECTED (Kurt msg 1581846457256910889) superseding pre-#495
AGENTS.md; M8 open_in_memory x3; m1 named-file adds; m2 missing-file
stimulus; m3 worker_panic: prefix; m4 gate scoped to deposit lanes; m5 Task 0
greps both files; m6 spec-status + ROADMAP steps (Task 6); m8 cost note.

## r2 delta (4+1 nit, ALL VALID after controller grep-verification, folded CONTROLLER-SIDE)

r2-1 test (h) reshaped to seed-level direct audit_and_seed_kick call (dispatch
refuses existing target :1579-1580; mtime-order documented), renamed
wi_a_seed_applies_staged_outcome_and_dispatcher_skips_second_kick; r2-2 test
(e) writes tmp/config.json {"vault_path":...} beside db_path
(librarian/mod.rs:190-207); r2-2b WI-D(b) config placement verified CORRECT
via env (llm_generation_configured reads get_brain_dir_inner()/CURATED_BRAIN_DIR)
+ clarifying comment; r2-3 WI-E(c) pending seed 1->0 (ingest_counted
fetch_add(1) :319-321); r2-4 new Task 0 Step 3 verifies the missing-file
stimulus reaches the ingest Err arm before trusting RED (early return Ok arms
:968-999); nit m8 wording fixed (ordinary notes pay nothing).

## r3 (1 finding + 1 nit + 1 slip, ALL VALID, folded CONTROLLER-SIDE)

r3-1 Task 1 Step 5 rewritten in full — remove_file seed-failure cleanup arm
preserved (:1664-1670), kick handle bound via Option<KickHandle>
(Ok((reply, handle)) :1698/:2007), skip-and-label decision extracted into pure
spawn_decision helper + unit test (i); nit test (e) sends canonicalized vault
path (source_path_candidates strips canonical root :208-210); slip
reaper-bounds wording fixed. r3 CONFIRMED all r2 dispositions.

OWNER RULING (Kurt VanDusen, Discord msg 1581867429640806502, 2026-12-13):
r3-1(c) resolved — KICK_LABEL_APPLIED_TERMINAL = "skipped"; reply kick field
reports SPAWN action (started|no_ingest_host|skipped), row state stays in
wisdom_deposit_status, BOTH call sites route through spawn_decision. Folded
into spec §3.1 (design item 5 + test (e)) and plan (const + resolved STOP
gate). Spec committed 2f0cbd90 on the lane.
GATE ADVANCE per owner: r4 was the final plan-gate round; its APPROVE WITH
NITS closed the plan gate (implementation GO, taken after PR #495 merged and
the lane rebased onto post-#495 main).
