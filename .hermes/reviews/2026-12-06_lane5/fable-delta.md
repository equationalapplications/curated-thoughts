# Fable delta verdict — bd4689e6..05f73d24 (fold of Fable T4)
# Model claude-fable-5-2, 44 turns, $3.20 (cap $6.50). VERDICT: REQUEST CHANGES.
# 0 BLOCKER. 1 MAJOR: F6 test vacuous (TEXT affinity converts 42 to 42; seed a
# BLOB via x-char-2A, assert typeof=blob then foreign-type(<blob>)).
# F2-F6 MINOR (rollback mock dual-shape + beforeEach; Errata self-contradiction
# -> trace-fact-only + Q3 pointer; KIND_VOCAB comment "backfill re-writes" false;
# F7 json key decision record; engine version in Errata). F7-F11 nits.
# Verified correct: typed refusal downcast, error routing, refusal count, removed
# symbols, F8 fixes, records (status/module order/CONTRIBUTING ops+bound).

# Review: Lane 5 fold of Fable T4 findings (`bd4689e6...05f73d24`, branch `lane5-kind-tagging`)

The production changes are sound, but the test added for F6 never exercises the fixed path, and the F1 rollback test misses the regression it was written for.

This was a static review against the branch worktree. I ran no cargo, vitest or sqlite3 (sqlite3 was denied). I could not search the engine package's `.d.ts` files, so the "`updateOkfType` is not exported" claim is unchecked.

## BLOCKER

None.

## MAJOR

**1. The F6 test never produces a non-TEXT cell, so it passes on the pre-fix code.**
- **Where:** `src-tauri/tests/kind_retag.rs:295-317`; the write is `SET okf_type = 42` at `:300`.
- **Why it is vacuous:** the production DDL declares `okf_type TEXT` (`src-tauri/src/db/okf_ddl.rs:31`), and the test uses that DDL via `open_in_memory`. SQLite's TEXT affinity converts the integer to the text `'42'` on storage. Classification therefore takes the ordinary `Value::Text` arm and refuses it as `foreign-type(42)`.
- **Consequence:** the new `Integer`, `Real` and `Blob` arms of `okf_type_cell` (`src-tauri/src/wisdom_kind.rs:138-146`) have zero coverage, and `slug.contains("42")` holds either way. The doc comment's "(e.g. INTEGER 42)" is false for this fixture.
- **Related:** under the shipped DDL only a BLOB can be non-TEXT in this column, so the `<integer N>` and `<real N>` arms are unreachable outside a hand-built table.
- **Fix:** seed a BLOB (`SET okf_type = x'2A'`), assert `typeof(okf_type) = 'blob'` first, then assert `foreign-type(<blob>)`. If the integer and real arms should stay covered, add a case on a table whose column has no TEXT affinity.

## MINOR

**2. The item-15 rollback test cannot detect the regression F1 named.**
- **Where:** `src/__tests__/clearTierTypedData.test.ts:195-216` (mock) and `:240-249` (assertions a and b).
- **Problem:** the mock records a `clear` event and mutates `rows` only for the exact vocab-skip SQL shape. A catch block that re-clears with the old unconditional shape is neither logged nor applied.
- **Effect:** that unconditional re-clear is the one that would erase operator kinds, and it passes all three assertions. Assertion (b) cannot fail under this mock at all. Only a re-clear through `clearTierTypedData` itself is caught.
- **Disclosure is wrong:** the comment at `:183-186` says a re-clearing regression "must fail it".
- **Fix:** reuse the dual-shape mock the sibling test already has at `:128-132` (added for ladder c3 F3), and count any `SET okf_type = NULL` after the failure.

**3. The new rollback `describe` has no `beforeEach` and depends on leftover state.**
- **Where:** `src/__tests__/clearTierTypedData.test.ts:187`.
- **Problem:** it relies on the previous `describe`'s last test leaving the selection at `schema-org`. If an earlier test ends on `schema-software-org`, `applyOntologyChange` returns early (`src/lib/wiki.ts:168`) and `rejects.toThrow` fails for an unrelated reason.
- **Fix:** repeat the `clearAllMocks` / `__resetOntologySelectionForTests` / `initWorkspaceId` setup from `:58-62`.

