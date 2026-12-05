# LEDGER — #396 watcher-lane kick ledger advance

Two disciplines: (1) log every paid dispatch the moment it returns; (2) log
every controller-side verification with its evidence.

| # | When (ET) | What | Spend | Result |
|---|---|---|---|---|
| 0 | 12-04 19:35-20:00 | Controller recon: issues, rulings, code reads (no agents) | $0 | Ground truth pinned; see spec cites |
| 1 | 12-04 20:0x | Spec + draft PR #439 (controller-authored) | $0 | PR open, gates held |
| 2 | 12-04 20:44 | Plan-review round 1, Opus rail (opus-review --doc, cap $1.00) | $0.6374 | REQUEST CHANGES: M1 any-Ok-implies-success wrong (skip paths); M2 no wiring test; M3 full-scan cost claim false; M4 crash window understated; m1-m6 |
| 3 | 12-04 20:44 | Plan-review round 1, GLM rail (delegate child, watched) | (GLM) | REQUEST CHANGES: F1 orphan worker-lane test; F2 weak D2 pin; F6 missing e2e gate; minors (stub-first RED, byte-identical wording, T5.2 driver) |
| 4 | 12-04 20:5x | Controller verification of load-bearing round-1 claims | $0 | All confirmed live: skip-path Ok exits (mod.rs:322/334/345/352/441; synthesis.rs:2006/2130); is_doc_clean :256; watermark gate short-circuit :1769-1786; no pipeline.rs arm tests; PipelineWorker harness real; no generation-stub env; flip-test ranges :4018-4142/:4144+/:4318 |
| 5 | 12-04 20:5x | T0 clippy base pre-flight, attempt 1 (fresh worktree) | $0 | FAIL exit 101 — missing gitignored sidecar resource (binaries/…mcp…gnu); NOT a lint result |
| 6 | 12-04 20:5x | T0 fix: touch placeholder (CI's own approach, build.yml:196); clippy re-run in flight | $0 | pending |
| 7 | 12-04 21:0x | Spec rev 2 + plan rev 2 committed (fold: watermark-governed D1/D2, D5 kick-side self-heal, filtered select, worker-level test, corrected gates/ranges, ROADMAP done-mark task, WIP-commit fallback) | $0 | round-2 review next |

## Working notes

- (fill as tasks run)
