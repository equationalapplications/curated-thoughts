# Deposit kind, Librarian leave-out rule, Librarian guidance (Lane 2)

**Status:** Implemented (rev 2 — owner-approved 2026-11-28 with explicit rulings on Q1–Q8 incl. a Q5 addendum; rulings recorded verbatim in PR #406 comment)
**Date:** 2026-11-28
**Issue:** CT #343 (engine twin: expo-llm-wiki #375, PR #379, spec `specs/librarian-guidance/spec.md`).
**Base:** origin/main c0959527 (3.21.0).

## Problem

Three gaps keep agent memory noisy and untyped.

1. A deposit cannot say what kind of statement it holds. `ct recall` and `ct wisdom brief` already return `kind`, but no ingest path ever sets it.
2. The built-in Librarian prompts never tell the model to leave out what a better record already holds. Facts that restate code or specs go stale.
3. An installer cannot give the Librarian domain guidance. The two prompts are hard-coded constants.

## Root cause (verified against 3.21.0)

### `kind` ground truth

- `kind` is not a column. It is `llm_wiki_entries.okf_type`, filtered through a fixed vocabulary. `KIND_VOCAB` is `rule`, `decision`, `lesson`, `trap` (`src-tauri/src/wisdom_match.rs:286`).
- `kind_for` returns the value only when it is in `KIND_VOCAB`. Anything else, including NULL, `fact` and `handoff`, yields no kind (`src-tauri/src/wisdom_match.rs:290`).
- `ct recall` and `ct wisdom brief` read it through `kind_for` (`src-tauri/src/wisdom_match.rs:1121`, `src-tauri/src/wisdom_match.rs:1988`). `kind_tier` orders the brief (`src-tauri/src/wisdom_match.rs:298`).
- The engine-9x-adoption spec ratified that the kind IS the `okf_type` slug (`specs/engine-9x-adoption/spec.md:74`).
- **The gap:** `commit_fact_add` inserts a Librarian fact without `okf_type`. The INSERT column list omits it (`src-tauri/src/db/commit.rs:1726`). The outbox payload passes `None` for it (`src-tauri/src/db/commit.rs:1780`). Every new Librarian fact is untyped.
- The deposit writer renders frontmatter only for attribution and `hub:` (`src-tauri/src/wisdom_deposit.rs:200`). It has no `kind:` key. `WisdomDepositParams` has no kind field (`src-tauri/src/wisdom_deposit.rs:38`).
- The Librarian already reads one deposit frontmatter key, `hub:`, with `deposit_hub_from_content` (`src-tauri/src/librarian/mod.rs:515`). It uses `parse_frontmatter` (`src-tauri/src/okf/frontmatter.rs:465`). That reader runs on every synthesised document, with no path gate.
- `commit_fact_add` already carries one deposit-derived value without a schema change. `area` rides the `fact_add` payload and binds verbatim (`src-tauri/src/db/commit.rs:1722`). `deposit_origin_tier` maps evidence chunks to a deposit path (`src-tauri/src/db/commit.rs:1186`).
- Fact IDs are random. `commit_fact_add` assigns `generate_llm_id("fact_")` (`src-tauri/src/db/commit.rs:1679`). Cross-machine agreement cannot rest on IDs.
- The validate pass builds each `fact_add` payload from typed fields only (`src-tauri/src/librarian/synthesis.rs:1096`). A model-returned `kind` key is dropped today.

### Prompts and config

- The two prompts are `SYNTHESIS_SYSTEM_PROMPT_BASE_SUMMARIZE` (`src-tauri/src/librarian/synthesis.rs:658`) and `SYNTHESIS_SYSTEM_PROMPT_BASE_SYNTHESIZE` (`src-tauri/src/librarian/synthesis.rs:671`). The issue cites `:603` and `:616`. Those lines are stale.
- `build_system_prompt` appends the vocabulary clauses to the chosen base (`src-tauri/src/librarian/synthesis.rs:715`). Its single production caller is at `src-tauri/src/librarian/synthesis.rs:1668`. The caller holds `source_path`. Three test callers also exist (`src-tauri/src/librarian/synthesis.rs:3551`, `:3570`, `:4517`); adding a parameter touches them all.
- `resolve_prefix` is the shared deepest-prefix resolver (`src-tauri/src/config/mod.rs:219`). It is generic over `T: PartialEq + Copy`. `String` is not `Copy`, so a `folders` map needs a `HashMap<String, &str>` view or a `Clone` bound. It returns `Match`, `NoMatch`, `Unplaceable` or `Tie` (`src-tauri/src/config/mod.rs:187`).
- The Librarian holds an absolute `source_path` (`src-tauri/src/librarian/mod.rs:326`). `resolve_prefix` with an absolute path and no vault root returns `Unplaceable`. The tier gate routes around this through the cached `IngestPolicy` (`src-tauri/src/config/mod.rs:770`, `src-tauri/src/librarian/mod.rs:268`). Guidance must use the same route.
- `IngestConfig` declares `folder_tiers`, `folder_ontology`, `ontology_default` and `folder_ages` (`src-tauri/src/config/mod.rs:412`).
- Lenient load salvages each ingest key on its own and records a degraded state for ontology keys (`src-tauri/src/config/mod.rs:2216`, `src-tauri/src/config/mod.rs:2287`). The lenient arm has its own `known_ingest_keys` list (`src-tauri/src/config/mod.rs:2199`). The strict arm has a second, separate list (`src-tauri/src/config/mod.rs:1707`). Both must gain the new key.
- Migration ground truth: `okf_type TEXT` already exists on `llm_wiki_entries` (`src-tauri/src/okf_ddl.rs:31`). This spec needs no schema change, so it adds no migration.
- Two watermarks exist. `ontology_config_watermark_hash` (`src-tauri/src/config/mod.rs:857`) hashes only ontology fields. `is_doc_clean` (`src-tauri/src/librarian/mod.rs:238`) keys on the document hash and the active model. Guidance enters neither today.

## Scope (owner-ruled, settled)

1. A deposit can carry `kind:`. The kind reaches the stored statement. The ruling record is the owner epic directive of 2026-11-28, not issue #343. #343's "statement kinds as node types" is a different concept from this `okf_type` slug on a fact. In this document, the issue's "ruling" maps to code's "decision".
2. The built-in prompts gain one general leave-out rule. #343 ruling 1 puts the rule into both built-in prompts. This is settled and not re-asked here.
3. Librarian guidance is a brain setting, added in a marked section. It never replaces the prompt.
4. Guidance applies to new extraction only. The fast model never decides the kind. A fast-model pre-filter is optional and OFF by default. The "would an agent act differently knowing this?" test and the fixture gate also come from that same owner directive.

Out of scope: Librarian kind-tagging of existing or untyped statements (Lane 5).

## Proposed change

### A. Deposit `kind:`

1. `WisdomDepositParams` gains `kind: Option<String>`. The `ct wisdom deposit` command gains `--kind` (`tools/src/bin/ct.rs:383`). The MCP schema derives through `schemars` on the struct (`src-tauri/src/mcp_server.rs:261`); no separate schema file exists. Adding the field also breaks the struct literal at `tools/src/bin/ct.rs:647` and any test literals.
2. The door validates `kind` against `KIND_VOCAB`. A value outside the vocabulary must fail the deposit before any file exists. Absent means untyped.
3. `render_deposit_file` renders `kind: <value>` inside the leading frontmatter block (`src-tauri/src/wisdom_deposit.rs:183`). With no attribution, no hub and no kind, the output must stay byte-identical to today. The existing `attribution_kind:` key stays distinct; the config reference must note the difference for readers.
4. A hand-written deposit file can carry the same `kind:` key. The Librarian must read it with a new `deposit_kind_from_content`, shaped like `deposit_hub_from_content`. A value outside `KIND_VOCAB` must be ignored and logged. The fact stays untyped. Unlike the hub reader, this reader must gate on the deposit directory, using the same deposit-path test as `deposit_origin_tier` (`src-tauri/src/db/commit.rs:1186`). A user note with `kind: book` must never type a fact. This keeps INTENT rule 1: the deposit stays the only way in.
5. The synthesis step must stamp the parsed kind onto each `fact_add` payload it validates from that deposit, after the payload is built. The model never emits the kind, and the builder drops such a key today. A test must pin that a stub model returning `kind` yields NULL.
6. `commit_fact_add` must bind `okf_type` from the payload `kind`, NULL when absent. It must pass the same value into the outbox payload at `src-tauri/src/db/commit.rs:1780`. Column and payload must never disagree.
7. A `fact_update` must keep the existing `okf_type` (`src-tauri/src/db/commit.rs:1899`). This lane does not change that path. A declared kind on a deposit that yields an update is therefore lost with no signal. The synthesis step must log one diagnostic line when this happens. Whether an update may fill a NULL kind is Q8. `wisdom_propose_supersession` deposits do not accept `kind:` in this lane; Lane 5 owns that question.
8. A multi-fact deposit gives every derived fact the deposit's kind. A deposit holds one kind. An agent that needs two kinds must write two deposits.

### B. Built-in leave-out rule

The rule sentence, character for character:

> Memory leaves out what a better record already holds, and points to that record.

The filter question, added with it: "Would an agent act differently knowing this?"

- Both bases gain the sentence and the question in their `Rules:` lists (`src-tauri/src/librarian/synthesis.rs:680`). #343 ruling 1 settles this; the rule is unconditional in CT.
- Whether the Summarize base also receives guidance is Q1. The rule itself is not in question.
- The engine appends the rule only when guidance is set. CT adds it always. This differs from the engine on purpose, per ruling 1. The engine marked its always-on variant EXPLORATORY and gated it on a test. The benchmark gate below is that test (Q6). The benchmark is a safety check on a ruled change, not the thing that licenses it.
- The pointer channel is the fact text. No structured pointer exists in this spec.

### C. Librarian guidance setting

**Name:** `ingest.librarian_guidance`. It sits beside `folder_tiers` because it follows the same folder-prefix resolution.

```json
"ingest": {
  "librarian_guidance": {
    "default": "The code and the specs are the record.",
    "folders": { "works/api": "Name the endpoint, not the payload." }
  }
}
```

- `default` is brain-wide text. `folders` maps a vault-relative prefix to text.
- Resolution goes through the cached `IngestPolicy`, like the tier gate. The policy supplies the vault root, so an absolute `source_path` still resolves. The deepest match wins. No match or `Unplaceable` uses `default`.
- Per-folder text replaces or appends to `default`. Q2 decides. Recommended: append, joined by one newline, the deepest folder text last. The exact joined text pins the byte-exact goldens in tests 5 and 7.
- A tie (two keys normalize to one prefix with different text) must not guess. Its outcome is Q3.
- A value that is empty or whitespace-only after trimming counts as unset.
- The cap is 2,000 UTF-16 code units. Whether it counts each value or the assembled text is Q4. Recommended: each value, plus the assembled text. An over-cap value must refuse with a diagnostic named in the engine's `guidance_too_long` shape, so tests can assert the code. It must never truncate.
- `build_system_prompt` gains one trailing parameter, the resolved guidance. The caller at `src-tauri/src/librarian/synthesis.rs:1668` resolves it once per document. The function appends this marked section after the vocabulary clauses:

```
--- Brain guidance ---
<the effective guidance text>
--- End brain guidance ---
```

- The guidance text must never pass through placeholder expansion. It must never enter the grounding or evidence corpus.
- With no guidance, the prompt must equal the post-rule built-in prompt byte for byte.
- Guidance applies to new extraction only. Nothing re-processes stored facts. Guidance must never enter `ontology_config_watermark_hash`, and it must never enter the `is_doc_clean` synthesis watermark. A guidance edit alone must leave a clean document clean (`src-tauri/src/librarian/mod.rs:238`).
- By contrast, `ct librarian set --schema` writes `ontology.schema`, which does enter `ontology_config_watermark_hash` when `ontology_default` is absent (`src-tauri/src/config/mod.rs:897`). It fires a drift report. The docs must say so.
- The Rust side adds `librarian_guidance` to `IngestConfig`, to the strict-arm `known_ingest_keys` (`src-tauri/src/config/mod.rs:1707`) and to the lenient-arm list (`src-tauri/src/config/mod.rs:2199`). Salvage must handle the key on its own, like `folder_ages`. Missing one list can duplicate or drop the key on write.
- Recommended pairing docs: the config reference must recommend setting code and spec folders to `chunks-only` beside strong guidance, and show `ct librarian set --tier 'src=chunks-only'` (prefixes match literally — no globs).

### D. `ct` command

**Name:** `ct librarian set`. It joins the existing `Librarian` group (`tools/src/bin/ct.rs:91`). Guidance is a Librarian setting. `ct ontology set` is the precedent for a config-writing `set` verb (`tools/src/bin/ct.rs:266`).

Flags:

- `--guidance <text>` or `--guidance-file <path>`: brain-wide text.
- `--dir <prefix>` with `--guidance`: per-folder text.
- `--clear` with optional `--dir`: remove guidance.
- `--tier <prefix>=<full|chunks-only|none>`: write `folder_tiers`. Repeatable.
- `--schema <selection>`: select the ontology schema. It must call the same code path as `ontology_set_run` (`tools/src/cmds.rs:415`), so two writers cannot drift.
- `--json`: print the resulting settings. It must print length, source and a hash per guidance entry, never the text.
- `--yes`: confirm the write.

Rules:

- The command must validate every value before it writes anything. A refusal must leave the file byte-unchanged.
- It must refuse on a degraded or tied config, as `ontology_set_run` does (`tools/src/cmds.rs:455`).
- It must reuse `validated_folder_key` for prefixes.
- It must write through `BrainConfig::write` (`src-tauri/src/config/mod.rs:2377`), never by raw JSON edit.
- It must never print the guidance text on a diagnostic line. It prints length and source only.

### E. Fast-model pre-filter (optional)

A System One pre-filter may judge "would an agent act differently knowing this?" per extracted fact. It stays OFF by default. This spec does not build it. This spec only reserves the rule: any such filter judges, logs and never writes a kind. INTENT rule 6 bars only the fast model; it does not bar the Librarian LLM in a future lane.

## Owner decisions (stop for approval)

| # | Question | Recommended default |
|---|----------|---------------------|
| Q1 | Does Summarize mode also receive guidance, or Synthesize only? The leave-out rule is in both bases already, by ruling 1. | Synthesize only. Summarize emits `summary_update` prose, not facts, so guidance has less to act on. |
| Q2 | Append or replace, and what does the cap count? Under append: the separator (one newline) and which part comes last (deepest folder). | Append, one newline, deepest last. The cap counts each value and the assembled text; both must fit. |
| Q3 | A malformed guidance entry, and separately a tie: fall back to the built-in prompt, or hold extraction? A tie gates no commit validity, unlike an ontology tie. | Fall back to the built-in prompt for that document in both cases, with a loud load diagnostic. Guidance is advice, not a safety gate. The engine also falls back. |
| Q4 | Reuse the engine cap of 2,000 UTF-16 with refusal diagnostics, and what happens when each part fits but the sum does not? | Yes. Refuse over-cap text, per part or assembled. No fallback to the other value. Refusing all guidance keeps the prompt predictable. |
| Q5 | The `ct` command shape: `ct librarian set` as above? | Yes. One command sets guidance, `folder_tiers` and schema, validating before it writes. |
| Q6 | The leave-out rule is always on in CT, already ruled by #343 ruling 1. The benchmark is a safety check. If it fails, gating the rule on guidance would amend ruling 1. Accept? | Yes, keep the ruled always-on behavior if the benchmark passes. Gating on guidance is an owner choice that amends ruling 1; pick it only on a failed benchmark. |
| Q7 | The keep-recall floor: 38 of 40 with one allowed loss accepts up to 5% loss of needed facts. | 38 of 40. The owner cares about this number; state it explicitly rather than burying it. |
| Q8 | May a `fact_update` fill a NULL `okf_type` when the deposit declares a kind? | No, in this lane. Log the loss. Lane 5 owns kind repair. |

## Benchmark gate

INTENT step 4 gates ingest changes with the two-machine test. The owner directive of 2026-11-28 asked for a fixture gate on the leave-out rule here, because the rule can cut recall.

**Harness found.** `docs/benchmarks/README.md` covers retrieval benches only (SciFact, YAML, code). No harness measures extraction. The nearest pieces are `tools/src/bin/run_librarian_once.rs`, `cli_common::librarian_run` and `src-tauri/tests/librarian_evidence_e2e.rs`. The engine repo holds no CT-side fixtures. This spec adds the harness.

**CT-side fixture:** `src-tauri/tests/fixtures/leave_out/`, 80 deposit files:

- 40 keep deposits. Each holds one fact an agent needs and no better record holds. A sidecar JSON file lists its required key phrases, with any-of matching allowed.
- 40 leave-out deposits. Each restates content that a named record holds, such as a spec or a code comment. Every leave-out deposit must cite its record in-text. The model sees only the document chunks, so it cannot know "a better record holds this" otherwise. A sidecar JSON file lists the restated phrases.

**Command:** the gate is an in-crate `#[cfg(test)]` test, not a `tests/` integration test. The synthesis module is private (`src-tauri/src/librarian/mod.rs:6`), and the old prompt constant no longer exists once the rule lands. The in-crate test can call `build_system_prompt` and hold a frozen pre-rule golden constant as the old-prompts arm. It is marked `#[ignore]` and runs only with `CT_LIVE_LLM=1`. Without that variable it must skip, never fail. Plain `slow-tests` suites stay deterministic; a live provider call must never join a documented full-suite run. Existing `slow-tests` suites use frozen embeddings or `mockito` stubs; this gate does not.

```bash
cd src-tauri
CT_LIVE_LLM=1 cargo test --features "test-utils,slow-tests" leave_out_extraction -- --ignored --nocapture
```

It runs every fixture through the real synthesis call on a scratch brain in Synthesize mode. It runs three arms:

- (a) old prompts (the frozen pre-rule constant), no guidance;
- (b) new prompts, no guidance. This arm proves always-on is safe. Q6 depends on it;
- (c) new prompts with one fixed guidance string committed beside the fixtures.

Each arm runs at least twice; a conditional third run fires only when the per-run criteria disagree; the verdict takes the median of the decided runs. The gate is satisfied PER RUN — Run 6 passed in every decided run (Errata re-adjudication, 2026-12-01 UTC); the reported medians only summarize, they do not set the bar. Matching uses the sidecar key phrases only. Matching normalizes case and whitespace and accepts any listed phrase. No model judges the result. A paraphrase miss must not count as a leave-out hit.

**Pass criteria (numbers):**

- Keep-recall, arm (b), median of the decided runs: at least 38 of 40 (95%). The floor is Q7.
- Keep-recall in arm (b) must lose no more than 1 fixture against arm (a).
- Leave-out restatements, arm (b): at most 60% of arm (a)'s count — i.e. at least a 40% reduction in restatements. This ratio counts only if arm (a) restates at least 20 of 40 fixtures. Below that floor the ratio is noise, and the criterion is not met or failed. *(Errata, owner Q6 ruling 2026-11-30: was "at most 50%", an uncalibrated pre-run estimate. Run 6 measured 18/33 = 54.5% — a 45.5% cut with zero keep-recall loss; at N=40 the 1.5-fixture gap to the old bar sits inside single-sigma binomial noise.)*
- Two ingests of all 80 files must create no duplicates. This pins the watermark skip: the second ingest must add zero rows because `is_doc_clean` holds, not because IDs repeat. Fact IDs are random. A forced re-run would create new rows and is out of scope for this gate.
- One gate model is pinned before the run. Its id, provider, temperature, seed (if any), run date and rough token cost go in Errata. Without a pinned model the thresholds mean nothing. The test is not in CI.

## Two-machine test obligations

- Only the ingesting machine may retire a fact. This change touches no retire path. The existing retire-ownership tests must still pass.
- Ingesting the same deposit twice must create no duplicate facts. Fact IDs are random (`generate_llm_id("fact_")`, `src-tauri/src/db/commit.rs:1679`). The watermark skip (`is_doc_clean`, `src-tauri/src/librarian/mod.rs:238`) is what stops the second ingest. The test must pin that skip. A forced re-run is not covered here.
- Two machines that ingest one deposit with `kind: rule` must produce the same `okf_type`. The kind derives from the deposit file bytes, so every machine that reads the same bytes stamps the same slug. Fact identity plays no part. A test must show it.
- A machine must not change `okf_type` on a fact it received through sync. The receive path already binds it (`src-tauri/src/db/bundle_apply.rs:501`).

## Test plan

1. **Kind door.** Valid kinds render in frontmatter. An invalid kind fails before file creation. No attribution, hub or kind gives the byte-identical legacy file.
2. **Kind to row.** A deposit with `kind: trap` ingests to `okf_type = 'trap'`. `ct recall` and `ct wisdom brief` return `kind: trap`. An untyped deposit returns no kind.
3. **Model cannot set kind.** A stub model that returns `kind: rule` on a payload from an untyped deposit must yield NULL.
4. **Hand-written file.** A bad `kind:` value gives an untyped fact and one log line. A `kind:` key on a non-deposit path is ignored. A `kind:` on a deposit that yields an update logs the lost kind.
5. **Prompt parity.** With no guidance, the built prompt equals a golden string committed after the rule lands. A golden string of the pre-rule prompt pins the diff to exactly the rule.
6. **Rule sentence.** The sentence appears character for character in the Synthesize prompt.
7. **Guidance placement.** The marked section appears once, after the vocabulary clauses. Text with `{{...}}` passes through verbatim. The text never appears in the evidence corpus.
8. **Resolution.** The deepest folder wins. No match and `Unplaceable` use `default`. The Q2, Q3 and Q4 outcomes are asserted, including the separator and the assembled-cap refusal.
9. **Cap.** 2,000 units pass. 2,001 refuse with the named diagnostic and no guidance. A string of two-unit characters counts by UTF-16 units. Two under-cap parts with an over-cap sum refuse.
10. **Config.** Salvage keeps good keys beside a bad `librarian_guidance`. Both `known_ingest_keys` lists carry the key. The strict arm keeps unknown keys. A guidance edit leaves both the ontology watermark hash and the `is_doc_clean` state unchanged.
11. **`ct librarian set`.** Each flag writes the expected config. Any invalid value leaves the file byte-unchanged. A degraded config refuses. `--json` prints length, source and hash, never text. Diagnostics never echo guidance text.
12. **Benchmark gate.** The fixture run meets the numbers above, under the pinned model.
13. **No duplicates on re-ingest.** The second ingest adds zero rows through the watermark skip.
14. **Cross-machine kind parity.** Two machines ingesting the same `kind: rule` deposit produce the same `okf_type`.
15. **Sync kind is frozen.** A received fact keeps its `okf_type` on the receiving machine.
16. **Brief order with typed facts.** A typed fact enters the brief at its `kind_tier` slot (`rule`/`trap` at tier 0). The existing brief fixture tests for order, budget and determinism must pass with typed facts present.

## Privacy

The Librarian sends the guidance text to the generation provider on every call. Guidance must hold no secrets, no keys and no personal data. The `ct` help text and the docs must say so. Diagnostics must carry length and source, never text.

## INTENT alignment

- Rule 1: the deposit stays the only way in. The Librarian still writes the fact. The deposit file carries the kind, and the kind reader gates on the deposit directory.
- Rule 3: the deposit status path is unchanged. The kind adds no new pending state.
- Rule 5: the kind comes from the file bytes, so two machines still agree. Fact IDs are random and play no part.
- Rule 6: the fast model never decides the kind. The pre-filter is OFF and only judges. Rule 6 does not reach the Librarian LLM in this lane.
- Rule 7: the benchmark gate guards recall of needed facts, with the floor as Q7.
- Rule 12: the Rust side writes `okf_type`, an engine column, with an engine type slug.
- Step 4: the two-machine test and the fixture gate apply. No recall or injection matcher SQL changes. Agent-declared kinds do drive `ct wisdom brief` order through `kind_tier` (`src-tauri/src/wisdom_brief.rs:540`); test 16 covers that gate.

## Files touched

- `src-tauri/src/wisdom_deposit.rs` — kind param, validation, render.
- `src-tauri/src/librarian/mod.rs` — `deposit_kind_from_content` with the deposit-path gate.
- `src-tauri/src/librarian/synthesis.rs` — rule text, guidance parameter, kind stamp. Three test callers of `build_system_prompt` need the new parameter.
- `src-tauri/src/db/commit.rs` — bind `okf_type` and outbox kind.
- `src-tauri/src/config/mod.rs` — `librarian_guidance`, both `known_ingest_keys` lists, salvage, cap.
- `src-tauri/src/tool_dispatch.rs` and the `schemars` derive on `WisdomDepositParams` — optional `kind` field. `src-tauri/src/mcp_server.rs` is verify-only.
- `tools/src/bin/ct.rs` and `tools/src/cmds.rs` — `--kind`, `ct librarian set`. The struct literal at `tools/src/bin/ct.rs:647` and test literals need the new field.
- The in-crate benchmark test and `src-tauri/tests/fixtures/leave_out/` — the gate.
- Docs: the config reference (including the `chunks-only` pairing and the `attribution_kind` note) and the `ct` help text.

No database migration. No schema change.

## Rejected alternatives

- **A new `kind` column.** We rejected it because `okf_type` already is the kind (`specs/engine-9x-adoption/spec.md:74`).
- **The model chooses the kind.** We rejected it here because the owner deferred Librarian kind-tagging to Lane 5. INTENT rule 6 bars only the fast model; it does not forbid the Librarian LLM. Lane 5 may revisit this.
- **Whole-prompt override.** We rejected it because it drops the JSON output contract and later prompt improvements.
- **Guidance in the database.** We rejected it because the brain config already holds ingest settings and `ct` can validate it.
- **Truncate over-cap guidance.** We rejected it because truncation changes instructions mid-sentence.
- **Re-run stored facts on a guidance edit.** We rejected it by owner ruling of 2026-11-13.

## Errata

**Benchmark gate, Run 6 (2026-11-30, head d6c3e520 + c3 amendment) — PASS.**
- Pinned gate model: `zai-org/GLM-5.3-Flash` (external ZAI profile; key injected via `CT_GATE_GENERATION_JSON`, sourced at runtime, never in argv).
- Temperature/seed: harness sets none — provider defaults (not recorded by the provider).
- Run date (UTC): 2026-11-30 (gate completed 17:31Z).
- Keep-recall per arm (median of runs): (a) pre-rule golden 40/40; (b) new prompts 40/40; (c) new prompts + fixed guidance 30/40 (reported, not asserted).
- Leave-out restatements per arm (median): (a) 33/40; (b) 18/40 (54.5% of arm (a)); (c) 11/40 (reported, not asserted).
- Verdicts: keep-recall floor PASS (40 ≥ 38); loss vs (a) PASS (0 ≤ 1); restatement ratio PASS under the amended ≤60% bar (45.5% reduction).
- Token cost: not metered by the harness; rough run spend under the announced $2.00 cap — exact figure from the provider dashboard (owner-side read pending).
- Harness notes: scoring filters `item_type IN ('fact_add','fact_update')` through the per-fixture doc join (the pre-redesign `'fact'` literal could never match under the schema CHECK); the commit-time entry-embedding precompute noise ("leaving NULL for the sweep") is non-fatal by design — the benchmark loop never reads embeddings (textual matcher only).
- Criterion-3 amendment: owner Q6 ruling 2026-11-30 (msg 1577015226841305190), rationale in the pass-criteria line above; harness predicate amended in the same commit (`b_leave * 5 <= a_leave * 3`).
- Run-6 re-adjudication: COMPLETE, PASS (2026-12-01 UTC, fold T3-1d M1 fix + controller journal resume, zero provider calls). The gate is satisfied PER RUN: every decided run passes under the shared `c3_pass` predicate — run 1 (a) 35 / (b) 20 → 20·5=100 ≤ 35·3=105 PASS; run 2 (a) 33 / (b) 18 → 18·5=90 ≤ 33·3=99 PASS. Both runs decided → no third run scheduled. Medians unchanged (reported, not the bar): keep-recall (a) 40/40, (b) 40/40, loss 0; restatements (b) 18/40 vs (a) 33/40 = 54.5%. Criterion 3 is now single-sourced (`c3_pass`) in both `adjudicate` and the run-3 scheduler.

**§D `--schema` "same code path" — adjudicated as INTENT, not literal routing (2026-11-30, owner, in-thread).** §D's "`--schema <selection>` … must call the same code path as `ontology_set_run`" is not literally implementable: `ontology_set_run` (`tools/src/cmds.rs:415`) writes the node-typing `OntologyMode` (off/strict) plus `--entity/--dir/--fallback` — it has no `ontology.schema` (`OntologySelection`) writer at all. The T3-1a fold therefore implements §D's intent: ONE writer for `ontology.schema` (top-level `ontology.schema` via the config-layer `OntologyConfigBlock` mutation, mirroring `BrainConfig::replace_ontology`'s degrade-clearing steps, `src-tauri/src/config/mod.rs:1678–1703`), with `ontology_set_run`'s refusal predicates shared verbatim (degraded-config refusal, `ontology_degraded_or_tied` ties check, NO-manifest-rows warning mirrored wording), plus the §D-mandated drift-report and watermark behavior (`ontology.schema` enters `ontology_config_watermark_hash` when `ontology_default` is absent). Parity is test-pinned in `tools/tests/ct_librarian_set.rs`. The next review rung treats this reading as ADJUDICATED — re-raising literal routing without new evidence is an FP per the cycle-1 fence.
