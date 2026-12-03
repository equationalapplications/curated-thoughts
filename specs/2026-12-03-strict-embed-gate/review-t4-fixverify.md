# T4 fix-verify delta (rev 6) — findings and controller dispositions

Reviewer: opus/low delta, session 9fa3c41f-29b6-4242-9277-48f787e91233, $0.36 of $2 cap, 2 turns.
Verdict: REQUEST CHANGES (1 major + 1 nit). All prior T4 findings except M2's recovery confirmed fixed.

## Dispositions

- **Major (REAL — verified `pipeline/mod.rs:2664` "embed_key never written on failure").** The heal-tick re-queue had no stopping condition: NULL keys on indexed docs also come from embed FAILURES (Cloud arm always errors per DD2; a consistently failing External doc), so an unbounded re-queue would retry forever, and a legacy pre-`embed_key` brain would mass re-embed on the first tick. FIXED by bounding: at most `SWEEP_BATCH_SIZE` (64) docs per heal tick, id-ordered — the same bounded-batch discipline as the null sweep (`embed_sweep.rs:9-14`); loop property stated (a failing doc gets at most one attempt per tick); legacy-NULL brains re-embed progressively; NEW AC pins one attempt per tick per doc via `CURATED_EMBED_COUNT_FILE` across three consecutive ticks; implementer greps for legacy NULL keys and records the finding.
- **Nit (REAL).** W8.4 item 6 now states the Connected-crash case explicitly (only the Strict-gated state reports configured without a live handle).

## Changed text since your last review (rev 6 → rev 7)

- W4.7 automatic-recovery paragraph (rewritten: bound, loop property, legacy note, new AC).
- W8.4 item 6 (crash clause).
- Front-matter status line (rev 7).
