# Investigation — Issue #422: gate fidelity (phrase match window vs synthesis truncation)

**Date:** 2026-12-02
**Status:** Converged; owner ruling received and folded verbatim (§4)
**Lane:** `lane/422-gate-fidelity`, base `d0886cdc` (origin/main, release 3.26.1)
**Issue:** equationalapplications/curated-thoughts#422 (owner-ruled deferral out of PR #418, 2026-12-01, msg 1577483494475436063)
**Cite base:** every `file:line` below was read on disk on this branch at base `d0886cdc`.
**Correction (2026-12-03):** §1.1's "same full-doc rule" reading for the
non-harvested loader and the exact fixture-size figures below are corrected
in `spec.md` (§1.1 item 2 and the §6 research receipts) — the non-harvested
loader had no phrase check before this lane. This file is the converged
decision record; the spec is authoritative.

## 1. Verified current-state evidence

The leave-out benchmark gate scores whether a fixture's key phrases end up
in (for `keep`) or stay out of (for `leave_out`) the facts synthesis
extracts. Two surfaces in that pipeline disagree about how much of
`doc.md` participates:

1. **Fixture loader validates against the FULL document.**
   `load_one_harvested` (`src-tauri/src/librarian/synthesis.rs` ~:8768)
   enforces spec §5.3 Rule 3 per label: every key phrase must be a
   normalized substring of the whole `doc.md`
   (`norm_body.contains(a.as_str())`, ~:8879, where
   `norm_body = normalize(&body)` is the entire file). The same full-doc
   rule applies to the non-harvested fixture loader path (`Fixture`).
2. **A replayed gate truncates the prompt the model sees.**
   `run_one` (~:6849) seeds ONE `ChunkRow` carrying the full `fix.body`
   and calls `run_synthesis_with_completer`. That call assembles
   `full_context = candidates_section + context_body (+ structural)`
   (~:1695-1701) and then `let truncated = truncate_context(&full_context);`
   (~:1702). `truncate_context` (`~:942`) keeps only the first
   `CONTEXT_BYTE_LIMIT` **characters** — the constant at `synthesis.rs:20`
   reads `4000`; despite the name it counts chars, not bytes
   (`char_indices().nth(...)`). Only `truncated` reaches the completer.
3. **Verdict scoring.** `execute_unit_on_conn` (~:7107) calls
   `phrases_hit(&bodies, &fix.key_phrases)` (~:6621; normalize + any-of
   containment) over `fact_bodies(conn, doc_id)` (~:6806) — extracted
   `fact_add`/`fact_update` bodies scoped to the fixture's doc.
4. **Overhead is variable, not constant.** `candidates_section` comes from
   `format_candidates_section(&candidates)` and grows with the candidate
   count; `context_body` carries a `[label] ` prefix and chunk headers.
   So the amount of raw `doc.md` text surviving the 4000-char window is
   not a fixed constant; the fixture README estimates ~3800 chars of the
   document reach the model.

**Consequence:** a fixture whose key phrase lives past the truncation
boundary passes Rule 3 at load time, but during a replayed gate the model
never receives the passage. A `leave_out` "pass" on such a phrase cannot
be distinguished from "the model never had the chance to leak it." A
straddling phrase is worse: char 4000 can cut it MID-phrase, and
containment silently fails on the truncated side.

## 2. Empirical probe (live exposure)

- Every committed non-harvested `leave_out` fixture is tiny: largest
  `src-tauri/tests/fixtures/leave_out/*.md` is **261 bytes**. All are deep
  inside the window. **No committed fixture is affected today.**
- The harvested corpus in-repo is **empty**: `src-tauri/tests/fixtures/`
  `leave_out_harvested/` contains only `README.md` (`hv_*` packs are
  promoted out-of-band and never enter the git corpus). The exposure is
  **preventive**: it governs the future harvested corpus, whose docs come
  from real rejected Librarian proposals and can exceed 4000 bytes.
- The #418 closeout's warning bullet DID land:
  `src-tauri/tests/fixtures/leave_out_harvested/README.md:142-150` tells
  authors to keep target passages inside the window and points at this
  issue. It is guidance with **no enforcement** — the loader will still
  accept an out-of-window fixture.

## 3. What the ruling must decide (now decided — §4)

