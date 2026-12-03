# Issue #422 gate fidelity — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make both leave-out fixture loaders refuse a key phrase that the model never sees. The loaders compute the real surviving slice of the document with the real synthesis assembly and `truncate_context`. They report "missing from doc.md" and "truncated out of synthesis window" as two distinct diagnostics (owner ruling option 1, 2026-12-02).

**Architecture:** One pure extraction in production code: `synthesis.rs:1683-1702` moves into the module-private `assemble_synthesis_context`, which returns `AssembledContext`. Everything else is test code inside `mod tests` → `mod leave_out_extraction`: a seeding helper shared with `run_one`, a surviving-slice helper, the `phrase_window` classifier, and the loader wiring for `load_one_harvested` and `load_fixtures`. A golden prompt pin lands before the extraction. A parity pin proves that the load-time window equals the completer input.

**Tech Stack:** Rust (rusqlite, anyhow), `cargo test --lib` with `--features test-utils`.

**Spec:** `specs/2026-12-02-issue-422-gate-fidelity/spec.md` (Rev 3, owner-approved 2026-12-02, msg 1577850908765716693). This plan argues from the spec. Implementers read both. Where the plan and the spec disagree, the spec wins.

## Global Constraints

- Branch `lane/422-gate-fidelity`. Base HEAD `3d1dd853`. All line numbers below were re-anchored by grep at that base (Task 0). Re-anchor with grep before each edit, because earlier tasks shift the lines.
- **Heavy-build hold.** No task may run `cargo` (build, test, clippy or fmt) before Task 8. Task 8 is HELD until `/mnt/kv-work` has at least 30 GiB free, and the controller releases it. Each earlier task names the Task 8 step that verifies it.
- Commit order is fixed (spec §4, §4.1): golden pin → extraction → RED → enforcement → GREEN → parity → docs. Tasks 1-7 each give one commit, in that order. Task 8 adds only the `LEDGER.md` receipts commit. Do not squash or reorder.
- Visibility (spec §3.5, §7 item 2): no new item is `pub` or `pub(crate)`. `CandidateEntity` and `NumberedChunk` do not widen.
- No production behavior change (spec §6). The golden pin (Task 1) is the byte-level proof.
- Fixture directories in tests: `hv_001` in its own `TempDir`. A test that writes two fixtures into one root uses `hv_001` and `hv_002`. Never a case variant such as `HV_001` (spec §4.5).
- Files that the plan touches: `src-tauri/src/librarian/synthesis.rs`, `src-tauri/tests/fixtures/leave_out_harvested/README.md`, `docs/ROADMAP.md`, `specs/2026-12-02-issue-422-gate-fidelity/LEDGER.md`. Nothing else.
- **Build location (controller ruling on plan-review r1 MAJOR-1).**
  `CARGO_TARGET_DIR` is the AGENTS.md-canonical ABSOLUTE path inside this
  worktree: `/mnt/kv-work/build/worktrees/curated-thoughts/ct-422-gate-fidelity/.cargo-shared-target`
  (gitignored, `.gitignore:47`; the worktree root sits on `/mnt/kv-work`,
  so the cache lands on the same mount either way). This satisfies
  AGENTS.md's one-canonical-location rule literally. The repo-vs-vault
  `CARGO_TARGET_DIR` unification question is OWNER-PARKED (resource card
  `t_49005a62`, open item since 2026-12-02 15:25) — this lane takes the
  AGENTS.md side and does NOT amend AGENTS.md. Budget a cold rebuild at
  Task 8 (the shared vault cache is cold post-prune; documented budget
  ≈22 min). The `~/.hermes/bin/heavy-build` wrapper stays: it is the
  vault-level coordination layer (flock + floors + cgroups) that sits on
  top of, not against, AGENTS.md's location rule.
- **Bisect-window warnings, accepted.** Between the Task 2 and Task 4
  commits, the three `cfg_attr`-carried fields warn as dead code under
  `--features test-utils` (the enforcement wiring that reads them lands
  in Task 4). The RED test itself is warning-clean: it reads
  `CONTEXT_BYTE_LIMIT` directly, and its `CONTEXT_BYTE_LIMIT` import is
  used from the moment it lands. CI clippy runs at HEAD only (Task 0
  Step 5), so no CI surface is affected. Accepted for bisect granularity;
  noted here so an implementer does not "fix" it by reordering tasks.
