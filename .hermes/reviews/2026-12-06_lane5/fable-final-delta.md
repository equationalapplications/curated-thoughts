# Fable final delta verdict — 2c22f227...bdcc28ee (confirm fold)
# Model claude-fable-5-2, 56 turns, $3.05 (cap $4.80). VERDICT: REQUEST CHANGES.
# 0 BLOCKER. MAJOR 1: Errata "LLM-proposal-gated" false about the ENGINE - 9.20.1
# has a classifier edge screen (auto + minConfidence.edges floor; confident yes
# applies, no LLM proposal). Conclusion SURVIVES: private step, untyped-facts-only
# (kept kind rows never visited), probability-scored; CT forces classifier llm on
# switches. Controller VERIFIED premises in the 9.20.1 dist (testing dts 26-37,
# 4645-4659: "Edge outcomes are evaluated only for typing-ACCEPTED facts") + CT
# config (wiki.ts:198 classifier llm). F2 verified: ./testing export exposes
# WikiMemoryTestAccess.entryRepo. Findings 2-8 ride the fold.

# Review: Lane 5 fold of Fable confirmation findings (`2c22f227...bdcc28ee`, branch `lane5-kind-tagging`)

The code and test changes are sound, but the rewritten Q6 Errata entry again rests on a wrong reading of the engine, so I am requesting changes.

This was a static review against the branch worktree at `bdcc28ee`. I ran no cargo or vitest (the vitest run was denied), and `bdcc28ee` has no commit body, so no gate receipt exists for the new Rust test or the mock change. `gh` was denied, so issues #451 and #452 are unconfirmed.

## BLOCKER

None.

## MAJOR

**1. The re-traced Q6 Errata entry draws a false inference from `resolveSystemOneEdges`.**
- **Where:** `specs/2026-12-06-lane5-kind-tagging/spec.md:436-441` — "`resolveSystemOneEdges` resolves `'auto' | 'llm'` … so edge writes are LLM-proposal-gated."
- **What the pinned 9.20.1 engine says:** `'auto'` is the non-generative edge mode. Under `systemOne.edges: 'auto'` plus a `minConfidence.edges` floor, the classifier screens per-fact edge questions and confident "yes" answers apply the edge with no LLM proposal (`dist/testing-DS_d9qmP.d.ts:26-37`, `:4645-4659`).
- **The cited lines point there:** the docstring at `index.d.ts:238-242` names `specs/edge-suggestions-system-one`.
- **Why it matters:** the owner's Q6 condition was "an existing deterministic, local (non-LLM) engine call". The record closes that branch by denying that the one path resembling it exists. This fold's purpose was a truthful Errata, and this is the same class as the confirm review's finding 1.
- **The conclusion probably survives:** from the type docs, the screen is a private step (`_runClassifierBackfill`), asks only about untyped facts so kept kind rows are never visited, and is probability-scored rather than deterministic. I read the `.d.ts` docs only, not the JS.
- **CT's own configuration:** CT never sets `systemOne.edges` (`src/lib/wiki.ts:436-438`), and the switch forces `classifier: "llm"` (`src/lib/wiki.ts:198`). So "LLM-proposal-gated" is true of CT as configured, not of the engine.
- **Fix:** reword the entry to say the classifier edge screen exists, and why it does not meet the condition. State the LLM-gated claim as a fact about CT's configuration.

## MINOR

**2. The `updateOkfType` trace entry omits the `./testing` subpath.**
- **Where:** `spec.md:443-448`.
- **What holds:** `index.d.ts` has zero occurrences of `updateOkfType` and `EntryRepository` (verified).
- **What is missing:** the package publicly exports `./testing` (`package.json:14-18`). Its `WikiMemoryTestAccess` exposes `entryRepo: EntryRepository` (`testing-DS_d9qmP.d.ts:4920-4934`), marked "not part of the supported consumer API".
- **Fix:** say "reachable only through the unsupported `./testing` escape hatch", so the record cannot be falsified by one import.

