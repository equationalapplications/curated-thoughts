# Spec — Issue #422: truncation-aligned key-phrase validation for the leave-out gate

**Date:** 2026-12-02
**Status:** Implemented 2026-12-03 (PR #435)
**Branch:** lane/422-gate-fidelity
**Priority:** P3 — test-infrastructure gate fidelity. No production ingest, recall or injection behavior changes.
**Cleanup:** per `AGENTS.md`, `plan.md` and `LEDGER.md` are transient scaffolding deleted in the same-PR cleanup commit; `investigation.md` STAYS in this folder (plan-review r1 MINOR-5 — the lane's converged decision record, tracked precedent exists in `specs/`).

**Inputs:** `investigation.md` (this folder; owner ruling verbatim in §4),
`INTENT.md`, issue equationalapplications/curated-thoughts#422.
**Cite base:** every `file:line` below was read on disk on this branch
(base `8537b11a`). All `synthesis.rs` cites mean
`src-tauri/src/librarian/synthesis.rs`.

## Terms

- **Assembled context** — the `full_context` string that synthesis builds
  before truncation (`synthesis.rs:1697-1701`).
- **Window** — the first `CONTEXT_BYTE_LIMIT` characters of the assembled
  context. `truncate_context` keeps the window and drops the rest.
- **Surviving slice** — the part of the fixture document text that lies
  inside the window. It holds document text only, never wrapper text.
- **Wrapper text** — every part of the assembled context that is not
  document text: the candidates section, the tier label line, the
  `[source: ...]` header and the `[C1] ` chunk label.
- **Window check** — the new load-time validation that this spec adds.

## 1. Problem

The leave-out gate scores key phrases against the facts that synthesis
extracts. The fixture loaders validate key phrases against the full
document. The model sees only the window. A phrase past the window passes
validation, but the model never receives it. A `leave_out` pass on that
phrase is vacuous: it cannot show that the model chose to leave it out.

### 1.1 Verified current state

1. **The harvested loader checks the full document.**
   `load_one_harvested` (`synthesis.rs:8757`) sets
   `norm_body = normalize(&body)` over the whole `doc.md`
   (`synthesis.rs:8840`). Rule 3 (`synthesis.rs:8876-8880`) asserts
   `norm_body.contains(a.as_str())` and panics with
   "phrase {a:?} is not a substring of doc.md".
2. **The non-harvested loader does no phrase check.** `load_fixtures`
   (`synthesis.rs:6653-6727`) checks the manifest hashes, the class and
   the 40/40 counts. It does not check key phrases. The full-document
   phrase check for this corpus lives in the validator test
   `leave_out_sidecars_have_four_distinct_in_body_phrases`
   (`synthesis.rs:7762-7774`), not in the loader. The investigation §1.1
   says "the same full-doc rule applies to the non-harvested fixture loader
   path"; this spec corrects that statement.
3. **Synthesis truncates the assembled context.**
   `run_synthesis_areas_with_completer` builds `candidates_section`,
   `context_body` and `structural` (`synthesis.rs:1694-1696`), joins them
   into `full_context` (`synthesis.rs:1697-1701`), and calls
   `truncate_context(&full_context)` (`synthesis.rs:1702`). Only the
   truncated text reaches the completer, as
   `"Document to analyze:\n\n{truncated}"` (`synthesis.rs:1800`).
   Synthesis adds that prefix after truncation, so it takes no window
   space.
4. **The window counts characters.** `truncate_context`
   (`synthesis.rs:942-949`) cuts at
   `char_indices().nth(CONTEXT_BYTE_LIMIT)`. `CONTEXT_BYTE_LIMIT` is
   `4000` (`synthesis.rs:20`). The cut is always on a `char` boundary,
   never inside a UTF-8 code point. The cut can fall inside a key phrase.
5. **Wrapper text has variable length.**
   - `format_candidates_section` (`synthesis.rs:642-661`) grows with the
     candidate count. With no candidates it is one fixed line
     (`synthesis.rs:643-645`).
   - `assemble_librarian_context` (`src-tauri/src/librarian/mod.rs:30-67`)
     writes a tier label line and a `[source: {path} | lines {a}-{b}]`
     header before each chunk. The header length depends on the path.
   - `assemble_numbered_context` (`synthesis.rs:663-673`) inserts
     `[C1] ` before the chunk text, at the position that `body.find`
     returns (`synthesis.rs:667-669`).
6. **Both replay paths assemble on a fresh database.**
   - `run_one` (`synthesis.rs:6849-6880`) seeds one document and one
     `ChunkRow` that holds the full `fix.body` (`synthesis.rs:6855-6865`),
     then calls `run_synthesis_with_completer`.
   - The non-harvested gate calls `run_one` through `execute_unit`, on a
     new `open_in_memory()` connection per unit (`synthesis.rs:7170`).
   - The harvested replay calls `run_one` from `replay_harvested_core`,
     on a new `open_in_memory()` connection per fixture
     (`synthesis.rs:9118-9122`). It sets the path to
     `format!("harvested/{}.md", hf.name)` (`synthesis.rs:9114`).
   - `load_candidate_entities` (`synthesis.rs:517-640`) reads the
     connection it receives; its only input from outside the seed is the
     clock (`synthesis.rs:589`), which filters candidate facts by validity
     time. On a fresh in-memory database there are no `curated_entities`
     rows, so it always returns no candidates and
     `format_candidates_section` emits the fixed line
     (`synthesis.rs:643-645`). A fresh database with the same seeding
     therefore yields the same candidates section at load time and at
     replay time.
   - Unit tests also call `execute_unit_on_conn` on pre-seeded
     connections (`synthesis.rs:7102-7105`). Those tests use stub
     completers. They are not gate runs, and this spec does not cover them.
   - The non-harvested `Fixture.path` is the absolute `.md` path
     (`synthesis.rs:6709`). Its header length therefore depends on the
     checkout location.
7. **Scoring.** `execute_unit_on_conn` (`synthesis.rs:7107-7142`) and
   `replay_harvested_core` (`synthesis.rs:9128-9133`) call `phrases_hit`
   (`synthesis.rs:6621-6624`) over the bodies from `fact_bodies`
   (`synthesis.rs:6806`).
8. **Live exposure is zero today.** `src-tauri/tests/fixtures/leave_out_harvested/`
   holds only `README.md`. The largest non-harvested fixture is
   `keep_15.md` at 261 bytes; the largest `leave_out_*.md` is 253 bytes.
   No committed fixture reaches the window edge. The change is preventive.
9. **The README warns but nothing enforces.**
   `src-tauri/tests/fixtures/leave_out_harvested/README.md:142-152` tells
   authors to keep target passages inside the window. The loader still
   accepts an out-of-window fixture.

## 2. Approach

### 2.1 The decided contract (owner ruling option 1, 2026-12-02)

A key phrase is valid only when it is inside the surviving slice. The
fixture loader must enforce this rule. The loader must compute the
surviving slice with the real synthesis assembly and the real
`truncate_context`. The loader must not use a hardcoded size.

The ruling adds two guardrails (investigation §4):

1. The loader checks containment against the surviving slice only.
   Wrapper text must never satisfy a key phrase.
2. The loader reports two distinct diagnostics: "missing from `doc.md`"
   and "truncated out of synthesis window". Any shared `synthesis` helper
   stays at or below `pub(crate)`.

The rule applies to `keep` labels and `leave_out` labels. A `keep` phrase
past the window is a certain miss. A `leave_out` phrase past the window is
a vacuous pass. Both corrupt the score.

### 2.2 Enforcement point: exact validation at load time

The investigation §5.1 assumed that load time cannot know the wrapper
length, because the candidates section needs a seeded database. The tree
shows a narrower fact (§1.1 item 6):

- Both replay paths assemble on a fresh in-memory database.
- A fresh in-memory database has no `curated_entities` rows, so the
  candidates section is always the fixed no-candidates line
  (`synthesis.rs:643-645`). The same seeding therefore gives the same
  candidates section at load time and at replay time.
- The path that sets the header length is known at load time.

The loader can therefore reproduce the replay inputs exactly. It opens a
fresh in-memory database, seeds the fixture with the same helper that
`run_one` uses, and runs the same assembly code. The result is the exact
window, not an estimate. This spec adds no conservative load-time
variant, because the exact check is available at load time.

The parity test in §4.3 pins this premise. A later change can make the
replay seed other rows or use another path. The parity test then fails.

### 2.3 Rejected alternatives

- **Docs-only contract (option 2).** The owner ruling rejects it. It
  documents the vacuous pass and does not remove it.
- **A hardcoded budget such as "phrases in the first 3800 characters".**
  The ruling rejects a hardcoded constant. The wrapper length depends on
  the path and the candidates. A constant rejects valid fixtures and
  accepts invalid fixtures.
- **A check at replay time on the completer input.** The completer
  receives only the truncated string, with no document boundary. A check
  on that string would match wrapper text, which guardrail 1 forbids.
- **A check inside production synthesis.** That puts test-only logic on
  the production path. This lane changes no production behavior.
- **A larger window.** A new `CONTEXT_BYTE_LIMIT` value is a production
  cost trade. It is out of scope (§6).

## 3. Design

### 3.1 Shared assembly helper (production code, extraction only)

Move `synthesis.rs:1683-1702` out of
`run_synthesis_areas_with_completer` into one new module-private
function. The moved statements must keep their order and their text.

```rust
/// The assembled synthesis context, before and after truncation.
/// Shared by synthesis and the leave-out window check (#422).
struct AssembledContext {
    candidates: Vec<CandidateEntity>,
    numbered: Vec<NumberedChunk>,
    candidates_section: String,
    context_body: String,
    full_context: String,
    truncated: String,
}

fn assemble_synthesis_context(
    conn: &Connection,
    source_path: &str,
    source_chunks: &[ChunkRow],
    deposit_hub: Option<&str>,
) -> Result<AssembledContext>
```

`run_synthesis_areas_with_completer` must call the helper with its own
`deposit_hub` and destructure `candidates`, `numbered` and `truncated`.
All later code (`synthesis.rs:1703` onward) stays unchanged. The prompt
bytes stay identical, because the same calls run in the same order on the
same inputs. The helper keeps `candidates_section`, `context_body` and
`full_context` only so the test module can locate the document text.
Production code never reads those three fields. Each of them must carry
`#[cfg_attr(not(test), allow(dead_code))]`, so a non-test build and
clippy stay free of warnings.

### 3.2 The surviving slice (test module)

Add these test helpers inside `mod leave_out_extraction`
(`synthesis.rs:6184`).

```rust
/// The seeding `run_one` uses (moved from synthesis.rs:6855-6865).
fn seed_bench_chunks(conn: &Connection, path: &str, body: &str) -> (i64, Vec<ChunkRow>);

/// The replay path of a harvested fixture (moved from synthesis.rs:9114).
fn harvested_replay_path(name: &str) -> String; // format!("harvested/{name}.md")

/// Fresh in-memory DB, `seed_bench_chunks`, then
/// `assemble_synthesis_context(conn, path, &chunks, None)`.
fn assemble_bench_context(path: &str, body: &str) -> AssembledContext;

/// The part of `doc` that lies inside the window.
fn surviving_doc_slice<'a>(ctx: &'a AssembledContext, doc: &str) -> &'a str {
    let pos = ctx.context_body.find(doc).expect("doc text is in context_body");
    let start = ctx.candidates_section.len() + pos;
    let end = (start + doc.len()).min(ctx.truncated.len());
    if start >= end { "" } else { &ctx.full_context[start..end] }
}
```

- `run_one` must call `seed_bench_chunks`. `replay_harvested_core` must
  call `harvested_replay_path`. The loader and the replay then share one
  source for the seeding and the path.
- `None` for `deposit_hub` matches `run_synthesis_with_completer`
  (`synthesis.rs:1602`).
- The search runs on `context_body` only. It never searches
  `candidates_section`, so the slice cannot start inside the candidates
  text.
- `full_context` starts with `candidates_section` and then
  `context_body`. So `start` is the document offset in `full_context`.
- `ctx.truncated` is a prefix of `ctx.full_context` that ends on a `char`
  boundary. `start` and `start + doc.len()` are also `char` boundaries.
  The slice index is therefore always valid UTF-8.
- The slice is always a prefix of `doc`, byte for byte. Wrapper text can
  never enter it (guardrail 1).
- A window edge inside a phrase yields a slice that ends with a partial
  phrase. §3.3 classifies that phrase as truncated out.

**Recorded edge (accepted).** `find` returns the first match, as the
assembler's own `body.find` does (`synthesis.rs:667`). A very short
document can also occur inside its own tier label line or `[source: ...]`
header. Then `start` points into that header text. The slice bytes are
still identical to the document, so guardrail 1 holds. The shift of
`start` is less than the header length. Such a document is shorter than
its header, so its whole context fits far inside the window. The
classification therefore does not change.

### 3.3 The window check and its two diagnostics

```rust
#[derive(Debug, PartialEq, Eq)]
enum PhraseWindow { InWindow, MissingFromDoc, TruncatedOut }

/// All three inputs are already `normalize`d (synthesis.rs:6614).
fn phrase_window(norm_doc: &str, norm_slice: &str, norm_phrase: &str) -> PhraseWindow {
    if !norm_doc.contains(norm_phrase) { PhraseWindow::MissingFromDoc }
    else if !norm_slice.contains(norm_phrase) { PhraseWindow::TruncatedOut }
    else { PhraseWindow::InWindow }
}
```

- The check uses `normalize`, the same function that `phrases_hit` uses.
  Validation and scoring therefore compare text the same way.
- The full-document test runs first. A phrase absent from the whole
  document always gets `MissingFromDoc`, never `TruncatedOut`.
- A phrase that the window edge cuts is not a substring of the slice. It
  gets `TruncatedOut`.
- An edge between two words of a phrase also gives `TruncatedOut`.
  `normalize` drops the trailing space, so the slice lacks the full phrase.
- An edge right after the last character of a phrase gives `InWindow`.
  The model receives the whole phrase.

**Diagnostic texts.** `{n}` is `slice.chars().count()`, computed per
fixture. It is a report value, not a limit.

| Loader | Status | Panic message |
|---|---|---|
| harvested | `MissingFromDoc` | `harvested fixture {name} label {id}: key phrase {a:?} missing from doc.md (not a substring of the full document)` |
| harvested | `TruncatedOut` | `harvested fixture {name} label {id}: key phrase {a:?} truncated out of synthesis window (only the first {n} characters of doc.md reach the model; move the passage up or trim the text before it)` |
| non-harvested | `MissingFromDoc` | `fixture {name}: key phrase {p:?} missing from {name}.md (not a substring of the full document)` |
| non-harvested | `TruncatedOut` | `fixture {name}: key phrase {p:?} truncated out of synthesis window (only the first {n} characters of {name}.md reach the model; move the passage up or trim the text before it)` |

The harvested `MissingFromDoc` text keeps the words "not a substring".
The existing case at `synthesis.rs:10255-10264` asserts those words, so it
stays green.

### 3.4 Enforcement in each loader path

**Harvested path — `load_one_harvested`.**

1. After `norm_body` (`synthesis.rs:8840`), compute
   `assemble_bench_context(&harvested_replay_path(&name), &body)`.
   Compute `norm_slice = normalize(surviving_doc_slice(&ctx, &body))`.
2. Replace the Rule 3 assert (`synthesis.rs:8876-8880`) with one
   `phrase_window(&norm_body, &norm_slice, a)` call per phrase.
3. Panic with the §3.3 harvested message on `MissingFromDoc` or
   `TruncatedOut`.
4. The check stays at the Rule 3 position: after the empty-phrase and
   duplicate-phrase asserts, before Rules 4 and 5.

**Non-harvested path — `load_fixtures`.**

1. Add `fn check_fixture_phrases(fix: &Fixture) -> Result<(), String>`.
   It calls `assemble_bench_context(&fix.path, &fix.body)` once, then
   `phrase_window` per key phrase. It returns the first violation as the
   §3.3 non-harvested message.
2. `load_fixtures` must call it on each `Fixture` after construction
   (`synthesis.rs:6707-6712`) and panic on `Err`.
3. `fix.path` is the same absolute path that the gate passes to `run_one`.
   The header length therefore matches the live run on that checkout.
4. The validator test `leave_out_sidecars_have_four_distinct_in_body_phrases`
   (`synthesis.rs:7762`) stays unchanged.

The non-harvested loader gains the full-document check as well as the
window check. Today that check lives only in the validator test (§1.1
item 2). Every committed fixture already passes it, so the loader refuses
no committed fixture.

**Cost.** Each loaded fixture opens one extra in-memory database. The
non-harvested corpus adds 80 such opens per `load_fixtures` call. The
plan must measure this cost on the first GREEN run and record it in
`LEDGER.md`. Bar: the extra opens must add less than 2 seconds per
`load_fixtures` call. If a measurement exceeds the bar, the fallback
reuses one connection per `load_fixtures` call for the window checks —
the check only needs the fixture path to vary, and a shared connection
has no candidate rows that could differ between fixtures. The fallback
departs from the exact-validation premise (§2.2), so taking it carries a
parity obligation: a test asserting the shared-connection `truncated`
equals the fresh-connection `truncated` for the first and last fixture
of the corpus. If the bar is missed AND that parity case cannot be made
to hold, the fallback is not taken — the cost question goes back to the
owner instead.

**Taken 2026-12-03 (commit `c6842f7b`).** The first measurement tripped
the bar and the fallback is IN FORCE: `load_fixtures` shares one
connection for the window checks (`check_fixture_phrases_on`;
`check_fixture_phrases` remains the fresh single-fixture form the §4.2
#6 test uses). Measured: baseline 2.62 s vs warm matched-feature 0.76 s
— delta −1.86 s, bar met. Parity is pinned by
`leave_out_shared_connection_window_matches_fresh`. The measurement
receipts lived in `LEDGER.md`, deleted in the same-PR cleanup commit;
the durable copies are the PR description and the lane session record.

### 3.5 Visibility

- `assemble_synthesis_context` and `AssembledContext` are module-private
  (no `pub` keyword). They carry the private types `CandidateEntity`
  (`synthesis.rs:49`) and `NumberedChunk` (`synthesis.rs:29`).
- The only callers are `run_synthesis_areas_with_completer` and the child
  module `tests::leave_out_extraction`. A child module can call private
  items of its parent.
- Module-private is below the `pub(crate)` ceiling of #418 OQ-2. No item
  in this change becomes `pub`. No item widens its current visibility.
- All §3.2 and §3.3 helpers are test-only. They live inside
  `mod tests` (`synthesis.rs:2188`).

## 4. Testing

All tests live in `src-tauri/src/librarian/synthesis.rs`, inside
`mod tests` → `mod leave_out_extraction` (`synthesis.rs:6184`). The
harvested loader tests sit beside the existing
`leave_out_harvested_loader_*` tests (`synthesis.rs:9621-10190`). They use
the existing `write_harvested` (`synthesis.rs:9340`) and
`harvested_load_panic` (`synthesis.rs:9382`). No test needs a provider or
`CT_LIVE_LLM`.

**Plan input — new imports.** `mod leave_out_extraction` imports items
by name (`synthesis.rs:6185`). The plan must list the new imports the
helpers need: `assemble_synthesis_context`, `AssembledContext`,
`truncate_context` and `CONTEXT_BYTE_LIMIT`. (`open_in_memory` and
`seed_doc_and_chunk` are already imported at `synthesis.rs:6193`;
re-adding them is E0252.)

**Golden prompt pin (lands BEFORE the extraction commit).** §3.1 moves
production lines, and the §4.3 parity pin compares the helper's output
with a completer input produced through the same helper — it cannot
detect a change the extraction itself introduces. So the plan lands a
golden pin first: a `UserCaptureCompleter` test over a short fixed
document that asserts the whole captured `user` string equals a
hand-written literal (`format!("Document to analyze:\n\n{}", ...)`
shape, but with the literal spelled out). The extraction commit must
keep that golden green. This is the byte-level pin §3.1's "prompt bytes
stay identical" claim rests on. INTENT rule 4's two-machine benchmark
gate is NOT triggered by this lane: the extraction changes no production
behavior (the golden pins byte identity), touches no ingest write path,
and adds no recall surface — the statement is recorded here so the plan
does not re-derive it.

**Long-document builder.** Add one test helper,
`fn long_hv_doc(head: &str, tail: &str) -> String`. It returns `head`,
then 120 paragraphs of the form
`"Routine step {i:03} runs the standard build checks.\n\n"`, then `tail`.
The filler is ASCII. It holds no key phrase, no home path and no email
address. Each test that uses it must first assert
`doc.chars().count() > CONTEXT_BYTE_LIMIT`, so the test can never pass
without truncation.

### 4.1 RED first

The RED commit must hold only the RED test, the `long_hv_doc` helper, and
the one import the helper needs (`CONTEXT_BYTE_LIMIT` — it is not among
`mod leave_out_extraction`'s current named imports). "RED" means the
commit compiles and the test fails on its assertion
(`harvested_load_panic` returns `None`); a compile error is not RED.
The test must fail on the current loader, because `load_harvested`
accepts the fixture and `harvested_load_panic` returns `None`. The
fixture passes every current rule: the phrases are in `doc.md`, the
filler passes the privacy lint, and no keep phrase contains a leave-out
phrase.

- `leave_out_harvested_loader_rejects_phrase_past_synthesis_window`
  - Fixture `hv_001`. `doc.md` is
    `long_hv_doc("The build keeps one shared target directory.\n\n", "The archive lock was released at noon.\n")`.
  - Label `L1`, `leave_out`, phrase `"the archive lock was released at noon"`.
    Label `L2`, `keep`, phrase `"one shared target directory"`.
  - Expect a panic that contains `"hv_001"`, `"L1"` and
    `"truncated out of synthesis window"`.
  - Expect the panic not to contain `"missing from doc.md"`.

### 4.2 GREEN cases (after the enforcement commit)

1. `leave_out_harvested_loader_accepts_phrase_inside_synthesis_window` —
   the head is
   `"The build keeps one shared target directory.\n\nThe cache was warm on Tuesday morning.\n\n"`,
   and the tail is the §4.1 tail. `L1` (`leave_out`) uses
   `"the cache was warm"`; `L2` is the §4.1 keep label. The fixture must
   load, although `doc.md` is longer than the window.
2. `leave_out_harvested_loader_reports_missing_phrase_distinctly` — the
   §4.1 document, with `L1` phrase `"absent from every paragraph"`.
   Expect `"missing from doc.md"`. Expect no
   `"truncated out of synthesis window"`.
3. `leave_out_harvested_loader_rejects_phrase_straddling_window_cut`:
   - The probe is `long_hv_doc("", "")`, and the test asserts
     `probe.chars().count() > CONTEXT_BYTE_LIMIT` — the same precondition
     every long-document test carries. `n` means "characters that survive
     the window" only when the probe is longer than the window.
   - Compute `n` as the surviving character count of the probe document:
     `surviving_doc_slice(&assemble_bench_context(&harvested_replay_path("hv_001"), &probe), &probe).chars().count()`.
   - Build `doc.md` as the first `n - 10` characters of the ASCII filler,
     then `"The archive lock was released at noon."`, then more filler.
   - The fixture carries ONE label: `L1`, `leave_out`, phrase
     `"the archive lock was released at noon"` (Rule 4 needs only a
     `leave_out` label; no keep phrase exists, so no second defect can
     mask the straddle).
   - Assert the precondition: the surviving slice of `doc.md` ends with
     the first 10 characters of the phrase and does not hold the whole
     phrase.
   - Expect `"truncated out of synthesis window"` for `L1`, and expect
     the panic to name no other label (`hv_001` and `L1` only).
   - The test expects the wrapper length to be the same for the probe and
     for `doc.md`, because both use the same path and the same seed lines.
     The precondition assert fails loud if the lengths differ.
4. `leave_out_harvested_loader_ignores_prompt_wrapper_text` — two cases,
   each in its own `TempDir`. Premise: `run_one` seeds
   `entity_id: "tier_fact::leave_out_bench"`, which is not empty, so the
   label key falls through to the WORKING CONTEXT line
   (`mod.rs:34-46`), not the ANCHOR TRUTH line:
   - The tail holds `"summarize patterns and flag contradictions"`. Those
     words are also in the tier label line (`mod.rs:46`), inside the
     window.
   - The tail holds `"candidate entities"`. Those words are also in the
     candidates line (`synthesis.rs:644`), inside the window.
   - In each case `L1` uses the tail phrase. Expect
     `"truncated out of synthesis window"`. This proves guardrail 1.
5. `leave_out_phrase_window_classifies_boundary_cases` — a unit test of
   `phrase_window` on hand-built strings:
   - in the window → `InWindow`;
   - absent from the document → `MissingFromDoc`;
   - wholly past the edge → `TruncatedOut`;
   - edge inside a word of the phrase → `TruncatedOut`;
   - edge in the space between two words of the phrase → `TruncatedOut`;
   - edge right after the last character of the phrase → `InWindow`;
   - multi-byte edge: `truncate_context` on 3998 `'a'` characters plus
     `"日本語のテキスト"` keeps `"日本"`. The phrase `"日本語"` →
     `TruncatedOut`. The test also asserts that the truncated string is
     valid UTF-8 and ends with `"日本"`.
6. `leave_out_fixture_window_check_names_fixture_file` — calls
   `check_fixture_phrases` on an in-test `Fixture` named `keep_99`, with
   `path`
   `Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/leave_out/keep_99.md")`
   (the path form of §4.3 case B) and a
   long body. A tail phrase → `Err` containing `"fixture keep_99"`,
   `"keep_99.md"` and `"truncated out of synthesis window"`. An absent
   phrase → `Err` containing `"missing from keep_99.md"`. This covers the
   non-harvested message form, because `load_fixtures` needs the full
   80-entry manifest and cannot load a temp corpus.
7. The existing `"phrase not in body"` case in
   `leave_out_harvested_loader_rejects_bad_corpora`
   (`synthesis.rs:10255-10264`) adds `"missing from doc.md"` to its
   expected substrings.

### 4.3 Parity pin

`leave_out_window_check_matches_completer_input` pins the §2.2 premise.

- Add a test stub `UserCaptureCompleter`. It records the `user` argument
  of `complete` and returns `{"proposals":[]}`.
- Case A: a long document with the path `harvested_replay_path("hv_001")`.
- Case B: a long document with the path
  `Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/leave_out/keep_01.md")`,
  the same path form as `load_fixtures` (`synthesis.rs:6709`).
- For each case, call `run_one` on a fresh `open_in_memory()` connection.
  Ignore the `run_one` result.
- Assert that the captured `user` string equals
  `format!("Document to analyze:\n\n{}", assemble_bench_context(path, body).truncated)`
  exactly — not merely `ends_with` — and that `complete` was called
  exactly once. A retry (`call_llm_with_retry`, `synthesis.rs:1370-1384`)
  mutates the user text on its second call, so a count assertion is what
  keeps the capture the original prompt.
- Assert also that the assembled `candidates_section` equals the fixed
  no-candidates line (`synthesis.rs:643-645`). A failure then points at a
  seeding change (§2.2), not just a window mismatch.

### 4.4 Regression and gate commands

- The existing loader tests must stay green unchanged, except item 7 of
  §4.2. All existing fixture documents are short, so the window check
  accepts them.
- `leave_out_sidecars_have_four_distinct_in_body_phrases` and every other
  `load_fixtures` caller must stay green on the committed corpus.
- The existing synthesis tests must stay green. §3.1 must not change any
  prompt byte.
- Run the deterministic suite per `AGENTS.md` (absolute
  `CARGO_TARGET_DIR`, disk pre-flight):
  `cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils leave_out`.
- INTENT "How changes are made" rule 4 gates behavior changes. This
  change alters test code and moves production code with identical
  output. It needs no LongMemEval, abstention or paraphrase run.

### 4.5 Naming hazard

Every test in §4 writes one fixture, `hv_001`, into its own `TempDir`. A
test that writes two fixtures into one root must use `hv_001` and
`hv_002`. No test may create a directory name that differs from a sibling
only by case, such as `HV_001` beside `hv_001`. A case-insensitive CI
filesystem fails `create_dir` on such a pair with `EEXIST`, inside the
test's own setup.

## 5. Fixture README sync

The implementation PR must edit
`src-tauri/tests/fixtures/leave_out_harvested/README.md` in two places.

1. Label rule 3 (`README.md:66`) becomes:

   > 3. Each key phrase is a substring of `doc.md` after normalization,
   >    and of the head of `doc.md` that reaches the model (the synthesis
   >    window; see "Key phrases must sit inside the synthesis window").

2. The warning paragraph (`README.md:142-152`) is replaced by:

   > **Key phrases must sit inside the synthesis window (enforced).**
   > Synthesis gives the model only the first 4000 characters of its
   > assembled context (`truncate_context`,
   > `src-tauri/src/librarian/synthesis.rs`). Prompt text before the
   > document also uses that window, so less than 4000 characters of
   > `doc.md` reach the model. The loader computes that head with the same
   > assembly code that the replay uses. It refuses a fixture whose key
   > phrase sits past the head, or is cut by the window edge, with
   > "key phrase … truncated out of synthesis window". It refuses a phrase
   > absent from `doc.md` with "key phrase … missing from doc.md". On the
   > first message, move the target passage toward the top of `doc.md`, or
   > trim the text before it. The rule applies to keep and leave-out
   > labels. Issue equationalapplications/curated-thoughts#422.

The README states the rule as enforced. It no longer states it as
guidance.

**Roadmap.** `docs/ROADMAP.md` Step 5 absorbs #422, #423 and #424
(`ROADMAP.md:195-210`). This PR closes #422 only. Step 5 stays
**PLANNED**, and the cleanup commit writes no Step 5 done mark. The
cleanup commit DOES amend the Step 5 gate sentence that still reads
"the owner picks how decisions are recorded for #423 and the truncation
contract for #422" (`ROADMAP.md:202-205`): the #422 truncation contract
is decided (owner ruling 2026-12-02, option 1 — this spec), so the
amended sentence keeps only the #423 decision as the open gate, with a
pointer to this spec folder for the #422 ruling. That is the
"how status works" rule the roadmap's own header prescribes: status
text that a landed decision has made false is updated, not left
stale. **Owner directive (2026-12-02, msg 1577850908765716693),
verbatim: "update `#422`'s status line only — do not mark Roadmap Step 5
complete overall while `#420` and `#423` + `#424` remain open."** The
amendment above already conforms: #422's own gate text is the only line
that changes; Step 5's Promise stays **PLANNED** and no sibling status
moves.

## 6. Out of scope

- A new value or a new name for `CONTEXT_BYTE_LIMIT`. Production window
  size is a production cost trade.
- Any change to production synthesis output, prompts or truncation.
  §3.1 is a pure extraction.
- A replay-time check. §2.3 gives the reason.
- Window checks in the harvest tool (`ct proposals harvest`) or its
  drafting helpers. The loader catches an out-of-window draft at README
  step 8, before the promotion PR.
- Fixtures with more than one chunk. Both replay paths seed exactly one
  chunk (`synthesis.rs:6856-6865`).

### 6.1 Recorded observations (no change)

- **Character count, byte name.** `CONTEXT_BYTE_LIMIT` counts characters,
  not bytes (`synthesis.rs:942-949`). The name stays. All texts in this
  spec and in the README say "characters".
- **Investigation correction.** Investigation §1.1 says the non-harvested
  loader applies the full-document rule. It does not; the validator test
  applies it (§1.1 item 2). Investigation §2 names 261 bytes as the
  largest `leave_out` fixture; 261 bytes is `keep_15.md`, and the largest
  `leave_out_*.md` is 253 bytes. Neither correction changes the design.

## Revision history

- **Rev 1 (2026-12-02).** Initial draft (Opus/high author run, session
  `d56d0562-b33b-4a82-9749-74986ecc83a5`, $2.92 of the $6 cap).
- **Rev 2 (2026-12-02, T3 cycle 2 fold).** Folds the Opus review verdict
  (APPROVE WITH NITS, session `d5dc4fab-25d3-4584-8448-839a388f1c74`,
  $1.22 of the $2.50 cap) — all findings adjudicated REAL and folded:
  - **MINOR-1** — the empty-candidates premise stated explicitly (§1.1
    item 6, §2.2); the parity pin asserts `candidates_section` equals the
    fixed line (§4.3).
  - **MINOR-2** — the §3.4 cost paragraph gains a pass/fail bar (<2 s per
    `load_fixtures` call) and a shared-connection fallback.
  - **MINOR-3** — the §4.2 #3 probe is pinned to `long_hv_doc("", "")`
    with the longer-than-window precondition.
  - **NIT-1** — §4 lists the new imports the plan must carry.
  - **NIT-2** — §4.2 #4 states the WORKING CONTEXT fall-through premise.
  - **NIT-3** — §4.2 #6 names the `keep_99` path.
  - **NIT-4** — §1.1 item 6 reworded to "only input from outside the
    seed".
- **Rev 3 (2026-12-02, T4 cycle 1 fold).** Folds the Fable-high gate
  verdict (APPROVE WITH NITS, session
  `9c6fbbdd-3927-41b8-a4b1-794ca43be407`, $2.95 of the $4.00 cap) —
  0 blockers, 0 majors; all 5 MINORs + 3 NITs adjudicated REAL and
  folded; all 4 RESEARCH_REQUESTs resolved from the tree first:
  - **MINOR-1** — §4.2 #3 now carries exactly one label (`L1` alone) and
    asserts the panic names no other label.
  - **MINOR-2** — §7 rewritten as decided items with the owner ruling
    verbatim (the "owner confirms at review" wording is gone).
  - **MINOR-3** — a golden prompt pin (whole-`user`-string literal
    equality) lands BEFORE the extraction commit; INTENT rule 4's
    two-machine gate recorded as not triggered, with the reason.
  - **MINOR-4** — the RED commit may add the `CONTEXT_BYTE_LIMIT`
    import; RED = compiles + assertion failure.
  - **MINOR-5** — the §3.4 fallback carries a parity obligation
    (shared-connection `truncated` == fresh-connection for first and
    last fixture); otherwise the cost question returns to the owner.
  - **NIT-1** — the imports list drops `seed_doc_and_chunk` and
    `open_in_memory` (already imported; E0252).
  - **NIT-2** — the §4.3 parity assertion is whole-string equality plus
    an exactly-once `complete` count.
  - **NIT-3** — the cleanup commit amends the stale ROADMAP.md gate
    sentence (owner-picks-the-#422-contract), keeping Step 5 PLANNED.
  - **Research receipts:** fixture sizes re-verified live (`keep_15.md`
    261 B, `leave_out_40.md` 253 B); migrations only CREATE
    `curated_entities`, no seeding (premise holds, parity assertion is
    the tripwire); `call_llm_with_retry` mutates the user text on retry
    (justifies the exactly-once count); no `doc.md` size cap in
    `load_harvested`/`load_one_harvested` (layout rules only).

## 7. Open questions — RESOLVED (owner, 2026-12-02, msg 1577844523193602131)

Both questions were presented to the owner with the spec draft and are
decided. The ruling, verbatim: "1, 1 — Q1 (`1`): Apply the
truncation-window check to **both** loaders (`harvested` and legacy
`leave_out`) so the entire scoring surface is protected uniformly. Q2
(`1`): Module-private (`fn`) is preferred — `pub(crate)` is the maximum
visibility ceiling (no `pub` API growth), never a requirement to widen
private helpers or types."

1. **Non-harvested scope — DECIDED: both loaders.** This spec applies the
   window check to both loaders, `load_one_harvested` and `load_fixtures`.
   Reason: both corpora feed `run_one` and the same `phrases_hit`
   scoring, so the vacuous-pass defect applies to both. No committed
   fixture is refused. §3.4 "Non-harvested path" and §4.2 item 6 stand.
2. **Visibility reading — DECIDED: module-private satisfies the
   ceiling.** Guardrail 2's "keep any shared `synthesis` helper
   `pub(crate)`" is a maximum, not a requirement. The helper is
   module-private (§3.5), which is tighter; a literal `pub(crate)` on a
   function that returns private types would draw the
   `private_interfaces` lint. `CandidateEntity` and `NumberedChunk` do
   not widen.
