# `read-surface-eligibility`: every read surface applies the shared eligibility arms (lane 1; CT #403 + #326)

**Date:** 2026-11-28
**Status:** Implemented (owner-approved rev 2 on 2026-11-28; all 12 plan tasks landed and reviewed — per-task Opus reviews plus a whole-branch review, APPROVE-WITH-FOLDS; rulings recorded verbatim in PR #407 comment 7244316095, in the PR body, and in §4/§6.3/§8 below)
**Base:** origin/main 3.21.0 (`c0959527`). The author read every cite below on disk at that commit.
**Builds on:** `specs/2026-11-27-recall-eligibility-provenance/spec.md` (Implemented). That spec shipped `entry_recall_arms`, `temporal_arms_sql` and `confidence_ordinal`.
**Review gate:** cleared 2026-11-28 (owner approval). The plan and LEDGER that executed this spec were deleted from the repo at closeout (commit `3784d9ba`, in this PR, per the closeout convention); archived copies live in the lane SDD archive alongside the session trail.

## 1. Problem

The recall lane (`ct recall`, the app recall tool, `ct wisdom brief`) now hides superseded, expired and forgotten facts. Other read surfaces still serve them.

1. **Sibling surfaces serve stale facts.** `curated_get_wiki_entry`, `ct wiki list`, `ct wiki get` and the wiki graph filter only `deleted_at` and the forgotten arm. They never check `superseded_by` or `valid_to`. Two copies of the temporal arms skip the forgotten arm.
2. **The correction path serves a forgotten fact.** `load_item` and `resolve_head` never check the forgotten state. A superseded fact whose replacement was forgotten returns that replacement as a correction.
3. **`curated_get_wiki_entry` ranks `inferred` above `confirmed`.** Its topic query sorts the confidence string (`ORDER BY e.confidence DESC`).
4. **Chunk search can return a deposit with no facts yet.** `ct recall` reads chunks through `RECALL_CHUNKS_SQL_BASE`, which filters only `d.status = 'indexed'`. The app's `semantic_search` and `related_chunks` share that filter. That status means the Librarian chunked the file. It does not mean fact extraction finished. This breaks INTENT rule 3.

The fix reuses the shared helpers. It adds no new SQL arm. It follows the rule from issue #378: every bypass site interpolates the shared arm and never keeps a copy.

## 2. Surface inventory (verified at 3.21.0)

"Cite" is the line the spec author read. Issue line numbers were stale; this table replaces them.

| # | Surface | Cite | Current arms | Gap |
|---|---|---|---|---|
| S1a | `curated_get_wiki_entry` (sidecar) | `tools/src/queries.rs:671` (`wiki_entry_sql`); handler `tools/src/bin/curated_thoughts_mcp.rs:258` | `deleted_at`, forgotten (`:673`) | No superseded arm. No `valid_to` arm. Topic query orders by `e.confidence DESC` (`:689`). |
| S1b | `curated_get_wiki_entry` (app) | `src-tauri/src/tool_dispatch.rs:738`; arm at `:748`; SQL at `:759` and `:769` | `deleted_at`, forgotten | Same gaps as S1a. Topic order at `:775`. The entity query matches `e.entity_id = ?1 OR e.id = ?1`; S1a matches `entity_id` only. The two copies already differ. |
| S2 | `ct wiki list` | `tools/src/queries.rs:733` (`wiki_list_cmd`) over `wiki_rows` at `:695` | `deleted_at`, forgotten (`:697`) | No superseded arm. No `valid_to` arm. |
| S3 | `ct wiki get` | `tools/src/queries.rs:752` (`wiki_get_cmd`), filters `wiki_rows` output | `deleted_at`, forgotten | Same as S2. The row carries no state label. |
| S4a | `wiki_search` (entry vectors) | `src-tauri/src/wiki_graph.rs:366` (`wiki_search_in_scheme`); SQL at `:396-400` | `deleted_at`, forgotten (`:393`) | No temporal arm. Feeds `wiki_context`. Its cosine-match SQL gains arms in this lane. |
| S4b | Graph traversal | `src-tauri/src/wiki_graph.rs:479` (`TraversalGate`), `:497` (`load_live_entry`), `:679-680` and `:720-721` (edge joins), `:1201` (`live_entry_exists`) | `deleted_at`, forgotten arms for `e`, `s`, `t` | No temporal arm. A superseded neighbor stays reachable. |
| S5 | Confirmation queue | `src-tauri/src/db/queue.rs:318-323` (inside `queue_rows_inner`, `:303`) | superseded, `valid_to` copies | No forgotten arm. A forgotten fact stays in the queue. |
| S6 | Calibration driver | `tools/src/bin/calibrate_two_stage.rs:1155` (`eligibility_where`; arms at `:1162-1167`) | superseded, `valid_to` copies | No forgotten arm. The doc comment at `:1148` claims byte equality with the core. That claim is false on shapes with forgotten events. |
| S7a | Correction head load | `src-tauri/src/wisdom_match.rs:1960` (`load_item`; filter at `:1966`) | `deleted_at` only | No forgotten arm. Builds the `ct wisdom match` corrections list. |
| S7b | Correction chain walk | `src-tauri/src/wisdom_match.rs:1905` (`resolve_head`; hop query at `:1926-1929`; checks at `:1943-1951`) | `deleted_at`, `valid_to` | No forgotten check on any hop. Feeds the corrections list. |
| S8a | `vault_semantic_search` (app + sidecar) | `src-tauri/src/search/mod.rs:145` (`semantic_search`; filter at `:158`) | `d.status = 'indexed'`, folder age | Returns chunks of a deposit with no live facts. |
| S8b | `vault_related_chunks` | `src-tauri/src/search/mod.rs:215` (`related_chunks`; filters at `:227` and `:270`) | same | Same defect, two statements. Caller `search/mod.rs:338` (`related_chunks`) was unlisted before rev 2. |
| S8c | `ct recall` / `ct search` chunks | `tools/src/queries.rs:76-91` (`RECALL_CHUNKS_SQL_BASE`); used by `recall_chunks` (`:364`, `:377`) with `ast_only = false` | `d.status = 'indexed'` only | The main recall chunk leg. Markdown deposits pass the filter. INTENT rule 3 names recall. Added in rev 2. |
| S8d | App recall chunk twin | `src-tauri/src/tool_dispatch.rs:374`; used at `:714` and `:841` | `d.status = 'indexed'` only | Verbatim twin of S8c. Pinned by `tools/tests/shared_queries.rs:56-62`. Added in rev 2. |

**Callers (corrected in rev 2).** `retrieval::semantic_search_chunks` (`retrieval/mod.rs:175`) serves the sidecar's `vault_semantic_search` (`curated_thoughts_mcp.rs:161`) and the app's `search_vault` (`lib.rs:3473`). It does **not** serve `ct recall`. `ct recall` and `ct search` read chunks through `RECALL_CHUNKS_SQL_BASE` (S8c). The sidecar's `curated_recall_context` and `curated_search_code` use the same base but add `RECALL_CHUNKS_AST_FILTER`, so markdown deposits are probably excluded there. The implementer must confirm that filter excludes `.md` chunks.

**Surfaces already correct.** `rank_wiki_entries` (both copies), `ct wisdom brief` and `wisdom match` output ordering use the shared arms. The live gate pin stays as is (section 7).

**Inspected and excluded (added in rev 2).** These sites read facts or chunks and stay out of scope, with a reason:

- `src-tauri/src/db/entities.rs:548-556` (`load_facts`, behind `get_entity`, the app entity detail view), `:514-520` (per-entity fact counts), and `db/connections.rs:50`, `:52`, `:124`, `:259` (edge labels, endpoint ids, backlinks). The app UI is human-facing. The owner may want history there. The implementer must list them in the plan as excluded with this reason.
- `src-tauri/src/prompt_drop.rs:341-344` (checks `deleted_at` only, no forgotten arm). Low risk: it reads hits that already passed recall.
- App chunk-graph reads at `lib.rs:3593`, `:3630`, `:3765`. They filter `d.status = 'indexed'` only. They serve human-facing app views and `related_chunks`-style lookups, not agent recall. Excluded for the same UI reason; the owner may pull them in under Q-D5.
- `src-tauri/src/librarian/synthesis.rs:570` and `:592-595` (synthesis candidate facts; forgotten arm present, temporal arms absent). In scope: a superseded fact fed as a candidate can be paraphrased back into a new live row. The comment at `:564-568` names this hazard. The implementer must add the temporal arms there.
- `wisdom_brief.rs:430/471/557` already use `entry_recall_arms`. Correct as is.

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
| S8a-S8d chunk search | n/a | n/a | n/a | H (Rec., Q-D5) |

**Rules behind the matrix.**

- Forgotten is the engine's removal state (INTENT rule 4). No surface may show a forgotten fact, labeled or not. This matches issue #378.
- "Labeled" means the row carries a `state` key: `live`, `superseded` or `expired`. It also carries `superseded_by` and `valid_to` when set. A labeled surface never shows a forgotten fact.
- A row with `superseded_by` set and `superseded_at` NULL counts as superseded. This matches the arm text (`NULL > :now` is NULL, so the row is hidden).
- When a row is both superseded and expired, `state` must read `superseded`. Supersession wins. The spec pins this order.

## 4. Owner decisions (ALL RULED — do not re-open)

Ruled 2026-11-28 by the owner (Hermes HQ msg `1576313571879420108`); verbatim durable record in [PR #407 comment 7244316095](https://github.com/equationalapplications/curated-thoughts/pull/407#issuecomment-7244316095). Rulings recorded per row below and, where INTENT requires, in §8 and the PR body.

| ID | Question | Recommended default | Ruling |
|---|---|---|---|
| **Q-D1** | `curated_get_wiki_entry`: hide or label superseded and expired facts? | **Hide.** The tool joins entries into one `full_text` string. A label cannot ride inside that string, and an agent reads the whole string as current. Hiding matches recall and CTI rule 3. History stays in the database and in `ct wiki get`. | **Ruled:** Hide superseded and expired facts on `curated_get_wiki_entry` (both S1a and S1b). |
| Q-D2 | `ct wiki get <entity_id>`: hide or label? | **Label.** Each JSON row gains `state`, `superseded_by` and `valid_to` keys (additive). The label is safe because each row carries an explicit `state` key, so a `Live` caller can never receive a labeled row unexpectedly. Text mode already prints each row as pretty JSON (`queries.rs:767`), so `state` appears as a key; no text-mode change is needed. `ct wiki list` stays hidden by default. Alternative: hide on both and add `--history` later. | **Ruled:** Label on `ct wiki get` via SQL-derived `state` (`live`, `superseded`, `expired` — `superseded` winning when both apply, `forgotten` always hidden); keep `ct wiki list` hidden by default. |
| Q-D3 | `wiki_search` and graph traversal: hide superseded and expired facts? | Hide. A superseded fact is not a live neighbor. `wiki_context` builds agent context from these paths. This changes graph reach on brains with superseded facts, so the owner must confirm. | **Ruled:** Hide superseded and expired facts on `wiki_search` and graph traversal (`wiki_search_in_scheme_at` + `TraversalGate` with explicit clock / safe parameter binding). |
| Q-D4 | Confirmation queue: drop forgotten facts? | Drop. A person must not confirm a fact the engine forgot. Adopting the shared arm adds the forgotten arm there by construction. | **Ruled:** Drop forgotten facts from the confirmation queue. |
| Q-D5 | #326 scope: gate only deposit-lane documents, or every document? | **Deposit-lane documents only**, but on corrected facts (rev 2). Ordinary documents *can* carry librarian evidence: `proposals.rs:318-328` writes `curated_proposal_sources` for every proposal source document, and `deposit_origin_tier` (`commit.rs:1186-1220`) exists only because non-deposit evidence exists. So "gate every document" would not empty chunk search; it would hide documents the Librarian has not finished. The real discriminator is the deposit path, not the evidence join. The predicate must reuse or derive `is_deposit_path` (`vault/safe_path.rs:67-71`) or the `tier_backfill.rs:31-43` two-shape SQL predicate, never a third path-match rule (issue #378 forbids that class). Alternative the owner may prefer: gate on the `synth_hash`/`synth_at` watermark (`synthesis.rs:1398-1409`) as the "finished processing" signal. See section 5.8. | **Ruled:** Gate chunk search (S8a–S8d) on deposit-lane documents with no live evidence (reusing the existing deposit-path logic + `doc_id` join, and accepting the `SUPERSESSIONS_PREFIX` zero-fact behavior as recommended). |
| Q-D6 | **Waiver scope.** Does the INTENT step 4 waiver (line 309) cover this lane, and for which surfaces? | The ruling text covers fixes whose "matcher SQL stays byte-identical". That holds only for `entry_eligibility_where` and `gated_entries` (pinned, section 8). Query-matching SQL changes on S7, S4a, S8a-S8d. The owner must rule per surface: either extend the waiver to the listed surfaces, or order the runs, or require the fixture-proof route for S7 (section 8). | **Ruled:** Extend the INTENT step 4 waiver to S7 (with the byte-identical + forgotten-head fixture proof — both tests landed and green), S4a, and S8a–S8d, keeping the no-superseded, byte-pin, and `pipeline/mod.rs:2813` exactly-once tests green. Recorded in §8 and in the PR body. |
| Q-D7 | Timing threshold for the S8 `NOT EXISTS` cost check. | The owner sets the p95 regression bound (section 6.4). Split from the waiver question in rev 2. | **Ruled 2026-11-28:** p95 ceiling `< 250 ms` (and `<= 1.5x` baseline) on the 10k-fact scratch brain. **Ruled 2026-11-29:** the absolute floor is WAIVED; Task 9 accepted on the `<= 1.5x` ratio arm — full ruling with errata in §8 and the PR body. |

Further open questions (author recommendation in brackets):

- **Q-G1 guard test.** Add a source-scan inventory test (section 6.3)? [Yes, narrow. The owner may drop it if the exemption list grows past 15.] **Ruled:** Yes (2026-11-28); then **INVERTED into an allowlist** on 2026-11-29 when the inventory hit 36 — ruling paragraph in §6.3.
- **Q-G2 sort tie-break.** Add `id` ascending as the last key of the `curated_get_wiki_entry` topic order? [Yes, same reasoning as recall-spec OQ-C.] **Ruled:** Yes (2026-11-28).

## 5. Design

### 5.1 Shared helpers (reuse, do not rebuild)

The lane adds no new arm text. It uses these existing items.

- `entry_recall_arms(conn)` (`src-tauri/src/wisdom_match.rs:468`) for the tools crate. It returns the arm SQL and `needs_now`.
- `temporal_arms_sql(&Temporal)` (`:800`) and `forgotten_entry_arm(&Temporal)` (`:820`) inside the core crate.
- `entry_not_forgotten_arm_for_temporal` (`:864`) as the model for an alias-parameterized variant.
- `confidence_ordinal` (`:310`).

**One mechanical addition.** The graph joins alias the table as `s` and `t`. Add `temporal_arms_sql_for_alias(t, alias)` beside `entry_not_forgotten_arm_for_temporal`. It must derive its text from `temporal_arms_sql` by rewriting only the `e.` prefix. It must not copy the arm strings. It needs its own shape guard: the temporal arm text starts with ` AND (e.superseded_by` or ` AND (e.valid_to`, so the forgotten variant's `starts_with(" AND (e.source_type = ")` check does not carry over. It must reject the aliases `fe` and `le`, like the forgotten variant.

### 5.2 S1a and S1b: `curated_get_wiki_entry`

Both copies call `entry_recall_arms` (or `temporal_arms_sql` in the app copy) and interpolate the arm text. Both bind `:now` by index: the bodies bind with `params_from_iter` (`curated_thoughts_mcp.rs:291`, `tool_dispatch.rs:787`), and `:now` follows `?1`, so it is parameter 2. Positional binding of `[topic, now]` works. "Bind `:now` only when `needs_now`" is not a method on its own; the plan must state the index rule. Both copies must take a clock-injectable core, as recall does (`rank_wiki_entries_at`). This applies if the owner accepts Q-D1 "Hide".

The two SQL bodies stay separate. Recall-spec section 7 item 2 already settled that. Their existing difference (S1b matches `e.entity_id = ?1 OR e.id = ?1`; S1a matches `entity_id` only) stays. The shared tests in section 6.1 must respect that difference.

**Ordering (in scope).** The topic query must order by `confidence_ordinal` descending, then `updated_at` ascending (today's secondary key), then `id` ascending (Q-G2). SQL cannot call `confidence_ordinal`. The implementer must select `e.confidence` and sort in Rust with a stable sort. The entity query keeps `ORDER BY e.updated_at`.

### 5.3 S2 and S3: `ct wiki list` and `ct wiki get`

`wiki_rows` (`tools/src/queries.rs:695`) takes a mode: `Live` or `History`.

- `Live` interpolates `entry_recall_arms`. `ct wiki list` uses it.
- `History` interpolates only `entry_not_forgotten_arm` (the forgotten arm stays). `ct wiki get` uses it if the owner accepts Q-D2 "Label".

**State derivation.** The `state` label must come from SQL, not from a Rust copy of the arm logic. The `History` query must derive a `live` flag from the shared arms, for example `e.id IN (SELECT e.id FROM llm_wiki_entries e WHERE 1=1{arms})`. A Rust re-computation from probed `superseded_at` and `valid_to` cells would crash on a TEXT value (the section 9 leak case), and it could not hold the parity test on those rows. If the implementer must read cells in Rust anyway, it must read them as `Value` and state the TEXT behavior. When a row is both superseded and expired, the flag must read `superseded`.

**Drift guard for the label.** A parity test must assert that `state == live` holds if and only if the row passes the arms, for every seeded state. If the owner rejects labels, `ct wiki get` uses `Live` and this paragraph drops.

### 5.4 S4: wiki graph

**Parameter binding (corrected in rev 2).** In `fetch_outbound_neighbors` and `fetch_inbound_neighbors` (`wiki_graph.rs:676-682`, `:717-723`) the arm sits inside the JOIN, before `WHERE ... = ?2`. A named `:now` there would take parameter slot 2 per SQLite's numbering rule and collide with the node id. That returns wrong rows silently. The implementer must bind the temporal arms one of two ways, at every gate consumer:

- fold `now_ms` into the arm text as a literal integer (no named parameter), or
- use explicit `?NNN` placeholders in the arm text and bind by index.

Fixed-length `params![..]` call sites at `:506` (`load_live_entry`) and `:1209` (`live_entry_exists`) must change to match whichever option wins. `load_live_entry` and `live_entry_exists` put the arm after every `?N`, so index-based binding is safe there, but the parameter count must grow.

**Clock entry point.** `TraversalGate` must carry `now_ms`, or its consumers must pass it. The gate resolves at `:826` and `:2650` today with no clock in scope. The public traversal entry points (`wiki_traverse_graph`, `wiki_context`) must name their clock source, as `wiki_search_in_scheme_at` does.

`wiki_search_in_scheme` replaces `forgotten_entry_arm` (`wiki_graph.rs:393`) with the shared temporal arms. It needs a clock: add `wiki_search_in_scheme_at(.., now_ms)`, with the existing function as a thin wrapper that supplies the real clock.

`TraversalGate` (`:479`) gains the temporal arms for `entry_arm` (alias `e`) and for `arm_s` and `arm_t` (through the alias variant in section 5.1). The gate resolves once per public traversal entry, as it does today. It keeps the no-`Default` rule. `live_entry_exists` (`:1201`) takes the same arm. The entity-space path stays ungated (it joins `curated_entities`).

### 5.5 S5 and S6: non-adopting copies

- S5 replaces the two `push_str` calls at `queue.rs:318-323` with one call to `temporal_arms_sql(&t)`. The result adds the forgotten arm. The queue keeps its own base (it deliberately omits the embedding and scheme arms, see the comment at `:304-310`). Note: the forgotten arm's subquery binds `le`, and the queue SELECT aliases `librarian_evidence` as `le` (`queue.rs:344`). SQLite resolves the inner scope first, so the result is correct. The implementer must add a comment naming this.
- S6 builds `eligibility_where` as its base plus `entry_recall_arms(conn).sql`. `entry_recall_arms` needs a `Connection`, so the pure pin at `tools/tests/calibrate_two_stage_harness.rs:375-407` can no longer run without a database. The spec picks one fix: `TemporalShape` gains a `has_forgotten_at` flag so the pin stays database-free, and the flag drives which literal the pin expects. `temporal_shape` (`:1137-1145`) must probe both `superseded_by` and `superseded_at` (the core probes both, `wisdom_match.rs:431-432`). The flags must not decide the `:now` bind; only `RecallArms::needs_now` may. On a half-migrated shape, binding `:now` when no arm references it fails, because rusqlite rejects an unused named parameter (`wisdom_match.rs:398-400`). This change makes the driver match the core on forgotten shapes, which the doc comment at `:1148` already claims.
- **Correction-head consistency (rev 2).** The driver builds one correction-head set from `find_corrections_public` (`calibrate_two_stage.rs:1624-1627`). After S7, that set changes on brains with forgotten correction heads. The implementer must check the two calibration arms stay head-symmetric after the change, and must state whether any existing calibration output must be re-run. Existing benchmark brains hold no forgotten facts, so no re-run should be needed; the plan must say so explicitly.

### 5.6 S7: corrections

- `load_item` (`:1960`) must alias the table as `e` and interpolate `forgotten_entry_arm(temporal)`. Its signature changes from `has_okf_type: bool` to `&Temporal`. The caller at `:1892` already holds one.
- `resolve_head` (`:1905`) must alias the table as `e` in the hop query (`:1926-1929`) and interpolate `forgotten_entry_arm(temporal)` after `WHERE e.id = ?1`. A forgotten hop then returns no row, and the existing `None` branch ends the chain. No new branch is needed.
- **Every hop, not only the terminal (named choice, rev 2).** The owner comment on #403 offered `load_item` or `resolve_head`'s terminal check. This spec gates every hop. Justification: it matches today's handling of deleted hops (`:1943-1945`). Consequence: on a chain A → B (forgotten) → C (live), every-hop gating returns no correction for A, while a terminal-only check would return C. The "forgotten mid-chain hop" test must pin the A → B → C result as "no correction".
- The old fact stays hidden because it is superseded. The correction does not appear. This matches the owner's stated intent, with the every-hop choice above as the spec's own ruling for the owner to confirm.

### 5.7 Confidence ordering

Covered in section 5.2. It applies to S1a and S1b only.

### 5.8 S8: chunked, no facts

**Rule.** `semantic_search` (S8a), `related_chunks` (S8b), `recall_chunks` (S8c) and the app twin (S8d) must exclude a chunk when its document is in the deposit lane and has no live librarian evidence. All other documents behave as today.

**Corrected premise (rev 2; replaces the false claim).** The old draft said ordinary documents never reach the evidence join. That is false. `proposals.rs:318-328` writes `curated_proposal_sources` for every proposal source document, and the test at `librarian/synthesis.rs:3071` gives a plain `/vault/documents/...` note evidence. `deposit_origin_tier` (`commit.rs:1186-1220`) exists only because non-deposit evidence exists. So the discriminator between deposit-lane and ordinary documents is the path, not the evidence join.

**Proposed predicate** (a shared SQL fragment, interpolated by all four surfaces, with no copy):

- "In the deposit lane" means the path matches the agent deposit prefix. The fragment must reuse or derive `is_deposit_path` (`vault/safe_path.rs:67-71`) or the `tier_backfill.rs:31-43` two-shape SQL predicate. That predicate handles the vault-relative key form that pre-B1 brains still hold (`wisdom_deposit.rs:332-349`) and normalizes `\` separators. A new segment-only match is a third copy of the rule; issue #378 forbids that bug class.
- "No live evidence" means no row exists in the evidence join keyed by `doc_id` (`ps.doc_id = d.id`), which avoids the path-form problem.

**Owner option: the synthesis watermark.** `documents.synth_hash` and `synth_at` (`synthesis.rs:1398-1409`) form a per-document watermark. It means "the Librarian finished processing this content". It is written even on zero-proposal runs (`:1737`), except when the run fails (`finish_failed_synthesis`). The owner may prefer `synth_hash IS NOT NULL` as the rule-3 "finished processing" predicate, because it gates every document honestly. Two checks must precede adoption: the implementer must confirm code files and other non-synthesized documents ever receive a watermark, and must never compare `synth_model` (a model change would hide everything). Whatever predicate wins, it must derive from the same source of truth that `wisdom_deposit_status` and `wisdom_pending` use. A second, independent definition of "ingested" is the copy-drift that section 11 rejects for arm strings.

**Honest cases the predicate must handle.**

- A deposit with legitimately zero facts reads `kick = ingested` and gets a watermark (`wisdom_deposit.rs:3839-3853`). The evidence-join predicate hides it from chunk search; the watermark predicate shows it. Chunk search must not disagree with `wisdom_deposit_status` and `wisdom_pending` on this row. The plan must name which predicate wins and show the row's state under both tools. **Ruled outcome (Q-D5, recorded at closeout):** processing complete and `ingested` is NOT the same as searchable — the deposit reports complete under `wisdom_deposit_status`/`wisdom_pending` while remaining hidden from chunk search under the evidence-join gate. The gate wins for search; the watermark wins for status. A zero-fact deposit is invisible to chunk search by design, not by failure. **Adjacent case named (tier-4 review):** a deposit whose proposals ALL resolve as non-add (e.g. duplicates of existing facts) writes no `librarian_evidence` rows on the proposal-resolution path (`commit_fact_add` is the sole writer on that path; `bundle_apply::apply_import` and `evidence_repair` also write evidence rows outside it), so the evidence-join gate keeps it hidden from chunk search indefinitely — that is the Q-D5 ruling's own condition (`no live evidence`), accepted with the zero-fact case above, not a separate defect.
- A deposit whose facts were all later archived (`deleted_at` set) drops out of the evidence join. Chunk search would then hide a document whose facts were legitimately superseded by history. The same discrepancy check applies.
- Out of scope (named so no reader mistakes it for a rule 3 gap): chunk search still returns the raw text of a deposit whose facts are all superseded. It returns a document, not a fact.

**Open point for the owner (inside Q-D5).** The supersession lane (`SUPERSESSIONS_PREFIX`, `wisdom_deposit.rs:23`, used at `:442`) writes files that yield zero facts by design. Their chunks would then never appear in chunk search. The recommendation accepts this: a supersession file is an instruction, not knowledge. The owner may instead exclude that sub-prefix from the rule.

**Cost.** The S8a/S8b statements already run two correlated subqueries per row for folder age. The new `NOT EXISTS` adds one. S8c/S8d do not run those subqueries; the added check is their only cost. The test plan includes a p95 timing check (section 6.4).

## 6. Test plan

The plan will name the files. Layout follows the repo. Core-crate tests live in `#[cfg(test)]` modules. Tools-crate tests live in `tools/tests/`.

### 6.1 One test per surface per state

| Surface | Test file | Tests (superseded, `valid_to` past, forgotten, chunked-no-facts) |
|---|---|---|
| S1a sidecar | `tools/tests/read_surface_eligibility.rs` (new; reuses `tools/tests/common/mod.rs` helpers `seed_fact`, `with_seeded_brain`) | superseded, expired, forgotten; chunked n/a |
| S1b app | `src-tauri/src/tool_dispatch.rs` `mod tests`, beside `recall_excludes_superseded` (`:2200`) and the existing `curated_get_wiki_entry` tests (`:2535-2617`) | same three |
| S2 `ct wiki list` | `tools/tests/read_surface_eligibility.rs`, through `wiki_rows` | same three |
| S3 `ct wiki get` | `tools/tests/read_surface_eligibility.rs`; extends `tools/tests/ct_graph_wiki.rs:139` for the CLI shape | superseded and expired labeled (or hidden per Q-D2); forgotten hidden; both-at-once reads `superseded` |
| S4a, S4b | `src-tauri/src/wiki_graph.rs` `mod tests`, beside `forgotten_gate_closes_graph_bypass_sites` (`:1251`) and `forgotten_neighbor_edges_are_gated_in_traversal` (`:1291`) | superseded, expired (forgotten already tested); plus a test seeding a superseded neighbor and asserting the edge rows (rev 2) |
| S5 | `src-tauri/src/db/queue.rs` `mod tests`; extends the fixture at `:1869-1904` | forgotten new; superseded and expired exist |
| S6 | `tools/tests/calibrate_two_stage_harness.rs`, beside `:375` | forgotten shape parity |
| S7 | `src-tauri/src/wisdom_match.rs` `mod tests`, beside `correction_chain_resolution` (`:2795`) | forgotten head; forgotten mid-chain hop (A → B forgotten → C live pins "no correction") |
| S8a, S8b | `src-tauri/src/search/mod.rs` `mod tests` (fixtures at `:363-370`) | chunked deposit without evidence hidden; deposit with evidence shown; ordinary document shown |
| S8c, S8d | `tools/tests/read_surface_eligibility.rs` through `recall_chunks`; the app twin through `tool_dispatch.rs` `mod tests` | same four states; markdown deposit without facts hidden, with facts shown |

Every hidden-state test must also assert that a live row on the same surface stays visible. Every test of a fixed surface must seed through the real migration path where the repo does so (`with_seeded_brain`), not a hand-built schema, except S8 whose existing fixtures hand-build the tables.

**Additional tests.**

- Degraded shapes (no `superseded_by`, no `valid_to`, no events `forgotten_at`): each fixed surface still returns rows. Reuse the recall-spec group 3 approach.
- Confidence order: `confirmed`, `certain`, `verified` rank above `inferred` on S1a and S1b (distinct `updated_at`, then an `id` tie).
- Corrections: the superseded fact stays hidden when its head is forgotten.
- Synthesis candidates: a superseded fact must not feed `synthesis.rs:570` as a candidate (temporal arms added there).

### 6.2 Pinned-SQL tests

| Test | Cite | Action |
|---|---|---|
| `entry_eligibility_where_sql_is_byte_pinned` | `src-tauri/src/wisdom_match.rs:4334` | **Unchanged.** No live gate SQL changes. Must stay green. |
| `temporal_arms_sql_is_the_suffix_of_the_eligibility_where` | `:4344` | Unchanged. |
| `eligibility_where_pins_the_core_fragment_by_literal` | `tools/tests/calibrate_two_stage_harness.rs:375` (literal at `:358-372`) | **Must update.** The literal has no forgotten arm. The driver gains it (section 5.5). Both literals need the forgotten arm: the loop literal at `:358-372` and the live-shape literal at `:398-406`. Once `eligibility_where` takes `conn`, the loop over `TemporalShape` combinations changes shape: the `has_forgotten_at` flag (section 5.5) keeps the pin database-free, and the plan must say how each combination maps to the new probe. |
| `message_mode_output_byte_identical` | `src-tauri/src/tool_dispatch.rs:2401` | **Must update (rev 2).** S7 changes `wisdom match` corrections on brains with forgotten heads, so a blanket byte-identical claim is false. Keep a fixture test that proves byte-identical output on a brain with no forgotten correction heads, and put a changed-output test on a forgotten head beside it (section 6.1, S7). |
| `tools_surfaces_hide_fully_forgotten_entry_and_keep_survivors` | `tools/tests/forgotten_read_gate.rs:32` | **Must edit; assertions stay.** `mcp_bodies` (`:21-28`) binds only `[arg]`; after S1a adds `:now` the statement has 2 parameters, so rusqlite raises an invalid-parameter-count error. The call at `:48` uses `wiki_rows(&conn)`; section 5.3 adds a mode argument, so it must pass the mode. |
| `traversal_gate_resolves_both_shapes` | `src-tauri/src/wiki_graph.rs:2369-2374` | **Must rewrite (rev 2).** The fixture keeps `superseded_by` and `valid_to`, so with temporal arms added the gate arms are non-empty and the test fails. After this lane, "pre-v19 shape" means the forgotten arm is absent, not that the gate is inert. |
| `tools/tests/shared_queries.rs` parity | `:56-62` | **Must update.** It pins S8c and S8d verbatim. The lane edits both copies in lockstep, or changes the parity test on purpose (section 2, S8d). |

### 6.3 Guard test (proposal, Q-G1)

#378 has behavioral guards per surface (`tools/tests/forgotten_read_gate.rs`, `wiki_graph.rs:1251`). The repo also has a source-scan pattern: `embed_scheme.rs:620` (writer inventory) and `:662` (reader inventory) walk every production string literal. The reader inventory fails when a candidate reader skips `{scheme_filter}`.

The proposed guard copies that pattern, with the limits named in rev 2:

- `production_literals()` (`embed_scheme.rs:464-486`) scans only `src-tauri/src`. S1a, S2, S3 and S6 live in the tools crate. The guard must scan both crates.
- The scan works one literal at a time. Statements built with `push_str` (for example `queue.rs:313-323` and `calibrate_two_stage.rs:1157-1167`) arrive after the base literal and would show up as false offenders. The guard must join the statement's literals or exempt them by name.
- Arm tokens have no common name (`{arm}`, `{forgotten_arm}`, `{arm_s}`, `{arm_t}`). The guard must define a naming rule instead of matching substrings.
- A per-line count misses statements that span several lines. The guard must not count lines.

The guard must fail when a production SQL literal reads `llm_wiki_entries` with `deleted_at IS NULL` and interpolates no arm token. It needs a named exemption list, with one reason per entry, and must report the count in the lane delivery ledger (deleted from the repo at closeout per the closeout convention; archived in the lane SDD archive — the shipped counts live in the §6.3 ruling above and the PR body). If the count passes 15, the owner decides whether to keep the guard, invert it into an allowlist of read-surface functions that must carry an arm token, or rely on the per-surface behavior tests alone. **Coverage note (tier-4 review, recorded at closeout):** the allowlist as shipped covers the 19 statements it was ruled on; several statements THIS lane arms are outside its detection design — S5 (`db/queue.rs` pushes a function result with no placeholder), S6, S7b (correction SQL whose WHERE has no `deleted_at IS NULL`), and the S8 chunk statements — those surfaces rest on the per-surface behavior tests alone (§6.1), within the 19-site ruling.

**Q-G1 ruling (owner, 2026-11-29).** The pre-ship inventory (out-of-tree scan honoring the rev-2 limits: both crates, `push_str` joined/credited, segment-based arm-token naming rule validated against every real helper, no line counting) found **36** production statements reading `llm_wiki_entries` with `deleted_at IS NULL` and no arm token; every principled narrowing (content-projecting SELECTs only, excluding COUNT/EXISTS/id-keyed maintenance reads) still yields ~22. The count passes 15, so per the fallback rule above the owner ruled: **invert the guard into an allowlist.** The guard pins the known arm-armed read-surface statements (19 sites across both crates at the ruling time: `db/connections.rs:261`, `db/entities.rs:518/552`, `librarian/synthesis.rs:611`, `tool_dispatch.rs:477/794/803`, `wiki_graph.rs:429/559/736/781/1274`, `wisdom_brief.rs:470/557`, `wisdom_match.rs:2051`, `tools/src/queries.rs:211/695/703/864`) and FAILS when a pinned statement disappears or loses its arm token. No exemption list is shipped; the full 36-row inventory is preserved in the SDD `task-11-report.md`. The rev-2 limits still bind the inverted guard's scan. Line numbers in the site list above are ruling-time cites only; the in-tree guard's pin table (file + locating needle, line-agnostic) is the authoritative and drifting-proof record — the guard fails when a pin's needle disappears, so drifted cites cannot hide a lost statement.

### 6.4 Benchmarks for #326

A timing check: `semantic_search` p95 on a scratch brain must not regress beyond the threshold the owner sets in Q-D7. The ORIGINAL target corpus was 10,000 facts and many chunks; the ACCEPTED Task 9 run (below) was measured on a smaller recorded corpus (500 facts / 20,000 chunks × 2560-dim), and the Q-D7 waiver accepts the measured ratio from THAT run. Maintainers reproducing the accepted result should use the recorded corpus parameters in the Measured paragraph, not the original 10,000-fact target. The run uses real embeddings on a scratch brain, never the live brain.

**Measured (Task 9, 2026-11-29).** Harness `tools/src/bin/semantic_search_bench.rs` (`4bf242a5`); one shared scratch brain (2,000 docs / 500 deposit-lane / 20,000 chunks × 2560-dim qwen3-embedding-4b via OpenRouter, 500 facts, live evidence join populated); fresh-process runs, 3 discarded warmups + 40 rounds, i5-3320M. BEFORE `9fd72467` p95 342.562 ms; AFTER `4bf242a5` p95 399.417 ms. Verdict and waiver: section 8, Q-D7 ruling. Reviewer precision note (Task 9 review, APPROVE-WITH-FOLDS): median ratio 1.109x (370.337/333.850); the p95 tail is driven by 3 AFTER outliers; floor-to-floor bulk shift ~36 ms — the two round distributions do not overlap, so the systemic gate shift is real while the recorded 1.166x p95 ratio stays conservative.

## 7. INTENT alignment

- **Rule 3.** "Recall and injection never read files that haven't been ingested." S8a-S8d close the gap for chunk search, including `ct recall` itself (rev 2). Section 5.8 limits the rule to deposit-lane documents, where rule 3 applies. The sidecar's `curated_recall_context` and `curated_search_code` legs are covered only if the AST filter excludes `.md` deposits; the implementer must confirm, and pull them in if it does not.
- **Rule 4.** Superseded means the engine's `supersede` or `expire`. It never means `deleted_at`, which is the forgotten state. The spec keeps them apart: an operator surface may label superseded facts, and no surface shows forgotten facts.
- **The Librarian must provide** "Recall that skips superseded and expired facts". S1, S2, S4 and S7 extend this to sibling surfaces.
- **Rule 12.** No new engine writes. All changes read.
- **Out of scope in INTENT:** "Quietly ranking facts lower because of where they came from". The confidence-order fix follows owner ruling OQ-B and changes no origin-based ranking.

## 8. Benchmark gates and the waiver

INTENT step 4, line 309: a compliance or eligibility fix whose **matcher SQL stays byte-identical** may waive the LongMemEval, abstention and paraphrase runs by owner ruling. The no-superseded, exactly-once and byte-identical tests still apply.

**Surfaces whose query-matching SQL changes (rev 2; complete list).**

- **S7.** `load_item` (`wisdom_match.rs:1964-1967`) and `resolve_head` (`:1926-1929`) build the `corrections` list in `ct wisdom match`. Their SQL gains the alias and the forgotten arm. A forgotten head stops appearing as a correction. That is the purpose of S7, so the matcher output does change.
- **S4a.** `wiki_search_in_scheme` (`wiki_graph.rs:396-400`) ranks facts against a query by cosine. Its SQL gains temporal arms.
- **S8a-S8d.** Chunk-search SQL gains the deposit predicate. `ct recall` (S8c) is the main recall surface.

- **Byte-identical, pinned.** `entry_eligibility_where` and `gated_entries` do not change (pin `wisdom_match.rs:4334`). The pin is green, but it covers only the live gate; it does not pin the correction SQL or the surfaces above.
- **Waiver scope (Q-D6).** The owner must rule per surface. For each surface in the list above, the ruling either extends the waiver, or the lane runs the benchmarks. For S7 the spec may claim the waiver only with a fixture proof: a test that `wisdom match` output stays byte-identical on brains with no forgotten correction heads, with a changed-output test on a forgotten head beside it (section 6.2). The spec must not claim the waiver for S7, S4a or S8 on its own authority.
- **Required:** the no-superseded fixture tests (section 6.1), the byte-pin tests (section 6.2), and exactly-once. Exactly-once is a delivery property (INTENT step 4). The lane adds no write path. The existing exactly-once suite, including the pipeline test at `pipeline/mod.rs:2813`, must stay green, and the plan must name it explicitly because S7 changes `wisdom match` corrections.
- **Not covered: `ct wisdom brief` gate** (line 311). This lane does not touch the brief.

The ruling gets recorded in this spec and in the PR body, as INTENT requires. No INTENT edit is needed or allowed here.

**Q-D7 ruling (owner, 2026-11-29).** The `< 250 ms` absolute p95 floor is **WAIVED**; Task 9 is **accepted on the `<= 1.5x` ratio arm** (1.166x: BEFORE `9fd72467` 342.562 ms p95 -> AFTER `4bf242a5` 399.417 ms p95, +56.9 ms) measured across 20,000 x 2560-dim real-embedding chunks on the ThinkPad T420 (i5-3320M). Errata for the record: the floor was unmeetable by ANY SQL eligibility gate at that corpus size on this host — the pre-change baseline alone misses it, because O(n) full-scan cosine over 20k × 2560-dim vectors costs ~343 ms p95 on Sandy Bridge hardware before the gate adds anything; the `<= 1.5x` relative bound is the true gate-overhead check and passes cleanly, well inside the 1.5 s `SKIP_AFTER` budget. PR #407 stays zero-migration per section 9 (no DDL index added in this PR); `curated_proposal_sources(doc_id)` was verified already indexed (`okf_ddl.rs:284`, present in the bench brain), so a follow-up index issue is NOT needed; the ANN architecture follow-up is filed as **#412**. Raw measurement tables: the archived LEDGER Task 9 row (lane SDD archive; the LEDGER was deleted from the repo at closeout) and the controller's `task9-measure-run.log` (copied into the same archive).

## 9. Out of scope

- **TEXT-typed `superseded_at` and `valid_to`.** A non-numeric TEXT value compares greater than any integer `:now`, so the arm treats the row as live forever. The live gate shares this behavior. A fix changes pinned gate SQL and needs its own lane (owner comment, issue #403). **Filed as [#413](https://github.com/equationalapplications/curated-thoughts/issues/413)** ("Non-numeric TEXT `superseded_at`/`valid_to` defeats the temporal arms") at Task 12 closeout, per the Task 12 duty to file or link it. This lane must not touch the arm text.
- **O(n) chunk-search scan at scale.** `semantic_search` full-scans embeddings and misses the 250 ms p95 floor beyond ~20k × 2560-dim chunks on modest hosts (Task 9 measurement; Q-D7 waived on the ratio arm, section 8). **Filed as #412** (ANN vector indexing, sqlite-vec class). This lane adds no index and no migration; the deposit gate's EXISTS stays O(log N) via the existing `idx_curated_proposal_sources_doc` (`okf_ddl.rs:284`).
- A second guard on `wisdom match` correction ordering.
- Re-processing stored facts; any migration; any engine write.
- A `--history` flag on `ct wiki list` (see Q-D2 alternative).
- Exit-code changes on `ct wiki get`.
- The app UI sites in the "Inspected and excluded" list (section 2), unless the owner pulls them in.

## 10. Files touched (from the verified inventory)

- `src-tauri/src/wisdom_match.rs`: `load_item`, `resolve_head`, alias variant of the temporal arms, tests.
- `src-tauri/src/tool_dispatch.rs`: S1b arms, clock injection, ordering, S8d twin, tests.
- `src-tauri/src/wiki_graph.rs`: S4a and S4b arms, clock injection, `TraversalGate`, parameter binding, tests.
- `src-tauri/src/db/queue.rs`: S5 arm adoption, alias comment, tests.
- `src-tauri/src/search/mod.rs`: S8 predicate for `semantic_search` and `related_chunks`, tests.
- `src-tauri/src/librarian/synthesis.rs`: temporal arms on candidate-fact reads (`:570`, `:592-595`).
- `tools/src/queries.rs`: `wiki_entry_sql` (deleted at closeout — dead public API, tier-3 fold), `wiki_entry_sql_at` (clock param dropped at closeout), `wiki_rows` (mode), `wiki_get_cmd`, `wiki_list_cmd`, `RECALL_CHUNKS_SQL_BASE` (S8c), deposit gate adoption (shape-adaptive, tier-3 fold).
- `tools/src/bin/curated_thoughts_mcp.rs`: handler at `:258` (bind `:now` by index, sort in Rust). Wrapper logic otherwise unchanged.
- `tools/src/bin/calibrate_two_stage.rs`: `eligibility_where`, `TemporalShape` flag, correction-head consistency check.
- `tools/src/bin/semantic_search_bench.rs` (NEW, Task 9): timing harness — p95 gate + accepted Q-D7 ratio run (waiver in §8).
- `src-tauri/src/embed_scheme.rs` (Task 11): Q-G1 allowlist guard + RED fixtures (test module; production code untouched — inventory helpers reused).
- `src-tauri/src/vault/safe_path.rs` (closeout): sync-note doc only (gate + tier_backfill named; case-difference recorded).
- Tests: `tools/tests/read_surface_eligibility.rs` (new), `tools/tests/ct_graph_wiki.rs`, `tools/tests/forgotten_read_gate.rs` (must edit, section 6.2), `tools/tests/shared_queries.rs` (lockstep or purposeful change), `tools/tests/calibrate_two_stage_harness.rs` (pin update), `tools/tests/ct_age_registration.rs` (touched), `src-tauri/tests/mcp_integration.rs` (`:542` lists the tool; check only), `src-tauri/tests/wiki_graph.rs` (touched), `src-tauri/src/db/schema_guard.rs` (migrated-shape proof test, closeout fold).
- `specs/2026-11-28-read-surface-eligibility/` (this folder; plan.md + LEDGER.md deleted at closeout, archived in the lane SDD dir).
- NOT touched: `INTENT.md`, the live gate SQL, the live brain.

## 11. Rejected alternatives

- **Copy the arm strings into each surface.** Drift. Issue #378 and the `:311` comment already record this bug class.
- **Reuse `entry_eligibility_where` on sibling surfaces.** It carries embedding, scheme and NOT NULL arms. Wiki reads must still return facts without embeddings.
- **Label superseded facts on `curated_get_wiki_entry`.** The response joins entries into `full_text`. A reader cannot tell a labeled row from a live one inside that string.
- **Gate every document in chunk search on the evidence join.** The old reason was wrong: ordinary documents do get librarian evidence (`proposals.rs:318-328`). The corrected reason to stay deposit-lane-only is path discrimination, per Q-D5 and section 5.8.
- **Match deposits in `semantic_search` through `deposit_kick_state`.** The ledger keys by vault-relative path and `documents.path` is absolute. The key-form problem is documented at `wisdom_deposit.rs:332-349`. A `doc_id` join avoids it.
- **Invent a third path-match rule for deposits.** A segment-only match misses the vault-relative key form and Windows separators. Reuse `is_deposit_path` or the `tier_backfill` two-shape predicate. Issue #378 forbids a third copy.
- **Compare `synth_model` in the watermark predicate.** A model change would hide every document.
- **Compute the `state` label in Rust from probed timestamp cells.** A TEXT value crashes the read, and the parity test cannot hold on those rows. Derive `live` from the shared arms in SQL.
- **Bind `:now` by name inside the graph edge JOIN arms.** A named parameter after `?1` takes slot 2 and collides with the node id. Bind by explicit `?NNN` index or fold the clock into the arm text.
- **Order in SQL with a `CASE` on confidence.** It would copy the ordinal table. Sorting in Rust reuses `confidence_ordinal`.
- **Fix the TEXT-timestamp leak here.** The owner ruled it needs its own lane, because it changes pinned gate SQL.

## 12. Review fold record (rev 2)

Folded from review A and review B (both REQUEST CHANGES, independent):

- **A-M1 / B-M1 (same finding).** The byte-identical waiver claim was false for S7 and silent about S4a. Section 8 now lists every surface whose query-matching SQL changes and routes the waiver through Q-D6, with the fixture-proof route for S7. The calibration correction-head consistency check and §6.2 pin actions are added.
- **A-M2 / B-M2 (same finding).** The inventory named the wrong caller for `ct recall`. Section 2 now lists S8c and S8d, corrects the `retrieval/mod.rs:175` caller claim, notes the sidecar AST filter, and lists the app chunk-graph reads as excluded with a reason. Section 7 no longer claims rule 3 is closed while `ct recall` stays unfixed.
- **B-M3.** The named `:now` in the edge JOIN arms would take parameter slot 2 and collide with `?2`. Section 5.4 now requires explicit `?NNN` indices or a folded literal at every gate consumer, names the clock entry point, and adds the superseded-neighbor test. The `params![..]` call sites at `:506` and `:1209` are listed.
- **A-M3 / B-M4 (same finding).** Q-D5's premise was false: ordinary documents do get librarian evidence. Section 5.8 and Q-D5 are re-argued on corrected facts, the `synth_hash`/`synth_at` watermark is evaluated as the rule-3 predicate with its two open checks, and the predicate must reuse `is_deposit_path` or the `tier_backfill` two-shape SQL, never a third path rule.
- Minors folded: A-m1 (every-hop choice named and pinned), A-m2 (SQL-derived `state`, tie-break, TEXT behavior, Q-D2 wording), A-m3 with B-M3 (clock and binding method), A-m4 (guard-test limits), A-m5 with B-m3 (inspected-and-excluded list, synthesis candidates in scope), A-m6 (path forms via the shared predicate), A-m7 (named exactly-once suite), A-n1 (calibration re-run statement), A-n2 (both pin literals, loop shape), A-n3 (bind by index), A-n4 (Q-D6 split into Q-D6/Q-D7), A-n5 (superseded-facts deposit out of scope), B-m1 (test files marked must-edit), B-m2 (`TemporalShape` flag, both-probe, `needs_now`), B-m4 (alias-variant shape guard), B-m5 (index binding, S1a/S1b query difference), B-n1 (`le` alias comment), B-n3 (`search/mod.rs:338` caller).
- Rejected: none. B-n2 confirmed two INTENT line cites; no change needed.

## 13. Post-merge amendment (PR #443, 2026-12-05)

**Owner-ruled exception to "No surface may show a forgotten fact" (§7, Rules behind the matrix; Q-D4).**
The agent-readable pending-signature listing (#440, `signature_list`'s routed branch) lists routed corrections
whose TARGET fact is forgotten, keeping the target's title (and showing the proposed replacement body). The owner
ruled this on the #440 PR review (ruling ③, PR #443, 2026-12-05): forgotten routed targets remain signable (the
commit path has no forgotten filter), blanking their titles would regress the app's sign UX, and the pending
correction is the person's own work item — it must stay visible to be resolvable. This listing is an explicit,
owner-ruled exception to the rule above; the recall/labeled-surface rules and Q-D4's fact-row drop
(`queue_rows_inner`, which keeps its forgotten arm) are unchanged. The #440 spec (DD3, §4.4 "NO forgotten arm is
added") carries the implementing contract; this section records that the exception was deliberately taken.
