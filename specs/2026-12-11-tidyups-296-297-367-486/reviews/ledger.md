# Review ledger — PR #492 (lane/296-297-367-486-tidyups)

Merged 2026-12-12 19:23:52Z, merge commit `aeea108c`. Durable receipts
for the review receipts that lived in the transient in-flight LEDGER.md
(deleted pre-merge per owner ruling) plus the 3-3 cycle records. Full
per-task run transcripts stayed in the lane scaffold (jsonl, not
archived); the markdown findings and paid-tier verdicts are archived
here.

## Baseline (T0)

GREEN 8/8 legs on base tree `279a6dba`: lib 2,434 passed / 0 failed;
tools; clippy ×2; tsc; vitest 106 files / 715+1sk.

## Per-task implementation reviews (opus, independent, 7 of 8 tasks)

All VERDICT APPROVE. T6 was controller-direct (no code surface, no
per-task review). Costs and NIT discharges:

- T1 $0.36 — 2 plan-level NITs, no change requested (`t1-review.md`)
- T2 $0.33 — 2 NITs noted (`t2-review.md`)
- T3 $0.47 — NITs 1-2 discharged by commit `7efaf838` (`t3-review.md`)
- T4 $0.45 — 2 rustfmt-only NITs (`t4-review.md`)
- T5 $0.41 — NIT 1 discharged by commit `1ed79a25` (`t5-review.md`)
- T7 $0.32 — 1 comment-stacking NIT noted (`t7-review.md`)
- T8 $0.34 — NIT 1 discharged by commit `14b33de3` (`t8-review.md`)

## Whole-branch Opus review (T3 cycle 1)

APPROVE, $1.03, 3 doc-precision NITs — all discharged (areas §20
anchors verified post-merge; REARM_MIN_GAPS noted-no-change; ROADMAP
#296 wording fixed in `7d7b45d8`). (`branch-opus-review.md`)

## T4 Fable cycle 1 ($4.11, 48 turns, head `7d7b45d8`)

REQUEST CHANGES — "code is sound with no blockers." M1 (restore
plan/LEDGER) REJECTED by owner ruling (verbatim in spec §9 Errata;
AGENTS.md lifecycle line corrected post-merge). m1/m4 fixed in fold
commit `fd613051`; m3 deferred to ROADMAP "Outside the steps"; m7 errata
count fixed; m2/m5/m6 noted. (`t4-fable-c1-verdict.md`, fence:
`t4-fable-c1-fence.md`)

## CodeRabbit (CHILL profile)

Two CHANGES_REQUESTED reviews (heads `450f7539`, `7d7b45d8`), whose only
actionable finding was the same M1; both threads answered with the
owner-cited disposition and resolved. Post-merge state: APPROVED.

## T3 tail convergence cycle (opus medium, $0.96, 21 turns, head `fd613051`)

REQUEST CHANGES, "code is sound" — M1 discharged via the reviewer's own
alternative arm (single-PR owner waiver recorded in spec §9 Errata AND
the PR body); m1 accepted coverage note under the owner's
live-window-check waiver; m2 mechanism-verified no-change; m3 stale
(quoted the diff minus side); n1/n2 noted. No code changes required.
(`t3-tail-verdict.md`)

## Cycle shape and spend

T3 c1 (whole-branch Opus) → T4 c1 (Fable, folded at `fd613051`) → T3
tail (converged; adjudication record committed at `e8b0be69`). Review
spend recorded: $0.36+$0.33+$0.47+$0.45+$0.41+$0.32+$0.34+$1.03+$4.11+
$0.96 = **$9.42** across 10 paid runs (the earlier "$6.03" figure
covered only this session's three runs). CI green on `7d7b45d8`,
`fd613051` and `e8b0be69` (9/9 checks each).
