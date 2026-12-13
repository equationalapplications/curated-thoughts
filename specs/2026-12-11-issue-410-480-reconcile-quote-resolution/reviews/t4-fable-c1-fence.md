# T4 Cycle-1 Fence — PR #491 (lane/410-reconcile-quote-resolution)

Reviewer: this fence governs what is SETTLED. Do not re-raise adjudicated ground; spend the round on new ground. Every receipt named here exists in the tree.

## 1. Owner rulings (verbatim-anchor summaries — binding)

- **2026-12-11, spec (commit `7466ce17`, Draft→Reviewed):** three owner rulings recorded in the combined #410+#480 spec.
- **2026-12-12, spec+plan (commit `ff55b47b`):** hash probes stay GLOBAL — doc scope feeds ONLY the quote fallback (spec §3.1 as amended, §3.2); G2 waived.
- **Ready-time cleanup (owner, 2026-12-12):** `plan.md`/`LEDGER.md` are removed from the branch BEFORE merge (done in `59e7b6b7`); durable receipts fold into `spec.md` §Errata; review receipts archive under `specs/<lane>/reviews/` post-merge.
- **Merge gate (owner):** all 10 CI checks green + CodeRabbit green + 0 unresolved review threads, then an owner `--merge` tap. The merge decision is the OWNER's, not the controller's.

## 2. Settled dispositions (do not re-litigate)

- **Plan gate (pre-implementation), Tier-3 chain:** 3 seats, converged 0 MAJOR / 0 MINOR; one drifted seat discarded for reviewing the pre-Task-1 tree. Evidence: `issuecomment-7656892750` (controller-fetched 2026-12-13).
- **Task-scoped reviews T1–T5 (5 seats):** all APPROVE. T1 verbatim matcher move (`20a082f1` receipt); T2 hash-probe-global + doc-scope SET semantics (`5b043acf`); T3 10/10 binding checks, its Minor-1 LEDGER re-anchor note fixed in `e1d082c0`; T4 0 Critical / 0 Important; T5 7/7 requirements, stale-watermark negative case verified genuinely RED-able.
- **T6/T7:** controller-verified line-by-line INSTEAD of reviewer-seated — deviation recorded in the LEDGER (removed at `59e7b6b7`; the deviation line survives in spec §Errata).
- **Whole-branch proportional rung (Tier-3):** full 63-file / 24-commit diff — 0 Critical / 0 Important / 4 Minor, all four dispositioned in `spec.md` §Errata (Minor 4 typo fixed in `f8e4cdaa`). Verdict class: SHIP-READY.
- **Gate battery (plan verification point):** clippy (both shapes) + 2,945 src-tauri + 576 tools + 718 vitest, 0 failed — recorded in LEDGER history and re-run green after every fold below.
- **CodeRabbit round 1 (9 threads incl. 1 Major):** all folded in `e04dec8e` — quote-fallback matched chunk carried into deposit-tier classification (`EvidenceAnchor`, `quote_chunk_deposit_tier`), doc-scope lookup moved below the anchor probes, 6 stale split-command strings fixed, ROADMAP/spec doc polish. RED→GREEN pinned by `commit_fact_add_quote_fallback_carries_deposit_tier`. All 9 threads replied + resolved.
- **CodeRabbit round 2 (1 new Minor: first-quote masking):** folded in `1516caa6` — `EvidenceAnchor::QuoteChunks(Vec<i64>)` carries EVERY uniquely grounded quote; classification applies the deposit tier if any grounded match is under the agent deposit directory (parity with `deposit_origin_tier`). RED→GREEN pinned by `commit_fact_add_quote_fallback_deposit_tier_checks_all_quotes`. Thread replied + resolved. Receipts: `spec.md` §Errata (round-1 + round-2 + gate receipts).
- **Known parallel-only flakes (issue #178 family, NOT regressions):** `outbox::sync_batch_tests`, `strict_embed_command_tests::search_vault_returns_exactly_the_refusal_constant`, `ct_watch_e2e`.

## 3. Commits since the last verdict (whole-branch rung + T7 battery)

- `59e7b6b7` — cleanup commit: ready-time receipts folded into spec §Errata; plan.md + LEDGER.md removed from the branch (owner's standing ready-time ruling).
- `e04dec8e` — CodeRabbit round-1 fold (Major: quote-fallback tier carry + EvidenceAnchor + lazy doc-scope lookup + split strings + docs).
- `1516caa6` — CodeRabbit round-2 fold (all-quotes tier classification).
- (This fence commit itself is docs-only.)

## 4. Live state at fence-write time (controller-verified via `gh` CLI, 2026-12-13 ~12:40 EST)

- PR #491: OPEN, not draft, MERGEABLE; reviewDecision CHANGES_REQUESTED is a STALE CodeRabbit review from the pre-fold push — all 10 review threads (9 + 1) are RESOLVED.
- Head at fence write: `1516caa6` + fence commit. CI on `1516caa6`: CodeRabbit/CodeQL/check/frontend/release-config/tauri-alignment/Analyze(js) PASS; rust-ubuntu, rust-macos, Analyze(rust) pending at fence time (full 10-check matrix runs on every push).
- CI has no Rustfmt gate failure pending: `cargo fmt --check` clean on all touched files, `cargo clippy --all-targets -- -D warnings` exit 0 on both crates (src-tauri WITH `--features test-utils,mcp-server`).

## 5. What this round is

Owner-ordered Tier-4 (Fable, effort-high) cycle 1 of max 3 in the 3-3 review cycle. FULL `--pr` review of the current head. Convergence target: an APPROVE-class verdict with zero BLOCKER/MAJOR; nits folded in the same pass are the stopping point. Foldable findings are folded by the controller with local gates re-run; anything requiring owner ground (waiver, ruling, spec-chain authority) is surfaced to the owner, not written controller-side.
