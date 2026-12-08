# Delta review, cycle 3: okf-v03-carry spec rev 4

I reviewed this from the document text only. I did not re-read the code.

## Prior findings

**M1, settling the audit form: not fully fixed. Two problems remain.**

1. **The audit list names a snapshot emitter as an `absent_at_writer()` site.** §3.2 lists "`commit.rs` `commit_fact_update`, body-unchanged arm — builder call only (pre-edit `:2190`)". That arm is a snapshot emitter. §2.3 says so, and Task 1 says it must pass `OkfV03Cols` "read from the row". The list also only adds up to 11 if this entry is dropped: 2+2+2+2+2 from the five new-row sites plus 1 for the supersede bind is 11, and this entry would make 12.
   - **Failure:** an implementer who follows the binding audit list writes `absent_at_writer()` at `:2190`. Every body-unchanged metadata update then emits explicit `null`s and clears engine-written values on Postgres, which is the exact hazard §2.3 exists to prevent. The audit would also approve it, because the site is on the list. Task 1's RED test would catch it, but only if the test exists and the reviewer trusts the test over the gate.
   - **Fix:** remove the `commit_fact_update` line from the §3.2 list.

2. **Tasks 3 and 4 still have the old "let"-friendly wording.** The changelog says "Tasks 1/3 amended", but Task 3 is unchanged. It still says "bound from `OkfV03Cols::absent_at_writer()`, which is also passed to the builder at `:539`". Task 4's `create_task` uses the same wording at `:112`.
   - **Failure:** an implementer reads Task 3 or 4 literally and writes one shared `let` per function. That gives 2 hits instead of 4 in `bundle_apply.rs` and 1 instead of 2 in `tasks.rs`, so the "11 hits" gate fails or gets waived. This is the r1/r2 ambiguity surviving in two of the three affected tasks.
   - **Fix:** use Task 1's inline-at-both wording in Task 3 (both INSERTs) and in Task 4's `create_task`.

**Step-5 test filter: fixed, with one nit.** Per-file `#[cfg(test)]` cutoffs work. The nit is that the cutoffs are given as pre-edit line numbers, and those move as binds and tests are added. Today the production hits sit well above the old cutoffs, so this is harmless. It would be more robust to say "the `#[cfg(test)]` line at audit time".

**Sites identified by file and function: fixed.** This is subject to the wrong entry in item 1 above.

**m1, the queue test name: fixed.** The test is now `queue_confirm_okf_v03_carries_keys`.

**m3, status markers: fixed.** The frontmatter says `draft-rev-4` and the body says "rev 4", so they now agree.

**§3.2 code block: fixed.** It is now a single `impl` with consistent `pub(crate)` visibility.

## Regressions in the changed text

The only regression is item 1 above: the r2 list rewrite added `commit_fact_update` to the audit list. Nothing else new.

**Verdict: REQUEST CHANGES.** Remove the `commit_fact_update` entry from the §3.2 audit list, and switch Tasks 3 and 4 to the inline-at-both wording.