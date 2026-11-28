# `read-surface-eligibility`: every read surface applies the shared eligibility arms (lane 1; CT #403 + #326)

**Date:** 2026-11-28
**Status:** Draft
**Base:** origin/main 3.21.0 (`c0959527`). The author read every cite below on disk at that commit.
**Builds on:** `specs/2026-11-27-recall-eligibility-provenance/spec.md` (Implemented). That spec shipped `entry_recall_arms`, `temporal_arms_sql` and `confidence_ordinal`.
**Review gate:** this spec stops at the `Owner decisions` section (section 4). No plan and no code exist until the owner answers.

## 1. Problem

The recall lane (`ct recall`, the app recall tool, `ct wisdom brief`) now hides superseded, expired and forgotten facts. Other read surfaces still serve them.

1. **Sibling surfaces serve stale facts.** `curated_get_wiki_entry`, `ct wiki list`, `ct wiki get` and the wiki graph filter only `deleted_at` and the forgotten arm. They never check `superseded_by` or `valid_to`. Two copies of the temporal arms skip the forgotten arm.
2. **The correction path serves a forgotten fact.** `load_item` and `resolve_head` never check the forgotten state. A superseded fact whose replacement was forgotten returns that replacement as a correction.
3. **`curated_get_wiki_entry` ranks `inferred` above `confirmed`.** Its topic query sorts the confidence string (`ORDER BY e.confidence DESC`).
4. **`vault_semantic_search` can return a deposit with no facts yet.** `semantic_search` filters only `d.status = 'indexed'`. That status means the Librarian chunked the file. It does not mean fact extraction finished. This breaks INTENT rule 3.

The fix reuses the shared helpers. It adds no new SQL arm. It follows the rule from issue #378: every bypass site interpolates the shared arm and never keeps a copy.

## 2. Surface inventory (verified at 3.21.0)

"Cite" is the line the spec author read. Issue line numbers were stale; this table replaces them.

| # | Surface | Cite | Current arms | Gap |
|---|---|---|---|---|
| S1a | `curated_get_wiki_entry` (sidecar) | `tools/src/queries.rs:671` (`wiki_entry_sql`); handler `tools/src/bin/curated_thoughts_mcp.rs:258` | `deleted_at`, forgotten (`:673`) | No superseded arm. No `valid_to` arm. Topic query orders by `e.confidence DESC` (`:689`). |
| S1b | `curated_get_wiki_entry` (app) | `src-tauri/src/tool_dispatch.rs:738`; arm at `:748`; SQL at `:759` and `:769` | `deleted_at`, forgotten | Same gaps as S1a. Topic order at `:775`. |
| S2 | `ct wiki list` | `tools/src/queries.rs:733` (`wiki_list_cmd`) over `wiki_rows` at `:695` | `deleted_at`, forgotten (`:697`) | No superseded arm. No `valid_to` arm. |
| S3 | `ct wiki get` | `tools/src/queries.rs:752` (`wiki_get_cmd`), filters `wiki_rows` output | `deleted_at`, forgotten | Same as S2. The row carries no state label. |
| S4a | `wiki_search` (entry vectors) | `src-tauri/src/wiki_graph.rs:366` (`wiki_search_in_scheme`); SQL at `:396-400` | `deleted_at`, forgotten (`:393`) | No temporal arm. Feeds `wiki_context`. |
| S4b | Graph traversal | `src-tauri/src/wiki_graph.rs:479` (`TraversalGate`), `:497` (`load_live_entry`), `:679-680` and `:720-721` (edge joins), `:1201` (`live_entry_exists`) | `deleted_at`, forgotten arms for `e`, `s`, `t` | No temporal arm. A superseded neighbor stays reachable. |
| S5 | Confirmation queue | `src-tauri/src/db/queue.rs:318-323` (inside `queue_rows_inner`, `:303`) | superseded, `valid_to` copies | No forgotten arm. A forgotten fact stays in the queue. |
| S6 | Calibration driver | `tools/src/bin/calibrate_two_stage.rs:1155` (`eligibility_where`; arms at `:1162-1167`) | superseded, `valid_to` copies | No forgotten arm. The doc comment at `:1148` claims byte equality with the core. That claim is false on shapes with forgotten events. |
| S7a | Correction head load | `src-tauri/src/wisdom_match.rs:1960` (`load_item`; filter at `:1966`) | `deleted_at` only | No forgotten arm. |
| S7b | Correction chain walk | `src-tauri/src/wisdom_match.rs:1905` (`resolve_head`; hop query at `:1926-1929`; checks at `:1943-1951`) | `deleted_at`, `valid_to` | No forgotten check on any hop. |
| S8a | `vault_semantic_search` | `src-tauri/src/search/mod.rs:145` (`semantic_search`; filter at `:158`) | `d.status = 'indexed'`, folder age | Returns chunks of a deposit with no live facts. |
| S8b | `vault_related_chunks` | `src-tauri/src/search/mod.rs:215` (`related_chunks`; filters at `:227` and `:270`) | same | Same defect, two statements. |

