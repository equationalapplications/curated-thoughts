---
status: in-flight
date: 2026-12-09
lane: issue #451 (ontology-manifest switch), kanban card t_dcdfffda, CT kanban 2
spec: specs/2026-12-08-ontology-manifest-switch/spec.md (Reviewed 2026-12-09)
---

# LEDGER — ontology-manifest switch spec lane

What's in flight: spec Reviewed; plan v1 + LEDGER owner-signed-off
(2026-12-09, msg 1580249338058383571); D2 tracking issue filed
(expo-llm-wiki#535). Lane PARKED until PR #477 is MERGED on origin/main
(zero .rs edits, no worktree, no heavy-build.owner claim until then).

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
- [ ] I1: implementation lane — PARKED until PR #477 MERGED on origin/main
      (owner guardrails: zero .rs edits, no worktree, no heavy-build.owner
      claim until then; PR opens --draft; `gh pr ready` + `--merge` held for
      owner word; T2 verifies every cleared typed column rides explicit
      null).
- [ ] I2: archive spec folder in-tree with the implementation PR; post-merge
      `Status → Implemented (<merge_sha>)` flip is orchestrator-tracked
      follow-through.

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
