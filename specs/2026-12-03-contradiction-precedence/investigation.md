# Investigation — CT #346 contradiction precedence + CT #328 Librarian applies supersessions

Date: 2026-12-03. Worktree: `/mnt/kv-work/ct-346-contradiction` (detached at dcc173f1 = origin/main tip). All cites are `file:line` in this worktree, read before writing.

**Headline finding — #328's premise is CONFIRMED, not stale.** Supersession deposits are created, ingested, and then deliberately left pending: no production code path applies them. `wisdom_deposit.rs:1516-1518`: "Kick: supersessions/ is `summarize` — the file ingests and drains with zero facts (V25 override). Librarian APPLICATION of the supersession is the follow-up reconcile spec (rule 4 mechanics); until then status stays pending." A test pins this: `wisdom_deposit.rs:1763-1772` (`status_supersession_lane_stays_pending_after_ingested_kick`). The only writers of `superseded_by` in the repo are test fixtures (`db/queue.rs:1950`, `db/queue.rs:2056`, `wisdom_match.rs:2206` — all inside `#[cfg(test)]` modules).

**Second headline finding.** Today's conflict handling does NOT match the owner's rule set at all: the synthesis *prompt* asks the model to resolve contradictions by proposing `fact_update` (an in-place body overwrite that leaves no supersession link and no history row), and a missing item decision silently reads as "rejected" downstream. Both are reshaped by this lane.

---

## 1. Current supersession machinery

### 1.1 Creation (deposits)

- MCP tool `wisdom_propose_supersession` (`mcp_server.rs:292-294`): "writes a supersession deposit under immutable-source-files/agents/supersessions/ with the supersedes token in frontmatter. The Active Librarian applies it automatically for agent-tier targets; human-tier targets become proposals a human resolves in the app." **That description is aspirational — no code implements either arm.**
- CLI surface: `ct wisdom propose-supersession` (`tools/src/bin/ct.rs:482-483`, dispatch at `:876-878` via `dispatch_wisdom_propose_supersession_awaiting_kick`).
- Lane constants: `wisdom_deposit.rs:17-23` (`SUPERSESSIONS_DIR`/`SUPERSESSIONS_PREFIX`). Deposits into the lane are refused for ordinary `wisdom_deposit` (`wisdom_deposit.rs:1040-1044`).
- File format: `render_supersession_file` (`wisdom_deposit.rs:239-259`) writes two H1s plus `- supersedes: \`{target}\``, `- deposited_at:`, `- reason:` bullets. The target token is a librarian source-ref token (`wisdom_deposit.rs:1395-1435` resolves brain id → token; legacy shapes refused, test `supersession_by_fact_id_rejects_legacy_source_ref_shapes` at `:2016`).
- Validation at write: exactly one target required (`wisdom_deposit.rs:1892+` test), archived targets refused (`:2281+`), symlinked lane components refused (`:2080+`).

### 1.2 Where they sit "pending"

- The supersessions folder has a folder-mode override `summarize:1` seeded in SQL (`db/connection.rs:779`), so ingest summarizes the file and drains to **zero facts** — comment at `db/connection.rs:755-757`: "standalone facts from supersession proposals (CodeRabbit finding 2)". Tested at `db/connection.rs:5788-5846`.
- `wisdom_deposit_status` forces the lane back to `pending` even after the kick reports `ingested`: `wisdom_deposit.rs:453-458` (`(Some((s,_,_)), _, _) if s == "ingested" && supersession_lane => "pending"`), with the honesty comment at `:450-452`.
- `wisdom_pending` lists deferred supersession deposits read-only (`mcp_server.rs:313-314`).

### 1.3 Who could apply them / why nobody does