Callers of S8a: `retrieval/mod.rs:175` (the `ct recall` chunk leg and the CLI), `tool_dispatch.rs:186`, `pipeline/mod.rs:2813` (test).

**Surfaces already correct.** `rank_wiki_entries` (both copies), `ct wisdom brief` and `wisdom match` use the shared arms. The live gate pin stays as is (section 7).

**Ground truth that differs from the issue text.**

- #403 cites `tools/src/queries.rs:608-640`. The code now sits at `:671-722`.
- #403 says `curated_get_wiki_entry` is one surface. It is two copies: S1a (sidecar) and S1b (app). Both need the fix.
- #403 says the ordering bug sits in `curated_get_wiki_entry`. It sits in the topic query only. The entity query orders by `updated_at`.
- Recall-spec section 3.1 says the two non-adopting copies have no forgotten arm. Confirmed: S5 and S6 both lack it.
- The brief calls `load_item` and `resolve_head` a #403 gap. Confirmed: `load_item` checks only `deleted_at` (`:1966`). `resolve_head` checks `deleted_at` and `valid_to` and never the forgotten state.

## 3. State by surface matrix

Legend: **H** hidden. **L** shown and labeled. **Q** open question (section 4). "n/a" means the state cannot occur on that surface. "Rec." is the recommended default.

| Surface | Superseded | `valid_to` past | Forgotten | Chunked, no facts |
|---|---|---|---|---|
| S1a/S1b `curated_get_wiki_entry` | **H** (Rec., Q-D1) | **H** (Rec., Q-D1) | H (today) | n/a |
| S2 `ct wiki list` | H | H | H (today) | n/a |
| S3 `ct wiki get` | **L** (Rec., Q-D2) | **L** (Rec., Q-D2) | H (today) | n/a |
| S4a `wiki_search` | H (Rec., Q-D3) | H (Rec., Q-D3) | H (today) | n/a |
| S4b graph traversal | H (Rec., Q-D3) | H (Rec., Q-D3) | H (today) | n/a |
| S5 confirmation queue | H (today) | H (today) | H (Rec., Q-D4) | n/a |
| S6 calibration driver | H (today) | H (today) | H (restores parity) | n/a |
| S7 corrections | H (the chain skips it) | H (today, `:1949`) | H (new) | n/a |
| S8a/S8b chunk search | n/a | n/a | n/a | H (Rec., Q-D5) |

**Rules behind the matrix.**

- Forgotten is the engine's removal state (INTENT rule 4). No surface may show a forgotten fact, labeled or not. This matches issue #378.
- "Labeled" means the row carries a `state` key: `live`, `superseded` or `expired`. It also carries `superseded_by` and `valid_to` when set. A labeled surface never shows a forgotten fact.
- A row with `superseded_by` set and `superseded_at` NULL counts as superseded. This matches the arm text (`NULL > :now` is NULL, so the row is hidden).

## 4. Owner decisions (Awaiting owner)

This lane stops here. The author must not write a plan until the owner answers.