- **Cite bases.** The three documents name consecutive lane commits as
  their cite bases (investigation `d0886cdc`, spec `8537b11a`, plan
  `3d1dd853`). All line cites re-anchor at THIS plan's base `3d1dd853`
  by grep (Task 0 Step 1) before any edit; a later drift dispute resolves
  against the Task 0 receipts, not the older bases.
- Full gate output goes to a file. Compare counts with awk. Never pipe a gate command through `| tail`. Every gate shell sets `set -o pipefail`.

---

### Task 0: Plan-time verification checks (no cargo)

**Files:** none (checks only; receipts recorded here).

- [x] **Step 1: Re-anchor the spec cites at `3d1dd853`.**

```bash
cd /mnt/kv-work/build/worktrees/curated-thoughts/ct-422-gate-fidelity
grep -n "^const CONTEXT_BYTE_LIMIT\|^fn truncate_context\|let chunk_ids: Vec<i64> = source_chunks\|let truncated = truncate_context\|mod leave_out_extraction\|fn load_fixtures\|let fixture = Fixture {\|fn run_one\|path: format!(\"harvested/\|fn load_one_harvested\|let norm_body = normalize\|// Rule 3\.\|fn harvested_load_panic\|fn write_harvested\|\"phrase not in body\"\|fn call_llm_with_retry" src-tauri/src/librarian/synthesis.rs
```

Receipt: `20` const, `942` `truncate_context`, `1683`–`1702` the assembly block, `1370` `call_llm_with_retry`, `6184` `mod leave_out_extraction`, `6653` `load_fixtures`, `6707` `Fixture {`, `6849` `run_one`, `8757` `load_one_harvested`, `8840` `norm_body`, `8876` Rule 3, `9114` harvested path, `9340` `write_harvested`, `9382` `harvested_load_panic`, `10256`/`10263` the "phrase not in body" case. All match the spec. No drift.

- [x] **Step 2: Check the import list (spec §4 "Plan input — new imports").**

```bash
sed -n 6189,6194p src-tauri/src/librarian/synthesis.rs
```

Receipt: synthesis-module items come from `use super::super::{build_llm_completer, run_synthesis_with_completer, LlmCompleter, SynthesisMode, GUIDANCE_SECTION_OPEN};` (`:6189-6192`). `use super::{open_in_memory, rule_suffix, seed_doc_and_chunk, watermark_of, RULE_LINE};` (`:6193`). `ChunkRow` and `rusqlite::Connection` are already imported (`:6194`, `:6196`). The new names go into the `super::super` list: `CONTEXT_BYTE_LIMIT` (Task 3), `assemble_synthesis_context` + `AssembledContext` (Task 4), `truncate_context` (Task 5, with its first use). Do not re-add `open_in_memory` or `seed_doc_and_chunk`, because that is E0252.

- [x] **Step 3: Check fixture sizes and the harvested corpus.**

```bash
wc -c src-tauri/tests/fixtures/leave_out/*.md | sort -n | tail -3
ls -A src-tauri/tests/fixtures/leave_out_harvested/
```

Receipt: the largest fixture is `keep_15.md` at 261 bytes. The largest `leave_out_*.md` is 253 bytes. The harvested corpus holds only `README.md`. The window check refuses no committed fixture.

- [x] **Step 4: Check the docs anchors.**

```bash
grep -n "^3\. Each key phrase\|Keep target passages" src-tauri/tests/fixtures/leave_out_harvested/README.md
grep -n "truncation contract for #422" docs/ROADMAP.md
```

Receipt: README rule 3 is at `:66`. The warning paragraph starts at `:142` and ends at `:152`. The ROADMAP gate sentence is at `:202-206`.

- [x] **Step 5: Check the CI gate set.**

```bash
grep -n "clippy\|fmt" .github/workflows/ci.yml
```

Receipt: CI runs clippy `-D warnings` on `src-tauri` (`--all-targets --features test-utils`) and on `tools` (`--all-targets`). CI runs no `cargo fmt`, so Task 8 runs no fmt gate.

- [x] **Step 6: Check the git state and the disk.**

```bash
git log --oneline -1 && git status --short && df -h /mnt/kv-work && df -Bm --output=avail /mnt/kv-work | tail -1
```

