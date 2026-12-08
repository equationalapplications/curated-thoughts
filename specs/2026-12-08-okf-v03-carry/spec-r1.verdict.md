# Review: okf-v03-carry spec, rev 2

**Verdict: REQUEST CHANGES.** One MAJOR finding and four MINOR ones. Nearly every claim I checked matches the worktree code, so this is close to approval.

## Claims that check out

- **Builders:** `wiki_fact_outbox_payload` is at `commit.rs:1364-1418` and `wiki_task_outbox_payload` at `:1421-1461`. The fact builder hard-codes `"last_accessed_at": null` and `"access_count": 0` at `:1414-1415`. Neither builder has the two new keys. `&FactTemporal` is the fact builder's last parameter, so adding a trailing `okf_v03` is a clean change.
- **The 14 production builder calls:** the counts match exactly. That is 5 new-row calls (`commit.rs:1948`, `:2556`, `tasks.rs:112`, `bundle_apply.rs:539`, `:657`) and 9 snapshot calls (`commit.rs:2190`, `drafts.rs:71`, `areas_rename.rs:262`, `kind_retag.rs:308`, `wisdom.rs:507`, `tasks.rs:231`, `:330`, `restore_sync.rs:717`, `:809`).
  - The callers of `fact_row_outbox_payload` are the 5 the spec lists.
  - The only test calls are `commit.rs:4312` and `:4320`.
- **No other paths emit full snapshots.** I swept every `push_entries_outbox` / `push_tasks_outbox` call and every raw `INSERT INTO llm_wiki_outbox`. The rest are Delete tombstones (`queries.rs:220/236`, `bundle_apply.rs:1217/1231`, `commit.rs:637/2444`, `wisdom.rs:583`), a verbatim replay (`restore_sync.rs:490`), or test code (`evidence_repair.rs:655`).
- **Test-module boundaries:** the boundaries the spec cites are where it says (`commit.rs:3894`, `bundle_apply.rs:1267`, `tasks.rs:357`, `entities.rs:897`, `restore_sync.rs:841`, `drafts.rs:156`, `queue.rs:1124`, `areas_rename.rs:336`, `kind_retag.rs:410`, `wisdom.rs:599`). The investigation's 16 cites really are 14 lines.
- **INSERT shapes:**
  - The fact INSERTs at `commit.rs:1907` and `:2350` end at `?15`, so the new binds `?16, ?17` are correct.
  - The bundle entry INSERT ends at `?23` (`bundle_apply.rs:507`) and the bundle task INSERT at `?18` (`:630`), so `?24/?25` and `?19/?20` are correct.
  - The task INSERTs end in `NULL, NULL`, so `(…, NULL, NULL, ?6, ?7)` is correct.
- **Column indices for `from_row`:**
  - `drafts.rs` selects columns 0–19, so starting at 20 is right.
  - `areas_rename.rs` selects 0–21, so 22 is right.
  - `kind_retag.rs` selects 0–23, with the override at 22/23, so 24 is right.
- **Supersede path:** `commit.rs:2381-2387` builds both the new-row Insert and the old-row Update through `fact_row_outbox_payload`. So with do-not-inherit, the new row emits `null` and the old row's Update carries its stored values, as the spec says.

## MAJOR

**M1. The `ABSENT_AT_WRITER` audit gate can be bypassed and can't be checked as written** (spec §3.2 "Audit invariant", §7.1 step 5, §7.2 first risk).

The spec makes this grep the review-blocking safeguard against snapshot emitters inventing a `null`. It has three holes:

1. **The struct's fields are `pub`.** An implementer can write `&OkfV03Cols { stale_after_raw: None, okf_extra: None }` at a snapshot site such as `tasks.rs:231`. That compiles, avoids the grep, and sends an explicit clear on the wire. Leaving out `Default` does not stop a struct literal.
2. **The §7.1 command can't produce the "exactly" result.** `rg -n 'OkfV03Cols::ABSENT_AT_WRITER' src-tauri/src` also finds the new shape tests in `commit.rs mod tests`, and nothing in the command filters out test code.
3. **The expected count is ambiguous.** Task 1 says "the same binding is passed to the builder", meaning one `let` per site, which gives about 6 hits. §3.2 lists 5 builder calls, 5 INSERT binds and the supersede bind, which gives 11. A reviewer can't tell pass from fail.

**Fix:**
- Make the fields private (keep `pub(crate)` getters).
- Expose only two constructors, `from_row` and a `const fn absent_at_writer()`, so a snapshot site can't build a NULL pair silently.
- State the exact allowed hits per file and line (one per production site), and say explicitly that hits in `mod tests` don't count, or count them with `rg … | grep -v` against the known test lines.

## MINOR

**m1. The RED-receipt name filter misses some RED tests** (§7.1 step 1, Tasks 2 and 3).

- The filter is `okf_v03`. `replace_import_over_engine_written_row_is_explicit_null` doesn't contain that string.
- Task 2's queue-confirm check is described as "a one-line assertion". If it goes into an existing test, that test's name won't match either.
- Result: those RED receipts never get captured in `LEDGER.md`.
- **Fix:** rename them to include `okf_v03`, or list the full test names to run.

**m2. Task 5 doesn't pin the new column index for `reassert_entries`.**

- The current SELECT (`restore_sync.rs:652-656`) ends with `valid_from, superseded_by, superseded_at`, and `FactTemporal::from_row(r, 22)` (`:687`) reads columns 22–24.
- Appending the new columns puts them at `from_row(r, 25)`. Tasks 2 and 6 give their indices; Task 5 should too.
- **Fix:** state `OkfV03Cols::from_row(r, 25)` in Task 5.

**m3. Some rev-1 text wasn't updated for rev 2.**

- The header still says "Rev 1" and that §8 lists "the two owner confirmations needed before it can move to `Reviewed`".
- Task 1's supersede test still says "`null` under the Q1 default", although Q1 is now a ruling.
- The status line says `Draft` while the frontmatter says `draft-rev-2`.
- **Fix:** add a rev-2 changelog line, change "Q1 default" to "Q1 ruling", and make the two status markers agree.

**m4. Source cites for the Delete payloads are a few lines off** (§2.3).

- The spec cites `commit.rs:641` and `wisdom.rs:588`. The `push_entries_outbox` calls start at `:637` and `:583`. The cited lines are probably inside the call.
- This doesn't matter for behaviour, but the spec claims every location was re-read.
- **Fix:** cite the line where each call starts.

## Not a finding, but worth a test note

`reassert_*` runs through `run_pending` on the reopened `AppDb` (`lib.rs:2469`, `:4810`). After this change it selects V34 columns. It already selects V30+ columns such as `area` and `valid_from`, so it already assumes the database was migrated when it was reopened. The new columns don't add a new risk. If you want this pinned, the Task 5 RED test can open its fixture DB through the same migration path that `run_pending` uses.

**Verdict: REQUEST CHANGES.** Fixing M1 (private fields plus a precise audit) and m1 should be enough to approve.