| ID | Question | Recommended default | Status |
|---|---|---|---|
| **Q-D1** | `curated_get_wiki_entry`: hide or label superseded and expired facts? | **Hide.** The tool joins entries into one `full_text` string. A label cannot ride inside that string, and an agent reads the whole string as current. Hiding matches recall and CTI rule 3. History stays in the database and in `ct wiki get`. | Awaiting owner |
| **Q-D2** | `ct wiki get <entity_id>`: hide or label? | **Label.** This is an operator tool that prints full rows. History is useful there. Each row gains `state`, `superseded_by` and `valid_to` keys (additive). Text mode prints the state next to the id. `ct wiki list` stays hidden by default. Alternative: hide on both and add `--history` later. | Awaiting owner |
| Q-D3 | `wiki_search` and graph traversal: hide superseded and expired facts? | Hide. A superseded fact is not a live neighbor. `wiki_context` builds agent context from these paths. This changes graph reach on brains with superseded facts, so the owner must confirm. | Awaiting owner |
| Q-D4 | Confirmation queue: drop forgotten facts? | Drop. A person must not confirm a fact the engine forgot. Adopting the shared arm adds the forgotten arm there by construction. | Awaiting owner |
| Q-D5 | #326 scope: gate only deposit-lane documents, or every document? | **Deposit-lane documents only.** Ordinary vault and code documents never have librarian evidence (`wisdom_deposit.rs:1249-1254` joins evidence only for deposits). Gating them would empty chunk search. See section 5.8. | Awaiting owner |
| Q-D6 | Does INTENT step 4 waiver (line 309) cover #326? | The ruling covers "matcher SQL stays byte-identical". Chunk search is not the matcher, and its SQL changes. See section 8. The owner must ratify a waiver for #326 or order the runs. | Awaiting owner |

Further open questions (author recommendation in brackets):

- **Q-G1 guard test.** Add a source-scan inventory test (section 6.3)? [Yes, narrow. The owner may drop it if the exemption list grows past 15.]
- **Q-G2 sort tie-break.** Add `id` ascending as the last key of the `curated_get_wiki_entry` topic order? [Yes, same reasoning as recall-spec OQ-C.]

## 5. Design

### 5.1 Shared helpers (reuse, do not rebuild)

The lane adds no new arm text. It uses these existing items.

- `entry_recall_arms(conn)` (`src-tauri/src/wisdom_match.rs:468`) for the tools crate. It returns the arm SQL and `needs_now`.
- `temporal_arms_sql(&Temporal)` (`:800`) and `forgotten_entry_arm(&Temporal)` (`:820`) inside the core crate.
- `entry_not_forgotten_arm_for_temporal` (`:864`) as the model for an alias-parameterized variant.
- `confidence_ordinal` (`:310`).

**One mechanical addition.** The graph joins alias the table as `s` and `t`. Add `temporal_arms_sql_for_alias(t, alias)` beside `entry_not_forgotten_arm_for_temporal`. It must derive its text from `temporal_arms_sql` by rewriting only the `e.` prefix. It must not copy the arm strings. It must reject the aliases `fe` and `le`, like the forgotten variant.

### 5.2 S1a and S1b: `curated_get_wiki_entry`

Both copies call `entry_recall_arms` (or `temporal_arms_sql` in the app copy) and interpolate the arm text. Both bind `:now` only when `needs_now`. Both copies must take a clock-injectable core, as recall does (`rank_wiki_entries_at`). This applies if the owner accepts Q-D1 "Hide".

The two SQL bodies stay separate. Recall-spec section 7 item 2 already settled that.

