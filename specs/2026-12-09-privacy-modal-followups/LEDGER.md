# LEDGER: privacy disclosure follow-ups (#463 + #464)

| # | Task | Status |
|---|------|--------|
| 1 | T1 premise verification (issues + tree reads) | ✅ done 2026-12-09 |
| 2 | T2 #463 seam + emit (best-effort resolve per r1 minor 3) | ✅ done 2026-12-09 |
| 3 | T3 #464 modal hardening + mandatory-Esc decision (implementer; flagged for owner confirmation) | ✅ done 2026-12-09 |
| 4 | Frontend test pins (focus, in-flight, failure, Esc) | ✅ 22/22 across the two disclosure-modal suites + 17/17 trap suite at the fold head (8 zero-candidate a11y pins added per the CodeRabbit round; was 16/16 pre-fold) |
| 5 | Rust seam test (persist + single emit, FakeTokenStore) | ✅ integration-target receipt: `provider_privacy_gates` 20/20 at 92af4b6e incl. the resolve-failure pin (targeted run exit 0; the lib count in row 6 does not cover this file — T3 cycle-2 correction) |
| 6 | Wrapped gate chain (fmt/clippy/suites) | ✅ attempt 4 receipts at 639c7fab (fmt clean, clippy 0D, serial lib 2364/0/2, integration 4/4); ⏳ fold-head full re-run verified before merge |
| 7 | Review ladder (T1.5 × 3 + T3 Opus + CodeRabbit) | ✅ CONVERGED at T3: cycle 3 APPROVE (0B/0M), conditions folded, same-session resume returned CONDITIONS SATISFIED at 01d79ef3; status flips Reviewed as the verdict's recorded consequence |
| 8 | CI green on final head | ✅ 8/8 on 639c7fab and 88e226f1; ⏳ the FINAL fold head re-verified green before merge (88e226f1 receipts do not cover the folds) |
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
- T1.5 r3 (claude-haiku-5-5, max, cap $1.50 — cost $0.6703, turns=61):
  REQUEST CHANGES — 0 BLOCKER / 2 MAJOR (spec lifecycle flip path unstated;
  ladder composition unrecorded — both folded: lifecycle path now states
  Draft→Reviewed@convergence→Implemented@follow-through, composition +
  owner directive recorded in spec §1b and the PR body) / 8 MINOR (emit
  consumer audit → spec §1a; rustfmt reflow suspicion → to be confirmed by
  the gate run; LEDGER overstatement → rows corrected; "ruling" wording →
  implementer decisions; dangling wikilink → AGENTS.md section cite;
  ackError-reset parity → mirrored into EphemeralDisclosureModal;
  inaccurate comments → corrected). Model caveat noted by the rung: T1.5
  composition is owner-directed (spec §1b), not a substitute for the GLM+Opus
  default pair chosen by Tessera.
- CodeRabbit (2026-12-09 14:07Z, first review after the draft→ready flip,
  CHANGES_REQUESTED): 1 MINOR — focus containment while the ack is pending
  (zero-candidate branch releases Tab; disabling the focused button drops
  focus to `<body>` in real browsers). Adjudicated REAL, and worse than
  described; folded at e4084d17 with a class sweep into
  EphemeralDisclosureModal (8 new vitest pins; eslint + tsc clean; vitest
  713 passed). Thread reply posted (comment 4857943830).
- T3 Opus cycle 1 (opus, effort high, cap $1.00 — cost $0.5448, turns=6):
  REQUEST CHANGES — 0 BLOCKER / 2 MAJOR / 7 MINOR, all adjudicated REAL and
  folded: MAJOR 1 (Reviewed flip not backed by an approving rung; code
  landed after the flip) → status reverted to Draft, lifecycle text
  corrected, re-flip gated on an approving rung; MAJOR 2 (scope grew past
  the spec: shared-hook change touches all five consumers + Ephemeral
  parking) → spec §1c added as the governing scope text; MINOR 1 stale
  "r3: pending" line → deleted; MINOR 2 rows 5/6/8 → gate receipts; MINOR 3
  §1b overstatement → corrected; MINOR 4 hook doc consumer contract
  (tabIndex={-1}) → added; MINOR 5 redundant assertion → dropped; MINOR 6
  swallowed-resolve arm unpinned → Rust test added (premise verified:
  chosen=false routes resolve through token_store.get()); MINOR 7 ladder-ID
  cite in a comment → rationale-only rephrase.
- T3 Opus cycle 2 (delta over the cycle-1 fold, opus effort high, cap
  $1.00 — cost $0.5966, turns=9): REQUEST CHANGES — 0 BLOCKER / 2 MAJOR /
  5 MINOR; code confirmed sound. MAJOR 1 (ladder waiver + scope amendment
  lack an Errata home per AGENTS.md "Where decisions live") → REAL: spec
  `## Errata` added (E1 = ladder waiver authority text; E2 = scope
  amendment authority text), §1b/§1c converted to pointers, §1 heading
  cross-referenced. MAJOR 2 (LEDGER rows 5/6/8 claimed ✅ receipts that
  don't cover the fold heads; row 5 used a lib count for an
  integration-target test) → REAL: rows re-stated with the correct
  receipt types (integration-target 20/20 at 92af4b6e cited for row 5;
  rows 6/8 ⏳ until the final fold head verifies). MINOR 1 (stale vitest
  counts in LEDGER row 4 + plan §T4) → updated (22/22 + 17/17). MINOR 2
  ("fold commit e4084d17-era" cite) → corrected to 92af4b6e. MINOR 3
  (missing §1 → Errata pointer) → added. MINOR 4 (focus-parking
  useEffect leaves a pre-paint escape window) → both modals switched to
  useLayoutEffect. MINOR 5 (Migration lacks Ephemeral's acknowledgingRef
  guard; reviewer notes nothing broken today — the ref exists for
  Ephemeral's Esc gate, not double-fire) → NOT-A-BUG / noted-only: no
  code change; React 18 discrete-click flushing + the disabled attribute
  block double-fire, and the spec's "same in-flight discipline" claim
  refers to the disabled-while-pending behaviour both modals share.
- T3 Opus cycle 3 (confirmation delta, opus effort high, cap $1.00 —
  cost $0.6440, turns=8): VERDICT **APPROVE with minor fixes** — 0
  BLOCKER / 0 MAJOR / 3 MINOR. MINOR 1 (new-pin count said 7, diff adds
  8 — verified by counting added it() blocks) → corrected in Errata E2 +
  LEDGER rows 4/trail. MINOR 2 (three comments re-carried ladder IDs
  against the lane's rationale-only ruling) → reworded to rationale
  alone. MINOR 3 (onAcknowledged throw reported as a failed save) →
  known/recorded parity debt (T1.5 r2), no action. Conditions folded at
  01d79ef3; same-session resume (session 1512eb0b) returned **VERDICT:
  CONDITIONS SATISFIED** — T3 CONVERGED. Cumulative T3 spend $1.79
  ($0.5448 + $0.5966 + $0.6440 + confirmation resume). Spec frontmatter
  flips Draft → Reviewed as the approving verdict's recorded consequence
  (this commit; docs-only, post-verdict per the corrected lifecycle).
