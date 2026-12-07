# Kind-tagging of existing statements (Lane 5)

**Status:** Implemented (rev 3 — owner-approved 2026-12-06; rulings Q1–Q12 recorded verbatim in this section; thread msgs 1579135714791133305, 1579135812623278171, 1579135820512895188)
**Date:** 2026-12-06
**Issue:** none filed for Lane 5. The deferral record is Lane 2's out-of-scope line (`specs/2026-11-28-deposit-kind-guidance/spec.md:49`). Issue #451 records an off-lane divergence this spec uncovered (Q6).
**Base:** origin/main e78a7257 (INTENT charter revision, #448).

**Rev 3** folds the owner's rulings on all twelve questions (2026-12-06). Question numbers are the rev 2 numbers. Rev 2 folded three review cycles; its question map from rev 1 is Q1–Q10 → Q2, Q4, Q5, Q6, Q7, Q8, Q9, Q10, Q11, Q12, with Q1 and Q3 new in rev 2.

## How to read this draft

The owner ruled on Q1–Q12. Each ruling is quoted verbatim under "Owner decisions". The body states the settled design in the present tense. The one formerly-open branch — whether the Q6 edge fix can re-derive edges — was traced and CLOSED clear-edges-only; the trace results are recorded in the Errata, at the end of this file.

"L2-Q8" means Lane 2's settled question 8: a `fact_update` never fills or changes `okf_type`. It is not Lane 5's Q8.

## Problem

Lane 2 gave new deposits a `kind`. The existing brain has no way to get one.

1. A stored statement with `okf_type` NULL stays untyped. `ct recall` and `ct wisdom brief` return no `kind` for it, and the brief orders it last (`kind_tier` returns 3 for no kind, `src-tauri/src/wisdom_match.rs:357`).
2. A statement typed wrongly stays wrong. No production path rewrites an existing row's `okf_type`.
3. Facts the Librarian wrote before Lane 2 are all untyped. A comment in the sso9 migration records one brain with 1,436 of 2,420 live rows at NULL `okf_type` (`src-tauri/src/db/connection.rs:2087`). That is one brain at one date, not a measure of yours.

## Root cause (verified against e78a7257)

### `kind` ground truth

- `kind` is `llm_wiki_entries.okf_type` filtered through a fixed vocabulary. `KIND_VOCAB` is `rule`, `decision`, `lesson`, `trap` (`src-tauri/src/wisdom_match.rs:345`).
- `kind_for` (`src-tauri/src/wisdom_match.rs:349`) returns the value only when it is in `KIND_VOCAB`. NULL, `fact`, `handoff`, `session_recap`, unknown slugs and wrong case all give no kind. `kind_tier` is at `src-tauri/src/wisdom_match.rs:357`.
- Recall reads `okf_type` from entries only (`src-tauri/src/wisdom_match.rs:1153`, `:1259`). Nothing in CT reads a kind from `llm_wiki_tasks`.
- The column exists on both tables: `llm_wiki_entries.okf_type` (`src-tauri/src/db/okf_ddl.rs:31`) and `llm_wiki_tasks.okf_type` (`src-tauri/src/db/okf_ddl.rs:110`). Lane 2 cites `src-tauri/src/okf_ddl.rs:31`; that directory is wrong, the file lives under `db/`.
- **No schema work is needed.** The column is engine-managed and already present. This spec adds no column and no migration.

### Absence: nothing retypes an existing row

- Every `SET okf_type` outside tests is one of two. The sso9 migration rewrites old type slugs to new ones in one pass (`src-tauri/src/db/connection.rs:2468-2476`). The frontend ontology reset NULLs `okf_type` per entity (`src/lib/wiki.ts:97-111`, the `UPDATE` statements at `:100` and `:104`). Neither assigns a kind.
- `commit_fact_add` binds `okf_type` from the payload `kind` on INSERT only (`src-tauri/src/db/commit.rs:1891-1917`). Parity between column and outbox payload is test-pinned (`src-tauri/src/db/commit.rs:4378-4447`).
- `fact_update` never fills or changes `okf_type`. This is settled and test-pinned (`src-tauri/src/db/commit.rs:4531-4564`, doc comment "(settled)"). When the body changes, the update lands on a NEW row that copies the old kind (`src-tauri/src/db/commit.rs:4549-4551`).
- The MCP registry has 19 `name =` entries (`src-tauri/src/mcp_server.rs:19-349`). None retypes a row. The write-capable ones, `wisdom_deposit` and `wisdom_propose_supersession`, end in a deposit file, not a row write (`src-tauri/src/tool_dispatch.rs:1688-1702`). The `ct` CLI has no kind verb. `ct wisdom deposit --kind` covers new deposits only (`tools/src/bin/ct.rs:471-474`).
- The Tauri app has two generic SQL commands, `wiki_exec` and `wiki_run` (`src-tauri/src/lib.rs:3589`, `:3606`). They run caller-supplied SQL with no outbox push and no audit row. The webview uses them. They are not an agent surface and not a tagging design.

### The engine's own `okf_type` operation

The engine package (`@equationalapplications/core-llm-wiki` 9.18.0) exposes exactly one `okf_type` write, `updateOkfType(id, entityId, okfType, tx)`. Its doc comment reads "Sets okf_type only when currently NULL — additive by construction" (`dist/testing-CI0n5qQk.d.ts:2483-2487`). Its SQL is `UPDATE <prefix>entries SET okf_type = ? WHERE id = ? AND entity_id = ? AND okf_type IS NULL AND deleted_at IS NULL` (`dist/index.js:4646-4650`). The engine has no operation that retypes a non-NULL row or clears one. The statement shown sets `okf_type` only; whether the caller's transaction bumps `updated_at` or pushes an outbox row is not traced here.

The engine is TypeScript, loaded by the webview (`src/lib/wiki.ts:129-175`). The `ct` CLI is a Rust binary and has no route to it. CT's Rust side writes engine tables directly today (`src-tauri/src/db/commit.rs:1901-1925`).

### Who the Librarian is at runtime

- The Librarian is an LLM synthesis pass. It runs from the desktop pipeline worker, `ct watch`, or `ct librarian run` (`tools/src/bin/ct.rs:359`; `src-tauri/src/mcp_server.rs:311` names the same hosts).
- It writes brain facts only by committing proposal items. The item types are fixed by a CHECK: `fact_add`, `fact_update`, `fact_archive`, `edge_add`, `task_add`, `summary_update` (`src-tauri/src/db/okf_ddl.rs:255-256`). The commit dispatch matches the same list (`src-tauri/src/db/commit.rs:3761-3776`). No item type retypes a row. A Librarian-driven retag would need a new item type, so a new CHECK list, which is schema work.
- The engine already has an LLM typer. `runOntologyBackfill(entity, { classifier: "llm" })` fills `okf_type IS NULL` rows when the app switches ontology manifest (`src/lib/wiki.ts:76-80`, `:156-173`). The `schema-software-org` manifest declares `rule`, `decision`, `lesson` and `trap` as the four statement kinds (`src-tauri/src/db/vendored/schema-software-org-9.18.0.manifest.json:70-88`). So one engine path can already write a kind-vocabulary slug into NULL rows. It runs only from the app, only on a manifest switch.

### Prior art for a retro-update of one column

`ct wisdom areas rename` is the one existing verb that rewrites a column on stored facts.

- Dry run by default; `--yes` executes (the `Rename` variant at `tools/src/bin/ct.rs:624`, its dispatch arm at `:1263`, the runner at `tools/src/cmds.rs:2716`). `AreasCmd` is the enum that holds it (`tools/src/bin/ct.rs:621`).
- One `BEGIN IMMEDIATE` transaction holds capture, UPDATE, outbox and audit (`src-tauri/src/db/areas_rename.rs:52-66`, `:108`).
- The UPDATE binds the captured ids. A changed-row count that differs from the captured count aborts and rolls back (`src-tauri/src/db/areas_rename.rs:209-233`). Zero matching rows is a refusal, not a success (`src-tauri/src/db/areas_rename.rs:173-179`).
- `updated_at` is bumped to `max(local clock, max stored + 1)`, so a skewed clock never lowers the ordering token (`src-tauri/src/db/areas_rename.rs:192-207`).
- Each changed row gets one full-row outbox `Update` built by `wiki_fact_outbox_payload` (`src-tauri/src/db/areas_rename.rs:235-294`, `src-tauri/src/db/commit.rs:1364-1418`). The `Update` verb already exists (`src-tauri/src/db/outbox_format.rs:17-21`).
- One `curated_agent_log` row records the actor from `os_account()` in the same transaction, with the hub id as its `target` argument (`src-tauri/src/db/areas_rename.rs:297-315`, the `Some(hub_id)` at `:310`; helper at `src-tauri/src/db/commit.rs:90-105`). A failed audit insert rolls the rename back.
- Its INTENT rule 1 reconciliation rests on three claims: `area` is metadata, not fact content; the command is owner-invoked; the actor is audited (`specs/2026-11-14-areas/spec.md:135`, point 5). The Q1 ruling applies the metadata reading to `kind`.

### Row liveness

`llm_wiki_entries` rows exist in three deleted-or-hidden states, and two further states take a live-looking row out of recall.

| State | How it looks | Source |
|---|---|---|
| Soft-deleted | `deleted_at` set, `updated_at` set, `entity_id` rekeyed to the survivor, outbox `Delete` pushed | `src-tauri/src/db/commit.rs:2427-2433` |
| Hard-deleted | row absent, outbox `Delete` pushed | `src-tauri/src/db/wiki_forget.rs:20-24` |
| Forgotten-event | `deleted_at` NULL, but a backing event has `forgotten_at` set and no backing event is live | `src-tauri/src/wisdom_match.rs:961-968` |
| Superseded in effect | `superseded_by` set and `superseded_at` not in the future | `src-tauri/src/wisdom_match.rs:883-884` |
| Expired | `valid_to` set and not after now | `src-tauri/src/wisdom_match.rs:931-936` |

The shared recall predicate is three temporal arms, in order: superseded, `valid_to`, forgotten (`temporal_arms_sql`, `src-tauri/src/wisdom_match.rs:926-941`). The forgotten arm keeps four row classes visible even when a forgotten event exists: `source_type = 'user_stated'`, the entity root row (`id = entity_id`), rows with a `tier_*` id, and rows under a `tier_*` entity (`src-tauri/src/wisdom_match.rs:961-964`). `entry_not_forgotten_arm_for` builds that arm for any alias (`src-tauri/src/wisdom_match.rs:984-1017`). The empty return on shapes without the forgotten columns is in `forgotten_entry_arm` (`src-tauri/src/wisdom_match.rs:950-951`).

The arm's carve-outs mean it cannot serve as the retag's forgotten test: it would admit a forgotten `user_stated` row. The Q7 ruling refuses every forgotten row.

### Sync reality

- CT implements the outbox writer only. The sink-side apply and ordering are an assumption CT does not implement (`specs/2026-11-14-areas/spec.md:94`, `:136`).
- Bundle import is a plain INSERT that binds `okf_type` (`src-tauri/src/db/bundle_apply.rs:498-518`, outbox payload at `:549`). In Merge mode a fact id that already exists is skipped and counted (`src-tauri/src/db/bundle_apply.rs:448-452`). A bundle therefore never carries a retag onto a row the receiving machine already holds.
- The webview's ontology reset (`src/lib/wiki.ts:97-111`) goes through `wiki_run`. It pushes no outbox row and bumps no `updated_at`. After a manifest switch the local machine loses `okf_type` while its peers keep it.

### Threat model

An agent under the same OS user can write the brain database directly. INTENT rule 13 forbids it, and no local gate can stop it. For the same reason, "owner-invoked" is a convention, not a control: any agent that can run `ct` can run any `ct` verb. A CLI verb's only control is the after-the-fact audit row. So the design question is what a forged retag costs and what it leaves behind. `curated_agent_log` is machine-local by design (`specs/2026-11-14-areas/spec.md:135`). A peer machine sees the outbox `Update` and the bumped `updated_at`, not the audit row.

## Scope

Settled by the record and the rulings:

1. The work exists as Lane 5. Lane 2's out-of-scope line reads, verbatim: "Out of scope: Librarian kind-tagging of existing or untyped statements (Lane 5)." (`specs/2026-11-28-deposit-kind-guidance/spec.md:49`).
2. This lane delivers explicit, operator-supplied tagging (Q10). Librarian LLM auto-tagging, the work the deferral line names, stays deferred as owned backlog (Q10 ruling).
3. The kind is the `okf_type` slug, filtered through `KIND_VOCAB`. A new column is out (`specs/engine-9x-adoption/spec.md:74`, cited by Lane 2).
4. L2-Q8 stays closed and test-pinned (Q12).
5. No schema change, no migration.

## Proposed change

### A. One new verb

A new `ct wisdom kind set` command joins the `Wisdom` group in `tools/src/bin/ct.rs`, beside `AreasCmd` (`tools/src/bin/ct.rs:621`) (Q2). It shares `areas rename`'s shape. The MCP registry and the Tauri command list gain nothing.

The command takes:

- `--id <fact_id>`, repeatable: the rows to tag. At most 50 per run. No filter or wildcard selector (Q11).
- `--kind <rule|decision|lesson|trap>`: the new kind, validated against `KIND_VOCAB` before any database read.
- `--clear`: sets the kind back to NULL (Q8). `--kind` and `--clear` are mutually exclusive.
- `--yes`: executes. Without it the command prints a dry-run preview and writes nothing (Q2).
- `--json`: prints the report.

### B. Write path

The verb runs one `BEGIN IMMEDIATE` transaction, following `areas_rename` (`src-tauri/src/db/areas_rename.rs:60-66`). Inside it:

1. It captures the given ids and classifies each against the eligibility rule in section C: **eligible**, **unchanged** (already holds the target `okf_type`, or is already NULL under `--clear`), or **refused** with a reason.
2. Under `--yes`, any refused id refuses the **whole run** and nothing is written (Q8). The report lists every refused id with its reason. This is `areas_rename`'s all-or-nothing posture (`src-tauri/src/db/areas_rename.rs:227-233`). The dry run prints the same classification.
3. Unchanged ids are reported as "unchanged" and skipped. They get no `updated_at` bump, no outbox `Update` and no audit entry. If every id is unchanged the verb writes nothing.
4. For the eligible ids it runs `UPDATE llm_wiki_entries SET okf_type = ?, updated_at = ? WHERE id IN (captured)` and aborts if the changed-row count differs from the captured count.
5. It sets `updated_at` to `max(local clock, max stored + 1)` over the captured rows (Q5).
6. It re-selects the changed rows and pushes one full-row outbox `Update` per row through `wiki_fact_outbox_payload` and `push_entries_outbox` (Q5). The payload carries the new `okf_type`, so column and payload agree, as Lane 2 requires for deposits (`src-tauri/src/db/commit.rs:4378-4447`). The verb copies each row's stored `last_accessed_at` and `access_count` into the payload, overwriting the builder's hard-coded null and 0 (`src-tauri/src/db/commit.rs:1414-1415`). The override sits at the retag call site. The shared builder is not changed, so `areas rename` keeps its current payload.
7. It writes one `curated_agent_log` row (section D).

The write is a CT-side `UPDATE` for set (`NULL → kind`), retype (`kind → kind`) and clear (`kind → NULL`), bounded to `KIND_VOCAB` (Q3). A refused, forgotten or unchanged row never gets an outbox row.

`source_type`, `confidence`, `body`, `tags`, `source_ref`, `last_verified_*` and `lifecycle_status` are not touched (Q4).

### C. Eligibility rule

A row is taggable when all of these hold (Q7):

1. **C1.** It is in `llm_wiki_entries`. Tasks are out.
2. **C2.** `deleted_at IS NULL`.
3. **C3.** It is not superseded in effect and not expired. The verb binds the superseded arm and the `valid_to` arm from the shared arm text (`SUPERSEDED_ARM_CLAUSE`, `src-tauri/src/wisdom_match.rs:883-884`; the `valid_to` arm, `:931-936`), and never copies it. Both arms bind `:now`.
4. **C4.** It is not a forgotten-event row. There is no carve-out. A row with a forgotten backing event and no live backing event is refused, whatever its `source_type`. The verb cannot bind the forgotten arm as written, because the arm's carve-outs admit `user_stated`, entity-root and `tier_*` rows (`src-tauri/src/wisdom_match.rs:961-964`). The plan builds the refusal from the arm's two event subqueries alone (`:965-968`) and pins it by test.
5. **C5.** Its current `okf_type` is NULL or already in `KIND_VOCAB`. A row holding any other slug (an ontology type, `fact`, `handoff`) is refused and listed.
6. **C6.** `id <> entity_id AND id NOT GLOB 'tier_*' AND entity_id NOT GLOB 'tier_*'`. Structural containers stay untaggable.

Live `user_stated` and `user_confirmed` rows pass C1–C6. Their `source_type` is preserved (Q4).

On a database shape that lacks a column behind one of these arms, that arm drops, as `temporal_arms_sql` drops it for recall (`src-tauri/src/wisdom_match.rs:926-941`). A shape without the forgotten columns has no forgotten rows to refuse.

### D. Provenance and audit

- `source_type` is not changed (Q4). It is the trust tier of the row's content (`PROVENANCE_VOCAB`, `src-tauri/src/wisdom_match.rs:51-57`). Attestations and confirmations are not touched. CONTRIBUTING §Mechanics by rule, Rule 2, says no CLI path may stamp `user_confirmed`, and INTENT rule 5 says a machine never raises the tier of a row it received.
- The audit is one `curated_agent_log` row in the same transaction through `log_agent_access_checked_with_summary` (`src-tauri/src/db/commit.rs:90`). Client `ct-cli`, tool `wisdom_kind_set`, operation `write`. The `target` argument is `None`: a run can span several entities, and `areas_rename` could pass one hub id (`src-tauri/src/db/areas_rename.rs:310`) only because it has one. The per-id detail lives in the summary.
- Summary JSON: `{by, to, rows, from}`. `by` is `os_account()`. `from` is a map of fact id to its old `okf_type` (a slug or null). The summary holds ids and slugs, never fact text. The map keeps every previous value recoverable from the audit row, so a wrong run can be put back by hand.
- A failed insert rolls the whole write back. No vault file is written.

### E. Frontend ontology reset

`clearTierTypedData` (`src/lib/wiki.ts:97-111`) changes its two `UPDATE` statements to skip rows whose `okf_type` is in the kind vocabulary (Q6). Rows with any other slug are cleared as today. The TypeScript side holds the four slugs in one shared constant, and a test pins it equal to Rust's `KIND_VOCAB`.

Edges follow the Q6 ruling:

- **Re-derive branch.** Re-deriving the kept rows' edges is conditional on the plan's trace. If the plan finds an existing engine call that is deterministic, local and non-LLM, the reset calls it after the backfill for the kept rows.
- **Fallback.** If the trace finds no such call, the edge `DELETE` at `src/lib/wiki.ts:107-110` stays unconditional, so no edge outlives the new manifest. Restoring the kept rows' edges is left to issue #451. Lane 5 does not build it.
- **Reading.** This spec reads "clear-edges-only" in the ruling as keeping today's unconditional `DELETE`, because the ruling leaves restoration to #451. It does not read it as a selective delete for cleared rows only.

The plan records the trace result (recorded in Errata). The result selects the branch and nothing else in this section changes.

This departs from the engine's reset intent, which clears every classification so none outlives a manifest that no longer declares it (`src/lib/wiki.ts:85-96`). The Q3 ruling approves the CT-side divergence for the verb. Section E's keep-kinds skip is the Q6 ruling.

### F. Supersession

`wisdom_propose_supersession` gains no `kind` parameter (Q9). A correction reaches the brain as `fact_update`, or as `fact_archive` plus `fact_add` (`src-tauri/src/librarian/synthesis.rs:768`). A `fact_update` keeps the old kind (L2-Q8). A `fact_add` takes a kind only from its deposit, and supersession deposits carry none (Lane 2 §A.7). Section A's verb repairs the resulting row when needed. The plan must trace which of the two paths a supersession takes before it relies on this.

### G. Scope guards

- The operator supplies the kind. No model proposes or chooses a kind in this lane (Q10).
- No MCP tool and no Tauri command is added (Q2).
- The fast model never decides or writes a kind (INTENT rule 6).

## Owner decisions

The owner ruled on all twelve questions on 2026-12-06. The rulings are quoted verbatim. The grounds under each ruling are the drafter's and are kept for the record.

| # | Question | Status |
|---|----------|--------|
| Q1 | Under INTENT rule 1, is a retro-tag "changing a fact", or metadata maintenance? | Ruled |
| Q2 | Which surface writes a retag? | Ruled |
| Q3 | Rule 12: how does the write relate to the engine's `updateOkfType`? | Ruled |
| Q4 | What marks a retag, and is there an agent-versus-human tier? | Ruled |
| Q5 | Live-row UPDATE only, or UPDATE plus an outbox event? Peer usage fields? | Ruled |
| Q6 | Does the ontology reset keep retags, and what happens to their edges? | Ruled; one branch conditional on the plan's trace |
| Q7 | Which rows are taggable? | Ruled |
| Q8 | Can a kind be cleared? Does a failed id sink the run? | Ruled |
| Q9 | Does `wisdom_propose_supersession` gain `kind` now? | Ruled |
| Q10 | Who picks the kind? | Ruled |
| Q11 | How are targets selected, and how many per run? | Ruled |
| Q12 | Reopen L2-Q8? | Ruled |

### Q1 — the INTENT rule 1 reading

**RULING (owner, 2026-12-06, msg 1579135714791133305):** "Metadata maintenance (like `ct areas rename` and `ct heal`), not changing a fact under Rule 1. Setting/retyping/clearing `okf_type` within `KIND_VOCAB` alters brief classification/drop-order metadata without touching statement text, source citations, lifecycle state, or human/agent trust. Record this ruling explicitly."

Grounds:

- INTENT rule 1: "No agent tool may add, change, approve or archive facts in the brain." CONTRIBUTING §Mechanics by rule, Rule 1, names the MCP connection and the `ct` CLI as the agent tools.
- The `areas rename` precedent rests on "metadata, not fact content" (`specs/2026-11-14-areas/spec.md:135`). The ruling applies the same reading to `kind`. `kind` also reorders the brief through `kind_tier` (`src-tauri/src/wisdom_match.rs:357`); the ruling counts that as brief classification and drop-order metadata.
- "Owner-invoked" is not a control. Same-user agents can run any `ct` verb (Threat model). The control is the audit row (Q4). The ruling does not change that.

### Q2 — write surfaces

**RULING (owner, 2026-12-06, msg 1579135812623278171):** "Approved (default) — CLI only (`ct wisdom kind set`), never MCP, dry-run by default (`--yes` required to commit), audited in-transaction."

Grounds:

- **Surface map (from registry and dispatch code, not comments).** MCP: none retypes a row (`src-tauri/src/mcp_server.rs:19-349`, `src-tauri/src/tool_dispatch.rs:1648-1702`). CLI: `ct wisdom areas rename` is the only column rewrite (dispatch arm `tools/src/bin/ct.rs:1263`). App: `wiki_exec` and `wiki_run` run raw SQL for the webview with no audit (`src-tauri/src/lib.rs:3589`, `:3606`).
- It is the smallest surface with a shipped precedent.

### Q3 — rule 12 and the engine's `updateOkfType`

**RULING (owner, 2026-12-06, msg 1579135812623278171):** "Approved (default) — CT-side `UPDATE` for set (`NULL → kind`), retype (`kind → kind`), and `--clear` (`kind → NULL`), strictly bounded to `KIND_VOCAB`. (Coordination note: a sibling PR is reorganizing `INTENT.md` + `CONTRIBUTING.md`, placing engine-verb exceptions under `CONTRIBUTING.md` §Mechanics by rule → Rule 12 alongside `#346 D3` rather than benchmark `§Standing exceptions` — align placement cleanly on rebase.)"

Grounds:

- CONTRIBUTING Rule 12: "The Rust side writes the engine's tables only with the engine's own states and verbs, and goes through the engine wherever the engine exposes the operation." (`CONTRIBUTING.md:231-234`).
- The engine exposes `updateOkfType` for NULL→typed only (Root cause). It has no retype or clear. The CLI is Rust and cannot call the TypeScript engine. The ruling approves a CT-side `UPDATE` for all three operations.
- **Placement of the exception record.** Per the owner's coordination note, the record of this engine-verb divergence goes under `CONTRIBUTING.md` §Mechanics by rule → Rule 12, alongside `#346 D3`. It does not go under §Standing exceptions (`CONTRIBUTING.md:68`), per the ruling. A sibling PR is reorganizing `INTENT.md` and `CONTRIBUTING.md`. The implementing PR aligns the placement on rebase.
- The keep-kinds skip in section E is a second divergence from the engine's reset intent. It is the Q6 ruling.

### Q4 — provenance

**RULING (owner, 2026-12-06, msg 1579135812623278171):** "Approved (default) — never touch `source_type`, attestations, or confirmations; log one `curated_agent_log` row in-transaction."

Grounds:

- A retag has no deposit bytes to derive a `source_type` from. The `librarian_inferred` / `user_confirmed` pairing marks who vouched for the **content** (`src-tauri/src/wisdom_match.rs:51-57`).
- Writing either value on a retag would change recall provenance output and the human-trust display. CONTRIBUTING Rule 2 says no CLI path may stamp `user_confirmed`. INTENT rule 5 says a machine never raises a received fact's tier.
- No sibling column on `llm_wiki_entries` records who set the kind, and adding one is schema work this spec rules out. `last_verified_by` means verification, so overloading it is wrong.
- The audit row carries the record. It is machine-local. A peer sees the new `okf_type` and `updated_at`, never who set it.

### Q5 — sync vehicle and peer usage fields

**RULING (owner, 2026-12-06, msg 1579135812623278171):** "Approved (default) — in-transaction `UPDATE` + full-row outbox `Update` per changed row, skew-safe `updated_at` bump, preserving stored `last_accessed_at` and `access_count`."

Grounds:

- A live-row UPDATE alone leaves every peer untyped. Bundles do not help: Merge skips an id the peer already holds (`src-tauri/src/db/bundle_apply.rs:448-452`).
- No new outbox verb is needed. `OutboxOperation::Update` exists (`src-tauri/src/db/outbox_format.rs:17-21`) and `areas rename` pushes full-row `Update` rows (`src-tauri/src/db/areas_rename.rs:286-293`).
- Whether a peer's older untyped row re-loses the kind depends on the sink ordering by `updated_at`. CT cannot test that, because it has no inbound applier. This spec states it as an assumption about the sink, as the areas spec does. The skew-safe bump (`src-tauri/src/db/areas_rename.rs:192-207`) is the part CT controls.
- The builder hard-codes `last_accessed_at` null and `access_count` 0 (`src-tauri/src/db/commit.rs:1414-1415`). The ruling preserves the stored values instead.
- Lane 2's parity rule still binds: column and outbox payload carry the same `okf_type`.

### Q6 — frontend ontology reset

**RULING (owner, 2026-12-06, msg 1579135820512895188):** "Skip `KIND_VOCAB` slugs; for edges, re-derive kept rows' edges ONLY if plan-step tracing finds an existing deterministic, local (non-LLM) engine call — otherwise clear-edges-only (no manifest violations) and leave edge restoration to #451 so Lane 5 stays tightly scoped."

Grounds:

- `clearTierTypedData` NULLs every non-NULL `okf_type` on entries and tasks for an entity, then deletes **all** edges for that entity (`src/lib/wiki.ts:97-111`, edges at `:107-110`). It runs on every manifest switch (`src/lib/wiki.ts:150-152`). The backfill then scans only `okf_type IS NULL` rows (`src/lib/wiki.ts:76-80`, `:156-158`).
- Today a manifest switch wipes **Lane 2 deposit kinds as well as any retag**, and does it locally only (`wiki_run` has no outbox). Peers keep their kinds; this machine loses them. This gap predates Lane 5.
- The reset's stated reason is that stale types must not outlive a manifest that no longer declares them (`src/lib/wiki.ts:90-94`). That holds for ontology slugs. It does not hold for the four kinds: `kind_for` filters through `KIND_VOCAB` (`src-tauri/src/wisdom_match.rs:349`) and recall never consults the manifest. The reset has no undo, because the engine has no snapshot API (`src/lib/wiki.ts:182-189`).
- **Full cost of skipping kind slugs under the fallback.** The edge `DELETE` is unconditional, and the backfill never revisits a typed row. After a switch away and back, every kept kind-typed row (Lane 2 deposits, engine-backfilled kinds, and retags) ends with **no edges**. The rollback path in the catch block reclassifies from the just-cleared state by backfill, so it does not restore them either (`src/lib/wiki.ts:182-189`). Kept rows are typed and edgeless. The ruling accepts this for Lane 5 and leaves restoration to #451.
- Under a manifest that does not declare the four slugs, a row keeps a type the manifest does not know.
- Under `schema-software-org` the engine backfill may type NULL rows with kind-vocabulary slugs on its own (manifest `:70-88`). A row an operator cleared (Q8) can be refilled by that path. This spec does not stop it.
- **Off-lane divergence.** Tracing this reset surfaced a divergence between the app's reset and the engine's intent that is not Lane 5's to fix. It is filed as issue #451. This spec takes only the keep-kinds decision.
- **Formerly-open branch (traced, closed).** Whether an existing deterministic, local, non-LLM engine call can re-derive edges was traced by the plan; the result was NO such call — the clear-edges-only branch was selected (recorded in the Errata, at the end of this file).

### Q7 — eligibility

**RULING (owner, 2026-12-06, msg 1579135820512895188):** "Live entries only (`deleted_at IS NULL`, active/non-superseded/non-expired), current kind `NULL` or in `KIND_VOCAB`, tasks and structural containers excluded. No carve-out for forgotten (`deleted_at IS NOT NULL`) rows — forgotten rows are refused and never emit outbox updates (live `user_stated` / `user_confirmed` rows are eligible, with `source_type` preserved per Q4)."

Grounds:

- **Entries or tasks.** Recall and the brief read kind from entries only (`src-tauri/src/wisdom_match.rs:1153`). Tasks have the column (`src-tauri/src/db/okf_ddl.rs:110`) but no kind consumer. The sso9 migration retyped both tables because it moved ontology types, not kinds (`src-tauri/src/db/connection.rs:2468-2476`).
- **Forgotten rows.** The ruling's parenthetical writes forgotten as `deleted_at IS NOT NULL`. In the tree, soft-deleted rows carry `deleted_at` (C2) and forgotten-event rows have `deleted_at` NULL with a forgotten backing event (C4). The spec refuses both, so the ruling's intent holds under either reading. Soft-deleted rows are tombstones the peers were already told to delete (`src-tauri/src/db/commit.rs:2427-2433`).
- **Active, non-superseded, non-expired.** These are C3, taken from the shared superseded and `valid_to` arms (`src-tauri/src/wisdom_match.rs:883-884`, `:931-936`).
- **Structural containers.** C6 refuses the entity root, `tier_*` ids and `tier_*` entities. They are containers, not statements.
- **Other slugs.** `okf_type` is shared with the engine ontology (INTENT rule 12). Overwriting `Person` or `handoff` with `rule` destroys an engine classification (C5).

### Q8 — clear, and partial runs

**RULING (owner, 2026-12-06, msg 1579135820512895188):** "Approved (default) — `--clear` back to `NULL` on `KIND_VOCAB` slugs only; all-or-nothing batch refusal if any `--id` fails validation."

Grounds:

- `--clear` sets NULL on a row whose kind is in `KIND_VOCAB`, with the same audit and outbox as a retag, `to` null. It refuses a row holding any other slug.
- Under `--yes`, one refused id refuses the run. This is `areas_rename`'s posture: it commits all captured rows or none (`src-tauri/src/db/areas_rename.rs:227-233`). A typo in one id blocks the others. The dry run shows the whole classification first.
- A NULL row is open to the engine backfill after a manifest switch (Q6).

### Q9 — supersession-kind linkage

**RULING (owner, 2026-12-06, msg 1579135820512895188):** "No — keep deferred."

Grounds:

- Lane 2 deferred it to this lane (`specs/2026-11-28-deposit-kind-guidance/spec.md:61`). A supersession is a deposit under `agents/supersessions/` (`src-tauri/src/wisdom_deposit.rs:1549-1600`). The Librarian turns corrections into `fact_update` or `fact_archive` plus `fact_add` (`src-tauri/src/librarian/synthesis.rs:768`).
- Under L2-Q8 a kind on a `fact_update` is lost with no signal.
- The replacement row copies the old kind on the update path (`src-tauri/src/db/commit.rs:4549-4551`). The retag verb fixes the new row.

### Q10 — who decides the kind

**RULING (owner, 2026-12-06, msg 1579135820512895188):** "Approved (default) — explicit operator-supplied kind per run; Librarian LLM auto-tagging stays deferred as owned backlog."

Grounds:

- The deferral line says "Librarian kind-tagging" (`specs/2026-11-28-deposit-kind-guidance/spec.md:49`). Lane 2 rejected "the model chooses the kind" for itself and left it open for Lane 5 (same spec, Rejected alternatives).
- A Librarian proposal needs a new item type, so a CHECK change on `curated_proposal_items` (`src-tauri/src/db/okf_ddl.rs:255`), a commit arm, and a recall-effect benchmark like Lane 2's. That is schema work, and the ruling defers it.
- INTENT rule 6 bars only the fast model, not the Librarian LLM. The deferral is a scope call, not a rule bar.
- The engine already types NULL rows with an LLM on a manifest switch (Root cause).

### Q11 — selection and cap

**RULING (owner, 2026-12-06, msg 1579135820512895188):** "Approved (default) — explicit `--id` list, max 50 per run, no filter/wildcard selector."

Grounds:

- Explicit ids come from `ct recall` and `ct wisdom brief`, which already return fact ids and kinds.
- A filter such as "all untyped rows in entity X" with one `--kind` would stamp one kind on many rows.
- The cap bounds one transaction and one audit summary.

### Q12 — reopen L2-Q8

**RULING (owner, 2026-12-06, msg 1579135820512895188):** "No — keep closed and test-pinned."

Grounds:

- L2-Q8 is settled and test-pinned (`src-tauri/src/db/commit.rs:4531-4564`). A `fact_update` that filled a NULL kind would cover only rows a new deposit happens to touch, not the existing corpus.

## Test plan

1. **Door** (Q2, Q11). `--kind` outside `KIND_VOCAB` fails before any database read. `--kind` with `--clear` is refused. More than 50 ids are refused.
2. **Dry run** (Q2). Without `--yes` the database is byte-unchanged, including `curated_agent_log` and the outbox. The preview prints the eligible, unchanged and refused classification. A too-old brain bails with an upgrade hint and does not migrate, as `areas rename` does.
3. **Retag a NULL row** (Q7). The row ends with `okf_type = 'rule'`. `ct recall` and `ct wisdom brief` return `kind: rule`, and the brief places it at tier 0.
4. **Change a wrong kind** (Q7). `lesson` → `trap`.
5. **Untouched columns** (Q4). `source_type`, `confidence`, `body`, `tags`, `source_ref` and `lifecycle_status` are equal before and after. Attestation and confirmation records are unchanged.
6. **Eligibility refusals** (Q7). One case each: a soft-deleted row; a superseded-in-effect row; an expired row; a forgotten-event row whose `source_type` is not `user_stated`; a forgotten-event `user_stated` row (refused, no carve-out); a forgotten-event entity-root row; an entity root row; a `tier_*` row; an absent id; a row holding `fact`; a row holding an ontology slug; a task id. Each is listed with its reason.
7. **Live human-tier rows and forgotten outbox** (Q7). A live `user_stated` row and a live `user_confirmed` row are eligible and keep their `source_type`. No refused or forgotten row gets an outbox row, in a dry run or a `--yes` run.
8. **Whole-run refusal** (Q8). A `--yes` run with one eligible id and one refused id writes nothing: no UPDATE, no outbox row, no audit row. The report lists the refused id.
9. **No-op retags** (Q8). A run whose ids already hold the target kind reports them "unchanged" and writes nothing. A mixed run changes only the eligible rows: no `updated_at` bump, outbox `Update` or audit entry for the unchanged ones.
10. **Atomicity** (Q5). A forced changed-row-count mismatch rolls back the UPDATE, the outbox rows and the audit row.
11. **Outbox parity** (Q5). Each retagged row has one outbox `Update` whose `okf_type` equals the column. `updated_at` rises under a skewed-back clock. The payload's `last_accessed_at` and `access_count` equal the stored values, not null and 0. `areas rename`'s payload is unchanged.
12. **Audit** (Q4). One `curated_agent_log` row with client `ct-cli`, tool `wisdom_kind_set`, a null target, and a summary holding `by`, `to`, `rows` and the per-id `from` map, with no fact text. A forced audit-insert failure rolls the write back.
13. **Clear** (Q8). `--clear` sets NULL on a kind-typed row and refuses an ontology-typed row. The audit `from` map holds the old kind.
14. **Supersession** (Q9). The replacement row carries the old kind on the update path, and the retag verb changes it.
15. **Ontology reset, round trip** (Q6). A row typed `trap` survives `clearTierTypedData`; an ontology-typed row is cleared. The test then runs switch away and back and asserts the edge outcome of the branch the plan's trace selected: re-derived edges, or edges cleared with restoration left to #451. A rollback case (a failing backfill) asserts the same outcome. The TypeScript and Rust vocabularies are equal.
16. **No model path** (Q10). The verb makes no provider call.
17. **No schema drift.** The migration version and the schema tests are unchanged.

## Two-machine test obligations

CONTRIBUTING §G2 (`CONTRIBUTING.md:51-53`) gates ingest and reconcile changes with the two-machine test. A retag is not an ingest, but it syncs, so this spec applies the same tests (Q5):

- A retag on machine A reaches the outbox as one `Update` per row, with the new `okf_type` and a greater `updated_at`. CT can pin its writer side only. The sink-side apply is an assumption (`specs/2026-11-14-areas/spec.md:136`).
- Machine B's bundle import does not overwrite a retagged row, and does not carry the retag onto a row it already holds (`src-tauri/src/db/bundle_apply.rs:448-452`). A test pins the skip.
- Machine B never re-types a row it received. No receive path calls the new verb.
- Two machines that retag the same row differently resolve by `updated_at` at the sink. This spec states that and does not test it.
- A retag of a soft-deleted or forgotten row is refused on the machine that holds it, so no `Update` follows a `Delete` from that machine.
- Only the ingesting machine may retire a fact. This change touches no retire path. The existing retire-ownership tests must still pass.

## Privacy

The verb sends nothing to a provider. Its audit summary holds fact ids and kind slugs, never fact text. The report prints ids and slugs only.

## INTENT alignment

- **Rule 1.** Settled by the Q1 ruling: a retro-tag is metadata maintenance, not changing a fact. Setting, retyping or clearing `okf_type` within `KIND_VOCAB` alters brief classification and drop-order metadata. It does not touch statement text, source citations, lifecycle state, or human or agent trust. The reading matches `ct areas rename` and `ct heal`. The CLI cannot enforce who runs the verb; the control is the in-transaction audit row (Threat model, Q4).
- Rule 2: `source_type`, attestations and confirmations are untouched (Q4), so the verb cannot mint or strip human trust.
- Rule 5: a retag reaches peers through the outbox (Q5), and no machine raises a received row's tier.
- Rule 6: the fast model never decides a kind.
- **Rule 12.** The Q3 ruling approves a CT-side `UPDATE` for set, retype and clear, bounded to `KIND_VOCAB`, although the engine exposes `updateOkfType` for NULL→typed. The exception record sits under `CONTRIBUTING.md` §Mechanics by rule → Rule 12, per the ruling's placement note. The verb never overwrites a non-kind engine type (C5).
- Rule 13: the verb reaches the live brain only through the `ct` tool.
- Gates: CONTRIBUTING §G2 and the two-machine obligations above apply. No recall matcher SQL changes, so the recall benchmark gates are not triggered. The brief's tier order does change for retagged rows; test 3 covers it.

## Files touched

- `tools/src/bin/ct.rs` and `tools/src/cmds.rs`: the `kind set` subcommand and its runner.
- A new `src-tauri/src/db/kind_retag.rs` (the name is a suggestion), modeled on `src-tauri/src/db/areas_rename.rs`, exported from `src-tauri/src/db/mod.rs`.
- `src/lib/wiki.ts`: `clearTierTypedData` skips `KIND_VOCAB` slugs and applies the Q6 edge branch, plus its TypeScript tests.
- `CONTRIBUTING.md` §Mechanics by rule → Rule 12: the Q3 exception record, aligned on rebase with the sibling charter-reorg PR.
- Docs: the config reference and the `ct` help text.
- Read-only dependencies: `src-tauri/src/wisdom_match.rs` (`KIND_VOCAB`, the superseded and `valid_to` arms, the forgotten event subqueries) and `src-tauri/src/db/commit.rs` (`wiki_fact_outbox_payload`, `push_entries_outbox`, the audit helper).

No database migration. No schema change. `src-tauri/src/mcp_server.rs` and `src-tauri/src/tool_dispatch.rs` are untouched.

## Rejected or deferred by the rulings

- **A new `kind` column.** `okf_type` already is the kind (`specs/engine-9x-adoption/spec.md:74`), and no column means no migration.
- **Extending `fact_update`.** L2-Q8 stays closed and test-pinned (Q12; `src-tauri/src/db/commit.rs:4531-4564`).
- **An MCP tool or a deposit-applied retag.** Q2 rules CLI only, never MCP.
- **An in-row provenance stamp or a `source_type` change.** Q4 rules neither.
- **Routing NULL→typed through `updateOkfType` only.** Q3 rules a CT-side `UPDATE` for all three operations.
- **Librarian LLM auto-tagging.** Deferred as owned backlog (Q10).
- **`kind` on `wisdom_propose_supersession`.** Deferred (Q9).
- **A filter or wildcard selector.** Q11 rules explicit ids only.
- **Raw SQL through `wiki_run` or direct database writes.** They bypass the outbox and the audit, and INTENT rule 13 forbids the second.

## Errata

Delivery-time deltas recorded 2026-12-06 (T6):

- **Duplicate `--id` handling** (§A silent): the implementation dedupes
  repeated `--id` values BEFORE the 50-distinct cap check — a repeated flag
  names the same row, so it cannot consume budget. Owner-aware (disclosed
  in-thread, 2026-12-06); ladder cycle-2 accepted (D1).
- **Exit codes**: the spec carries no exit table. Implementation: `0` =
  success including the no-op (all rows unchanged, nothing written); `1` =
  any refusal — INCLUDING a dry run whose classification contains refusals
  (ladder cycle-2 correction) — and non-refusal errors (busy/lock,
  count-mismatch) also exit 1 via the error path.
- **Refusal precedence**: when several classes match, the report shows the
  FIRST match in the order presence → deleted → superseded-in-effect →
  expired → forgotten → container → foreign-type → unchanged (controller
  item 4 in `.hermes/reviews/2026-12-06_lane5/t1-review-r1.md`:
  precedence approved, reason label only; write-set membership is
  precedence-independent).
- **Frontend `KIND_VOCAB` mirror**: §E/test-plan item 15's vocabulary
  equality is pinned by a vitest drift guard
  (`src/__tests__/clearTierTypedData.test.ts`) that reads
  `src-tauri/src/wisdom_match.rs` directly. The TS list is a mirror because
  no runtime Rust export reaches the call site (ladder cycle-3 ruling B:
  the test is required, not an Errata item — this line documents the mirror
  and the guard's location).
- **Q9 clarification**: `wisdom_propose_supersession` gains no `kind`
  parameter; supersession preserves `okf_type` onto the replacement via the
  update path (`src-tauri/src/db/commit.rs`, test
  `fact_update_preserves_existing_okf_type`), and retyping is the operator
  verb on eligible rows.
- **Sink assumption unchanged, now pinned**: CT has no inbound outbox
  applier, and bundle Merge skips existing ids
  (`src-tauri/src/db/bundle_apply.rs` merge-skip) — as §B already states;
  this entry pins it.
- **Q6 edge trace result** (Fable T4 whole-PR review F3; Fable confirm F1
  corrects the history): the trace selected clear-edges-only. The plan's
  original trace ran against a STALE 9.18.0 `node_modules` install in the
  main review checkout while `package.json` pinned 9.20.1 (pinned since
  `bed8bfa4`, 2026-11-28 — BEFORE this lane began, so "re-verify on bump"
  was owed immediately, not on a future bump). Both traces were re-run
  2026-12-06 on the pinned 9.20.1 (install verified = pin). NO existing
  deterministic, local, non-LLM engine call can be reused for edge
  restoration: the engine's `systemOne.edges: 'auto'` mode does engage a
  CLASSIFIER EDGE SCREEN when the classifier step runs and an explicit
  `minConfidence.edges` floor is set, and confident "yes" answers
  (`p > 0.5 && p >= floor`) apply the edge with NO LLM proposal — but that
  step fails the owner's Q6 condition ("an existing deterministic, local
  (non-LLM) engine call") on three grounds: (a) it is NOT separately
  callable — it runs only inside the public `runOntologyBackfill` pass,
  over that pass's untyped candidates; (b) edge outcomes are evaluated
  ONLY for typing-ACCEPTED (previously untyped) facts
  (`testing-DS_d9qmP.d.ts:4645-4659`) — the KIND_VOCAB rows a switch keeps
  are typed and never visited; (c) it is probability-scored, not
  deterministic — confident yes/no thresholds with an uncertain band that
  falls through to the generative step
  (`testing-DS_d9qmP.d.ts:4652-4655`). LLM-proposal-gated remains true OF
  CT AS CONFIGURED: CT never sets `systemOne.edges` (unset resolves to
  `'llm'` per `index.d.ts:238-242`), and the switch path forces
  `classifier: 'llm'` (`src/lib/wiki.ts:197`, comment at `:194`). The
  clear-edges-only branch premise HOLDS on 9.20.1 on these grounds. The
  frontend clears edges with the cleared rows; restoration belongs to
  issue #451.
- **`updateOkfType` trace result** (Fable T4 whole-PR review F3; re-traced
  on the pinned 9.20.1, 2026-12-06): NOT exported from the supported API —
  reachable only through the unsupported `./testing` escape hatch. The
  supported entry point `dist/index.d.ts` has ZERO occurrences of
  `updateOkfType` AND of `EntryRepository`. The package does export a
  `./testing` subpath (its entry `dist/testing.d.ts` re-exports from the
  shared chunk `testing-DS_d9qmP.d.ts`), whose `WikiMemoryTestAccess`
  exposes `entryRepo: EntryRepository` — marked "not part of the
  supported consumer API". For the grounds of
  the Rule-12 exception, see Q3 (Owner decisions above); this entry
  records the trace fact only.
- **Committed-run JSON key** (Fable delta F6; Fable confirm F7 rewords the
  reason): a committed run keeps the `would_write` key — one key for both
  modes; the text label reads `written`.
- **Committed-run outbox enqueue timestamp** (Fable confirm F3): the
  enqueue timestamp is WALL-CLOCK, while the drain orders on
  `created_at ASC` (`src-tauri/src/outbox/mod.rs:113`); the skew-safe bump
  stays the ROW-version token (`updated_at`) only. The sibling defect in
  areas_rename is tracked in issue #452.
