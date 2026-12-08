I'm requesting changes to the spec: one major issue (the audit gate's site count doesn't match the code) and one minor one (two different status lines). Everything else I spot-checked matches the source. The implementation has already landed on this branch (`ffc7e321`), so I checked the spec against that code.

**Checked and correct**
- **14 production builder calls (§2.3):** I count exactly 14 outside test modules: areas_rename 1, bundle_apply 2, commit 3, drafts 1, kind_retag 1, restore_sync 2, tasks 3, wisdom 1.
- **Six production INSERT sites and the private constructors (§2.1, §3.2):** consistent with the code. `OkfV03Cols::absent_at_writer()` is a `pub(crate) const fn` (`commit.rs:1379`), and every snapshot emitter uses `OkfV03Cols::from_row(...)`.
- **`from_row(r, 25)` (Task 5):** `restore_sync.rs:689` matches.
- **`supersede_with_new_row` (§3.2):** it binds `absent_at_writer()` only at the INSERT (`commit.rs:2424-2425`). The new row's payload is built from the row itself via `drafts::fact_row_outbox_payload` (`commit.rs:2444`), which agrees with the "INSERT bind" only listing.
- **Old line cites (§1, §2):** `commit.rs:1364` and `:1421` are from before the edit (baseline `153523e2`, as the spec says). The builders now sit at `:1404` and `:1464`. That's expected, not a defect.

**MAJOR — the audit gate's "11 production hits" can't match the code (spec.md:358, with :341-357 and §7.1 step 5 around :648)**
- **What the spec says:** the gate runs `rg -n 'OkfV03Cols::absent_at_writer' src-tauri/src`, drops test hits, and expects **11 production hits**: one per INSERT bind plus one per builder call.
- **What the code does:** each INSERT bind calls the constructor twice, once per column (`.stale_after_raw()` and `.okf_extra()`).
  - `commit.rs`: 1971/1972, 2424/2425, 2614/2615
  - `bundle_apply.rs`: 535/536, 657/658
  - `tasks.rs`: 111/112
- **Actual production count is 17:** 6 binds × 2 + 5 builder calls. By file: commit.rs 8, bundle_apply.rs 6, tasks.rs 3.
- **Failure scenario:** a reviewer runs step 5 and gets 17 hits. Either the gate fails and blocks a correct implementation, or the reviewer starts mapping hits loosely by function. Loose mapping is exactly the weakness rev 4 was meant to close: an extra, wrong explicit-clear `absent_at_writer()` could then hide inside a listed function, because "one hit per bind" can no longer be checked.
- **Fix (pick one):**
  - Restate the expected total as **17**, with per-site counts (bind = 2 hits, builder = 1; `supersede_with_new_row` = 2), and make the gate check counts per function.
  - Or require a single bind expression per site and keep 11. That would mean a code change.

**MINOR — two different status lines (spec.md:2 vs :14)**
- The frontmatter says `status: draft-rev-5 (review-r3 folded)`, but the body says `Status: Reviewed — rev 5 (owner approved…)`.
- AGENTS.md makes the spec's status line the lifecycle carrier, so two lines that disagree make the state ambiguous.
- **Fix:** update the frontmatter to `Reviewed`, or move it straight to `Implemented` in the cleanup commit.

**Not covered:** I didn't re-verify the full INSERT sweep across `src-tauri/src` ("222 hits, 47 files"), or the cutoff locators at :361-364. Both are only locators and don't affect the conclusions above.

**Verdict: REQUEST CHANGES**