- INTENT.md already assigns it: the Librarian's **Reconcile** job is "retire facts whose source is gone, flag inconsistencies, apply supersessions" (`INTENT.md:251-253`) — but `reconcile.rs` only reconciles `documents` rows against the filesystem (`reconcile.rs:1-10`); it never touches `llm_wiki_entries` supersession columns. **There is no reconcile engine for facts.**
- The commit path CAN express retirement: `commit_fact_archive` sets `deleted_at` (`db/commit.rs:2074`) — but INTENT rule 4 explicitly says "Superseded means the engine's `supersede`/`expire`; it never means `deleted_at`, which is the engine's forgotten state" (`INTENT.md:136-138`). So the archive path is the wrong verb for supersession.
- The read side is fully ready and waits for a writer: `superseded_by`/`superseded_at` hide facts from delivery the moment they are stamped (`wisdom_match.rs:851` — `SUPERSEDED_ARM_CLAUSE = "e.superseded_by IS NULL OR e.superseded_at > :now"`; eligibility at `:829-844`; future-stamped supersessions stay eligible, tested `two_stage.rs:572`).
- `curated_proposals.status` has a `'superseded'` value in its CHECK (`db/okf_ddl.rs:245-246`) but **no code path ever writes it** (grep for `'superseded'` writes in commit.rs/proposals_review.rs: zero hits) — dead vocabulary awaiting this lane.

### 1.4 Schema (temporal columns)

Defined in `db/okf_ddl.rs:45-49` (inside the OKF DDL block): `valid_from INTEGER, valid_to INTEGER, superseded_by TEXT, superseded_at INTEGER, prior_valid_to INTEGER`. Mirrored/derived in `db/connection.rs:1011-1014` (shape probe pairs `("valid_to","INTEGER")`, `("superseded_by","TEXT")`, `("superseded_at","INTEGER")`) and `:1462` (`prior_valid_to`). Drop/rebuild repair handles all five (`db/connection.rs:3352-3355`, `:3372-3375`). Index on `(entity_id, superseded_by)`: `db/okf_ddl.rs:327-330`. `prior_valid_to`/`derived_events` are migration-derived (`db/connection.rs:1454`, `:7948`).

Proposal schema: `curated_proposals` (`db/okf_ddl.rs:237-250`, statuses `pending|approved|rejected|partial|superseded`, `reject_reason`, `resolved_at`) and `curated_proposal_items` (`:252-262`, item_type CHECK `fact_add|fact_update|fact_archive|edge_add|task_add|summary_update`, item status `pending|accepted|rejected`, `edited_payload`). Legacy `wiki_pages` table still carries its own `pending_review|approved|rejected` CHECK (`db/schema.rs:56`, `:94`) — the review_shim path, not the main lane.

## 2. Contradiction/conflict detection today

There is **no deterministic conflict detector anywhere**. "Detection" lives entirely in model prompts; "decisions" happen only at commit time, mechanically:

- Synthesis prompt (summarize mode): "Contradictions with existing facts: propose fact_update or fact_archive+fact_add with reasoning (not in summarize mode)." (`librarian/synthesis.rs:722`, duplicated `:2240`; base-synthesize variant `:740` and `:2256`: "Do not modify ANCHOR TRUTH chunks; contradictions become fact_update or fact_archive proposals with reasoning.")
- Summarize user prompt: "WORKING CONTEXT — summarize patterns and flag contradictions only:" (`synthesis.rs:9488`, golden fixture). So in summarize mode a contradiction "flag" is prose in the summary; there is no structured conflict object.
- **What the model sees**: candidate entities, chunks `[C1]..[Cn]`, and rules above. **What fixed rules decide** (all downstream of the model's proposal choice, none of it contradiction-aware):
  - Anchor truth: proposals against `tier='fact'` entries are blocked in synthesis validation (prompt-level, `:740`), not in commit.
  - Dedupe, not conflict: `commit_fact_add` returns `Duplicate` on exact normalized-body match (`db/commit.rs:3266-3277` — "Normalized body exactly matches an existing fact on the same entity"); counted as `facts_duplicated`, item marked rejected.
  - Summary conflicts: `commit_summary_update` flags a conflict only when the entity was updated after the proposal was created (`db/commit.rs:2127` — `ctx.conflicts.push(item.id.clone())`; outcome enum `SummaryUpdateOutcome::{Applied, Conflict, SkippedSilent}` at `:2155-2160`). `ReviewOutcome::conflicts` surfaces these to the human (`db/proposals_review.rs:1-8`).
  - `walk_vault.rs`: zero conflict/contradiction mentions (grep verified). `two_stage.rs`: dedupe of identical vectors only (`two_stage.rs:251-253`), plus the flipped-supersession eligibility test (`:565-572`).
- Conclusion for the spec: rules 1–6 of CT #346 must be built as a **fixed post-proposal judge** (comparing a new statement against live candidates before/instead of `fact_update`'s blind overwrite); today the model both detects AND decides (via its choice of `fact_update` vs `fact_archive+fact_add`), which is exactly what owner rule (1) forbids.

## 3. Statement/fact model + proposal lifecycle

- Facts live in `llm_wiki_entries` (OKF DDL `db/okf_ddl.rs:20-60`); provenance tiers `user_stated|user_confirmed|librarian_inferred|immutable_document|...` (queue membership test `db/queue.rs:1905-1930`; out-of-vocab provenance counts as unverified, `:1916-1919`). `tier` CHECK `('fact','wisdom')|NULL` = anchor truth vs updatable (`db/schema.rs:345-367`). `okf_type` = statement kind (`wisdom_match.rs:432-434`), written from payload `kind` (`db/commit.rs:1722-1729`).
- Lifecycle: librarian synthesis creates `curated_proposals` with status `'pending'` (`db/proposals.rs:287`, `:306`). Human surfaces resolve via `resolve_proposal` (`db/commit.rs:3050`), CLI/MCP via `review_approve`/`review_reject` (`db/proposals_review.rs:119`, `:203`; reject stamps `status='rejected', resolved_at, reject_reason, reviewed_by` at `:316-321`).
- Acceptance writes facts: `resolve_proposal` computes provenance arms (`db/commit.rs:3089-3102`): Path B all-sources-attested → `user_stated`; human surface → `user_confirmed`; else `librarian_inferred`; `approved_at_agent_tier` marker at `:3121-3126`. Per-item loop at `db/commit.rs:3237+`: accepted → `status='accepted'` + `edited_payload` (`:3315-3323`); `fact_add` INSERT at `:1734-1755` (embeds before transaction, `:3140-3159`).
- **#423 gap, verified live**: `db/commit.rs:3238-3243` — `let Some(decision) = decisions_by_id.get(item.id.as_str()) else { ctx.rejected_count += 1; UPDATE ... SET status = 'rejected' ...; continue; }`. A caller that submits decisions for only some items silently converts omitted `fact_update` items into rejections (i.e., the old statement survives with no retirement and no report entry distinguishing "not decided" from "decided no").
- **Retirement linkage today: none.** `commit_fact_update` overwrites `title/body/tags/...` in place (`db/commit.rs:1973-1997`); the old body is gone from the DB (only the outbox payload of the *update* carries it transiently). `commit_fact_archive` soft-deletes via `deleted_at` (`:2074`) and purges edges (`:2084-2086`) — a *forgotten* state, not a supersession link. No writer sets `superseded_by`/`superseded_at`/`valid_to` in production. `wiki_graph.rs` has no supersession edge type; it only *reads* temporal state for neighbors (`wiki_graph.rs:1387-1389`, `:1470`).

## 4. Approval/signature surfaces

- Desktop (Tauri): `proposals_api.rs` — `list_proposals_cmd` (`:24`), `get_proposal_detail_cmd` (`:33`), `resolve_proposal_cmd` (`:42`, loads items, drops the DbState mutex to embed, `db/commit.rs:122`); legacy wiki-page shim `get_review_queue`/`approve_wiki_page`/`reject_wiki_page` (`proposals_api.rs:114`, `:126`, `:191`) routed through `db/review_shim.rs:199/247`.
- CLI/MCP: `ct proposals` (`tools/src/bin/ct.rs:71`), MCP `curated_proposals_list` (`mcp_server.rs:220-224`) and `curated_queue_list` (`:238-242` — "No mutation surface: confirm/deny live in the desktop app only").
- Reviewer identity: `reviewed_by` — `desktop-ui` for the app, `os_account()` for CLI (`db/proposals_review.rs:72`; INTENT.md:241-244). `MIGRATION_V21` adds the column (`db/schema.rs:449-465`); stamped only on human decisions (`db/commit.rs:2768-2774`, tests `:5013+`).
- Per-brain settings mechanics (reusable patterns):
  - `config.json` typed blocks with `#[serde(default)]` merge + persist: `BrainConfig` (`config/mod.rs:1610-1652`), `ConfirmationsConfig { enabled: bool }` default-true (`:1335-1338`, "True unless config.json explicitly sets confirmations.enabled=false" `:1246`), persisted back on write (`:2938-2939`).
  - `ingest.librarian_guidance`: brain-wide `default` + folder-prefix map with tie/diagnostic handling (`config/mod.rs:366-372`, `:470-485`) — the merged #343/#345/#406 pattern for per-path text settings.
  - `ingest.folder_tiers` / `folder_ontology` / `folder_ages` prefix maps (`config/mod.rs:533-566`) — the pattern for per-kind or per-folder strictness lists.
  - DB-side per-folder overrides: `folder_rules` table + `get_folder_mode` (`db/connection.rs:5829-5846`).
- Privacy Strict-mode precedent (`privacy/mod.rs:14-30`, `privacy/enforce.rs:3-10`): a three-value enum in config, plus pure `allows_*` predicate functions consumed at the gating sites, with truth-table unit tests. **Reusable**: the enum-in-config + predicate-module + gate-call-site shape. **New**: strict mode for #346 names statement kinds and signature state per fact (needs a DB-side signature/awaiting-signature list, not just a config enum), and must interplay with the confirmation queue rather than replace it.
- Nothing today blocks delivery of an unsigned statement over a signed one; the closest existing gate is provenance labeling (rule 10, `INTENT.md:200-210`) and `confirmations.enabled` which "turns the whole confirmation surface off" (`INTENT.md:207-208`).

## 5. Temporal/date machinery

- **Statement dates today are ingest-time only.** `commit_fact_add` binds `created_at, updated_at = ctx.now_ms` (`db/commit.rs:1734-1755`, `?10` twice); no source-given date, no `valid_from` write. `valid_from` exists in schema (`db/okf_ddl.rs:45`) but has no writer; reads treat NULL as "since ever" (`db/connection.rs:731`). OKF file writes never consult file mtimes: "File mtimes are NEVER consulted" (`okf/write.rs:10`) — `updated_at` frontmatter only (`:582-599`). Supersession deposit files carry `deposited_at` rendered from `now_ms()` (`wisdom_deposit.rs:246-252`). ⇒ Rule (2)'s "source-given date, else file date" has **no source-given-date extraction anywhere**; the spec must define one (frontmatter key on stated/ and supersession files) and note that "file date" is today effectively ingest time.
- Stamping/reading: `superseded_at`/`valid_to` are compared as epoch-ms against `:now` (`wisdom_match.rs:851`, `:888`); NULL `superseded_at` with non-NULL `superseded_by` counts as already in effect (`wisdom_match.rs:856-858`); future stamps stay eligible (`two_stage.rs:565-572`). The shared arm is derived, not duplicated, into the `superseded` label guard (`wisdom_match.rs:848-875`) and reused by the confirmation queue (`db/queue.rs:309-312`) and tools-sidecar queries (`tools/src/queries.rs:831-860`).
- **#413 risk is live in the SQL shape.** The columns are declared `INTEGER` (`db/okf_ddl.rs:46-48`) but SQLite is dynamically typed, and the arms use bare numeric comparison with **no `typeof` guard** (grep for `typeof` over valid_to/superseded arms: zero hits). A TEXT value in `valid_to`/`superseded_at` sorts after all numerics in SQLite, so `valid_to > :now` would be permanently true (never expires) and `superseded_at > :now` permanently true (supersession never takes effect). I found **no production writer that could insert TEXT** today (all binds are `i64` ms; unverified whether outbox/restore_sync or external JS-engine paths could ever land a string — the issue says "not re-verified", and this pass verified the arm side but not every exotic writer).

## 6. Report/reversal surfaces

- Activity/timeline: `db/events.rs` — `TimelineEvent`, `TimelineFilter`, `list_events` (`:12-39`); Tauri commands in `timeline_api.rs` (`:8-52`). Derived events column exists (`derived_events`, `db/connection.rs:1462`, `:7948`) — #424's provenance trail rides here.
- Agent-visible: MCP `curated_proposals_list` (`mcp_server.rs:220`), `curated_queue_list` (`:238`), `wisdom_pending` (`:313`), `wisdom_deposit_status` (`:274-276`).
- Human-visible: desktop review queue (`proposals_api.rs:114`), confirmation queue (queue membership `db/queue.rs:309-312+`).
- CLI: `ct status/search/recall/proposals/drift/trust/wiki ...` (`tools/src/bin/ct.rs:17-145`), `ct wisdom pending/status` (`:477`, `:501`); delivery log `tools/src/delivery_log.rs`; `ct drift` reports would-be changes dry (`reconcile.rs:29-32`).
- A "reversible contradiction report" has no dedicated surface today; the natural carriers are (a) `curated_proposals` rows in a new `conflict` shape surfaced through `curated_proposals_list`, and/or (b) `TimelineEvent` rows. Both keep rule (6)'s reversibility since nothing is deleted.

## 7. INTENT.md alignment

- **Rule 4** (`INTENT.md:130-141`), current text: "### 4. Old facts are superseded, not deleted, and only humans overrule humans — An agent retires a fact only by depositing a supersession file (`wisdom_propose_supersession`). If the old and new facts are both agent tier, the Librarian applies it automatically. If the old fact is human tier, it becomes a proposal that only a person can accept, in the app. Superseded means the engine's `supersede`/`expire`; it never means `deleted_at`, which is the engine's forgotten state." Note: the file's rule 4 already promises automatic Librarian application for agent-tier pairs — the code doesn't deliver it, and #346's owner ruling refines it (fixed precedence, correction notes, signatures). Also `INTENT.md:111` ("facts and superseded") and glossary `:58`, `:74`.
  - A spec must NOT contradict: supersession ≠ `deleted_at`; agents never overwrite human-tier facts directly.
- **Rule 2** (`INTENT.md:90-111`): human tier only via app-written attestations/confirmations; durable records `.attestations.jsonl`/`.confirmations.jsonl`. A correction-note signature mechanism must follow this pattern (app-written, durable record).
- **Rule 6** (`INTENT.md:156-163`): "The fast model judges; it never writes... It is optional: recall works without it." Directly answers the "fast judging model" question — a Jev pre-filter must be optional-off.
- **Rule 9** (`INTENT.md:191-198`): "Corrections are new supersession deposits." — the (3b) correction-note mechanism should reuse the supersession lane.
- **Rule 10** (`INTENT.md:200-210`): "human approval records accountability; it does not gate delivery. ... Corrections and supersession are the safety net." Strict mode's signature-before-delivery **tensions with rule 10's non-gating posture** — the spec must name this explicitly (owner already ruled strict mode exists, so the rule text likely needs the strict-mode carve-out noted, not silently contradicted).
- **Rule 11** (`INTENT.md:212+`): copies outside the brain sync via outbox — any retirement must write outbox rows consistently (`push_entries_outbox` in every commit arm, e.g. `db/commit.rs:2090-2102`).
- **Rule 13 / "How changes are made"** (`INTENT.md:286-296`): spec first under `specs/<name>/`, based on investigation reading real code; one PR for spec+plan+implementation; two independent AI reviews. Also owner rulings 2026-11-27 (`INTENT.md:297-311`): recall/injection changes must pass "no superseded fact is ever delivered" (`:299`); byte-identical-matcher waiver exists. Out of scope: "Deleting source files when a fact is retired" (`:284`), "Quietly ranking facts lower because of where they came from" (`:281-283`).

## 8. Test landscape

- In-file unit tests: `wisdom_deposit.rs:1763+` (lane stays pending — **will change** when application lands), `:1892+` (token/target validation — pinned, survives), `db/connection.rs:5788-5846` (folder-mode override — survives), `db/commit.rs` resolve tests (`:4455`, `:5013`, `:5063`, `:5090` double-resolve defence), `wisdom_match.rs` arm tests (`:4770-5010`, incl. `half_migrated_superseded_by_without_superseded_at_omits_the_arm` `:5006`), `two_stage.rs:572` (future supersession stays eligible), `db/queue.rs:1900-2110` (queue membership pins superseded/expired hiding).
- Integration (`tools/tests/`): `ct_proposals.rs` (17 test fns), `read_surface_eligibility.rs` and `ct_recall_eligibility.rs` (both reference supersession/resolve_proposal), `ct_wiki_forget.rs`, `ct_trust.rs`, `ct_wisdom_match.rs`, `cli_wisdom_two_stage.rs`, `shared_queries.rs`. Feature gates: temp-db/scratch-brain harness via `tools/tests/common/mod.rs` + `common/ct_age.rs`; test-utils style cfg gates appear as `#[cfg(test)]` modules in-crate (`db/test_support.rs`).
- Tests that **pin behavior this lane changes**: `status_supersession_lane_stays_pending_after_ingested_kick` (`wisdom_deposit.rs:1767`); any `ct_proposals.rs` expectations that omitted decisions are fine (see #423 fix); `db/queue.rs:1963-1967` (superseded hidden — survives, becomes reachable by production writes for the first time).

## 9. Open owner questions

1. **Strict mode vs high-audit mode.** The Aug-2026 owner directive (vault note) wants default auto-approve of clean facts + opt-in high-audit; CT #346 adds per-brain strict mode naming kinds needing signature. These could be one setting with levels, or two orthogonal settings. Recommended default: one `contradiction` config block with `mode: auto | strict`, plus `signature_kinds: [...]`; treat high-audit as an alias of strict until proven to mean something else.
2. **Whole-conflict test definition.** Rule (4) retires only on WHOLE conflict; single-clause conflicts keep both. Where is the line — normalized full-body equality? Owner-confirmed-identical subject? Recommended default: a conflict is whole iff the new statement asserts over the same entity AND its body, after normalization, makes the old body's central claim false or replaced (start conservative: near-verbatim contradiction pairs only; everything else goes to the report).
3. **Report location/retention.** Where does the reversible contradiction report live, and does it expire? Recommended default: DB `curated_proposals` rows of a new kind surfaced via `curated_proposals_list` + a `TimelineEvent` per decision; retain forever (append-only, rule 5/9 posture), UI filters by recency.
4. **Fast judging model.** Detect-only contradiction pre-screen by Jev, optional-off per rule 6? Recommended default: yes — a strictly advisory pre-filter that can only add candidates to the fixed judge's input, never decide; off unless `generation` is configured; every judgment logged per `INTENT.md:158-159`.
5. **Does #328's apply-supersessions ride in this PR or phase?** The machinery (read-side arms, folder-mode drain, pending status) is ready; only the application step + precedence judge are missing. Recommended default: same lane, phased commits — phase A applies agent-tier agent-tier supersessions through the fixed rules (fulfills rule 4 and #328), phase B adds correction notes + signatures (strict mode). One PR per INTENT.md:288-289, but the spec must scope both phases explicitly.
6. **(Addition) reviewed_by / signature identity for corrections given to an agent** — rule (3b) says the person signs from an in-app list; which identity stamp applies (`reviewed_by` today is `desktop-ui` or `os_account()`, `db/proposals_review.rs:72`)? Recommended default: reuse `reviewed_by` with a new value convention (`signature:<os_account>`) and store the signature event in the confirmations ledger family (`.confirmations.jsonl` precedent, `INTENT.md:98-100`).

## Cite spot-check table

| File | Line | Needle substring |
|---|---|---|
| src-tauri/src/wisdom_deposit.rs | 1516 | "Librarian APPLICATION of the supersession is" |
| src-tauri/src/wisdom_deposit.rs | 457 | `s == "ingested" && supersession_lane => "pending"` |
| src-tauri/src/db/commit.rs | 3238 | "decisions_by_id.get(item.id.as_str()) else" |
| src-tauri/src/db/commit.rs | 1973 | "SET title = ?1, body = ?2, tags = ?3" |
| src-tauri/src/db/commit.rs | 2074 | "SET deleted_at = ?1, updated_at = ?1, entity_id = ?3" |
| src-tauri/src/db/okf_ddl.rs | 246 | "CHECK(status IN ('pending','approved','rejected','partial','superseded'))" |
| src-tauri/src/db/okf_ddl.rs | 46 | "valid_to INTEGER," |
| src-tauri/src/wisdom_match.rs | 851 | "e.superseded_by IS NULL OR e.superseded_at > :now" |
| src-tauri/src/librarian/synthesis.rs | 722 | "Contradictions with existing facts: propose fact_update" |
| INTENT.md | 130 | "### 4. Old facts are superseded, not deleted" |
