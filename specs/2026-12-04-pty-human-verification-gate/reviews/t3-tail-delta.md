<!-- verbatim opus-review wrapper output (T3-tail DELTA 4cacba8f..HEAD), cost $0.2896 / 8 turns, head 478bf9ad. NOTE: ran unfenced — the fence file was lost in the same gateway restart that destroyed the first tail run's verdict; delta scope was a single fold commit. -->

## Review: `4cacba8f..HEAD` (T4 folds, PR #441)

I checked this with Read/Grep only. I did not run cargo or the tests.

### BLOCKER
None.

### MAJOR
None.

### MINOR

**1. The new `routed` field is also exposed over MCP, and the spec doesn't say so.**
- **Where:** `PendingReviewItem` is `#[derive(Serialize)]` (`src-tauri/src/db/proposals_review.rs:56`). `dispatch_curated_queue_list`'s sibling `curated_proposals_list` serializes the rows straight out (`src-tauri/src/tool_dispatch.rs:1229-1233`). So the new `routed: bool` (`proposals_review.rs:68`) now shows up in the MCP tool's JSON.
- **What's stale:**
  - The comment at `tool_dispatch.rs:1215-1217`, which lists "the plan's MCP shape", doesn't mention the field.
  - Spec §8 says "No app/UI change" and doesn't list an MCP output change.
- **Impact:** the change only adds a field, so it's low risk. But it widens what agents can see on that tool, and nobody has written that down.
- **Fix:** either note it in spec §8 and the dispatch comment, or mark the field `#[serde(skip)]` if the hint is meant for the CLI only.

**2. Nothing tests the routed card hint.**
- Grep for `.routed` finds only the consumer at `tools/src/cmds.rs:2595`. No test checks that `pending_review_queue` returns `routed == true` for a routed row and `false` for a normal one. The existing queue tests (`proposals_review.rs:1163`, `:1302`) don't check the field.
- **Why it matters:** the SELECT column indices moved (`:483-489`, now 8 columns). If `model` and `reasoning` were mis-indexed, the hint would silently read false, and the resolver guard would still refuse, which hides the bug.
- **Fix:** add one assertion to an existing routed-row fixture, such as the one behind `itemless_routed_reject_refuses_and_row_stays_pending`.

**3. `is_routed_correction` lost its rustdoc, and the merged comment is muddled.**
- **Where:** `proposals_review.rs:149-169`. The old `///` block for `is_routed_correction` (lines 149-157) now runs straight into the new `///` block for `is_routed_verdict` with no blank line or item between them.
- **Result:** rustdoc attaches both paragraphs to `is_routed_verdict`, and `is_routed_correction` (`:171`) has no doc at all. The combined text also says "Single definition" twice, about two different functions.
- **Fix:** move lines 149-157 below `is_routed_verdict` so they sit directly above `is_routed_correction`.

**4. The ledger rows are out of order.**
- **Where:** `specs/.../reviews/ledger.md:9-10`. The T4 row comes before the T3 row, but every other row is in chronological ladder order (rung 1 → 2 → CodeRabbit → 3).
- **Fix:** swap the two rows. This file is scaffolding deleted at Step 8, so this is only a nit.

**5. Nit: README line 72 is now hard to read.**
- **Where:** `README.md:72`. Two qualifications are packed into one parenthesised clause ("proposal decisions on human-tier corrections are app-only (routed corrections … cannot decide them), and plain CLI review resolves at agent tier, never as a person's confirmation").
- **Problem:** "human-tier corrections" and "routed corrections" are the same set described two ways, so a reader may take them as two categories.
- **Suggested wording:** "routed corrections (against a person's facts) are decided only in the desktop app; `ct proposals review` resolves everything else at agent tier, never as a person's confirmation."

### Verified clean
- **`os_account` filter (`proposals_review.rs:88-94`).** The filter is now inside `find_map`, so `USER=desktop-ui` with a valid `USERNAME` falls through to the next candidate. The reserved label still can never be returned.
- **Citation fixes.** `librarian/precedence.rs:67` really is `Self::Route => "route",`, and both comment sites cite it correctly.
- **Shared predicate.** `is_routed_verdict` matches the old inline logic exactly: the same `PRECEDENCE_MODEL` equality and `starts_with("route/")`. `is_routed_correction` delegates to it unchanged.
- **Struct construction.** `PendingReviewItem` is built only at `proposals_review.rs:505`, so adding a field breaks no other code.
- **Wording changes.** The rewritten help text in `ct.rs:294-297` and the comment in `cmds.rs:2448-2450` match spec §7.3 and §7.6 item 5. The spec edits to C3, §10 and §12 resolve the three contradictions T4 raised.
- **Audit COUNT assertion** (`ct_proposals.rs:469-476`). It is scoped to `tool = 'proposals_review_gate'` and complements the existing zero-resolution-rows check.
- **§7.6 item 7.** The residual for verbatim carriage of the reserved label is described accurately. The N1 test message points to it, and it is flagged to the owner rather than folded silently.

**Verdict: APPROVE WITH NITS. The folds are correct, with no blockers or majors. Fix items 1–2 (document the MCP field, add a `routed` assertion) before the T3-tail confirmation round. The Step-8 cleanup commit is still a merge gate.**

--- STATS: turns=8 cost=$0.2896 ---
