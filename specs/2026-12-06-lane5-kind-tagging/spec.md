# Kind-tagging of existing statements (Lane 5)

**Status:** Draft rev 1 — pending owner approval
**Date:** 2026-12-06
**Issue:** CT #343 (Lane 2 successor; the Lane 5 line is `specs/2026-11-28-deposit-kind-guidance/spec.md:49`).
**Base:** origin/main e78a7257 (INTENT charter revision, #448).

## How to read this draft

Nothing here is approved. Ten questions are open (Q1–Q10 under "Owner decisions"). "Proposed change" describes one design that holds **only if** the questions resolve as recommended. Every sentence in it that presupposes an answer says so with "assuming Q<N> resolves as recommended". If an answer differs, that sentence changes.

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

### Who the Librarian is at runtime

- The Librarian is an LLM synthesis pass. It runs from the desktop pipeline worker, `ct watch`, or `ct librarian run` (`tools/src/bin/ct.rs:359`; `src-tauri/src/mcp_server.rs:311` names the same hosts).
- It writes brain facts only by committing proposal items. The item types are fixed by a CHECK: `fact_add`, `fact_update`, `fact_archive`, `edge_add`, `task_add`, `summary_update` (`src-tauri/src/db/okf_ddl.rs:255-256`). The commit dispatch matches the same list (`src-tauri/src/db/commit.rs:3761-3776`). No item type retypes a row. A Librarian-driven retag would need a new item type, so a new CHECK list, which is schema work.
- The engine has its own typer. `runOntologyBackfill(entity, { classifier: "llm" })` fills `okf_type IS NULL` rows when the app switches ontology manifest (`src/lib/wiki.ts:76-80`, `:161-173`). The `schema-software-org` manifest declares `rule`, `decision`, `lesson` and `trap` as the four statement kinds (`src-tauri/src/db/vendored/schema-software-org-9.18.0.manifest.json:70-88`). So one engine path can already write a kind-vocabulary slug into NULL rows. It runs only from the app, only on a manifest switch.

### Prior art for a retro-update of one column

`ct wisdom areas rename` is the one existing owner-run verb that rewrites a column on stored facts.

- Dry run by default; `--yes` executes (`tools/src/bin/ct.rs:621-624`, `tools/src/cmds.rs:2716`).
- One `BEGIN IMMEDIATE` transaction holds capture, UPDATE, outbox and audit (`src-tauri/src/db/areas_rename.rs:52-66`, `:108`).
- The UPDATE binds the captured ids. A changed-row count that differs from the captured count aborts and rolls back (`src-tauri/src/db/areas_rename.rs:209-233`).
- `updated_at` is bumped to `max(local clock, max stored + 1)`, so a skewed clock never lowers the ordering token (`src-tauri/src/db/areas_rename.rs:192-207`).
- Each changed row gets one full-row outbox `Update` built by `wiki_fact_outbox_payload` (`src-tauri/src/db/areas_rename.rs:235-294`, `src-tauri/src/db/commit.rs:1364-1418`). The `Update` verb already exists (`src-tauri/src/db/outbox_format.rs:17-21`).
- One `curated_agent_log` row records the actor from `os_account()` in the same transaction. A failed audit insert rolls the rename back (`src-tauri/src/db/areas_rename.rs:297-315`, `src-tauri/src/db/commit.rs:90-105`).
- Its INTENT rule 1 reconciliation: `area` is metadata, the command is owner-invoked, and the actor is audited (`specs/2026-11-14-areas/spec.md:135`, point 5).

### Row liveness: three states

`llm_wiki_entries` rows exist in three states. A retag must name which it accepts.

| State | How it looks | Source |
|---|---|---|
| Soft-deleted | `deleted_at` set, `updated_at` set, `entity_id` rekeyed to the survivor, outbox `Delete` pushed | `src-tauri/src/db/commit.rs:2427-2433` |
| Hard-deleted | row absent, outbox `Delete` pushed | `src-tauri/src/db/wiki_forget.rs:20-24` |
| Forgotten-event | `deleted_at` NULL, but a backing event has `forgotten_at` set and no backing event is live | `src-tauri/src/wisdom_match.rs:961-968` |

The forgotten arm hides a forgotten-event row from reads. It keeps four row classes visible regardless: `source_type = 'user_stated'`, the entity root row, rows with a `tier_*` id, and rows under a `tier_*` entity (`src-tauri/src/wisdom_match.rs:961-964`). `entry_not_forgotten_arm_for` builds the arm for any alias and returns an empty string on pre-v19 shapes (`src-tauri/src/wisdom_match.rs:984-1017`). An eligibility rule that reuses the arm inherits those carve-outs and that pre-v19 empty case.

### Sync reality

- CT implements the outbox writer only. The sink-side apply and ordering are an assumption CT does not implement (`specs/2026-11-14-areas/spec.md:94`, `:136`).
- Bundle import is a plain INSERT that binds `okf_type` (`src-tauri/src/db/bundle_apply.rs:498-518`, outbox payload at `:549`). In Merge mode a fact id that already exists is skipped and counted (`src-tauri/src/db/bundle_apply.rs:448-452`). A bundle therefore never carries a retag onto a row the receiving machine already holds.
- The webview's ontology reset (`src/lib/wiki.ts:97-111`) goes through `wiki_run`. It pushes no outbox row and bumps no `updated_at`. After a manifest switch the local machine loses `okf_type` while its peers keep it.

### Threat model

An agent under the same OS user can write the brain database directly. INTENT rule 13 forbids it, and no local gate can stop it. So the design question is what a forged retag costs and what it leaves behind. `curated_agent_log` is machine-local by design (`specs/2026-11-14-areas/spec.md:135`). A peer machine sees the outbox `Update` and the bumped `updated_at`, not the audit row.

## Scope (owner-ruled, settled)

1. Lane 5 covers kind-tagging of **existing or untyped** statements. Source: Lane 2's out-of-scope line (`specs/2026-11-28-deposit-kind-guidance/spec.md:49`).
2. The kind is the `okf_type` slug, filtered through `KIND_VOCAB`. A new column is out (`specs/engine-9x-adoption/spec.md:74`, cited by Lane 2).
3. L2-Q8 is settled. Reopening it is an owner question (Q10), not a drafter choice.
4. No schema change, no migration.

## Proposed change

Everything in this section holds only assuming the cited questions resolve as recommended.

### A. One new owner-run verb

Assuming Q1 resolves as recommended, a new `ct wisdom kind set` command joins the `Wisdom` group in `tools/src/bin/ct.rs`, beside `AreasCmd::Rename` (`tools/src/bin/ct.rs:621`). It shares `areas rename`'s shape. The MCP registry and the Tauri command list gain nothing.

Assuming Q1, Q6 and Q9 resolve as recommended, the command takes:

- `--id <fact_id>`, repeatable: the rows to tag, capped per run (Q9 names the cap).
- `--kind <rule|decision|lesson|trap>`: the new kind, validated against `KIND_VOCAB` before any database read.
- `--clear`: sets the kind back to NULL. `--kind` and `--clear` are mutually exclusive.
- `--yes`: executes. Without it the command prints a dry-run preview and writes nothing.
- `--json`: prints the report.

### B. Write path

Assuming Q1, Q3 and Q5 resolve as recommended, the verb runs one `BEGIN IMMEDIATE` transaction, following `areas_rename` (`src-tauri/src/db/areas_rename.rs:60-66`). Inside it:

1. It captures the target rows: the given ids, restricted by the eligibility rule in section C. Any id that is absent, soft-deleted, forgotten-event or of an ineligible type is listed in the report as refused, with the reason. If no id is eligible the command refuses and writes nothing, as `areas_rename` does for zero matches (`src-tauri/src/db/areas_rename.rs:173-179`).
2. It runs `UPDATE llm_wiki_entries SET okf_type = ?, updated_at = ? WHERE id IN (captured)` and aborts if the changed-row count differs from the captured count.
3. It sets `updated_at` to `max(local clock, max stored + 1)` over the captured rows, assuming Q3 resolves as recommended.
4. It re-selects the changed rows and pushes one full-row outbox `Update` per row through `wiki_fact_outbox_payload` and `push_entries_outbox`. The payload carries the new `okf_type`, so column and payload agree, as Lane 2 requires for deposits (`src-tauri/src/db/commit.rs:4378-4447`). The payload shape hard-codes `last_accessed_at` to null and `access_count` to 0 (`src-tauri/src/db/commit.rs:1414-1415`); the sink-side effect is the same open assumption `areas rename` carries (Q3).
5. It writes one `curated_agent_log` row, assuming Q2 resolves as recommended (section D).

Assuming Q2 resolves as recommended, `source_type`, `confidence`, `body`, `tags`, `source_ref`, `last_verified_*` and `lifecycle_status` are not touched.

### C. Eligibility rule

Assuming Q5 resolves as recommended, a row is taggable when all of these hold:

1. It is in `llm_wiki_entries`. Tasks are out.
2. `deleted_at IS NULL`.
3. It passes `entry_not_forgotten_arm_for(conn, alias)` (`src-tauri/src/wisdom_match.rs:984`). The verb binds the arm text and never copies it. On a brain where the arm is empty (pre-v19) the verb refuses.
4. Its current `okf_type` is NULL or already in `KIND_VOCAB`. A row holding any other slug (an ontology type, `fact`, `handoff`) is refused and listed.

Assuming Q5 resolves as recommended, the arm's carve-outs make `user_stated` rows, entity root rows and `tier_*` rows taggable.

### D. Provenance and audit

Assuming Q2 resolves as recommended:

- `source_type` is not changed. It is the trust tier of the row's content (`PROVENANCE_VOCAB`, `src-tauri/src/wisdom_match.rs:51-57`). CONTRIBUTING §Mechanics by rule, Rule 2, says no CLI path may stamp `user_confirmed`, and INTENT rule 5 says a machine never raises the tier of a row it received.
- The audit is one `curated_agent_log` row in the same transaction through `log_agent_access_checked_with_summary` (`src-tauri/src/db/commit.rs:90`). Client `ct-cli`, tool `wisdom_kind_set`, operation `write`, summary JSON `{by, from, to, rows, ids}`. `by` is `os_account()`, as in `areas rename`. `from` is the set of old values. The summary holds ids and slugs, never fact text. A failed insert rolls the whole write back.
- No vault file is written.

### E. Frontend ontology reset

Assuming Q4 resolves as recommended, `clearTierTypedData` (`src/lib/wiki.ts:97-111`) changes its two `UPDATE` statements to skip rows whose `okf_type` is in the kind vocabulary. Rows with any other slug are cleared as today. The edge `DELETE` is unchanged. The TypeScript side holds the four slugs in one shared constant, and a test pins it equal to Rust's `KIND_VOCAB`.

### F. Supersession

Assuming Q7 resolves as recommended, `wisdom_propose_supersession` gains no `kind` parameter. A correction reaches the brain as `fact_update`, or as `fact_archive` plus `fact_add` (`src-tauri/src/librarian/synthesis.rs:768`). A `fact_update` keeps the old kind (L2-Q8). A `fact_add` takes a kind only from its deposit, and supersession deposits carry none (Lane 2 §A.7). Section A's verb repairs the resulting row when needed. The plan must trace which of the two paths a supersession takes before it relies on this.

### G. Scope guards

- Assuming Q8 resolves as recommended, the operator supplies the kind. No model proposes or chooses a kind in this lane.
- Assuming Q1 resolves as recommended, no MCP tool and no Tauri command is added.
- The fast model never decides or writes a kind (INTENT rule 6).

## Owner decisions (stop for approval)

Recommendation first, then the reason. Full grounds follow the table.

| # | Question | Recommended default |
|---|----------|---------------------|
| Q1 | Which surface writes a retag: CLI, MCP tool, Tauri app command, or a deposit the Librarian applies? | **CLI only: `ct wisdom kind set`, owner-run, dry-run default, mirroring `areas rename`.** It is the one shipped precedent for a retro-update, and it adds nothing to the MCP registry that INTENT rule 1 governs. |
| Q2 | What marks a retag, and is there an agent-versus-human tier? | **Leave `source_type` alone. Record the retag in one `curated_agent_log` row in the same transaction. No tier pairing.** `source_type` is the trust tier of the content, and a kind change must not mint or strip trust. |
| Q3 | Live-row UPDATE only, or UPDATE plus an outbox event? | **UPDATE plus one full-row outbox `Update` per row, with a skew-safe `updated_at` bump.** The `Update` verb exists and `areas rename` already uses it; a local-only write leaves peers untyped. |
| Q4 | Does the ontology reset keep retags? | **Yes: `clearTierTypedData` skips `KIND_VOCAB` slugs.** `kind_for` filters through `KIND_VOCAB`, not the active manifest, and the reset wipes tags with no undo. |
| Q5 | Which rows are taggable? | **Live entries only; current `okf_type` NULL or in `KIND_VOCAB`; tasks out.** Soft-deleted, forgotten and hard-deleted rows are not live, and any other slug is an engine classification a kind would destroy. |
| Q6 | Can a kind be cleared back to NULL? | **Yes, with `--clear`, same audit and eligibility, only on a row whose kind is in `KIND_VOCAB`.** A wrong tag needs an undo. |
| Q7 | Does `wisdom_propose_supersession` gain `kind` now? | **No, defer again.** A kind on the update path is silently lost under L2-Q8, and the retag verb already repairs the new row. |
| Q8 | Who picks the kind: the operator, or the Librarian LLM? | **The operator, explicit per run.** A model-proposed kind needs a new proposal item type, so a CHECK change, plus a benchmark gate. |
| Q9 | How are targets selected, and how many per run? | **Explicit `--id` list, capped at 50 per run, no filter selector.** A kind needs a judgment per row; a filter would stamp one kind on many. |
| Q10 | Reopen L2-Q8 so `fact_update` may fill a NULL kind? | **No.** It is settled and test-pinned, and a new verb serves the existing corpus without touching the update path. |

### Q1 — write surfaces

- **Surface map (from registry and dispatch code, not comments).** MCP: none retypes a row (`src-tauri/src/mcp_server.rs:19-349`, `src-tauri/src/tool_dispatch.rs:1648-1702`). CLI: `ct wisdom areas rename` is the only owner-run column rewrite (`tools/src/bin/ct.rs:1263`). App: `wiki_exec` and `wiki_run` run raw SQL for the webview with no audit (`src-tauri/src/lib.rs:3589`, `:3606`).
- **INTENT rule 1** says no agent tool may add, change, approve or archive facts. CONTRIBUTING §Mechanics by rule, Rule 1, lists the MCP connection and the `ct` CLI as the agent tools. So even a CLI verb needs a rule 1 reading. `areas rename` was reconciled as "metadata, owner-invoked, audited" (`specs/2026-11-14-areas/spec.md:135`). Whether `kind` is metadata like `area` is the owner's call. `kind` also reorders the brief, so it shapes what an agent sees first.
- **Options.**
  - A. CLI verb only (recommended). Same-user agents can run it, so the control is the audit row and the dry-run default, not a gate.
  - B. A deposit the Librarian applies, like a supersession: an agent files a retag request and the Librarian commits it. This keeps rule 1 whole and needs a new deposit shape, a new apply path, and likely a new item type.
  - C. An MCP tool. This adds an agent write surface that retypes facts, the kind of tool rule 1 says "must never return".
  - D. A Tauri app command for the desktop UI. No UI for it exists; this is a later lane.
- **Reason for A.** It is the smallest surface with a shipped precedent. If the owner reads `kind` as fact content, B is the rule-1-clean path and sections A–D need rework.

### Q2 — provenance

- A retag has no deposit bytes to derive a `source_type` from. The `librarian_inferred` / `user_confirmed` pairing marks who vouched for the **content** (`src-tauri/src/wisdom_match.rs:51-57`).
- Writing either value on a retag would change recall provenance output and the human-trust display. CONTRIBUTING Rule 2 says no CLI path may stamp `user_confirmed`. INTENT rule 5 says a machine never raises a received fact's tier.
- No sibling column on `llm_wiki_entries` records who set the kind, and adding one is schema work this spec rules out. `last_verified_by` means verification, so overloading it is wrong.
- **So the audit row carries it**, with the honest limit that the row is machine-local. A peer sees the new `okf_type` and `updated_at`, never who set it.
- **If the owner wants an in-row stamp:** a new column and a migration, with a number pinned from `db/schema.rs` and `db/connection.rs`. That needs its own grounds and is not drafted here.

### Q3 — sync vehicle

- **Live-row UPDATE only** leaves every peer untyped. Bundles do not help: Merge skips an id the peer already holds (`src-tauri/src/db/bundle_apply.rs:448-452`).
- **A new outbox verb is not needed.** `OutboxOperation::Update` exists (`src-tauri/src/db/outbox_format.rs:17-21`) and `areas rename` pushes full-row `Update` rows (`src-tauri/src/db/areas_rename.rs:286-293`).
- **Does a peer's older untyped row re-lose the kind?** Only if the sink orders by something other than `updated_at`. CT cannot test that, because it has no inbound applier. This spec states it as an assumption about the sink, as the areas spec does. The skew-safe bump (`src-tauri/src/db/areas_rename.rs:192-207`) is the part CT controls.
- **Inherited caveat:** the full-row payload sends `last_accessed_at` null and `access_count` 0 (`src-tauri/src/db/commit.rs:1414-1415`). The owner decides whether that is acceptable for a kind-only change or whether the retag needs a payload that preserves them.
- Lane 2's parity rule still binds: column and outbox payload carry the same value.

### Q4 — frontend ontology reset

- `clearTierTypedData` NULLs every non-NULL `okf_type` on entries and tasks for an entity, then deletes edges (`src/lib/wiki.ts:97-111`). It runs on every manifest switch (`src/lib/wiki.ts:150-152`). The backfill then fills only NULL rows (`src/lib/wiki.ts:76-80`).
- So today a manifest switch wipes **Lane 2 deposit kinds as well as any retag**, and does it locally only (`wiki_run` has no outbox). Peers keep their kinds; this machine loses them. This gap predates Lane 5.
- The reset's stated reason is that stale types must not outlive a manifest that no longer declares them (`src/lib/wiki.ts:90-94`). That holds for ontology slugs. It does not hold for the four kinds: `kind_for` filters through `KIND_VOCAB` (`src-tauri/src/wisdom_match.rs:349`) and recall never consults the manifest. The reset has no undo, because the engine has no snapshot API (`src/lib/wiki.ts:187-189`).
- **Cost of the recommendation:** under a manifest that does not declare the four slugs, a row keeps a type the manifest does not know. The edges are deleted anyway, so the graph does not see it. The owner decides whether that residue is acceptable.
- **Second order:** under `schema-software-org` the engine backfill may type NULL rows with kind-vocabulary slugs on its own (manifest `:70-88`). A row an operator cleared (Q6) can be refilled by that path. This spec does not stop it.

### Q5 — eligibility

- **Entries or tasks.** Recall and the brief read kind from entries only (`src-tauri/src/wisdom_match.rs:1153`). Tasks have the column (`src-tauri/src/db/okf_ddl.rs:110`) but no kind consumer. The sso9 migration retyped both tables because it moved ontology types, not kinds (`src-tauri/src/db/connection.rs:2468-2476`).
- **Liveness.** `deleted_at IS NULL` drops soft-deleted rows. The forgotten arm drops forgotten-event rows. Hard-deleted rows are absent. Soft-deleted rows are tombstones the peers were already told to delete, so a tag there is lost work. Traced: `entry_not_forgotten_arm_for` → `forgotten_entry_arm` → `FORGOTTEN_ENTRY_ARM_SQL` (`src-tauri/src/wisdom_match.rs:984`, `:949`, `:961`).
- **Carve-outs.** The arm keeps `user_stated` rows, entity roots and `tier_*` rows visible even with a forgotten event (`src-tauri/src/wisdom_match.rs:961-964`). Reusing the arm makes those taggable. The owner may want `user_stated` rows excluded, since a person typed them.
- **Pre-v19 shape.** The arm is an empty string there (`src-tauri/src/wisdom_match.rs:974`). The verb refuses on such a brain rather than run unguarded.
- **Other slugs.** `okf_type` is shared with the engine ontology (INTENT rule 12). Overwriting `Person` or `handoff` with `rule` destroys an engine classification.

### Q6 — clear

- Recommended: `--clear` sets NULL on a row whose kind is in `KIND_VOCAB`, with the same audit and outbox as a retag, `to` null. It refuses a row holding any other slug.
- **Cost:** a NULL row is open to the engine backfill after a manifest switch (Q4).

### Q7 — supersession-kind linkage

- Lane 2 deferred it here (`specs/2026-11-28-deposit-kind-guidance/spec.md:61`). A supersession is a deposit under `agents/supersessions/` (`src-tauri/src/wisdom_deposit.rs:1549-1600`). The Librarian turns corrections into `fact_update` or `fact_archive` plus `fact_add` (`src-tauri/src/librarian/synthesis.rs:768`).
- Under L2-Q8 a kind on a `fact_update` is lost with no signal. Giving the parameter only makes sense if L2-Q8 reopens (Q10).
- The replacement row copies the old kind on the update path (`src-tauri/src/db/commit.rs:4549-4551`). The retag verb fixes the new row.

### Q8 — who decides the kind

- Lane 2 rejected "the model chooses the kind" for itself and left it open for Lane 5 (`specs/2026-11-28-deposit-kind-guidance/spec.md`, Rejected alternatives).
- A Librarian proposal needs a new item type, so a CHECK change on `curated_proposal_items` (`src-tauri/src/db/okf_ddl.rs:255`), a commit arm, and a recall-effect benchmark like Lane 2's. That is a separate lane.
- INTENT rule 6 bars only the fast model, not the Librarian LLM. This is a scope call, not a rule bar.
- The engine already types NULL rows with an LLM on a manifest switch (Root cause). The owner may prefer to rely on it and keep Lane 5 to explicit tagging.

### Q9 — selection and cap

- Explicit ids come from `ct recall` and `ct wisdom brief`, which already return fact ids and kinds.
- A filter such as "all untyped rows in entity X" with one `--kind` would stamp one kind on many rows.
- The cap of 50 has no measured basis. The owner may pick another number. It bounds one transaction and one audit summary.
- A read-only `ct wisdom kind list --untyped` would help an operator find rows. It is not in the recommended scope; the owner may add it.

### Q10 — reopen L2-Q8

- A `fact_update` that fills a NULL kind would let a deposit with `kind:` repair an untyped row through the Librarian. That keeps rule 1 whole for that repair path.
- It reverses a settled, test-pinned ruling (`src-tauri/src/db/commit.rs:4531-4564`). It also covers only rows a new deposit happens to touch, not the existing corpus.
- Recommended: no. Reopening is an owner act.

## Test plan

Each test assumes the recommended resolution of the question named. Tests change with the answer.

1. **Door** (Q1, Q9). `--kind` outside `KIND_VOCAB` fails before any database read. `--kind` with `--clear` is refused. More ids than the cap are refused.
2. **Dry run** (Q1). Without `--yes` the database is byte-unchanged, including `curated_agent_log` and the outbox. A too-old brain bails with an upgrade hint and does not migrate, as `areas rename` does.
3. **Retag a NULL row** (Q5). The row ends with `okf_type = 'rule'`. `ct recall` and `ct wisdom brief` return `kind: rule`, and the brief places it at tier 0.
4. **Change a wrong kind** (Q5). `lesson` → `trap`.
5. **Untouched columns** (Q2). `source_type`, `confidence`, `body`, `tags`, `source_ref` and `lifecycle_status` are equal before and after.
6. **Eligibility refusals** (Q5). One case each: a soft-deleted row, a forgotten-event row, an absent id, a row holding `fact`, a row holding an ontology slug, a task id. Each is listed with its reason and nothing is written for it. A run where every id is ineligible refuses.
7. **Carve-outs** (Q5). A forgotten-event `user_stated` row is taggable as the arm says. The test pins the owner's answer either way.
8. **Atomicity** (Q3). A forced changed-row-count mismatch rolls back the UPDATE, the outbox rows and the audit row.
9. **Outbox parity** (Q3). Each retagged row has one outbox `Update` whose `okf_type` equals the column. `updated_at` rises under a skewed-back clock.
10. **Audit** (Q2). One `curated_agent_log` row with client `ct-cli`, tool `wisdom_kind_set`, and a summary holding `by`, `from`, `to`, `rows`, ids and no fact text. A forced audit-insert failure rolls the write back.
11. **Clear** (Q6). `--clear` sets NULL on a kind-typed row and refuses an ontology-typed row.
12. **Supersession** (Q7). The replacement row carries the old kind on the update path, and the retag verb changes it.
13. **Ontology reset** (Q4). A row typed `trap` survives `clearTierTypedData`; an ontology-typed row is cleared. The TypeScript and Rust vocabularies are equal.
14. **No model path** (Q8). The verb makes no provider call.
15. **No schema drift.** The migration version and the schema tests are unchanged.

## Two-machine test obligations

Sync is involved, so INTENT step 4 applies. Assuming Q3 resolves as recommended:

- A retag on machine A reaches the outbox as one `Update` per row, with the new `okf_type` and a greater `updated_at`. CT can pin its writer side only. The sink-side apply is an assumption (`specs/2026-11-14-areas/spec.md:136`).
- Machine B's bundle import does not overwrite a retagged row, and does not carry the retag onto a row it already holds (`src-tauri/src/db/bundle_apply.rs:448-452`). A test pins the skip.
- Machine B never re-types a row it received. No receive path calls the new verb.
- Two machines that retag the same row differently resolve by `updated_at` at the sink. This spec states that and does not test it.
- A retag of a soft-deleted row is refused on the machine that holds the tombstone, so no `Update` follows a `Delete` from that machine.
- Only the ingesting machine may retire a fact. This change touches no retire path. The existing retire-ownership tests must still pass.

## Privacy

The verb sends nothing to a provider. Its audit summary holds fact ids and kind slugs, never fact text. The report prints ids and slugs only.

## INTENT alignment

Each line holds only assuming the cited question resolves as recommended.

- Rule 1: assuming Q1 resolves as recommended, no MCP tool changes a fact. The CLI verb is owner-invoked and audited, on the `areas rename` reading. If the owner reads `kind` as fact content, Q1 option B is the rule-1-clean path.
- Rule 2: assuming Q2 resolves as recommended, `source_type` is untouched, so the verb cannot mint or strip human trust.
- Rule 5: assuming Q3 resolves as recommended, a retag reaches peers through the outbox, and no machine raises a received row's tier.
- Rule 6: the fast model never decides a kind.
- Rule 12: assuming Q5 resolves as recommended, the verb writes `okf_type` with an engine type slug and refuses to overwrite other engine types.
- Rule 13: the verb reaches the live brain only through the `ct` tool.
- Step 4: the two-machine obligations apply. No recall matcher SQL changes, so the recall benchmark gate is not triggered. The brief's tier order does change for retagged rows; test 3 covers it.

## Files touched

Assuming Q1, Q3, Q4 and Q5 resolve as recommended:

- `tools/src/bin/ct.rs` and `tools/src/cmds.rs`: the `kind set` subcommand and its runner.
- A new `src-tauri/src/db/kind_retag.rs` (the name is a suggestion), modeled on `src-tauri/src/db/areas_rename.rs`, exported from `src-tauri/src/db/mod.rs`.
- `src/lib/wiki.ts`: `clearTierTypedData` skips `KIND_VOCAB` slugs, plus its TypeScript test.
- Docs: the config reference and the `ct` help text.
- Read-only dependencies: `src-tauri/src/wisdom_match.rs` (`KIND_VOCAB`, the forgotten arm) and `src-tauri/src/db/commit.rs` (`wiki_fact_outbox_payload`, `push_entries_outbox`, the audit helper).

No database migration. No schema change. `src-tauri/src/mcp_server.rs` and `src-tauri/src/tool_dispatch.rs` are untouched.

## Rejected alternatives

Rejected on settled grounds only. Open choices are in the questions above.

- **A new `kind` column.** `okf_type` already is the kind (`specs/engine-9x-adoption/spec.md:74`), and no column means no migration.
- **Extending `fact_update`.** L2-Q8 is settled and test-pinned (`src-tauri/src/db/commit.rs:4531-4564`). Only the owner can reopen it (Q10).
- **Raw SQL through `wiki_run` or direct database writes.** They bypass the outbox and the audit, and INTENT rule 13 forbids the second.

## Errata

None at draft.