Receipt: HEAD `3d1dd853`, clean tree before this plan. `df -h` prints a
ROUNDED value (it rounds up to the next whole GiB and can show a mount
that is actually below floor); the `df -Bm` line is the precise MiB read
that the floor decision uses. At plan time the precise read was
30,099 MiB — above the 30,720 MiB (30 GiB) floor, but with thin margin,
so the Task 8 hold stays closed until the controller re-reads it at gate
time. The controller decides the hold release.

- [ ] **Step 7: Controller confirms the build path and the wrapper** (both are outside the agent sandbox): `CARGO_TARGET_DIR` is the AGENTS.md-canonical absolute worktree-local path `/mnt/kv-work/build/worktrees/curated-thoughts/ct-422-gate-fidelity/.cargo-shared-target` (gitignored at `.gitignore:47`; controller-verified). The repo-vs-vault unification of target locations is owner-parked (resource card `t_49005a62`) and OUT OF SCOPE here. `~/.hermes/bin/heavy-build` exists (controller-verified) and wraps every cargo command in Task 8.

---

### Task 1: Golden prompt pin (test only, before the extraction)

**Files:** `src-tauri/src/librarian/synthesis.rs` (`mod leave_out_extraction` only).
**Verified by:** Task 8 Step 2 (run at this commit) and Task 8 Step 4 (run at HEAD).

Spec §4 "Golden prompt pin" needs a whole-string pin that does not pass through the new helper. The §4.3 parity pin cannot detect a change that the extraction itself makes.

- [ ] **Step 1: Add the capture stub.** Add `UserCaptureCompleter` beside the other stubs (near `ScriptedFactsCompleter`, `synthesis.rs:9274`). It stores each `user` argument in a `Mutex<Vec<String>>` and returns `Ok(r#"{"proposals":[]}"#.to_string())`. Task 6 reuses it.

- [ ] **Step 2: Add the golden test `leave_out_bench_user_prompt_matches_golden`.**
  - Build a `Fixture` with `name: "golden"`, `path: "golden/bench.md"`, `body: "The golden fixture body."` and `key_phrases: vec![]`.
  - Call `run_one` on a fresh `open_in_memory()` connection with the stub. Ignore the result.
  - Assert that the stub captured exactly one `user` string.
  - Assert whole-string equality with this literal. It derives from `synthesis.rs:643-645`, `mod.rs:46`, `mod.rs:54-63`, `synthesis.rs:663-673` and `synthesis.rs:1800`:

```rust
const GOLDEN_USER: &str = concat!(
    "Document to analyze:\n\n",
    "CANDIDATE ENTITIES: none — propose a new entity if warranted.\n",
    "WORKING CONTEXT — summarize patterns and flag contradictions only:\n",
    "[source: golden/bench.md | lines 1-3]\n",
    "[C1] The golden fixture body.\n\n",
);
```

- [ ] **Step 3: Commit.**

```bash
git add src-tauri/src/librarian/synthesis.rs
git commit -m "test(synthesis): #422 golden whole-user-string prompt pin before the assembly extraction"
```

Expected: the commit touches one file and adds test code only. If Task 8 Step 2 shows a golden failure, the literal is wrong, not production code. Correct the literal only from the printed diff. Record the correction in `LEDGER.md`.

### Task 2: Extract `assemble_synthesis_context` (pure move)

**Files:** `src-tauri/src/librarian/synthesis.rs` (`run_synthesis_areas_with_completer` plus the new helper).
**Verified by:** Task 8 Step 4 (the golden and every synthesis test pass at HEAD) and Task 8 Step 5 (clippy `-D warnings`).

- [ ] **Step 1: Add the struct and the function** above `run_synthesis_areas_with_completer` (`synthesis.rs:1646`), as spec §3.1 shows. Neither item carries `pub`. Put `#[cfg_attr(not(test), allow(dead_code))]` on the fields `candidates_section`, `context_body` and `full_context`.

- [ ] **Step 2: Move the statements.** Move `synthesis.rs:1683-1702` (from `let chunk_ids` to `let truncated = truncate_context(&full_context);`) into the function body unchanged. Return all six values in `AssembledContext`. `load_candidate_entities` keeps the `deposit_hub` argument.

- [ ] **Step 3: Call the helper.** In `run_synthesis_areas_with_completer`, replace the moved lines with:

```rust
let AssembledContext { candidates, numbered, truncated, .. } =
    assemble_synthesis_context(conn, source_path, source_chunks, deposit_hub)?;
```

- [ ] **Step 4: Check the move by diff, without cargo.**