The issue's contract fork: (a) the phrase match applies the same
truncation the model sees, or (b) the gate is documented as a mechanical
full-document check that deliberately exceeds the model's window.

## 4. Owner ruling — VERBATIM (Kurt, 2026-12-02, Discord msg 1577833383864574013)

> 1 — enforce truncation-aligned validation in the fixture loader (RED-first
> test + spec fold), reusing the real synthesis context-truncation logic
> rather than a hardcoded byte constant.
>
> Pin two small guardrails in the spec so T3/T4 don't bounce on edge cases:
> 1. **Validate against the surviving document slice, not prompt framing:**
>    Check key-phrase containment (including phrases cut mid-phrase at the
>    UTF-8 truncation boundary) against the exact post-truncation `doc.md`
>    slice produced by synthesis assembly — not against surrounding prompt
>    header/template text — so phrases can't false-match static wrapper
>    wording.
> 2. **Clear error diagnostics + tight visibility:** Distinguish "key phrase
>    missing from `doc.md`" vs. "key phrase truncated out of synthesis
>    window" in the loader error message so harvested-fixture authors know
>    right away how to trim `doc.md`, and keep any shared `synthesis` helper
>    `pub(crate)` per our #418 OQ-2 rule.
>
> Proceed with the #422 spec pass under announced spend caps.

**Announced caps (controller, 2026-12-02 ~19:05 ET):** Opus author ≤$6;
T1.5 rungs ≈$0.5 total; T3 Opus delta reviews ≤$4; ladder soft cap ≈$12.
Option 2 (docs-only) is rejected by the ruling; nothing further to decide.

## 5. Design facts the spec must resolve (all tree-verified)

1. **Load-time vs replay-time enforcement.** The ruling says "fixture
   loader"; but at load time there is no DB, and the assembled context's
   `candidates_section` length is data-dependent (it needs candidates from
   a seeded DB, §1.4). The gate replay (`execute_unit_on_conn` / `run_one`)
   HAS the seeded DB and can compute the true assembled context before the
   completer call. The spec must pick the enforcement point(s): e.g. exact
   validation at replay time via the real assembly path, plus (if desired)
   a load-time conservative check derived from the same code, with the two
   distinct diagnostics of guardrail 2. Both must reuse the real
   `truncate_context` logic — a magic byte constant is ruled out.
2. **Char boundary, not byte boundary.** `truncate_context` cuts at
   `char_indices().nth(4000)` — chars, not bytes (constant name says
   BYTE_LIMIT; the README says "4000-character"). Mid-phrase cuts are
   possible at any multi-char phrase boundary; the UTF-8 boundary note in
   guardrail 1 is about this cut (char-aligned, never mid-codepoint).
3. **Visibility.** Any extracted shared helper (assembly or
   slice-extraction) stays `pub(crate)` per #418 OQ-2 — no public API
   growth from test-support code.
4. **False-match surface.** Containment must be checked against the
   surviving `doc.md` slice only — not `candidates_section` headers or
   `[label] ` prefixes — so a phrase can never "pass" by matching wrapper
   text (guardrail 1).
5. **RED-first.** The failing test lands before the enforcement change
   (repo SOP): a fixture with a key phrase past the window must be
   refused with the "truncated out of synthesis window" diagnostic
   (distinct from "missing from doc.md").
6. **Naming hazard (standing lesson):** when a RED test seeds sibling
   fixture directory names, never make one a case-variant of another
   (`HV_001` beside `hv_001`) — case-insensitive CI filesystems fail
   `create_dir` with EEXIST in the test's own setup.

## 6. Rejected alternatives

- **Docs-only (contract option b)** — rejected by the owner ruling §4;
  it documents the vacuous-pass defect rather than removing it.
- **Hardcoded conservative budget (e.g. "phrases must be in the first
  3800 chars")** — ruled out by the ruling's "rather than a hardcoded byte
  constant"; the real overhead is data-dependent (§5.1) and a constant
  both over- and under-rejects.
- **Grow the model window instead** — out of scope; production synthesis
  behavior is not this lane's subject (the issue scopes the contract to
  the gate/loader side; changing `CONTEXT_BYTE_LIMIT` is a production
  trade with its own cost profile).
