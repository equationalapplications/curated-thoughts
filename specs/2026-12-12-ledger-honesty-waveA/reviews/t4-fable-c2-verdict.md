## Review: `65539347...9ff99e0d` (T4 r2 folds)

Static review only: I ran no cargo commands, so the "full battery GREEN" receipts are unverified by me.

### BLOCKER

None.

### MAJOR

**M1 — The receipt-repair commit adds a receipt that does not resolve, and the r4 disposition text contradicts the code.**
- `specs/2026-12-12-ledger-honesty-waveA/reviews/plan-dispositions.md:17-18` says all three r4 fixes were folded in "LEDGER r4 section, commit `4659377e`".
  - `git cat-file -t 4659377e` returns "Not a valid object name", and no ref in `git log --all` starts with `4659`.
  - The LEDGER r4 section (`LEDGER.md:100-118`) cites no commit, and `LEDGER.md:120-124` still reads "no SHA yet — fill at commit time".
  - The plan landed as `d3dcfb37`.
- `plan-dispositions.md:20-23` says fix 1 was "FIXED: test (i) expects `(None, "no_ingest_host")`".
  - `LEDGER.md:109` records the actual disposition as `kick_decision(false,false)` → `(true, "no_ingest_host")`.
  - The code agrees with the LEDGER: `src-tauri/src/wisdom_deposit.rs:1617-1626` returns `(true, "no_ingest_host")`.
  - The appended text is the reviewer's suggested fix, not what was done.
- `plan-dispositions.md:30-32` places fix 3 at "Task 0/Step 6"; it is in Task 1 Step 6 (`plan.md:834-837`, matching `LEDGER.md:111`).
- This file is the durable archive that outlives LEDGER, and this is the same defect class as r2 M1.
- Fix: cite `d3dcfb37` (or drop the SHA), and copy the three dispositions from `LEDGER.md:109-111`.

### MINOR

**m1 — The lib-suite count in the fold receipt does not match the tree.**
- The commit message says "lib suite 0 failed (2496 incl. the two new tests)".
- LEDGER row 9 records 2494 passed / 2 ignored at `3e038885`.
- `git diff 3e038885..9ff99e0d -- src-tauri/src` adds four `#[test]` functions and removes none:
  - `get_folder_mode_matches_v25_rules_for_non_canonical_absolute_paths` (`aabfd5c8`)
  - `wi_d_watcher_privacy_blocked_keeps_the_privacy_marker` (`4cf8f96f`)
  - `v37_never_stamps_past_a_deferred_v22` and `wi_a_staged_privacy_blocked_outcome_keeps_the_marker` (this commit)
- The expected passed count is therefore 2498. 2496 is exactly 2494 + 2, which reads as derived, not observed.
- LEDGER row 12 defers to this message ("receipts in the fold commit message"), so it is the only receipt, and the previous lost test went unnoticed through just such a gap.
- Fix: paste the real `test result:` line into LEDGER row 12.

**m2 — The recorded reason for rejecting "do not stage non-outcomes" is not accurate.**
- The reason appears at `src-tauri/src/wisdom_deposit.rs:5856-5859`, LEDGER row 12 and the commit message: dropping the stage "would lose the non-outcome entirely".
- The seed writes the non-outcome itself from its own readiness read: `initial_kick_state` (`:1653-1659`) plus `kick_error` via `set_kick_state` (`:1559`).
- When readiness is the same at watcher and seed time, the staged row therefore adds nothing.
- When readiness differs, the staged row is the stale one: a row seeded `pending` under a now-usable host is flipped back to `(no_ingest_host, blocked_by_privacy_mode)` at `:1169-1175`.
- The new test models exactly that second case: it seeds `queued_watcher`/`None` (`:5900`), which the real seed never writes under `PrivacyBlocked`, despite the comment "the way audit_and_seed_kick does".
- The test is still a valid pin of the marker carry. The rejection may still be the right call, but it needs a true reason or an owner ruling.

**m3 — The T4 r2 dispositions are not in the spec's Errata.**
- `spec.md:333-371` has a dated Errata entry for the r1 folds and none for r2.
- The r2 dispositions, including the rejected alternative and the controller-restore root cause, live only in LEDGER row 12, which the cleanup commit deletes.
- AGENTS.md §Lifecycle requires dispositions to be folded into Errata before that happens.

### NIT

- **Stale Errata header:** `spec.md:333-334` still says "MAJOR + minors folded in-lane", contradicting the corrected status line at `spec.md:5-6` (m3 deferred).
- **Stale CI cite:** `spec.md:13` says rust-macos CI is green at `56c0abf7`, which predates the production change in `4cf8f96f`. The commit message reports CI success at `65539347`; cite that.
- **Missing SHA again:** LEDGER row 12 and `LEDGER.md:28` say "the T4-r2 fold commit" with no SHA, the same nit r2 raised on row 11. Backfill `9ff99e0d` in the next commit.
- **Archive shape:** the four plan `.json` envelopes were dropped as redundant, but `reviews/t4-fable-c2.json` is added in the same envelope format with no `-verdict.md` twin, unlike c1.
- **Wrong pointer word:** `plan-dispositions.md:11` says "LEDGER.md's r4 section below"; LEDGER is a different file.
- **Loose assertion:** `src-tauri/src/db/connection.rs:3827-3830` asserts `v < 37`. It does fail if the gate is removed, but `v < 22` (as in `v25_never_stamps_past_deferred_v22`, `:6703`) would pin the stated invariant.

### Checked and found sound

- **V37 stamp-gate test (`connection.rs:3819`):** `open_in_memory` is rootless and caps at 21, and the gate at `:2041` only stamps when the tail is 36. An ungated stamp would fail the test, and the DDL at `:2035` is ungated as the second assertion expects.
- **Staged-marker test (`wisdom_deposit.rs:5861`):** it does drive the stage → seed → apply path (`:973-975`, `:1072-1075`, `:1169-1175`). The file is written before staging, so the mtime check does not drop the row.
- **Skip log (`src-tauri/src/pipeline/mod.rs:432-435`):** `LlmGenerationReadiness` derives `Debug` (`librarian/synthesis.rs:320`), and nothing in the tree asserts the old wording.
- **LEDGER repoints:** no `/tmp/` paths remain in LEDGER, spec or plan-dispositions, and every `reviews/…` target exists.
- **Errata (21):** the predecessor cite is fixed to `3e038885`.

**Verdict: REQUEST CHANGES — no blockers and the code and tests are sound, but the receipt repair cites a nonexistent commit and misstates the r4 dispositions (M1), and the lib-suite count is two short of the tree (m1).**