**3. The `fable-t4.md` correction is now wrong on both counts.**
- **Where:** `.hermes/reviews/2026-12-06_lane5/fable-t4.md:89-92`.
- **Problem:** it still says the fence is "absent from the branch" and "mirrored in this archive's header". This diff commits `ladder-fence.md` to the branch, and the header (`:1-6`) holds only a path pointer.
- **Fix:** replace the text with "committed to this archive in `bdcc28ee`".

**4. The new `KIND_VOCAB` docstring sentence states the wrong behaviour.**
- **Where:** `src/lib/wiki.ts:91-95`.
- **Problem:** "the operator-slug rows are simply left cleared" is false; operator-assigned kinds are `KIND_VOCAB` slugs and are kept. It presumably means ontology-slug rows.
- **Also:** "which is why the clear skips…" inverts the cause, since the skip is the Q6 ruling and not a consequence of `off` skipping the backfill. "The kind-slug rows it can" is unexplained.
- **Fix:** "On a switch to `off` no backfill runs, so ontology-typed rows stay cleared and kind rows keep their slug."

**5. (nit) The new committed-run test pins only the key's presence.**
- **Where:** `tools/tests/ct_kind_set.rs:470-473`.
- **Problem:** `would_write: []` on a committed run would pass. `report.written` is a `Vec<String>` (`src-tauri/src/db/kind_retag.rs:51`).
- **Fix:** assert `v["would_write"] == json!(["f-json-ok"])`.

**6. (nit) Two comments in the rollback test still describe the old mock.**
- **Where:** `src/__tests__/clearTierTypedData.test.ts:185-187` and `:264-266`.
- **Problem:** both say the dual-shape mock "logs and applies" re-clears; logging is now any-shape (`:214`).
- **Also:** the substring check misses `SET x = ?, okf_type = NULL` and lowercase `null`. `/okf_type\s*=\s*NULL/i` would cover them.

**7. (nit) `kind_retag.rs:233-235` keeps a parenthetical with no purpose.**
- **Problem:** after the `bump_ms` rename nothing shadows `now_ms`, so the "read BEFORE" ordering note explains nothing.
- **Fix:** the confirm review's finding 12 suggested a single clock read, reused at `:246`; that removes the note.

**8. (nit) The main checkout's untracked fence copy will block the merge.**
- **Where:** `.hermes/reviews/2026-12-06_lane5/ladder-fence.md` in the main checkout, now tracked on the branch.
- **Problem:** git refuses to overwrite an untracked file, so the first pull after merge aborts until that copy is removed.
- **Unchecked:** the first 12 lines match the committed blob; I did not byte-compare the rest.

## Checked and found correct

- **Rename:** `bump_ms` feeds the UPDATE (`kind_retag.rs:265`), `outbox_now_ms` feeds the push (`:344`), and no value use of `now_ms` remains.
- **Drain citation:** `ORDER BY created_at ASC, rowid ASC` is at `src-tauri/src/outbox/mod.rs:113`. All four citations are updated and no `:89` remains.
- **Pin history:** `bed8bfa4` (2026-11-28) set 9.20.1; the worktree install is 9.20.1 and the main checkout's is the stale 9.18.0.
- **Prompt quote:** "optionally propose edges" is present in the 9.20.1 dist.
- **`ladder-c3.md`:** the header and body are restored to the original text of `99a7638a`, with the correction appended.
- **New Rust test:** the helper signatures match. The committed JSON arm prints one object with `executed` and `would_write` and returns 0 when nothing is refused (`tools/src/cmds.rs:2947-2959`).
- **Spec body:** `:12` and `:263` no longer contradict the `Implemented` status.

**Verdict: REQUEST CHANGES** — reword the Q6 Errata entry to acknowledge the classifier edge screen and say why it fails the owner's condition (finding 1); findings 2–8 can ride the same fold.