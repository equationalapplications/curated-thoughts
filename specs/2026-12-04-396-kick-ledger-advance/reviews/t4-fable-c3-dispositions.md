# T4 c3 delta dispositions — PR #439 (2026-12-05, cycle CONVERGED)

Run: `opus-review --range 319a23c9...7a3a2365 --model fable` (effort high, c1/c2
verdicts + dispositions as context), $2.0190 / 28 turns, cap $4.
Verdict: **APPROVE WITH NITS — 0 BLOCKER / 0 MAJOR / 4 MINOR.** 3-3 cycle
CLOSED at Tier 4 (c1 REQUEST CHANGES → folds → c2 REQUEST CHANGES → folds →
c3 APPROVE WITH NITS, no code defects).

## MINOR

- **m1 INTENT "zero hot-path impact" wording + transient state in a static
  file** — OWNER CALL, recorded not folded. The wording is the owner's
  verbatim ruling (Discord msg 1578804258684534875), declined for rewording
  once already on the same basis; the reviewer's accurate phrasing
  ("outputs unchanged; one filtered SELECT per synthesized file after
  extraction") + the staleness note go to the owner as an optional
  follow-up amendment in a later PR. Not blocking (reviewer: "an owner
  call"). Other grounds verified correct (no outbox files touched;
  `deposit_kick_state` in no outbox module).
- **m2 status description doesn't name `ct watch`** — ADOPTED (one-word
  class fix): "(headless `ct watch` / `ct librarian` runs)".
- **m3 base-identical flake receipt** — ADOPTED as documentation: the PR
  body's review record gains a receipt line (base-run evidence for the 4
  named flakes lives in the lane implementer log `ct396-fix2.log` — the 5
  named set with `strict_embed` passing on rerun — and the session record
  pushed to the vault post-merge).
- **m4 degrade-test failure-leak hardening (take() the sender)** —
  DECLINED post-convergence: optional hardening on a test-only static; the
  handler's spin is bounded by holder-commit latency and harmless, and a
  panic there aborts the whole test process anyway. Recorded for #442.

## NIT

- `spec.md:216` bare `` `:608` `` cite — DECLINED, noted for #442 (correct
  today; will rot like the others removed).
- ROADMAP date-if-merge-slips — DECLINED: convention allows pre-merge
  dating; correction path defined (next PR touching the file).
- Test doc comment incident history — DECLINED post-convergence (history
  is deliberate: it documents why the test is deterministic; full narrative
  lives in the commit messages and receipts).
- ~900-char tool description — DECLINED (size is the price of the honest
  state contract; restructuring belongs to a docs pass, noted for #442).
