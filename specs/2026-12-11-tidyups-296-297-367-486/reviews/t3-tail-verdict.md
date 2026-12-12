**Review: `origin/main...origin/lane/296-297-367-486-tidyups`** (22 files; PR #492)

### BLOCKER
None.

### MAJOR

**M1. `plan.md` and `LEDGER.md` were deleted before merge, which goes against the AGENTS.md lifecycle rule.**
- **Where:** `specs/2026-12-11-tidyups-296-297-367-486/spec.md:1155-1164` (the "Ready-time cleanup commit" Errata entry). On the branch the spec folder now holds only `spec.md`.
- **The rule:** AGENTS.md §Spec workflow says "`plan.md` + `LEDGER.md` are archived in-tree with the PR and are NOT deleted pre-merge."
- **The conflict:** Commit `7d7b45d8` removes both files as "transient" and cites a "house rule". The authority chain doesn't allow that. Folding the LEDGER content into the Errata is a reasonable way to keep it, but it doesn't replace the archived files.
- **The spec contradicts itself too:** its own §4 table (`spec.md:715`) still lists "this spec, `plan.md`, `LEDGER.md`" as the folder's contents.
- **Same problem with the review files:** `spec.md:1152-1154` says the review-findings files are "archived in-repo at closeout", but none of them are in the diff.
- **Fix:** restore `plan.md` and `LEDGER.md` from the commit before `7d7b45d8`. Or, if the owner really wants them dropped, record that as a single-PR waiver in the Errata and the PR body. Calling it a house rule isn't enough.

### MINOR

**m1. The re-arm path has no test.** `src-tauri/src/lib.rs:2128-2217` (diff lines)
- `maybe_rearm_watcher`, `RearmInFlightGuard` and `run_rearm_attempt` have no direct tests. The six tests in `watcher_rearm_tests` cover only the pure `rearm_decision` function and `RearmBackoff::reset`.
- I checked the locking by hand and it looks right:
  - `rec` is dropped before `latch_watcher_degraded` and before the thread is spawned.
  - `clear_watcher_degraded` takes `WATCHER_REARM` only while nothing else is holding it.
  - The thread's call to `replace_monitor` joins the old monitor, which exits within about 200 ms of being cancelled.
- But nothing pins those behaviours: `in_flight` blocking a second attempt, the guard clearing `in_flight` on panic, or the "gave up" line being logged only once. The spec accepts this because the manual check was waived, so this is a coverage note, not a defect.

**m2. The "gave up" message promises a retry that doesn't happen if the switch also fails.** `src-tauri/src/lib.rs` (`maybe_rearm_watcher`, Exhausted arm)
- The message tells the user to "switch to another vault and back, to retry".
- Switching does make one start call. But if that start fails, the backoff isn't reset, because only `clear_watcher_degraded` resets it and that runs only after a successful start. Automatic re-arm then stays exhausted with no further log line.
- Suggested wording: say the switch retries once.

**m3. The Errata describes the diff wrongly.** `spec.md:1160-1162`
- It says the final diff has "22 paths … minus the two transient spec files shown as deletions".
- Measured against `origin/main`, `plan.md` and `LEDGER.md` never existed, so no deletions show up. The 22 paths are the 21 §4 paths plus `docs/a11y/index.css`.
- This sentence goes away anyway if M1 is fixed.

### NIT

**n1. `gate_drops` can only ever be 1.** `src-tauri/tests/areas_write_path.rs:651-655`
- The `assert_eq!(gate_dropped_committed, 0)` just above it makes `usize::from(gate_dropped_committed == 0)` always 1.
- Calling it "derived" in the printed line overstates what is measured. A literal `1` with the fixture comment would say the same thing honestly.

**n2. The same 4-line comment is pasted at five glob build sites** (`hub_resolver.rs` ×2, `areas_check.rs`, `areas_set.rs`). A single shared `areas_glob(p)` helper would enforce "every build site uses the same default" rather than just stating it. This is optional; the lane scope may rule it out.

### Checked and fine
- **`areas_rename` chunking:**
  - Duplicate group ids are removed once, before any chunked loop, so a fact can't be captured twice.
  - Each statement binds at most 8000 ids plus 2 others, well under the 32766 variable limit. `FactTemporal::load_many` already chunks at 500, so the 33k-row test is sound.
  - The count check still compares against the full set of captured rows.
  - The dry run sees the deduplicated group because the variable is shadowed.
- **Areas spec §9.2:** the amended signature matches `wisdom_match.rs:787-790`, and the anchors `:787` / `:1236` are correct.
- **`--repo-path`:** the padding check runs before the value is made absolute or any brain access happens.
- **Lenient config load in `wisdom_areas_rename_cmd`:** it is read-only, and the `raw_wisdom` check separates a block that failed to load from one that is absent.
- **CSS:** the `docs/a11y/index.css` copy matches `src/index.css`.
- **Modal focus tests:** wrapping the focus assertion in `waitFor` is the right fix for that flake.
- **ROADMAP:** the done lines are written before merge, as AGENTS.md requires. The re-arm spacing deferral (stamping `last_attempt` at the start of an attempt) is recorded honestly.

**Verdict:** REQUEST CHANGES. The code is sound; the one change needed is to restore `plan.md`/`LEDGER.md` (or record an owner waiver) to satisfy AGENTS.md before merge.
--- STATS: turns=21 cost=$0.9577 session=989e77c9-24af-47d0-9a57-164772371656
EXIT=0
