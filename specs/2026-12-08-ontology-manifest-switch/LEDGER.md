---
status: implemented
date: 2026-12-09
lane: issue #451 (ontology-manifest switch), kanban card t_dcdfffda, CT kanban 2
spec: specs/2026-12-08-ontology-manifest-switch/spec.md (Reviewed 2026-12-09)
---

# LEDGER — ontology-manifest switch spec lane

What's in flight: IMPLEMENTED — PR #485 merged 2026-12-10 as 38a6efd5
(owner merge). Spec Reviewed; plan v1 + LEDGER owner-signed-off
(2026-12-09, msg 1580249338058383571); D2 tracking issue filed
(expo-llm-wiki#535). PR #477 MERGED 2026-12-09 (7c971a4a) — the parked
gate LIFTED and the implementation lane ran (see I1 below).

## Checklist

- [x] T-0: card claimed, lane boundaries confirmed (docs-only, scratch, no
      cargo, no heavy-build.owner) — kanban comment 2026-12-09.
- [x] T-0.1: issue #451 re-read; issue-vs-main delta verified (Q6 fold
      landed on main; direction 2 satisfied; D1/D2 remain) — evidence in
      spec §3, anchors at `da11f93c`.
- [x] T-0.2: code re-read at current main; all spec anchors verified by
      direct read (wiki.ts, wikiAdapter.ts, commit.rs, kind_retag.rs,
      bundle_apply.rs, restore_sync.rs, lib.rs).
- [x] S1: spec.md drafted at Draft (2026-12-09).
- [x] S2: plan.md v0 drafted (contingent, marked as such).
- [x] R1: owner ruling Q1 — emit parity events (msg 1580248228807450656).
- [x] R2: owner ruling Q2 — engine lane for edge restoration (same msg).
- [x] R3: owner ruling Q3 — edge deletes stay local-only (same msg).
- [x] S3: spec amended per rulings (carry-contract pin §4.1, engine lane
      + tracking-issue requirement §4.2); flipped Draft → Reviewed.
- [x] P0: plan.md re-anchored to v1-final (T1–T6; D2 tracking issue = T5).
- [x] P1: owner plan sign-off (msg 1580249338058383571, 2026-12-09).
- [x] I0: D2 engine-lane tracking issue FILED — expo-llm-wiki#535 (OPEN,
      verified read-back 2026-12-09); number pinned in spec §4.2 and plan T5.
- [x] I1: implementation lane EXECUTED 2026-12-09 evening (gate lifted:
      PR #477 MERGED 7c971a4a 23:07Z) — T1 scratch repro PASS, T2 Rust
      command `wiki_clear_tier_typed_data` (tier_switch_clear.rs) with 9
      unit tests, T3 frontend rewired (vitest green), T4 reviewed (NO
      compensating event needed), T6 gates green. Implementation PR
      **curated-thoughts#485** opened `--draft` (MERGEABLE);
      `gh pr ready` + `--merge` HELD for owner word. T4's original
      "no compensating event needed" verdict was CORRECTED in review
      (see the T4 section below): backfill re-typing does NOT replicate
      — RULED Q4 (C) engine lane w/ (A) interim, spec Errata E1. Review
      ladder: T1.5
      (3 rungs) + T3 opus + T4 fable converged; folds pushed through
      the T4-M1/M2 round (head 18c82f49). FULL T6 GATE SUITE GREEN ON THE
      COMMITTED HEAD: fmt 0, clippy src-tauri 0 (--deny warnings), clippy
      tools 0, all-targets suite 0 (2420 lib + all integration binaries
      incl. edge_writer_gate), frontend 714/714. Ladder CLOSED — T1.5
      (3 rungs) + T3 opus + T4 fable, all findings adjudicated and folded;
      spend $3.85 of ceilings $1.50+$2.50+$6.00.
- [x] I2: spec folder archived in-tree WITH PR #485
      (specs/2026-12-08-ontology-manifest-switch/, Status stays Reviewed in
      the archive); post-merge `Status → Implemented (<merge_sha>)` flip is
      orchestrator-tracked follow-through. Flake follow-up filed:
      curated-thoughts#486 (EphemeralDisclosureModal focus flake, 2/4
      full-suite runs, isolation x3 green, untouched by this lane).

