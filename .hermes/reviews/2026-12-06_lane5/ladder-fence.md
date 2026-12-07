# Lane 5 fence — settled ground for the T4 (Fable) whole-PR review of PR #450

This fence lists owner rulings and ladder-settled dispositions with receipts. The
ladder archives live on the PR branch under `.hermes/reviews/2026-12-06_lane5/`
(r1, ladder-c1..c5) — read them via the PR ref if needed. Do NOT re-raise what is
recorded here as settled; NEW findings on the same areas are welcome.

## Owner rulings (verbatim anchors)

- **Q6 AS FOLDED**: `clearTierTypedData` preserves `KIND_VOCAB` slugs on rows and
  KEEPS the entity-wide edge delete — NO selective edge retention. Edge restoration
  is issue #451, out of this lane.
- **Q7**: forgotten rows refused, NO carve-outs — refusal built from the forgotten
  arm's two event subqueries, never from `entry_not_forgotten_arm_for`.
- **Q3**: retag = metadata maintenance; the verb writes `llm_wiki_entries.okf_type`
  DIRECTLY (engine's `updateOkfType` not publicly reachable — traced); exception
  recorded in CONTRIBUTING.md under §Mechanics by rule → Rule 12 (committed in this
  PR).
- **Dedupe-before-cap**: repeated `--id` names the same row; deduped before the
  50-distinct cap (C2 D1 ACCEPT; spec Errata entry landed).
- **Exit codes**: 0 = success incl. no-op; 1 = any refusal (incl. dry run with
  refusals) and non-refusal errors via the error path (C2 D2 ACCEPT + correction;
  spec Errata entry landed).
- **Merge**: HELD for owner word. Regular `--merge` only, never squash on CT.

## Ladder-settled dispositions (all verified, receipts on the branch)

- C1 (cycle 1): T1 folds verified — `VALID_TO_ARM_CLAUSE` +
  forgotten-event-subquery constants shared (byte-identical arm text; containment
  test pins drift). Adaptation (no concat!) APPROVED.
- C2: T2+T3 APPROVE. D1–D5 accepted (dedupe; exit codes; --json per spec §A;
  fail-closed probe with all `entry_recall_arms` callers verified untouched — recall
  render identical by construction; watch e2e flake environmental). Findings 1–7
  folded in `8443162d`, verified by C3.
- C3: T4 REQUEST CHANGES → fixed in `0582c7d0` (spec-item-15 KIND_VOCAB drift guard
  REQUIRED and landed; json-arm gating; mock honesty) → APPROVED per exit condition.
- C4: T5 REQUEST CHANGES → F1–F6 folded in `cfc94063` (discriminating tier-0
  fixture w/ proven discrimination receipt; areas-payload pin; audit-failure
  RAISE(ABORT) rollback test; provider allow-list) → verified by C5.
- C5: APPROVE. T5 CLOSED. Downgrade-fixture deviation ruled ADEQUATE (ruling A).
- Opus tier: COMPLETE (r1 + C1–C5; total Opus spend ≈ $3.87).

## Commit list since spec rev 3 (`419ed327`)

`65f5567b` T1 eligibility core → `ee6b3772` C1-fold → `71f8081c` C1 archive →
`69d21018` C2-carry+RED → `6fa77e1d` T3 commit path → `4ebe7124` T2 CLI →
`e0c3ad74` fmt → `34c9fdf7` C2 archive → `8443162d` C2-fold → `99a7638a` C3 archive
→ `7d76b20f` T4 frontend → `30373a36` T6 Errata/rule-12/help → `bd4689e6` plan
deletion → review-archive commits.

## Known accepted residuals (do NOT re-raise as blocking)

- Item 12 audit-failure: FORCING test landed in C4-fold (resolved).
- Whole-tree `cargo fmt --check` RED at baseline (pre-existing drift, out of lane).
- 7 pre-existing Dependabot vulns on the default branch (out of lane).
- Known flake set (outbox sync_batch trio, strict_embed refusal, ct_watch_e2e
  parallel; serial receipts green) — environmental, out of lane.
