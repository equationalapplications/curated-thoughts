# Fable final2 verdict — bdcc28ee...03f4f851 (final fold)
# Model claude-fable-5-2, 37 turns, $2.10 (cap $4.58). VERDICT: APPROVE WITH NITS.
# 0 BLOCKER, 0 MAJOR. 3 minors (citation/wording in the new Errata) + 5 nits.
# Controller applied all 8 + ran vitest 671/0, build, tsc (Fable could not run
# gates; controller receipts at 03f4f851 and the nit commit). Substance fully
# confirmed (engine claims, CT config, ./testing trace, single-clock read,
# would_write pin, KIND_VOCAB docstring, fence commit, whitespace).

# Review: Lane 5 fold of Fable final-delta findings (`bdcc28ee...03f4f851`, branch `lane5-kind-tagging`)

The fold is sound: the Q6 Errata now acknowledges the classifier edge screen and its conclusion holds against the pinned 9.20.1 engine. What remains is minor: three citation or wording slips in the new Errata text and one comment this commit made stale.

This was a static review against the branch worktree at `03f4f851`. I ran no cargo or vitest (the vitest run was denied), and `03f4f851` has no commit body, so there is no gate receipt for the `kind_retag.rs` change, the tightened Rust assertion, or the mock regex.

## BLOCKER

None.

## MAJOR

None.

## MINOR

**1. The spec's new `wiki.ts:198` citation is off by one, caused by this same commit.**
- **Where:** `specs/2026-12-06-lane5-kind-tagging/spec.md:449`.
- **Problem:** the docstring edit at `src/lib/wiki.ts:93-94` removed a line, so the `classifier: "llm"` call moved from `:198` to `:197`. Line 198 is now the "No-progress guard" comment.
- **Fix:** cite `:197`. The "comment at `:194`" pointer still lands inside the comment (`:192-194`).

**2. Ground (c) cites lines that do not support it.**
- **Where:** `spec.md:445-446` — "probability-scored, not deterministic (`index.d.ts:238-242`)".
- **Problem:** those lines are the `resolveSystemOneEdges` docstring, which only says `systemOne.edges` defaults to `'llm'`. The probability thresholds are at `testing-DS_d9qmP.d.ts:4652-4655`, which also says uncertain answers fall through to the generative step.
- **Fix:** cite `testing-DS_d9qmP.d.ts:4652-4655` for (c). Move `index.d.ts:238-242` to "CT never sets `systemOne.edges`", where it supplies the missing link that unset resolves to `'llm'`.

**3. Ground (a) can be rebutted from CT's own code.**
- **Where:** `spec.md:442-443` — "a PRIVATE step inside `_runClassifierBackfill`, not an exported call".
- **Problem:** the step is private, but the public `runOntologyBackfill` runs it under configuration. CT already calls that with `classifier: "auto"` (`src/lib/wiki.ts:302`) and wires `classify` (`:416-418`). This is the same weakness the previous review's finding 2 raised for `updateOkfType`.
- **The conclusion still holds:** ground (b) carries it, since kept kind rows are typed and the pass never visits them.
- **Fix:** reword (a) to "not separately callable: it runs only inside the public `runOntologyBackfill` pass, over that pass's untyped candidates".

**4. (nit) The reworded test comment names a mechanism this commit removed.**
- **Where:** `src/__tests__/clearTierTypedData.test.ts:186-187` — "logged via the mock's `sql.includes` detection".
- **Problem:** the same commit replaced `sql.includes` with a regex test at `:216`.
- **Fix:** say "the mock's regex detection".

**5. (nit) "ANY SQL shape" overstates what the regex catches.**
- **Where:** `clearTierTypedData.test.ts:211-215` and `:266-270`.
- **Problem:** a re-clear that binds NULL as a parameter (`SET okf_type = ?` with `[null]`) is not detected. The Rust clear at `src-tauri/src/db/kind_retag.rs:259` uses exactly that form.
- **Fix:** say "any literal-NULL shape", or also log when the SQL has `okf_type = ?` and a null parameter.

**6. (nit) The `updateOkfType` entry still opens with the claim it then corrects.**
- **Where:** `spec.md:453-460`.
- **Problem:** it leads with "not publicly exported" and four lines later says the file "IS publicly reachable". It also treats `testing-DS_d9qmP.d.ts` as the `./testing` entry; that entry is `dist/testing.d.ts`, which re-exports from the shared chunk.
- **Fix:** lead with the accurate statement ("not exported from the supported API; reachable only through the unsupported `./testing` escape hatch") and drop the superseded wording.

**7. (nit) The rollback test's catch-block citation was already stale and is still wrong.**
- **Where:** `clearTierTypedData.test.ts:182` cites `wiki.ts:208`.
- **Problem:** the catch is at `:217` (it was `:218` before this commit). The commit edited this comment block without correcting it.

**8. (nit) The Errata rewrite dropped "(install verified = pin)".**
- **Where:** `spec.md:434-435`.
- **Problem:** the claim is still true (the worktree install is 9.20.1), and it was the evidence that answered the stale-9.18.0 history two lines above.
- **Fix:** restore the parenthetical.

## Checked and found correct

- **Engine claims in the Q6 entry:** the edge screen, the explicit-floor requirement, `p > 0.5 && p >= floor`, and "only for typing-ACCEPTED facts" all match `testing-DS_d9qmP.d.ts:26-37` and `:4645-4661`.
- **CT configuration:** `systemOne` appears nowhere in `src/` or `src-tauri/src/`, and both switch-path backfills pass `classifier: "llm"` (`wiki.ts:197`, `:231`).
- **`./testing` trace:** `package.json:14-18` exports it, `WikiMemoryTestAccess.entryRepo` is at `testing-DS_d9qmP.d.ts:4934`, the "not part of the supported consumer API" quote is at `:4920`, and `index.d.ts` has no `updateOkfType` or `EntryRepository`.
- **`kind_retag.rs`:** one clock read (`wall_now`, `:235`) feeds the bump's max (`:246`) and the outbox push (`:344`); no `outbox_now_ms` use remains in the file.
- **`ct_kind_set.rs`:** the committed JSON arm emits `would_write: report.written` (`tools/src/cmds.rs:2951`), so `["f-json-ok"]` is the right expectation for the single seeded fact.
- **`KIND_VOCAB` docstring:** `wiki.ts:93-94` now matches the code (`mode !== "off"` guard at `:191`, vocab-skip at `:129-138`).
- **`fable-t4.md` correction:** `ladder-fence.md` was added in `bdcc28ee`.
- **Previous finding 8:** the main checkout has no untracked copy of the fence file, so the merge is not blocked.
- **Whitespace:** `git diff --check` is clean.

**Verdict: APPROVE WITH NITS** — fix the off-by-one `wiki.ts:198` citation and the misattached `index.d.ts:238-242` citation (findings 1–2) before merge, and run the cargo and vitest gates on `03f4f851`, which I could not run and which have no receipt.