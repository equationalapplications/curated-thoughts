# T4 fold report (Fable cycle 1)

Pre-flight: branch lane/396-kick-ledger-advance, no modified tracked files, HEAD 319a23c9.
Nothing committed or pushed.

## Per fold
1. (m5) wisdom_deposit.rs comment now cites D5/§9.
2. (m6a) Both older `PIPELINE_STUB_GUARD` sites recover from poison.
3. (m6b) `BrainDirUnset` became `BrainDirRestore`, which restores the prior `CURATED_BRAIN_DIR`.
4. (m2) Errata gate bullet rewritten, naming the 4 flakes and the 5th; pipeline 11/11.
5. (m4) §9 worst-case kick latency bullet added.
6. (m3) New test `contended_kick_degrades_to_plain_queued_write_when_immediate_stays_busy`
   (100 ms scratch busy_timeout, 250 ms holder, control assert `ingested` first). Passes.
7. Comment now names the middle (overwritten) and last (model mismatch) cases.
8. UPDATE removed; asserts that ingest stored the disk hash. Passes.
9. Reordered with an `Ok(0)` early return.
10. Second eprintln renamed.
11. "[voided rounds omitted from this history]" added.
12. Hasher phrase deduped.
13. Parenthesis balanced.
14. "above" reference replaced inside the T5.1 errata text.
15. D5 body cites :716, :783 (x2), :713, :715, :794-797 de-numbered.
16. Review-ladder bullet names the Tier-3 Opus review as the standing rail.

## Deviations / notes for the controller
- Fold 9: the code is in `flip_queued_watcher_row` (shared by both flips), not in
  `mark_watcher_lane_synthesis_succeeded` itself, so the failure flip gets the early return too.
- Fold 15: only the listed cites were changed. Other line cites remain in the D5 body
  (e.g. `wisdom_deposit.rs:696-716`, `:1185-1190`, `:608`, `:600-601`) and elsewhere in the spec.
  Revision history left as written.
- Fold 16: INTENT.md's owner ruling of 2026-11-27 describes the GLM replacement as
  "Fable design+code review plus /code-review", not an Opus review. The wording follows
  the fold instruction; please check it against that ruling (it also asks for the PR body to record it).
- Fold 4: the bullet's "lib 2272+" and the non-pipeline counts are carried over; clippy,
  pipeline_config, librarian_evidence_e2e and mcp_write_integration were not rerun.
- Edits were applied with exact-match scripts in /tmp/ct396-fold-scripts/. No cargo fmt or clippy run.

## Gates
- `--lib wisdom_deposit`: 63 passed, 0 failed.
- `--lib`: 2273 passed, 5 failed, 2 ignored. Failures: ddl_compat 1 (missing node_modules),
  outbox 3, and strict_embed `search_vault_returns_exactly_the_refusal_constant`.
  The strict_embed test passed when rerun alone (1/1). Base was not rerun for comparison.
- `--test pipeline`: 11 passed, 0 failed.
