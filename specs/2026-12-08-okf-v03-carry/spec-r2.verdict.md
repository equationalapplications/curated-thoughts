# Delta review, cycle 2: okf-v03-carry spec rev 3

I checked the rev 3 text against the prior findings. I did not re-read the worktree code in this cycle.

## Prior findings

**M1: partly fixed.**
- **Fixed:** the fields are now private. The only constructors are `absent_at_writer()` and `from_row`, and there is no `Default`, so a struct literal can no longer bypass the audit.
- **Fixed:** the audit now names an exact 11-site list.
- **Not fixed: the expected count is still ambiguous.** The prior finding pointed out that Task 1 implies one `let` per site, which gives about 6 hits, not 11. That text is unchanged:
  - Task 1 still says the INSERT is "bound from `OkfV03Cols::absent_at_writer()` (the same binding is passed to the builder)".
  - Task 3 still says it is "bound from `OkfV03Cols::absent_at_writer()`, which is also passed to the builder".
  - §3.2 instead requires 11 separate hits, one for the INSERT bind and one for the builder call at each site.
  - **Failure:** a reasonable implementer writes `let okf = OkfV03Cols::absent_at_writer();` once per function and gets 6 hits. That fails the "EXACTLY these 11" gate, or the reviewer waives it, and then the gate means nothing.
  - **Fix:** say which form is required. Either call the constructor inline at both the bind and the builder call, or use one `let` per function and change the list to 6 function-level sites.
- **New gap: the step-5 filter does nothing.** The command is `rg -n … | grep -v ' mod tests'`. `rg` prints only the matching line, and that line never contains "mod tests", so the filter removes nothing. Every test hit stays in the output, and the reviewer falls back to the "eyeball" step every time.
  - **Fix:** exclude test code properly, for example by using each file's `mod tests` line number as a cutoff, or by listing the test hits that are allowed.
- **New gap: the list is pinned to pre-edit line numbers.** The 11 sites are given as current lines such as `:1902` and `:1948`. The implementation adds columns and binds above several of these lines, so after the edit none of them will match.
  - **Fix:** identify each site by file and function (for example `commit_fact_add`, INSERT bind and builder call) rather than by line number.

**m1: fixed.** All RED tests now contain `okf_v03`. One nit: `promote_draft_okf_v03_queue_confirm_carries_keys` lives in `queue.rs` and tests the queue-confirm path, so the `promote_draft_` prefix is misleading.

**m2: fixed.** Task 5 now states `from_row(r, 25)` and explains why.

**m3: partly fixed.** "Q1 default" is now "Q1 ruling", and there is a rev-3 changelog line. But the frontmatter still says `status: draft-rev-2 (Q0/Q1 resolved)` while the body says "Draft — rev 3", so the two markers still disagree. That is the exact mismatch the finding asked to fix.

**m4: fixed.** The cites are now `commit.rs:637` and `wisdom.rs:583`.

## Regressions in the changed text

**The illustrative code block in §3.2 contradicts itself** (nit, but this is the type that enforces the gate).
- It has two `impl OkfV03Cols` blocks, and both declare `from_row`.
- The first declares `pub(crate) fn from_row`, the second `pub fn from_row`.
- The commented-out `const fn absent_at_writer` body is missing its closing `}`.
- **Failure:** an implementer copies the second block and makes `from_row` `pub`. That does not break the gate, but the visibility the spec wants becomes unclear.
- **Fix:** collapse it into one block with consistent `pub(crate)` visibility.

**Verdict: REQUEST CHANGES.** Two things are needed: settle whether the audit expects 11 inline calls or 6 per-function bindings (Tasks 1 and 3 versus §3.2), and make the audit identify sites by function and exclude test code properly. The frontmatter status marker and the code block are nits.