# Review ledger — PR #491 (lane/410-reconcile-quote-resolution)

Merged 2026-12-13T18:10:58Z, merge commit `a6ec624016ae56da0392f2accf22479e6942176f` (10/10
checks SUCCESS: rust-ubuntu, rust-macos, check, frontend, CodeQL x2, CodeRabbit,
release-config, tauri-alignment). Closes #410 + #480. Durable receipts for the
review rounds that lived in the transient in-flight LEDGER.md (deleted at
`59e7b6b7` pre-merge); markdown verdicts, dispositions and fence are archived
beside this file.

## CodeRabbit round 1 (bot, head `e04dec8e`)

9 threads, all folded in `e04dec8e`. The Major was verified against
commit.rs first: quote fallback IS on the commit-time deposit path; the
matched chunk was discarded at `QuoteMatch::One(_)`, so tier lookup saw
only dead anchors. Fix shape: `evidence_live_anchor` -> `EvidenceAnchor`
gate + `quote_chunk_deposit_tier`; plus lazy doc-scope lookup (below-
anchor probes), 6 stale split-command strings, ROADMAP/spec polish.
RED->GREEN pin: `commit_fact_add_quote_fallback_carries_deposit_tier`.

## CodeRabbit round 2 (bot, head `1516caa6`)

1 new Minor: first-quote masking — an ordinary quote resolved first hid a
deposit-classified quote behind it. Fix: `EvidenceAnchor::QuoteChunks(Vec<i64>)`
carries ALL uniquely grounded quotes; deposit tier applies if ANY grounded
match is a deposit doc. RED->GREEN pin:
`commit_fact_add_quote_fallback_deposit_tier_checks_all_quotes`.

## Tier-4 Fable cycle 1 (effort-high, full --pr, head `8281c57a`)

APPROVE-with-nits — 0 BLOCKER / 0 MAJOR / 10 MINOR. Metered **$5.3647**
(cap $8), 29 turns, session `a6bec1b9-13c8-4d38-8c7d-2ef67e236285`.
Convergence reached; per procedure the cycle stopped here (no cycle 2 for
a nit-free verdict). Fence commit `0817777e`; fold commit `8281c57a`
carried 8 of 10 minors (item 10's CSS premise was INVALID — skipped with
reason); items 4 and 5 ERRATA-dispositioned with no code change.
(`t4-fable-c1-verdict.md`, dispositions: `t4-fable-c1-dispositions.md`,
fence: `t4-fable-c1-fence.md`)

## Cycle shape and spend

CodeRabbit r1 (`e04dec8e`) -> CodeRabbit r2 (`1516caa6`) -> T4 Fable c1
(fence `0817777e`, fold `8281c57a`) -> merge `a6ec6240`. Review spend:
**$5.36** across 1 paid run (CodeRabbit rounds are the free bot tier);
final lane cumulative under the owner cap. Zero unresolved review threads
at merge (10 total, all replied + resolved; CodeRabbit APPROVED).

## Post-merge follow-ups

- Errata item 5 (quote-grounded-but-hash-dead visibility; optional auto
  re-anchor) filed as issue #494 post-freeze.
- Errata item 4 (multi-source proposal doc-id-churn re-anchor reach) is a
  deliberate spec-sanctioned scope limit (§3.2/§7) — recorded in the spec
  §Errata; no ticket.
