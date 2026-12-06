```
VERDICT — cycle 2
VERDICT: REQUEST CHANGES

FOLD DEFECTS:
- MAJOR — specs/2026-12-06-intent-charter-revision/spec.md:142-146 (§Gates, added in 1af57b06):
  The record of which reviews were swapped in gets the 2026-11-27 ruling wrong.
  CONTRIBUTING.md §Review ladder says the GLM rung may be replaced by "a second Claude
  review (a Fable design and code review plus `/code-review`)", and that the swap is
  recorded in the spec and the PR body. The new text says the pair is Opus plus Fable,
  and then that "controller adjudication is the GLM rung".
  That doesn't hold together. If Fable is the second review, Fable replaced GLM, so
  controller adjudication is not a rung. The ruling's required `/code-review` leg is
  then missing from the record; the CodeRabbit round folded in bfab2bb8 is not
  `/code-review`. The ruling allows no "controller adjudication" swap.
  Fix: record "Opus rung = Opus 5.5 review; GLM rung replaced per 2026-11-27 by Fable
  design+code review + `/code-review`", and confirm `/code-review` actually ran. If it
  didn't, run it, or record the gap for the owner to decide. The PR body must match.
- nit — spec.md:109-111: the new `.gitignore` deliverable says it "untrack[s]
  work-session scratch". `.gitignore` only ignores files; the untracking was done in
  0d9a8318. Reword to "ignore".

NEW FINDINGS:
- nit — docs/ROADMAP.md:183-184: the edited line
  ("`CONTRIBUTING.md` §Mechanics by rule). The CLI edge is ruled (2026-12-01, D14): the Librarian database sweep")
  is still far past the file's wrap width. The fold reflowed lines 122-136 but not this
  one.
- nit — AGENTS.md:26-28: the wrap is ragged ("§Standing exceptions); single-PR" / "waivers live in…").
- nit — CONTRIBUTING.md:83-84 (E2): "which rule 12's §Standing-exceptions exception
  covers" reads clumsily. Suggest "…covered by rule 12's standing-exceptions carve-out
  and the INTENT preamble." Wording only; this doesn't touch the ruled divergence.
- unverified — spec.md:119-127: I couldn't confirm that #445, #446 and #447 exist and
  match (gh access was denied in this session). The controller should check them
  before merge.
- Checks that passed:
  - The fourth Strict refusal string matches src-tauri/src/librarian/synthesis.rs:190.
  - The INTENT preamble's precedence sentence ("Where a §Standing exceptions entry names
    a rule, that exception governs") settles the E2/E3 conflicts.
  - E3 now agrees with its source (contradiction-precedence spec.md:40-42) and with
    INTENT rule 3.
  - The edits to the ROADMAP Step 2 body are allowed. Step 2 has no step-level done
    mark (only per-issue lines; #363 and #397 are still open), so its body isn't frozen
    under "How status works".
  - The D14 pointers at ROADMAP lines 186-190 and 332-333 now point at CONTRIBUTING
    instead of INTENT, consistently.

RESIDUALS: none. All cycle-1 findings are fixed:
  - MAJOR-1: E3 wording (CONTRIBUTING.md:86-92).
  - MINOR-1: precedence sentence in the INTENT preamble (INTENT.md:13-14).
  - MINOR-2: heal bullet now states only the end state (CONTRIBUTING.md:253-257).
  - MINOR-3: ROADMAP past tense and reflow at lines 122-136.
  - MINOR-4: stale line counts dropped from the spec.
  - MINOR-5: "AI reviews" now matches between INTENT Part 7 and CONTRIBUTING.
  - Nits: INTENT/AGENTS wrap and the `.hermes/plans/` ignore exception.
```