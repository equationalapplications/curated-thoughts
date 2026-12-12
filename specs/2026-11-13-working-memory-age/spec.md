# `working-memory-age`: a chunks-only folder whose chunks drop out of search with age

**Date:** 2026-11-13
**Status:** Implemented — merged 2026-11-14, PR #350; shipped in v3.13.0. (This status line was corrected and plan/LEDGER removed 2026-12-01 in PR #426, owner ruling D7 — the same-PR cleanup was missed; the residual gap, opt-in to search older records, was spun out to #465 (closed 2026-12-11).) OQ1 DECIDED (owner, 2026-11-13): no code default in CT; the hard-coded default belongs to CTI, handled elsewhere. OQ2 DECIDED (owner, 2026-11-13): structural neighbors stay exempt. All open questions resolved. Rev 4: addresses the Opus spec delta round 3 (2 MAJOR: `aged_out` DROPPED — no surfacing ships, rationale in §9; registration is UNCONDITIONAL re-register-per-query, no guard, policy snapshot per query so config edits take effect next query; 3 MINOR fixed; research requests verified, §11). Rev 3: register-before-prepare at every filtered consumer (43 open sites make named-open incomplete); completeness test in §6.5. Rev 2: addresses the Opus spec review round 1 (4 MAJOR / 2 MINOR, all fixed: fifth consumer `recall_chunks`, `resolve_prefix` strip-then-relative, tie rule DECIDED larger-wins, `aged_out` flag, benchmark backdating, day-boundary semantics). Backed by the converged investigation of 2026-11-13 (Opus Tier-3 rounds 1-3 + Fable Tier-4 rev 4; every finding verified against the tree at `d26654a3` and addressed). Step-4 battery (LongMemEval/abstention/paraphrase) benchmark-pending — no in-repo runner; the hit-rate gate (docs/benchmarks/2026-11-13-working-memory-age-hit-rate.md) ran green 2026-11-13. Owner ruled 2026-12-11: the 'search may ask for older records on purpose' opt-in is DROPPED as enhancement-scope (not a regression), deferred until real caller demand justifies it; GitHub issue #465 closed as not planned.
**Issue:** #347. **Owner rulings:** 2026-11-12/13 (design); 90-day default proposed here, not ruled.

## 1. Problem

A working-memory folder holds session notes and handoffs. The owner rules it `chunks-only` with the existing `ingest.folder_tiers` key: the Librarian chunks it but never extracts facts. Today those chunks stay searchable forever. The ruling: after a set age, a note stops appearing in search. The file stays in the vault and in git. A search may ask for older records on purpose.

## 2. Settled decisions (do not re-ask)

- Extraction is settled by `ingest.folder_tiers = "chunks-only"`. This spec adds no extraction behavior.
- The age setting is a per-folder value, resolved like `folder_tiers` (deepest matching prefix wins).
- Aging hides chunks from search. It never deletes or edits vault files (INTENT rule 9).
- Existing facts extracted before a folder was tiered chunks-only are NOT re-processed. The wisdom layer is untouched.
- `ct wisdom match` is untouched: it queries `llm_wiki_entries`, which chunks-only folders never produce.
- Absent key = the folder never ages out. Empty config keeps today's behavior exactly.

## 3. The age setting: `ingest.folder_ages`

1. Add `#[serde(default)] pub folder_ages: HashMap<String, u64>` to `IngestConfig` (`config/mod.rs:400-420`). The value is days.
2. Add the key to `known_ingest_keys` (`config/mod.rs:1320`) and to the lenient-load salvage handling (`:1764-1796`), so a degraded load preserves and reports it like `folder_tiers` does.
3. Resolution reuses the `match_prefixes` core (`config/mod.rs:250-303`) on an already-relative path. **The scalar function must NOT call `resolve_prefix` with the raw absolute path** (rev 2, Opus MAJOR-2): the absolute branch pays `fs::canonicalize` calls on a strip miss (`walk_vault.rs:134/:138`). The function strips the captured root itself, then calls `resolve_prefix(&map, rel, None)`; `NoMatch` and `Unplaceable` both mean NULL ("never ages").
4. **Tie rule (DECIDED, rev 2 — Opus MAJOR-3): when two same-depth keys conflict, the LARGER age wins** — larger hides less, which is the conservative outcome, matching tiers' most-conservative-wins (`config/mod.rs:294-298`, `:368`); the diagnostic names the rule.
5. Add a resolver wrapper next to `ingest_tier_for` (for example `age_days_for(path) -> Option<u64>`) on the policy type.
6. **Default: there is NO code default (DECIDED — OQ1, owner 2026-11-13, option 1).** 90 days is the value the spec's example config documents. **The example prefix is `documents/records`, NOT root-level `records/`: the walker prunes a root-level `records/` folder from ingestion** (`walk_vault.rs:262-311`), and `folder_tiers` does not override that pruning — a root-level example would never produce searchable chunks (CodeRabbit PR #350). The example is an ingestible prefix:
   ```json
   "ingest": { "folder_tiers": { "documents/records": "chunks-only" },
               "folder_ages":  { "documents/records": 90 } }
   ```