## Working notes

- Lane boundary this session: strictly docs-only; no `.rs` edits, no cargo
  or pnpm runs, no worktree/branch, no heavy-build.owner claim. The
  eventual implementation re-derives every anchor by symbol name.
- The issue body's line anchors (e78a7257) are stale; current-main anchors
  live in spec §2 and are re-derived at implementation time.
- Carry-contract pin: payloads carry `okf_type` explicit-null and replay
  stored `last_accessed_at`/`access_count`/`stale_after_raw`/`okf_extra`
  (#458/#459 contract) — spec §4.1, plan T2.
- Engine work (Q2) needs the 14-day npm maturity gate and its own lane;
  tracking issue = plan T5.

## T4 verdict (recorded per plan T4, 2026-12-09 evening)

CORRECTED per T1.5 rung 2 (the original verdict rested on a false
premise): the engine's backfill re-typing (`entryRepo.updateOkfType`,
core-llm-wiki dist :1609-1616) is a bare UPDATE — it does NOT emit
outbox events and does not bump updated_at. Verified facts that still
hold: (1) the rollback reclassifies from the just-cleared state and
never un-clears, so emitted clear events match post-rollback local
state; (2) in-command failure is all-or-nothing (single BEGIN IMMEDIATE
tx; outbox pushed inside the same tx). OPEN QUESTION surfaced to the
owner — RULED Q4 (C) engine lane w/ (A) interim): after ANY successful
backfill (forward or
rollback), re-typed rows exist only locally — peers apply the clears
and stay untyped until their own local backfill runs. Options: (A)
accept as the Q1 posture and correct the spec text; (B) CT emits
re-typed rows post-backfill (broadcasts manifest-A types to peers whose
manifests are machine-local — possibly wrong); (C) route re-typing
emission to the D2 engine lane (expo-llm-wiki#535).

## OWNER RULINGS RECORDED (Kurt, 2026-12-09 evening, Discord msg 1580411241766199329)

- **E1/Q4 → (C):** re-typing outbox propagation routed to the D2 engine
  lane (expo-llm-wiki#535 — must add emission on `updateOkfType`);
  (A) peers re-type on their own schedule is the ACCEPTED INTERIM posture;
  CT emits no re-typed rows. Spec §4.1/§5/§9 amended.
- **E3/Q5 → parity KEPT:** tombstones stay in the clear's scope —
  `undeny_fact_at` (`queue.rs:1056`) resurrects tombstones across
  replicas, so a filter would wake restored rows with stale typed data;
  changed-rows-only emission means already-untyped tombstones create no
  churn. No code change (current behavior IS the ruling). Spec §5/§10
  amended.

## T1.5 rung-3 addendum (2026-12-09 evening)

Two-transaction gap DOCUMENTED (rung-3 MINOR, pre-existing pattern): the
typed-data clear (Rust command, emits) and the entity-wide edge delete
(frontend raw SQL, local-only) are separate transactions. If the DELETE
fails after the command commits, the rollback backfill re-types rows
while stale edges remain — local-graph-only inconsistency (edges do not
replicate, Q3). DISPOSITION (3-3 cycle 1): the rollback-order half was
FIXED in code (M1 fold — the tier registers in `clearedTiers` BEFORE the
delete, so the rollback reaches it); the two-transaction shape stays
documented-as-accepted (E2, not owner-ruled — damage is local-graph-only).

## Q5 OPEN ITEM (3-3 cycle 1, untraced — spec §5 records it; §10 E3
## cross-references it)

A CONCURRENT undeny on a peer racing this lane's fresher switch-clear
token could re-tombstone a resurrected row IF the peer apply is
last-writer-wins on `updated_at`. The apply-side LWW behavior was NOT
traced in this lane; open item for a focused apply-path trace. Not a
blocker: Q5's resurrection rationale dominates the filter decision
either way, and the engine's backfill recheck cooldown is not permanent
(cycle 2 verified), so peers can re-type either way.
