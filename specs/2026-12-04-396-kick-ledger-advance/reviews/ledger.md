# #396 review ladder ledger — 3-3 cycle closed at Tier 4 (2026-12-05)

PR #439 MERGED `378bc3e9` 2026-12-05T16:49:01Z (release 3.30.0). Per-run metered
receipts also in `~/.local/state/fable-review/ledger.jsonl` (ThinkPad).

| Leg | Model / effort | Verdict | Cost / turns | Fold commits |
|---|---|---|---|---|
| T1.5 ladder (3 rungs + 2 fix rounds; rung-3 verdict voided on two-dot Cargo.lock receipt, rerun) | haiku/sonnet/haiku | concluded | ~$0.33 | in-lane |
| T3 Opus full-range | opus | APPROVE WITH NITS | $0.7881 | `bbd1e312` et al. |
| CodeRabbit round 1 (CI gate) | coderabbitai | CHANGES_REQUESTED → APPROVED | — | `319a23c9` |
| T4 Fable cycle 1 (full) | fable high | REQUEST CHANGES (1 BLOCKER process / 6 MINOR / 10 NIT) | $3.0874 / 38t | `16cd0448` + `1cc9fa64` |
| T4 cycle 2 delta | fable high | REQUEST CHANGES (2 MAJOR / 5 MINOR) | $2.2240 / 31t | `b13a7b15` + `19cd0d6d` + `7a3a2365` |
| /code-review leg (INTENT rule 3 pairing) | claude-sonnet-5-5, effort high, depth xhigh | APPROVE WITH NITS | $0.8559 / 39t | `7a3a2365` |
| T4 cycle 3 delta (last allowed) | fable high | **APPROVE WITH NITS — 0 BLOCKER / 0 MAJOR / 4 MINOR, no code defects. CYCLE CLOSED** | $2.0190 / 28t | `d564079b` |

Ladder spend ≈ **$10.6**. CI 9/9 green on `d564079b`; CodeRabbit final APPROVED,
0 unresolved threads.

## Owner rulings

- **2026-12-05, two-machine benchmark exemption** (INTENT rule 4 dated line, added
  in `19cd0d6d`; see `owner-waiver-2026-12-05.md`): #396's brain-local post-ingest
  deposit-ledger cursor fix — zero outbox/sync wire surface, zero
  chunking/embedding/LLM-extraction hot-path impact — waived while macbook-01
  awaits #415's LaunchAgent restoration; the next routine two-machine run covers
  `main` inclusive of #396. Noted on #415 and kanban `t_49005a62`.
- Owner-call follow-up (c3 m1, non-blocking): the INTENT line's "zero hot-path
  impact" phrasing overstates (accurate: outputs unchanged; one filtered SELECT
  per synthesized file) and carries transient infra status — optional tightening
  in a later INTENT-amending PR.

## Adjudication receipts

- `t4-fable-c1-verdict.md` + `t4-fable-c1-dispositions.md` + `t4-fold-report.md`
  (implementer fold round: Sonnet print-mode, $0.53/23t)
- `t4-fable-c2-delta-verdict.md` (MAJOR-1 timing-window math error ×2 →
  deterministic busy-handler redesign; MAJOR-2 waiver grounding → INTENT amendment)
- `t4-fable-c3-delta-verdict.md` + `t4-fable-c3-dispositions.md` (closing)
- `code-review-leg.json` (the /code-review leg's full review text)

Base-run receipt for the four named env-flake failures (ddl_compat 1, outbox 3;
the 5th named, `strict_embed_command_tests::search_vault_returns_exactly_the_refusal_constant`,
passed on solo rerun): implementer log `~/.hermes/cache/scratch/ct396-fix2.log`,
cross-referenced in the lane session record
(vault `records/sessions/2026-12-05-ct-396-pr439-merged-3x3-cycle-closeout.md`).
