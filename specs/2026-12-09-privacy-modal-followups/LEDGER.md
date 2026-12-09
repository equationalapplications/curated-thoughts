# LEDGER: privacy disclosure follow-ups (#463 + #464)

| # | Task | Status |
|---|------|--------|
| 1 | T1 premise verification (issues + tree reads) | ✅ done 2026-12-09 |
| 2 | T2 #463 seam + emit (best-effort resolve per r1 minor 3) | ✅ done 2026-12-09 |
| 3 | T3 #464 modal hardening + mandatory-Esc ruling | ✅ done 2026-12-09 |
| 4 | Frontend test pins (focus, in-flight, failure, Esc) | ✅ 16/16 vitest green |
| 5 | Rust seam test (persist + single emit, FakeTokenStore) | ✅ in provider_privacy_gates.rs |
| 6 | Wrapped gate chain (fmt/clippy/suites) | ⏳ attempt 3 in flight (placeholder fix) |
| 7 | T1.5 review ladder | ⏳ r1 REQUEST CHANGES (4 findings) — all folded; r2 pending |
| 8 | CI green on final head | ⏳ watch running |
| 9 | Owner word: draft→ready flip + `--merge` | ⏳ HELD (both) |
| 10 | Post-merge: status flip follow-through, cleanup, card closeout | ⏳ pending |

## Review trail

- T1.5 r1 (claude-haiku-5-5, high, cap $1.50 — cost $0.0273): REQUEST
  CHANGES — 0 BLOCKER / 2 MAJOR (spec lifecycle: pre-merge `Implemented`,
  missing plan.md + LEDGER.md) / 2 MINOR (ack reports failure after
  successful write; Esc pin couldn't catch an onEscape regression).
  All four folded in the same session; r2 runs with this verdict as
  context.
