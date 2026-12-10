---
status: in-flight
date: 2026-12-10
lane: #474 + #487 burn-down bundle (owner-approved), kanban card t_dcdfffda, CT kanban 2
spec: specs/2026-12-10-474-487-ledger-payload/spec.md (Reviewed 2026-12-10)
---

# LEDGER — #474 + #487 burn-down lane

What's in flight: IMPLEMENTATION — spec Reviewed + plan v1 signed off
(owner msg 1580590064440836228, 2026-12-10); RED-first implementation
starting. Owner T4 pins: clean up the stale #474 comments
(wisdom_deposit.rs:378 region; check connection.rs comments only after
verifying kanban 1 is not touching connection.rs); keep the mod.rs edit to
the single module declaration.

## Checklist

- [x] T-0: card context recorded on t_dcdfffda (audit + bundle proposal
      comment, 2026-12-10); owner approved bundle #474 + #487.
- [x] T-0.1: open-issue audit for the burn-down PR — 33 open issues checked;
      zero 0-PR stale closures verified (#297/#307/#390/#367 all genuinely
      open or kanban 1's turf); #488 + #324 parked by owner ruling.
- [x] T-0.2: anchors re-derived on origin/main `bde3618c` by direct read
      (wisdom_deposit.rs, pipeline/mod.rs, connection.rs, kind_retag.rs,
      tier_switch_clear.rs); worktree created
      `/mnt/kv-work/ct-worktrees/474-487-ledger-payload`, branch
      `lane/474-487-ledger-payload`.
- [x] S1: spec.md drafted (Draft).
- [x] S2: plan.md v0 drafted (contingent, marked as such).
- [x] S3: owner spec/plan sign-off (msg 1580590064440836228, 2026-12-10);
      spec Draft → Reviewed, plan v0 → v1-signed-off.
- [ ] T1-T6: implementation per plan (not started).

## Working notes

- **Spec-level deviation from the #487 issue sketch:** the suggested
  `okf_type_override: Option<&str>` parameter is dropped; the helper reads
  `okf_type` from the row and both writers already guarantee
  column-payload parity by write order (kind_retag.rs:306-309 comment;
  tier_switch_clear NULLs the column before its push). Same invariant,
  smaller surface. Recorded here per the no-new-issues rule.
- Owner design pin: NO V36 migration — PR E already shipped the V35
  `'skipped'` widening; `failed` + true refusal text is terminal under the
  D5.3 guard and content-version-bounded re-kicks keep the cadence bounded
  (OQ-4 part 2 interaction guards inherited).
- Boundary: zero edits to commit.rs / areas_rename.rs / okf_ddl.rs /
  proposals_api.rs / tools/src/harvest.rs; read-only imports from commit.rs.
- No cargo run yet → no heavy-build.owner claim yet; claim at T5 (and any
  full-suite run), coordinated with CT kanban 1.
