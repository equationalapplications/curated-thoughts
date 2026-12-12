# Review fence — PR #492 (lane/296-297-367-486-tidyups), T4 Fable cycle 1

You are reviewing PR #492 on `equationalapplications/curated-thoughts`.
Range: `origin/main...origin/lane/296-297-367-486-tidyups` (merge-base
`16562d2c`; head `7d7b45d8`). Spec: `specs/2026-12-11-tidyups-296-297-367-486/spec.md`
(Reviewed v1). This is the SECOND deep-tier cycle over this branch: a
whole-branch Opus review (cycle 1) returned APPROVE with 3 doc-precision
NITs, all discharged. The prior 7 per-task Opus reviews all returned
APPROVE. Do not re-open settled ground below without NEW evidence a
settled fix is wrong.

## Owner rulings (settled — do not re-litigate)

1. Owner approval (2026-12-12, verbatim): "Approved on all four items —
   proceed into T0–T10 implementation on PR #492."
2. WI-D item 8 (`gate_drops = 1`) pulled INTO this PR as a test-only
   derive-or-relabel (owner ruling; prior ROADMAP routing superseded).
   Landed as commit `713f59b2` (T8b, controller-direct, no extra review
   round per the ruling).
3. E3: the defensive `waitFor` wrap on
   `MigrationDisclosureModal.test.tsx:124` STAYS (owner-confirmed kept).
4. E7: lane uses the shared cargo cache `/mnt/kv-work/build/cargo/curated-thoughts`;
   no repo-wide AGENTS.md/CONTRIBUTING edit inside #492.
5. App-session checks (T1 Queue-mode screenshot, WI-C manual
   lock-contention check) are OWNER-WAIVED to normal post-merge
   dogfooding (2026-12-12). Do not request them as review conditions.
6. Merge day 2026-12-12 authorized; done lines dated accordingly.

## Settled dispositions (do not re-report without new evidence)

- Whole-branch Opus review (cycle 1) NITs: (1) areas spec §20 errata
  anchors — discharged, anchors cite post-merge tree
  (`band_predicate_where` at `wisdom_match.rs:787`, call site `:1236`;
  verified live); (2) `REARM_MIN_GAPS` index-0 reading —
  noted-no-change per the reviewer's own disposition, guarded by
  `rearm_gaps_match_the_spec_table`; (3) ROADMAP #296 done-line wording
  — discharged in commit `7d7b45d8`.
- Per-task review NIT discharges landed as commits: `1ed79a25` (T5 NIT
  1, no-double-capture pin), `7efaf838` (T3 NITs 1-2, schedule-pin
  hardening), `14b33de3` (T8 NIT 1, trailing-space test).
- fmt is NOT a repo gate — no fmt CI check, no rustfmt.toml. Do not
  report rustfmt wrapping as a finding.
- Item 1/6/9/10 of #367 are OUT/DEFERRED to ROADMAP per spec §7 — the
  diff must NOT touch `synthesis.rs`; verify that fence, not the deferral.
- CI `frontend` payload-parity failure after the ready flip was real and
  fixed: `5555e49c` regenerates `docs/a11y/index.css` per its header
  recipe. The PR diff intentionally contains 22 paths (21 spec-§4 paths
  + the generated parity copy; transient `LEDGER.md`/`plan.md` deleted
  by `7d7b45d8` per house rule — durable receipts now live in spec §9
  Errata).

## Commits since the cycle-1 verdict head (450f7539)

- `5555e49c` — generated-file parity regen (docs/a11y/index.css).
- `7d7b45d8` — docs cleanup: owner waivers + durable review receipts in
  spec §9 Errata, done-line dates 2026-12-12, NIT 3 wording, LEDGER/plan
  removal.
- `e1969c80` — T4 Fable cycle-1 fold: m1 exhausted-message advice fixed
  ("restart the app, or switch to another vault and back, to retry";
  spec §3.3 step 4 amended), m4 logging-claim precision fixed (comment +
  spec), m3 deferred to ROADMAP ("Outside the steps"), m7 errata path
  count corrected (actual 20 paths), M1 REJECTED by owner ruling (see
  below), m2/m5/m6 noted-no-change. Verified: cargo check --lib clean;
  `cargo test --lib --features test-utils,mcp-server rearm` 6/6 RC=0.

## This is the T3-tail convergence cycle (after T4 cycle 1)

The T4 Fable cycle 1 returned REQUEST CHANGES with M1 (restore
plan.md/LEDGER.md per AGENTS.md) + m1-m7. Every finding was adjudicated
and the fold commit `e1969c80` landed. CodeRabbit independently posted
two CHANGES_REQUESTED reviews whose ONLY actionable finding is the same
M1; disposition replies citing the owner rulings are prepared and the
record lives in spec §9 Errata. Your job as the T3 tail: confirm the
fold is correct and complete, verify the fixed text (m1 message, m4
comment/spec) against the tree, check the m3 ROADMAP entry and the m7
count are accurate, and confirm convergence — do not re-litigate M1
(owner-ruled twice) or the settled ground above without NEW evidence.

## Contract

Verdict-first fixed format: `SPEC COMPLIANT yes|no`, then
`VERDICT: APPROVE | APPROVE WITH NITS | REQUEST CHANGES` as your first
line of the findings file. Full coverage of the 22-path diff expected —
if budget cuts coverage short, say so explicitly (a partial verdict is
not a convergence verdict). End with a RESEARCH_REQUEST list of facts
you could not verify with your tools. Adjudicate against the tree at
head; findings already addressed by later commits are stale.
