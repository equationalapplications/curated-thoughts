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
  All four folded (commit 9059edeb).
- T1.5 r2 (sonnet, high, cap $1.50 — cost $0.3372): REQUEST CHANGES —
  1 BLOCKER (from_slice vs &str payload) / 1 MAJOR (unused imports) —
  both already fixed in 53e50c79 while r2 was in flight; 4 MINOR: spec
  status premature + duplicated line (→ `Draft`, deduped), stale error
  alert not cleared on retry (→ cleared; the throwing-`onAcknowledged`
  misattribution is pre-existing shape shared with EphemeralDisclosureModal
  — recorded as parity debt, not fixed mid-lane), sync keyring read on
  main thread (pre-existing pattern per `get_privacy_mode` — noted only),
  ladder-ID cites in code comments (→ rationale-only comments).
- T1.5 r3: pending, on the post-r2-fold head.
