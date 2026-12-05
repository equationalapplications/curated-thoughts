# Review ledger — PR #441 (PTY gate #327/D12)

| Rung | Model / depth | Cost | Verdict | Disposition |
|---|---|---|---|---|
| T1.5 rung 1 | Haiku depth-high | $0.0092 | FINDINGS (1 MAJOR, 2 MINOR) | MAJOR folded (refusal message byte-identity on audit-insert failure paths, RED-first test `review_gate_refusal_message_survives_unmigrated_brain`, commit `07eff42c`); MINOR `unreachable!`→`bail!` folded; 1 MINOR FP declined with receipt |
| T1.5 rung 2 | Sonnet effort-high depth-xhigh | $0.5008 (15t) | REQUEST CHANGES | BLOCKER folded (CLI reject silenced routed corrections — resolver refuses every manual off-app decision on routed proposals, incl. item-less early path; commit `75e2562e`); MAJOR: W6.3 formally superseded in contradiction-precedence spec; MINORs folded (90-day audit retention documented §7.6 item 4, module doc de-staled, spec §9.4/§9.5 wording, rollback test + entity_id assertion) |
| Bot | CodeRabbit | $0 | CHANGES_REQUESTED (2026-12-05T03:19Z) | 1 MAJOR folded (OS account literally named `desktop-ui` masquerading as reserved app label — `os_account()` filters reserved label at source, RED-first test `os_account_never_returns_the_reserved_app_label`, commit `75e2562e`); rest adjudicated in that pass |
| T1.5 rung 3 | Haiku depth-max | $0.0122 (3t) | APPROVE WITH NITS | 4 MINOR adjudicated 2026-12-05 (this commit): (a) test `CURATED_BRAIN_DIR=/tmp` → `tempfile::TempDir` FOLDED; (b) routed-refusal audit exclusion DOCUMENTED as §7.6 item 5 (owner-flagged, not taken); (c) `run_review_decision` pub FP DECLINED — it calls `review_approve_with`/`review_reject_with`, which resolve through the guarded resolver (routed guard + W2 guards apply), and the TTY gate is a CLI-entry surface gate by design (process-boundary rule); (d) spec status IMPLEMENTED FP DECLINED — Step-8 cleanup commit flips Status→Implemented on the delivery branch pre-merge; implementation complete, ready-flip owner-ordered (msg `1578610042180083783`) |

Verdict artifacts: `rung1-haiku-high.md`, `rung2-sonnet-xhigh.md`, `rung3-haiku-max.md` (verbatim wrapper output; the wrapper writes markdown into the `--out` file — format-unstable, never `json.load`).

Reviewer self-disclosure on rung 3: max-depth cross-file trace NOT completed (first pass) — minors adjudicated against the tree by symbol; T3 (Opus fresh-full) owns range coverage.

Ladder state after rung 3: T1.5 complete (rungs 1–3). Next per convergence plan: T3 Opus fresh-full (cap ~$4) → T4 Fable → deltas per convergence → rebase onto moved origin/main → merge ask (merge HELD for owner).