**4. The Rule 12 record disagrees with itself again.**
- **Where:** `CONTRIBUTING.md:235-244` and `specs/2026-12-06-lane5-kind-tagging/spec.md:435-438`.
- **Problem:** CONTRIBUTING now gives the Q3 grounds (one additive-only write, no retype or clear, no Rust route) and says the engine "exposes" `updateOkfType`. The Errata it cites says `updateOkfType` is "not publicly exported" and that this "is the grounds for the Rule-12 exception".
- **Why it matters:** this is T4 F4's contradiction moved into the Errata by the F3 fold, in a section that carries INTENT authority.
- **Fix:** reword the Errata as a trace fact only, and point to Q3 (`spec.md:223`) for the grounds.

**5. The rewritten `KIND_VOCAB` comment is wrong in a new way.**
- **Where:** `src/lib/wiki.ts:86-89`.
- **Problem:** "they survive the switch because the backfill re-writes them" is false. They survive because the clear skips them; the backfill is additive-only (`:108`) and never rewrites a row that still holds a slug.
- **Also:** `:86` still calls the slugs "manifest-independent" while the next clause says the manifest-driven backfill writes them, and `:117` still says "not manifest-derived".
- **Fix:** say that operator and librarian tags must outlive a switch, so the clear skips every row holding a vocabulary slug whoever wrote it.

**6. F7 was folded only for the text line, and that is not disclosed.**
- **Where:** `tools/src/cmds.rs:2951`.
- **Problem:** a committed run still emits the JSON key `would_write` beside `executed: true`. T4 F7 named that key; the commit message lists F7 as folded.
- **Fix:** keeping the key stable for machine readers is defensible, but record it as a decision in the Errata or PR body, or add a `written` key.

**7. (nit) Engine version in the new Errata does not match the pin.** `spec.md:432` says the edge trace was on engine 9.18.0; `package.json:50-51` pins 9.20.1. The deleted plan was the only source, so state which version was actually traced.

**8. (nit) "concurred in C1" is unsupported.** `spec.md:409-411` now correctly credits controller item 4 (`t1-review-r1.md:66`). But "C1" in that file (`:83`) is a spec-clause check on task versus absent ids, and no `ladder-c*.md` mentions precedence. Drop it or name the source.

**9. (nit) Spec body still describes an open branch.** `spec.md:12`, `:164` and `:263` say the plan "records" or "traces" the result and that it is "not yet traced", under a status of `Implemented`. Add a pointer to the Errata entries.

**10. (nit) Assertion messages are silently dropped.** `clearTierTypedData.test.ts:235` and `:238` pass a second argument to `toBeGreaterThan`. Vitest ignores it, and `tsconfig.json:24` excludes tests from typecheck so nothing flags it. Use `expect(value, 'message')`.

**11. (nit) The archived verdict points at an untracked file.** `.hermes/reviews/2026-12-06_lane5/fable-t4.md:6` cites `ladder-fence.md (main checkout)`, which is untracked on main and absent from the branch.

## Checked and found correct

- **Typed refusal (F5):** `KindSetAllRefused` is returned with no context wrapper, so the downcast at `cmds.rs:2911` works. The transaction rolls back on drop, and no post-rollback classify remains.
- **Error routing:** non-refusal errors still fall through to `Err(e)`, and the dry-run upgrade-hint guard still runs first.
- **Refusal count:** `classifications.len()` equals the deduped id count because `id` is the primary key.
- **Removed symbols:** `now_ms_utc` and `db_fingerprint()` have no remaining users; `seed_fact` is still used in `ct_kind_set.rs`.
- **F8 fixes:** the distinctive body makes the audit assertion falsifiable, the dedupe test now names 50 distinct ids across 60 flags, and the dry-run test uses the WAL-aware fingerprint plus row counts.
- **Records:** `lib.rs` module order is sorted, the status line reads `Implemented`, and CONTRIBUTING now carries the three operations and the `KIND_VOCAB` bound per Q3.

**Verdict: REQUEST CHANGES** — make the F6 test seed a real non-TEXT (BLOB) cell so it can fail (finding 1) and tighten the rollback mock (finding 2); findings 3–11 can ride the same fold.