```bash
git diff -U0 src-tauri/src/librarian/synthesis.rs | grep '^[-+]' | grep -v '^+++\|^---' \
  | sed 's/^[-+][[:space:]]*//' | sort | uniq -u
```

Expected: the unique lines are only the new struct, the signature, the attribute lines, the return expression and the destructuring call. Each moved statement appears once as `-` and once as `+`, so it is not unique.

- [ ] **Step 5: Commit.**

```bash
git add src-tauri/src/librarian/synthesis.rs
git commit -m "refactor(synthesis): #422 extract assemble_synthesis_context (pure move, module-private)"
```

### Task 3: RED — the loader must refuse an out-of-window phrase

**Files:** `src-tauri/src/librarian/synthesis.rs` (`mod leave_out_extraction` only).
**Verified by:** Task 8 Step 3 (this commit compiles and the test fails on its assertion) and Task 8 Step 4 (the test passes at HEAD).

Scope (spec §4.1): the RED test, the `long_hv_doc` helper and the `CONTEXT_BYTE_LIMIT` import. Nothing else.

- [ ] **Step 1: Add the import.** Add `CONTEXT_BYTE_LIMIT` to the `use super::super::{...}` list (`synthesis.rs:6189-6192`; re-anchor).

- [ ] **Step 2: Add `long_hv_doc(head: &str, tail: &str) -> String`** per spec §4 "Long-document builder": `head`, then `format!("Routine step {i:03} runs the standard build checks.\n\n")` for each `i` in `0..120`, then `tail`.

- [ ] **Step 3: Add `leave_out_harvested_loader_rejects_phrase_past_synthesis_window`** beside `leave_out_harvested_loader_rejects_bad_corpora`:
  - `let doc = long_hv_doc("The build keeps one shared target directory.\n\n", "The archive lock was released at noon.\n");`
  - `assert!(doc.chars().count() > CONTEXT_BYTE_LIMIT);`
  - Labels: `L1` `leave_out` `["the archive lock was released at noon"]`; `L2` `keep` `["one shared target directory"]`.
  - Write `hv_001` with `write_harvested` into a new `TempDir`.
  - `let msg = harvested_load_panic(root).expect("out-of-window phrase must be refused");`
  - Assert that `msg` contains `"hv_001"`, `"L1"` and `"truncated out of synthesis window"`. Assert that it does not contain `"missing from doc.md"`.

- [ ] **Step 4: Commit.**

```bash
git add src-tauri/src/librarian/synthesis.rs
git commit -m "test(synthesis): #422 RED — harvested loader must refuse a key phrase past the synthesis window"
```

Expected at Task 8 Step 3: the commit compiles, and the test fails on the `expect` message "out-of-window phrase must be refused". A compile error is not RED. If Task 8 Step 3 shows a compile error, stop and report it to the controller.

### Task 4: Enforcement in both loaders

**Files:** `src-tauri/src/librarian/synthesis.rs` (`mod leave_out_extraction` only).
**Verified by:** Task 8 Step 4 (the Task 3 test passes; every existing loader test stays green).