**Ordering (in scope).** The topic query must order by `confidence_ordinal` descending, then `updated_at` ascending (today's secondary key), then `id` ascending (Q-G2). SQL cannot call `confidence_ordinal`. The implementer must select `e.confidence` and sort in Rust with a stable sort. The entity query keeps `ORDER BY e.updated_at`.

### 5.3 S2 and S3: `ct wiki list` and `ct wiki get`

`wiki_rows` (`tools/src/queries.rs:695`) takes a mode: `Live` or `History`.

- `Live` interpolates `entry_recall_arms`. `ct wiki list` uses it.
- `History` interpolates only `entry_not_forgotten_arm` (the forgotten arm stays). It selects `superseded_by`, `superseded_at` and `valid_to`, each probed, and computes `state` in Rust. `ct wiki get` uses it if the owner accepts Q-D2 "Label".

**Drift guard for the label.** The Rust `state` computation must match the arm semantics. A parity test must assert that `state == live` holds if and only if the row passes the arms, for every seeded state. If the owner rejects labels, `ct wiki get` uses `Live` and this paragraph drops.

### 5.4 S4: wiki graph

`wiki_search_in_scheme` replaces `forgotten_entry_arm` (`wiki_graph.rs:393`) with the shared temporal arms. It needs a clock: add `wiki_search_in_scheme_at(.., now_ms)`, with the existing function as a thin wrapper that supplies the real clock. Its SQL binds entity ids and tier positionally today. The implementer must bind `:now` by name in the same statement, and bind only when `needs_now`.

`TraversalGate` (`:479`) gains the temporal arms for `entry_arm` (alias `e`) and for `arm_s` and `arm_t` (through the alias variant in section 5.1). The gate resolves once per public traversal entry, as it does today. It keeps the no-`Default` rule. `live_entry_exists` (`:1201`) takes the same arm. The entity-space path stays ungated (it joins `curated_entities`).

### 5.5 S5 and S6: non-adopting copies

- S5 replaces the two `push_str` calls at `queue.rs:318-323` with one call to `temporal_arms_sql(&t)`. The result adds the forgotten arm. The queue keeps its own base (it deliberately omits the embedding and scheme arms, see the comment at `:304-310`).
- S6 builds `eligibility_where` as its base plus `entry_recall_arms(conn).sql`. `TemporalShape` (`calibrate_two_stage.rs:1132`) can drop its two flags or keep them for the `:now` bind decision. This change makes the driver match the core on forgotten shapes, which the doc comment at `:1148` already claims.

### 5.6 S7: corrections

- `load_item` (`:1960`) must alias the table as `e` and interpolate `forgotten_entry_arm(temporal)`. Its signature changes from `has_okf_type: bool` to `&Temporal`. The caller at `:1892` already holds one.
- `resolve_head` (`:1905`) must alias the table as `e` in the hop query (`:1926-1929`) and interpolate `forgotten_entry_arm(temporal)` after `WHERE e.id = ?1`. A forgotten hop then returns no row, and the existing `None` branch ends the chain. No new branch is needed.
- The old fact stays hidden because it is superseded. The correction does not appear. This is the owner's stated intent (issue #403 comment).

### 5.7 Confidence ordering

Covered in section 5.2. It applies to S1a and S1b only.

### 5.8 S8: chunked, no facts

**Rule.** `semantic_search` and `related_chunks` must exclude a chunk when its document is in the deposit lane and has no live librarian evidence. All other documents behave as today.

**Why not "every document".** `wisdom_deposit.rs:1249-1254` shows the evidence join: `librarian_evidence` to `curated_proposal_sources` to `documents` to a live `llm_wiki_entries` row. Only deposits and attested files reach this join. A normal vault note or a code file never does. A blanket rule would hide all of them.

**Proposed predicate** (a shared SQL fragment in `search/mod.rs`, interpolated by both functions, with no copy):

- a document is "in the deposit lane" when the path matches the agent deposit prefix. The ledger table `deposit_kick_state` keys by vault-relative path, while `documents.path` is absolute (`wisdom_deposit.rs:332-349` explains the key forms). So the predicate must match by path segment (`/immutable-source-files/agents/`) and not by ledger join.
- the predicate excludes the chunk when no row exists in the evidence join keyed by `doc_id` (`ps.doc_id = d.id`), which avoids the path-form problem.

**Open point for the owner (inside Q-D5).** The supersession lane (`SUPERSESSIONS_PREFIX`, `wisdom_deposit.rs:23`, used at `:442`) drains to zero facts by design. Its chunks would then never appear in chunk search. The recommendation accepts this: a supersession file is an instruction, not knowledge. The owner may instead exclude that sub-prefix from the rule.

**Cost.** The statement already runs two correlated subqueries per row for folder age. The new `NOT EXISTS` adds one. The test plan includes a p95 timing check (section 6.4).

## 6. Test plan

The plan will name the files. Layout follows the repo. Core-crate tests live in `#[cfg(test)]` modules. Tools-crate tests live in `tools/tests/`.

### 6.1 One test per surface per state

| Surface | Test file | Tests (superseded, `valid_to` past, forgotten, chunked-no-facts) |
|---|---|---|
| S1a sidecar | `tools/tests/read_surface_eligibility.rs` (new; reuses `tools/tests/common/mod.rs` helpers `seed_fact`, `with_seeded_brain`) | superseded, expired, forgotten; chunked n/a |
| S1b app | `src-tauri/src/tool_dispatch.rs` `mod tests`, beside `recall_excludes_superseded` (`:2200`) and the existing `curated_get_wiki_entry` tests (`:2535-2617`) | same three |
| S2 `ct wiki list` | `tools/tests/read_surface_eligibility.rs`, through `wiki_rows` | same three |
| S3 `ct wiki get` | `tools/tests/read_surface_eligibility.rs`; extends `tools/tests/ct_graph_wiki.rs:139` for the CLI shape | superseded and expired labeled (or hidden per Q-D2); forgotten hidden |
| S4a, S4b | `src-tauri/src/wiki_graph.rs` `mod tests`, beside `forgotten_gate_closes_graph_bypass_sites` (`:1251`) and `forgotten_neighbor_edges_are_gated_in_traversal` (`:1291`) | superseded, expired (forgotten already tested) |
| S5 | `src-tauri/src/db/queue.rs` `mod tests`; extends the fixture at `:1869-1904` | forgotten new; superseded and expired exist |
| S6 | `tools/tests/calibrate_two_stage_harness.rs`, beside `:375` | forgotten shape parity |
| S7 | `src-tauri/src/wisdom_match.rs` `mod tests`, beside `correction_chain_resolution` (`:2795`) | forgotten head; forgotten mid-chain hop |
| S8a, S8b | `src-tauri/src/search/mod.rs` `mod tests` (fixtures at `:363-370`) | chunked deposit without evidence hidden; deposit with evidence shown; ordinary document shown |

Every hidden-state test must also assert that a live row on the same surface stays visible. Every test of a fixed surface must seed through the real migration path where the repo does so (`with_seeded_brain`), not a hand-built schema, except S8 whose existing fixtures hand-build the tables.

**Additional tests.**

- Degraded shapes (no `superseded_by`, no `valid_to`, no events `forgotten_at`): each fixed surface still returns rows. Reuse the recall-spec group 3 approach.
- Confidence order: `confirmed`, `certain`, `verified` rank above `inferred` on S1a and S1b (distinct `updated_at`, then an `id` tie).
- Corrections: the superseded fact stays hidden when its head is forgotten.

### 6.2 Pinned-SQL tests

| Test | Cite | Action |
|---|---|---|
| `entry_eligibility_where_sql_is_byte_pinned` | `src-tauri/src/wisdom_match.rs:4334` | **Unchanged.** No live gate SQL changes. Must stay green. |
| `temporal_arms_sql_is_the_suffix_of_the_eligibility_where` | `:4344` | Unchanged. |
| `eligibility_where_pins_the_core_fragment_by_literal` | `tools/tests/calibrate_two_stage_harness.rs:375` (literal at `:358-372`) | **Must update.** The literal has no forgotten arm. The driver gains it (section 5.5). Add forgotten shapes to the literal. |
| `message_mode_output_byte_identical` | `src-tauri/src/tool_dispatch.rs:2401` | Unchanged. The lane does not touch `wisdom match` output. |
| `tools_surfaces_hide_fully_forgotten_entry_and_keep_survivors` | `tools/tests/forgotten_read_gate.rs:32` | Unchanged. Must stay green. |

### 6.3 Guard test (proposal, Q-G1)

#378 has behavioral guards per surface (`tools/tests/forgotten_read_gate.rs`, `wiki_graph.rs:1251`). The repo also has a source-scan pattern: `embed_scheme.rs:620` (writer inventory) and `:662` (reader inventory) walk every production string literal. The reader inventory fails when a candidate reader skips `{scheme_filter}`.

The proposed guard copies that pattern. It must fail when a production SQL literal reads `llm_wiki_entries` with `deleted_at IS NULL` and interpolates no arm token. A rough count finds 20 lines that match `deleted_at IS NULL` with `llm_wiki_entries` in the same line. Many are admin, heal or write paths. The guard therefore needs a named exemption list, with one reason per entry. The implementer must report the exemption count in the LEDGER. If it passes 15, the owner decides whether to keep the guard or rely on the per-surface tests alone.

### 6.4 Benchmarks for #326

A timing check: `semantic_search` p95 on a scratch brain with 10,000 facts and many chunks must not regress beyond a threshold the owner sets (Q-D6). The run uses real embeddings on a scratch brain, never the live brain.

## 7. INTENT alignment

- **Rule 3.** "Recall and injection never read files that haven't been ingested." S8 closes the gap for chunk search. Section 5.8 limits the rule to deposit-lane documents, where rule 3 applies.
- **Rule 4.** Superseded means the engine's `supersede` or `expire`. It never means `deleted_at`, which is the forgotten state. The spec keeps them apart: an operator surface may label superseded facts, and no surface shows forgotten facts.
- **The Librarian must provide** "Recall that skips superseded and expired facts". S1, S2, S4 and S7 extend this to sibling surfaces.
- **Rule 12.** No new engine writes. All changes read.
- **Out of scope in INTENT:** "Quietly ranking facts lower because of where they came from". The confidence-order fix follows owner ruling OQ-B and changes no origin-based ranking.

## 8. Benchmark gates and the waiver

INTENT step 4, line 309: a compliance or eligibility fix whose **matcher SQL stays byte-identical** may waive the LongMemEval, abstention and paraphrase runs by owner ruling. The no-superseded, exactly-once and byte-identical tests still apply.

- **Matcher SQL stays byte-identical.** The lane reuses existing arms. `entry_eligibility_where` and `gated_entries` do not change (pin `wisdom_match.rs:4334`). No matcher output changes.
- **Waived by the ruling, if the owner ratifies it for this lane:** LongMemEval hit rate, abstention precision and the 200-prompt paraphrase run. They measure the `wisdom match` gate. This lane does not touch it.
- **Required:** the no-superseded fixture tests (section 6.1), the byte-pin tests (section 6.2), and exactly-once (the lane adds no write path).
- **Not clearly covered: S8.** `semantic_search` is chunk search and its SQL changes. The ruling text names "matcher SQL". The author reads that as a gap. LongMemEval corpora hold ordinary documents, and the new predicate leaves those unchanged, so the runs would show no difference. The owner must still say so in the ruling (Q-D6). The spec must not claim the waiver for S8 on its own authority.
- **Not covered: `ct wisdom brief` gate** (line 311). This lane does not touch the brief.

The ruling gets recorded in this spec and in the PR body, as INTENT requires. No INTENT edit is needed or allowed here.

## 9. Out of scope

- **TEXT-typed `superseded_at` and `valid_to`.** A non-numeric TEXT value compares greater than any integer `:now`, so the arm treats the row as live forever. The live gate shares this behavior. A fix changes pinned gate SQL and needs its own lane (owner comment, issue #403). **Candidate follow-up issue:** "Non-numeric TEXT `superseded_at`/`valid_to` defeats the temporal arms." The implementer must file or link it. This lane must not touch the arm text.
- A second guard on `wisdom match` correction ordering.
- Re-processing stored facts; any migration; any engine write.
- A `--history` flag on `ct wiki list` (see Q-D2 alternative).
- Exit-code changes on `ct wiki get`.

## 10. Files touched (from the verified inventory)

- `src-tauri/src/wisdom_match.rs`: `load_item`, `resolve_head`, alias variant of the temporal arms, tests.
- `src-tauri/src/tool_dispatch.rs`: S1b arms, clock injection, ordering, tests.
- `src-tauri/src/wiki_graph.rs`: S4a and S4b arms, clock injection, `TraversalGate`, tests.
- `src-tauri/src/db/queue.rs`: S5 arm adoption, tests.
- `src-tauri/src/search/mod.rs`: S8 predicate for `semantic_search` and `related_chunks`, tests.
- `tools/src/queries.rs`: `wiki_entry_sql`, `wiki_rows` (mode), `wiki_get_cmd`, `wiki_list_cmd`.
- `tools/src/bin/curated_thoughts_mcp.rs`: handler at `:258` (bind `:now`, sort in Rust). Wrapper logic otherwise unchanged.
- `tools/src/bin/calibrate_two_stage.rs`: `eligibility_where` and `TemporalShape`.
- Tests: `tools/tests/read_surface_eligibility.rs` (new), `tools/tests/ct_graph_wiki.rs`, `tools/tests/forgotten_read_gate.rs` (stays green), `tools/tests/calibrate_two_stage_harness.rs` (pin update), `src-tauri/tests/mcp_integration.rs` (`:542` lists the tool; check only).
- `specs/2026-11-28-read-surface-eligibility/` (this folder).
- NOT touched: `INTENT.md`, the live gate SQL, the live brain.

## 11. Rejected alternatives

- **Copy the arm strings into each surface.** Drift. Issue #378 and the `:311` comment already record this bug class.
- **Reuse `entry_eligibility_where` on sibling surfaces.** It carries embedding, scheme and NOT NULL arms. Wiki reads must still return facts without embeddings.
- **Label superseded facts on `curated_get_wiki_entry`.** The response joins entries into `full_text`. A reader cannot tell a labeled row from a live one inside that string.
- **Gate every document in chunk search (#326).** Ordinary documents never have librarian evidence. Chunk search would return nothing for them.
- **Match deposits in `semantic_search` through `deposit_kick_state`.** The ledger keys by vault-relative path and `documents.path` is absolute. The key-form problem is documented at `wisdom_deposit.rs:332-349`. A `doc_id` join avoids it.
- **Order in SQL with a `CASE` on confidence.** It would copy the ordinal table. Sorting in Rust reuses `confidence_ordinal`.
- **Fix the TEXT-timestamp leak here.** The owner ruled it needs its own lane, because it changes pinned gate SQL.
