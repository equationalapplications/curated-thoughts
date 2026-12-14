# T4 r2 delta scope + contract — PR #496 Wave A

## Scope of THIS round (delta-only)
Commits after the c1 verdict head (`56c0abf7`):
- `4cf8f96f` — fix(waveA): the c1 folds (M1 privacy-marker carry + m1/m2/m4 + nits 1/2/3/5; nit 4 rejected). Full disposition in the commit message and LEDGER row 11.
- `65539347` — docs(reviews): in-repo archive of every rung artifact (T4 c1 verdict+fence, T3 whole-branch r1, plan-gate r1-r4) — docs-only.

Controller-run gate receipts at `4cf8f96f` (controller-verified, not self-reported):
RED receipt `wi_d_watcher_privacy_blocked_keeps_the_privacy_marker` failed pre-fix
`(no_ingest_host, None)`; post-fix GREEN; full lib suite 0 failed; `--test pipeline` 20 passed
/ 0 failed; fmt src+tools 0; clippy `-D warnings` src+tools 0. CI rust-macos GREEN at
`56c0abf7` (the aabfd5c8 macOS fix, pre-fold).

## Contract
1. Verify each fold does what its commit claims (esp. M1: does the marker now survive BOTH
   the direct flip AND the WI-A staging path? is the readiness bound exactly once?).
2. Check the folds introduced no NEW defects (signature change callers — grep every
   `mark_watcher_lane_no_ingest_host` call site; the new stderr line vs tests that assert
   stderr silence; the deduped raw-spelling removal vs the raw-only fallback).
3. Confirm or retract each c1 finding at the new head (M1, m1-m4, the 5 nits — nit 4 was
   REJECTED with evidence: dispatcher source-text pin + kick_decision unit test + both lanes'
   integration tests; re-adjudicate only with new evidence).
4. Owner-ack items (Errata (21)/(22)) are RECORDED for the owner menu, not implementation
   gaps — do not re-raise as findings.

## Changed text since your last review
- `src-tauri/src/wisdom_deposit.rs` — mark_watcher_lane_no_ingest_host signature + doc
  comment; supersession_inner reply comment.
- `src-tauri/src/pipeline/mod.rs` — no-host gate block (single readiness read, marker carry,
  new stderr line) + the new wi_d privacy test.
- `src-tauri/src/librarian/mod.rs` — source_path_candidates spellings dedupe.
- `src-tauri/src/db/connection.rs` — reaper doc comment + new v37 stamp-gate test.
- `specs/2026-12-12-ledger-honesty-waveA/spec.md` — status line + Errata (21)-(23).
- `specs/2026-12-12-ledger-honesty-waveA/LEDGER.md` — row 11 + spend row.
- `specs/2026-12-12-ledger-honesty-waveA/reviews/*` — NEW archive dir (docs-only).