- [ ] **Step 1: Add the imports** `assemble_synthesis_context` and `AssembledContext` to the `super::super` list. `truncate_context` waits for Task 5 (its first use is Task 5 #5); adding it here would warn as unused for the whole Task 4 commit (plan-review r1 MINOR-4).

- [ ] **Step 2: Add the spec §3.2 helpers:** `seed_bench_chunks`, `harvested_replay_path`, `assemble_bench_context` and `surviving_doc_slice`. `assemble_bench_context` panics with the path in its message when the database or the assembly fails.

- [ ] **Step 3: Rewire the replay to the shared helpers.** `run_one` (`synthesis.rs:6855-6865`) calls `seed_bench_chunks`. `replay_harvested_core` (`synthesis.rs:9114`) calls `harvested_replay_path(&hf.name)`.

- [ ] **Step 4: Add the spec §3.3 `PhraseWindow` enum and the `phrase_window` function** as the spec shows them.

- [ ] **Step 5: Wire the harvested loader** per spec §3.4 items 1-4. After `norm_body` (`synthesis.rs:8840`), compute `ctx` and `norm_slice`. Replace the Rule 3 assert (`synthesis.rs:8876-8880`) with a `match` on `phrase_window(...)`. The two panic texts must match the harvested rows of the spec §3.3 table, character for character. `{n}` is `surviving_doc_slice(&ctx, &body).chars().count()`.

- [ ] **Step 6: Wire the non-harvested loader** per spec §3.4. Add `check_fixture_phrases(fix: &Fixture) -> Result<(), String>` with the two non-harvested texts of the §3.3 table. In `load_fixtures`, after `let fixture = Fixture {...};` (`synthesis.rs:6707-6712`), add `if let Err(msg) = check_fixture_phrases(&fixture) { panic!("{msg}"); }`. Leave `leave_out_sidecars_have_four_distinct_in_body_phrases` unchanged.

- [ ] **Step 7: Check the texts and the visibility without cargo.**

```bash
grep -n "truncated out of synthesis window (only the first\|(not a substring of the full document)" src-tauri/src/librarian/synthesis.rs
grep -nE "pub(\(crate\))? (fn|struct|enum) (assemble_synthesis_context|AssembledContext|PhraseWindow|phrase_window|surviving_doc_slice|check_fixture_phrases|assemble_bench_context|seed_bench_chunks|harvested_replay_path)" src-tauri/src/librarian/synthesis.rs
```

Expected: the first command shows the four message sites, two per loader. (A message split across source lines shows as more than one line; each of the four texts must appear.) The second command prints nothing.

- [ ] **Step 8: Commit.**

```bash
git add src-tauri/src/librarian/synthesis.rs
git commit -m "feat(synthesis-tests): #422 enforce truncation-aligned key-phrase validation in both leave-out loaders"
```

### Task 5: GREEN cases (spec §4.2 #1-#7)

**Files:** `src-tauri/src/librarian/synthesis.rs` (`mod leave_out_extraction` only).
**Verified by:** Task 8 Step 4 (each named test passes; the pinned count rises as Task 8 Step 6 states).

Each harvested case writes `hv_001` into its own `TempDir` (spec §4.5). Each long-document case first asserts `doc.chars().count() > CONTEXT_BYTE_LIMIT`.

- [ ] **Step 1: `leave_out_harvested_loader_accepts_phrase_inside_synthesis_window`** (spec §4.2 #1). Head `"The build keeps one shared target directory.\n\nThe cache was warm on Tuesday morning.\n\n"`, the §4.1 tail. `L1` `leave_out` `["the cache was warm"]`; `L2` is the §4.1 keep label. Assert `harvested_load_panic(root) == None`.

- [ ] **Step 2: `leave_out_harvested_loader_reports_missing_phrase_distinctly`** (§4.2 #2). The §4.1 document. `L1` phrase `"absent from every paragraph"`. Assert that the panic contains `"missing from doc.md"` and does not contain `"truncated out of synthesis window"`.

- [ ] **Step 3: `leave_out_harvested_loader_rejects_phrase_straddling_window_cut`** (§4.2 #3).
  - `let probe = long_hv_doc("", "");` Assert `probe.chars().count() > CONTEXT_BYTE_LIMIT`.
  - `n = surviving_doc_slice(&assemble_bench_context(&harvested_replay_path("hv_001"), &probe), &probe).chars().count()`.
  - `doc` = the first `n - 10` characters of `probe`, then `"The archive lock was released at noon."`, then `long_hv_doc("", "")`.
  - Precondition: the surviving slice of `doc` (same path) ends with `"The archiv"` and does not contain the whole phrase.
  - ONE label only: `L1` `leave_out` `["the archive lock was released at noon"]`.
  - Assert that the panic contains `"hv_001"`, `"L1"` and `"truncated out of synthesis window"`, and contains no other label id (`"L2"` is absent).

- [ ] **Step 4: `leave_out_harvested_loader_ignores_prompt_wrapper_text`** (§4.2 #4). Two cases, each in its own `TempDir`. Premise comment: `run_one` seeds `entity_id: "tier_fact::leave_out_bench"`, so the label key falls through to WORKING CONTEXT (`mod.rs:34-46`).
  - Case 1: tail `"Summarize patterns and flag contradictions in the log.\n"`, `L1` `["summarize patterns and flag contradictions"]`.
  - Case 2: tail `"Candidate entities are listed in the appendix.\n"`, `L1` `["candidate entities"]`.
  - Each case uses head `""` and expects `"truncated out of synthesis window"`.

- [ ] **Step 5: `leave_out_phrase_window_classifies_boundary_cases`** (§4.2 #5). Call `phrase_window` on hand-built `normalize`d strings for the six cases of the spec list. The multi-byte case: `let t = truncate_context(&format!("{}日本語のテキスト", "a".repeat(3998)));` assert `t.ends_with("日本")`, then `phrase_window(&normalize(full), &normalize(&t), "日本語") == PhraseWindow::TruncatedOut`. `t` is a `String`, so it is valid UTF-8 by type; the test asserts `std::str::from_utf8(t.as_bytes()).is_ok()` to state it.

- [ ] **Step 6: `leave_out_fixture_window_check_names_fixture_file`** (§4.2 #6). `Fixture { name: "keep_99", path: Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/leave_out/keep_99.md").to_string_lossy().into_owned(), body: long_hv_doc(...), key_phrases }`.
  - A tail phrase: `Err` contains `"fixture keep_99"`, `"keep_99.md"` and `"truncated out of synthesis window"`.
  - An absent phrase: `Err` contains `"missing from keep_99.md"`.
  - The test creates no file. `keep_99.md` does not exist on disk, and the check does not read it.

- [ ] **Step 7: Update the existing case** (§4.2 #7). In `leave_out_harvested_loader_rejects_bad_corpora`, the `"phrase not in body"` case (`synthesis.rs:10263`, re-anchor) becomes `&["hv_001", "L1", "not a substring", "missing from doc.md"]`.

- [ ] **Step 8: Commit.**

```bash
git add src-tauri/src/librarian/synthesis.rs
git commit -m "test(synthesis): #422 GREEN cases — in-window, missing, straddle, wrapper text, boundary classifier, non-harvested form"
```

### Task 6: Parity pin (spec §4.3)

**Files:** `src-tauri/src/librarian/synthesis.rs` (`mod leave_out_extraction` only).
**Verified by:** Task 8 Step 4.

- [ ] **Step 1: Add `leave_out_window_check_matches_completer_input`.** It reuses `UserCaptureCompleter` (Task 1). For each case:
  - Case A: path `harvested_replay_path("hv_001")`, body `long_hv_doc("", "")`.
  - Case B: path `Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/leave_out/keep_01.md")` as a string, body `long_hv_doc("", "")`.
  - Call `run_one` on a fresh `open_in_memory()` connection. Ignore the result.
  - Assert that the stub captured exactly one `user` string (a retry in `call_llm_with_retry`, `synthesis.rs:1370`, changes the user text).
  - Assert `user == format!("Document to analyze:\n\n{}", ctx.truncated)`, where `ctx = assemble_bench_context(path, body)`. Use whole-string equality, not `ends_with`.
  - Assert `ctx.candidates_section == "CANDIDATE ENTITIES: none — propose a new entity if warranted.\n"`. A failure here points at a seeding change (spec §2.2).

- [ ] **Step 2: Commit.**

```bash
git add src-tauri/src/librarian/synthesis.rs
git commit -m "test(synthesis): #422 parity pin — load-time window equals the completer input (harvested + leave_out paths)"
```

### Task 7: Docs sync — fixture README (the ROADMAP line lands in the cleanup commit)

**Files:** `src-tauri/tests/fixtures/leave_out_harvested/README.md`.
**Verified by:** the grep checks in this task. No cargo applies.

- [ ] **Step 1: README rule 3** (`README.md:66`). Replace the line with the spec §5 item 1 text, character for character.

- [ ] **Step 2: README warning paragraph** (`README.md:142-152`). Replace the whole paragraph with the spec §5 item 2 text, character for character.

- [ ] **Step 3: Check the scope.**

```bash
grep -c "Keep target passages" src-tauri/tests/fixtures/leave_out_harvested/README.md
grep -c "(enforced)" src-tauri/tests/fixtures/leave_out_harvested/README.md
```

Expected: `0`, then `1`.

- [ ] **Step 4: Commit.**

```bash
git add src-tauri/tests/fixtures/leave_out_harvested/README.md
git commit -m "docs: #422 fixture README states the window rule as enforced"
```

**ROADMAP note.** The `docs/ROADMAP.md` #422 gate-sentence amendment does NOT land here. Spec §5 Roadmap and AGENTS.md both place it in the completing PR's cleanup commit — see Task 8 Step 9, which carries the exact replacement text and the owner-directive scope (#422 clause only; Step 5 stays **PLANNED**).

### Task 8: Gates (HELD until disk floor clears)

**Files:** `specs/2026-12-02-issue-422-gate-fidelity/LEDGER.md` (create it if absent; the cost note and the gate receipts).

This is the ONLY task that runs cargo. Do not start it until the controller releases the hold. Every step runs from a clean tree.

- [ ] **Step 1: Pre-flight and environment.**

```bash
set -o pipefail
cd /mnt/kv-work/build/worktrees/curated-thoughts/ct-422-gate-fidelity
git status --short   # must print nothing
# Precise MiB read — df -B*G rounds UP and can pass a sub-floor mount.
MIB=$(df -Bm --output=avail /mnt/kv-work | tail -1 | tr -dc 0-9)
mountpoint -q /mnt/kv-work && [ "$MIB" -ge 30720 ] \
  || { echo "kv-work not mounted or <30720 MiB free (got $MIB MiB)"; exit 3; }
export CARGO_TARGET_DIR=/mnt/kv-work/build/worktrees/curated-thoughts/ct-422-gate-fidelity/.cargo-shared-target   # AGENTS.md canonical, absolute, worktree-local (gitignored .gitignore:47); unification is owner-parked t_49005a62
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
LOG=/mnt/kv-work/scratch/tmp/ct422-gates; mkdir -p "$LOG"
sha() { git log --format=%H --grep="$1" -n 1; }
GOLDEN=$(sha '#422 golden'); RED=$(sha '#422 RED'); BRANCH=lane/422-gate-fidelity
echo "golden=$GOLDEN red=$RED"   # both must be non-empty
```

The `tail -1` here reads `df` output, not a gate result.

- [ ] **Step 2: Golden at its own commit** (Task 1 verification, before the extraction).

```bash
git checkout --detach "$GOLDEN"
~/.hermes/bin/heavy-build --need-mb 3500 --mem-high 4500 --mem-max 6000 -- bash -c '
  set -o pipefail
  cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils \
    leave_out_bench_user_prompt_matches_golden -- --test-threads=1
' > "$LOG/golden.log" 2>&1; echo "exit=$?"   # golden runs alone, so exit is its result
awk '/test result:/' "$LOG/golden.log"
```

Expected: `exit=0`, `1 passed; 0 failed`.

- [ ] **Step 3: RED at its own commit, and the cost baseline** (Task 3 verification).

```bash
git checkout --detach "$RED"
~/.hermes/bin/heavy-build --need-mb 3500 --mem-high 4500 --mem-max 6000 -- bash -c '
  set -o pipefail
  cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils \
    leave_out_harvested_loader_rejects_phrase_past_synthesis_window -- --test-threads=1
  echo "red_exit=$?"
  /usr/bin/time -f "baseline_secs=%e" cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils \
    leave_out_sidecars_have_four_distinct_in_body_phrases -- --exact --test-threads=1
' > "$LOG/red.log" 2>&1; echo "exit=$?"
grep -n "out-of-window phrase must be refused\|error\[E" "$LOG/red.log"
awk '/test result:|red_exit=|baseline_secs=/' "$LOG/red.log"
```

Expected: `red_exit=101`. The log shows the panic "out-of-window phrase must be refused" and no `error[E`. The first result line shows `0 passed; 1 failed`, and the second shows `1 passed; 0 failed`. The awk prints `baseline_secs=`. The second `cargo test` reuses the binary that the first one built, so the timing holds no compile time. A compile error is not RED: stop and report it.

- [ ] **Step 4: Full src-tauri suite at HEAD.**

```bash
git checkout "$BRANCH"
~/.hermes/bin/heavy-build --need-mb 3500 --mem-high 4500 --mem-max 6000 -- bash -c '
  set -e -o pipefail
  cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -j 2 -- --test-threads=1
  /usr/bin/time -f "after_secs=%e" cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils \
    leave_out_sidecars_have_four_distinct_in_body_phrases -- --exact --test-threads=1
' > "$LOG/suite.log" 2>&1; echo "exit=$?"
awk '/test result:/ {n++; if ($0 !~ / 0 failed/) bad++} END {print n" result lines, "bad+0" with failures"}' "$LOG/suite.log"
awk '/after_secs=/' "$LOG/suite.log"
for t in leave_out_bench_user_prompt_matches_golden leave_out_harvested_loader_rejects_phrase_past_synthesis_window \
  leave_out_harvested_loader_accepts_phrase_inside_synthesis_window leave_out_harvested_loader_reports_missing_phrase_distinctly \
  leave_out_harvested_loader_rejects_phrase_straddling_window_cut leave_out_harvested_loader_ignores_prompt_wrapper_text \
  leave_out_phrase_window_classifies_boundary_cases leave_out_fixture_window_check_names_fixture_file \
  leave_out_window_check_matches_completer_input leave_out_harvested_loader_rejects_bad_corpora \
  leave_out_sidecars_have_four_distinct_in_body_phrases; do
  grep -q "$t \.\.\. ok" "$LOG/suite.log" && echo "ok   $t" || echo "MISS $t"; done
```

Expected: `exit=0`, `0 with failures`, and eleven `ok` lines with no `MISS`.

- [ ] **Step 5: Clippy on both manifests.**

```bash
~/.hermes/bin/heavy-build --need-mb 3500 --mem-high 4500 --mem-max 6000 -- bash -c '
  set -e -o pipefail
  cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings
  cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils,mcp-server -- -D warnings
  cargo clippy --manifest-path tools/Cargo.toml --all-targets -- -D warnings
' > "$LOG/clippy.log" 2>&1; echo "exit=$?"
grep -c "^warning\|^error" "$LOG/clippy.log"
```

Expected: `exit=0`, count `0`. The first clippy line is the CI form (Task 0 Step 5). The second adds `mcp-server` so the sidecar build stays warning-free. CI gates no `cargo fmt`, so no fmt step runs.

- [ ] **Step 6: Pinned lib count.** Compare the `src-tauri` lib `test result:` line of `suite.log` with the same line on `origin/main` at base (the controller records the base count). Expected: net `+9` lib tests (golden, RED, seven Task 5/6 tests: #1, #2, #3, #4, #5, #6 and the parity pin). Task 5 Step 7 edits an existing test and adds none.

- [ ] **Step 7: Cost note in `LEDGER.md`** (spec §3.4). Record `baseline_secs`, `after_secs` and the delta. Bar: the delta must be below 2 seconds per `load_fixtures` call.
  - Delta below 2 s: record "cost bar met" and continue.
  - Delta 2 s or more: stop. Report to the controller. The spec §3.4 fallback (one shared connection per `load_fixtures` call) then needs its own task with a parity test: the shared-connection `truncated` equals the fresh-connection `truncated` for the first and the last corpus fixture. If that parity cannot hold, the cost question goes to the owner, and the fallback is not taken.

- [ ] **Step 8: Post-run sweep.**

```bash
df -h /mnt/kv-work
du -sh "$CARGO_TARGET_DIR"
find /mnt/kv-work/build/worktrees/curated-thoughts/ct-422-gate-fidelity -maxdepth 3 -type d -name target
git status --short
```

Expected: no stray `target/` directory and a clean tree except `LEDGER.md`. Record `df` AND the `du -sh` build-tree size in `LEDGER.md` (the AGENTS.md post-session sweep line — it is what makes the next lane's disk accounting possible). Commit `LEDGER.md` with message `docs(specs): #422 gate receipts + cost note`.

- [ ] **Step 9: Wrap.** Push. Run the review ladder on the PR. CI must be green. The owner approves the merge. The same-PR cleanup commit then:
  - (a) sets the spec `**Status:**` to `Implemented`;
  - (b) amends the ROADMAP Step 5 **Gate:** sentence (`ROADMAP.md:202-206`). Owner directive (2026-12-02, msg 1577850908765716693), verbatim: "update `#422`'s status line only — do not mark Roadmap Step 5 complete overall while `#420` and `#423` + `#424` remain open." Change only the #422 clause; the sentence keeps the #423 decision as the open gate and points at this spec folder for the #422 ruling:

> **Gate:** the owner picks how decisions are recorded for #423. The #422 truncation contract is decided (owner ruling 2026-12-02, option 1: the loaders check key phrases against the 4,000-character window the model sees; `specs/2026-12-02-issue-422-gate-fidelity/`). #424 waits on #423's recording shape.

    The remaining sentences of that paragraph (the 2026-12-01 deferral) stay as they are. **Absorbs:** and **Promise:** stay unchanged. Step 5's Promise stays **PLANNED**. No done mark is written. Scope check after the edit: the ROADMAP diff touches only the **Gate:** lines of Step 5.
  - (c) deletes this plan file and `LEDGER.md` per `AGENTS.md`. **`investigation.md` STAYS** (plan-review r1 MINOR-5): it is the lane's converged decision record and tracked precedent exists in `specs/` (`git ls-files` shows one).
  - That commit does not touch ROADMAP beyond the #422 clause of (b).
