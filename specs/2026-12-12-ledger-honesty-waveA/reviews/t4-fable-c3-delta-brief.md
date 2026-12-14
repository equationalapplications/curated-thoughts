# T4 r3 delta scope + contract — PR #496 Wave A (FINAL Fable cycle — T4 cap 3)

## Scope of THIS round (delta-only)
The r2 fold commit only: `65539347...9ff99e0d`.
- `9ff99e0d` — fix(waveA): the r2 folds. Full disposition in the commit message and LEDGER row 12.

Controller-run gate receipts at `9ff99e0d` (controller-verified, full battery re-run — the
first full battery since `3e038885`, covering both production commits `aabfd5c8`+`4cf8f96f`):
- lib suite (`--lib`, test-utils,mcp-server): 0 failed (2496 passed incl. the two new tests
  `v37_never_stamps_past_a_deferred_v22` and `wi_a_staged_privacy_blocked_outcome_keeps_the_marker`).
- ALL integration targets (`--tests`): 0 failed across every target (pipeline 20/0).
- fmt src+tools: 0. clippy `-D warnings` src+tools: 0.
- CI SUCCESS at `65539347` (pre-fold head); rust-macos included.

## Contract
1. Verify each r2 fold does what its commit claims: the re-landed V37 stamp-gate test; the
   staged-privacy-marker test (stage → seed → apply end-to-end); the receipt repairs
   (LEDGER repoints, plan-dispositions r4 dispositions, spec status line now states the m3
   DEFERRAL explicitly); the nit fixes (Errata (21) cite, readiness-variant log line, test
   label, SHA backfill, dropped .json envelopes).
2. Check the folds introduced no NEW defects (the new tests' fixtures; the fmt-normalized
   hunks; the log line's format string).
3. Confirm or retract each r2 finding at the new head (M1, m1-m3, the 5 nits).
4. Owner-ack items (Errata (21)/(22)) remain RECORDED for the owner menu — not
   implementation gaps.
5. This is the FINAL Fable dispatch on this PR (Tier-4 cap = 3: r1 + r2 + this). If anything
   non-mechanical remains, say so explicitly — the lane returns to Tier-3 delta cycles with
   your findings attached.

## Changed text since your last review
- `src-tauri/src/db/connection.rs` — v37_never_stamps_past_a_deferred_v22 (re-landed).
- `src-tauri/src/wisdom_deposit.rs` — wi_a_staged_privacy_blocked_outcome_keeps_the_marker
  (new test, fmt-normalized).
- `src-tauri/src/pipeline/mod.rs` — log line variant + test doc label (fmt-normalized).
- `specs/.../spec.md` — status line rewritten (m3 deferral stated, r2 recorded).
- `specs/.../LEDGER.md` — row 11 SHA backfill, row 12 added, all scratch paths repointed.
- `specs/.../reviews/plan-dispositions.md` — rewritten (r4 dispositions + archive pointers).
- `specs/.../reviews/` — 4 plan .json envelopes REMOVED; t4-fable-c2.json + delta brief added.