## 4. The age basis (DECIDED)

Age = days since the document's first successful index: `MIN(run_at)` over `ingest_runs WHERE outcome = 'indexed'` (migration V10, `schema.rs:171-185`). This needs no schema migration. The known limits, which this spec accepts:

1. Documents indexed before V10 have no `ingest_runs` row. They never age. (V10 inserts no backfill rows; the only production inserts are `mark_document_indexed`/`mark_document_error`, `db/queries.rs:106/:118`.)
2. Deleting a document row wipes its history (the `none`-tier round trip, issue #211; duplicate-row cleanup `connection.rs:143-164`; `queue.rs:130/:186`; `lib.rs:1074`). A rename keeps the doc id and the age (`reconcile.rs:297-302`).
3. The insert is best-effort; a failed insert never fails the index.
4. The only bulk wipe is `switch_vault` without backup restore (`clear_vault_tables`, one caller `lib.rs:2091`). Ages restart on a later switch back. Accepted; no cross-reset preservation.
5. The basis answers "how long in the index", never "how old is the note".

## 5. Where the filter applies

The filter runs at SQL level, as one shared WHERE fragment added to the existing `d.status = 'indexed'` arm. Applies to:

1. `search::semantic_search` (`search/mod.rs:145-201`) — MCP `vault_semantic_search` and the CLI facade.
2. `related_chunks` / `related_chunks_try_paths` (`search/mod.rs:203-308`).
3. `RECALL_CHUNKS_SQL_BASE` and its verbatim twins — both copies (`tool_dispatch.rs:371`, `tools/src/queries.rs:76`) and both SQL-shape tests change together. FIVE consumers build queries from the shared constant: the four `format!` sites (`tool_dispatch.rs:692`, `:810`, `curated_thoughts_mcp.rs:239`, `:363`) plus `recall_chunks` (`tools/src/queries.rs:316`, which uses `.to_string()` and serves the `ct` CLI). A missed registration makes SQLite fail with `no such function` — CLI recall must not break, not even with empty config.
4. The app commands by delegation: `search_vault` (`lib.rs:3129`) calls `retrieval::semantic_search_chunks` → `search::semantic_search`, so it inherits the fragment; `get_related_chunks` (`lib.rs:3146`) delegates into the search module's related-chunks path. INTENT requires the app and the agent tools to stay one pipeline.

Does NOT apply to:

- `get_structural_neighbors` (`lib.rs:3223`, queries `:3262`/`:3299`) — navigation, not recall. The spec keeps it working on aged chunks. (Open question OQ2 for the owner.)
- `chunk_ids_for_entry` (`lib.rs:3340`, query `:3434`) — evidence anchoring for heal/re-anchor; hiding aged chunks there could sever provenance. Exempt.
- `ct wisdom match` and all `llm_wiki_entries` paths — out of scope by §2.

## 6. The mechanism: a registered scalar function

The age depends on each row's path, so per-row resolution must happen in SQL. Three mechanisms were weighed in the investigation; the spec chooses **(a)**:

1. Add one `pub fn register_ct_functions(&Connection)` to `tauri_app_lib`. It registers one scalar function, `ct_folder_age_days(path)`, which returns the configured cutoff in days for the row's folder, or NULL when the folder is unconfigured.
2. **Register before prepare, at every filtered consumer — UNCONDITIONALLY (rev 4, Opus delta MAJOR-2).** rusqlite has no API to ask whether a function is already registered, so there is NO guard: `create_scalar_function` simply replaces the previous registration, which IS the idempotency mechanism. Each filtered query calls `register_ct_functions(conn)` right before preparing; the closure captures the policy snapshot for that call from the policy cache (`ingest_policy_for_db` — one config read per query through the refresh-on-change cache, never per row), and per-row evaluation touches only that in-memory snapshot. Consequences, all intended: a missed open site can still not fail the query (the 43 open sites in 19 files stay irrelevant); a config edit takes effect on the NEXT query even on a long-lived sidecar connection (§7's reversibility promise holds); and within one query the snapshot is stable, so cached-vs-fresh byte-identity is unaffected.
3. Enable rusqlite's `functions` feature (workspace level; today the workspace has `["bundled"]`, `src-tauri` has `["backup"]`, tools inherits none). This is a new pattern in this repo; the shared helper keeps it in ONE function body.
4. Extend `tools/tests/shared_queries.rs:14` to pin the fragment on both crates (its fixture runs on `open_brain_readonly`, `:25-28`). Update the SQL-shape assertions (`tools/src/queries.rs:1269-1272`).
5. **Registration completeness test (rev 3, replaces the rev-2 §11 pointer):** one test runs EVERY recall entry point — the five shared-SQL consumers, `semantic_search`, `related_chunks`, and the app commands `search_vault`/`get_related_chunks` — each on a freshly opened raw connection and with an age configured for one folder. Any missed `register_ct_functions` call fails the entry point with `no such function`; the test asserts success instead.

The function's runtime rules (from the investigation, Fable M2):

- Capture the policy AND the vault root once per connection, not per row. Never call `fs::read` of config.json per row, never `fs::canonicalize` per row.
- Relativize the row's path with a pure string `strip_prefix` against the captured root. A placement miss means "never ages".
- The sidecar learns the vault root from `IngestPolicy.vault_root` (`config/mod.rs:706`); loading it is new work for the sidecar, stated in the plan.

The full WHERE fragment (both NULL arms are mandatory — an unconfigured folder never ages, and a pre-V10 document never ages):

```sql
AND (
      ct_folder_age_days(d.path) IS NULL                       -- folder unconfigured: never ages
   OR (SELECT MIN(ir.run_at) FROM ingest_runs ir
        WHERE ir.doc_id = c.doc_id AND ir.outcome = 'indexed') IS NULL   -- pre-V10: never ages
   OR (unixepoch()
       - (SELECT MIN(ir.run_at) FROM ingest_runs ir
          WHERE ir.doc_id = c.doc_id AND ir.outcome = 'indexed')) / 86400
       <= ct_folder_age_days(d.path)
    )
```

**Semantics and cost (stated, rev 2 — Opus MINOR-2):** integer division means a note ages out the day AFTER its N-day boundary, not at exactly N×24 hours; that is the intended semantics. With empty config the OR short-circuits on the first arm — the added per-row cost is one in-memory lookup. With an age configured, the two correlated subqueries run per row; both are covered by `idx_ingest_runs_doc_time` (`schema.rs:182`). A grouped LEFT JOIN would halve that but would add a JOIN to every consumer's query even with the feature unused; the spec keeps the subqueries and records the trade-off.

Rejected: (b) generated `CASE`/`LIKE` SQL — two implementations of one rule, drift-prone; (c) Rust post-filter before truncation — correct today (no SQL LIMIT on these paths) but duplicates the rule at five-plus call sites forever and breaks when an ANN path applies LIMIT in SQL.

## 7. Filter, not delete

Aged chunks stay in the index. Aging is reversible: changing the config restores results with no re-ingest. No reaper, no compaction in this PR. Index growth is accepted; a future compaction pass is the answer if size matters.

## 8. Benchmarks ("How changes are made" step 4)

This is a recall change, so the gates apply: no superseded fact injected; LongMemEval hit rate; abstention precision; paraphrase tests (at least 200, across models); exactly-once; cached output byte-identical to fresh output. The spec records that hiding chunks by folder and age is a form of ranking by origin, which INTENT lists as out of scope for ranking — the gate run is the check that this does not degrade recall.

**Backdating requirement (rev 2, Opus MINOR-1):** scratch brains are freshly indexed, so `MIN(run_at)` is about now and the filter never fires in a plain benchmark run. The benchmark fixture must backdate `ingest_runs.run_at` on a known share of documents (or set age 0 on one folder), and the gates run BOTH with the filter active and with it off, so the delta is measurable.

## 9. Surfacing: NONE in this PR (DECIDED, rev 4 — Opus delta MAJOR-1)

Three review rounds could not produce an honest signal at SQL level: hidden rows never reach Rust, so a relevance-weighted count needs their scores and defeats the filter; a scope-wide count is true on nearly every search and says nothing; a bare flag invites the caller to read "you missed a hit" when it means "this scope holds aged material". The spec therefore ships NO surfacing field. The response shape is byte-identical to today's. The operator who set the age knows aging is on. A relevance-honest signal (a second scoring pass over the aged subset only) is a possible follow-up and needs its own spec.

## 10. Open questions for the owner

- **OQ1 — the 90-day default — DECIDED (owner, 2026-11-13, option 1): no code default in CT.** The documented example config carries the 90-day value. Option 2 (a hard-coded default) was rejected FOR THIS REPO; the owner notes the hard-coded default will live in **curated-thoughts-integrations instead, handled by another agent** — out of scope here (see §12, CTI changes).
- **OQ2 — structural neighbors — DECIDED (owner, 2026-11-13, option 1): keep exempt.** `get_structural_neighbors` stays age-unfiltered: it is navigation, not recall, and aged notes stay findable by deliberate browsing. Search surfaces still filter. (Option 2, filtering every app surface, was rejected.)

## 11. Verified answers to the delta round's research requests (rev 4)

1. `ingest_runs.run_at` is `INTEGER NOT NULL DEFAULT (unixepoch())` — unix SECONDS; the §6 arithmetic is correct.
2. The workspace bundles SQLite via `libsqlite3-sys 0.30.1`, which bundles SQLite 3.46 — `unixepoch()` (needs ≥ 3.38) is available.
3. `search/mod.rs:145-308` contains no SQL `LIMIT`; both app commands delegate into the search module (§5.4).
4. The five shared-SQL consumer lines and the rusqlite feature sets were verified in rounds 1-3.

## 12. Out of scope

- Extracting facts from working-memory folders, or re-processing existing facts.
- Deleting chunks or documents by age.
- CTI-side changes (lessons/decisions deposited separately is a separate repo's work).
- Note-date ("how old is the note") aging. The investigation keeps it as the alternative if the owner rules against the index-age basis.
