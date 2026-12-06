# Kind-tagging of existing statements (Lane 5)

**Status:** Draft rev 2 — pending owner approval
**Date:** 2026-12-06
**Issue:** none filed for Lane 5. The deferral record is Lane 2's out-of-scope line (`specs/2026-11-28-deposit-kind-guidance/spec.md:49`). Issue #451 records an off-lane divergence this spec uncovered (Q6).
**Base:** origin/main e78a7257 (INTENT charter revision, #448).

**Rev 2** folds three independent review cycles. Question numbers changed: rev 1 Q1–Q10 are now Q2, Q4, Q5, Q6, Q7, Q8, Q9, Q10, Q11, Q12. Q1 (INTENT rule 1 reading) and Q3 (engine routing) are new.

## How to read this draft

Nothing here is approved. Twelve questions are open (Q1–Q12 under "Owner decisions"). Q1 is gating: it decides whether the rest of the design is available at all. "Proposed change" describes one design that holds **only if** the questions resolve as recommended. Every sentence in it that presupposes an answer says so with "assuming Q<N> resolves as recommended". If an answer differs, that sentence changes.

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

The engine package (`@equationalapplications/core-llm-wiki` 9.18.0) exposes exactly one `okf_type` write, `updateOkfType(id, entityId, okfType, tx)`. Its doc comment reads "Sets okf_type only when currently NULL — additive by construction" (`dist/testing-CI0n5qQk.d.ts:2483-2487`). Its SQL is `UPDATE <prefix>entries SET okf_type = ? WHERE id = ? AND entity_id = ? AND okf_type IS NULL AND deleted_at IS NULL` (`dist/index.js:4646-4650`). The engine has no operation that retypes a non-NULL row or clears one. The statement shown sets `okf_type` only; whether the caller's transaction bumps `updated_at` or pushes an outbox row is not traced here. Whether the declaration is reachable from the package's public exports, not only an internal repository type, is for the plan to confirm.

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
- Its INTENT rule 1 reconciliation rests on three claims: `area` is metadata, not fact content; the command is owner-invoked; the actor is audited (`specs/2026-11-14-areas/spec.md:135`, point 5). The first claim does not transfer unexamined, because `kind` reorders brief output (Q1).

### Row liveness: three states

`llm_wiki_entries` rows exist in three states. A retag must name which it accepts.

| State | How it looks | Source |
|---|---|---|
| Soft-deleted | `deleted_at` set, `updated_at` set, `entity_id` rekeyed to the survivor, outbox `Delete` pushed | `src-tauri/src/db/commit.rs:2427-2433` |
| Hard-deleted | row absent, outbox `Delete` pushed | `src-tauri/src/db/wiki_forget.rs:20-24` |
| Forgotten-event | `deleted_at` NULL, but a backing event has `forgotten_at` set and no backing event is live | `src-tauri/src/wisdom_match.rs:961-968` |

The forgotten arm hides a forgotten-event row from reads. It keeps four row classes visible regardless: `source_type = 'user_stated'`, the entity root row (`id = entity_id`), rows with a `tier_*` id, and rows under a `tier_*` entity (`src-tauri/src/wisdom_match.rs:961-964`). `entry_not_forgotten_arm_for` builds the arm for any alias (`src-tauri/src/wisdom_match.rs:984-1017`). The empty return on pre-v19 shapes is in `forgotten_entry_arm` (`src-tauri/src/wisdom_match.rs:950-951`); the wrapper only forwards it.

### Sync reality

- CT implements the outbox writer only. The sink-side apply and ordering are an assumption CT does not implement (`specs/2026-11-14-areas/spec.md:94`, `:136`).
- Bundle import is a plain INSERT that binds `okf_type` (`src-tauri/src/db/bundle_apply.rs:498-518`, outbox payload at `:549`). In Merge mode a fact id that already exists is skipped and counted (`src-tauri/src/db/bundle_apply.rs:448-452`). A bundle therefore never carries a retag onto a row the receiving machine already holds.
- The webview's ontology reset (`src/lib/wiki.ts:97-111`) goes through `wiki_run`. It pushes no outbox row and bumps no `updated_at`. After a manifest switch the local machine loses `okf_type` while its peers keep it.

### Threat model

An agent under the same OS user can write the brain database directly. INTENT rule 13 forbids it, and no local gate can stop it. For the same reason, "owner-invoked" is a convention, not a control: any agent that can run `ct` can run any `ct` verb. A CLI verb's only control is the after-the-fact audit row. So the design question is what a forged retag costs and what it leaves behind. `curated_agent_log` is machine-local by design (`specs/2026-11-14-areas/spec.md:135`). A peer machine sees the outbox `Update` and the bumped `updated_at`, not the audit row.

## Scope

Settled by the record:

1. The work exists as Lane 5. Lane 2's out-of-scope line reads, verbatim: "Out of scope: Librarian kind-tagging of existing or untyped statements (Lane 5)." (`specs/2026-11-28-deposit-kind-guidance/spec.md:49`).
2. The kind is the `okf_type` slug, filtered through `KIND_VOCAB`. A new column is out (`specs/engine-9x-adoption/spec.md:74`, cited by Lane 2).
3. L2-Q8 is settled. Reopening it is an owner question (Q12), not a drafter choice.
4. No schema change, no migration.

**Not settled:** who tags. The deferral line says "Librarian". This draft's recommended path has an operator pick the kind. Whether that is the same work, or a different lane that retires the Librarian-framed deferral, is the owner's call (Q10). If the owner takes the operator-only path, the deferral line needs either a named successor lane for Librarian-driven tagging or an explicit retirement.

## Proposed change

Everything in this section holds only assuming the cited questions resolve as recommended. Section A through D need rework if Q1 resolves as "retag changes a fact".

### A. One new verb

Assuming Q1 resolves as "metadata maintenance" and Q2 resolves as recommended, a new `ct wisdom kind set` command joins the `Wisdom` group in `tools/src/bin/ct.rs`, beside `AreasCmd` (`tools/src/bin/ct.rs:621`). It shares `areas rename`'s shape. The MCP registry and the Tauri command list gain nothing.

Assuming Q2, Q8 and Q11 resolve as recommended, the command takes:

- `--id <fact_id>`, repeatable: the rows to tag, capped per run (Q11 names the cap).
- `--kind <rule|decision|lesson|trap>`: the new kind, validated against `KIND_VOCAB` before any database read.
- `--clear`: sets the kind back to NULL. `--kind` and `--clear` are mutually exclusive.
- `--yes`: executes. Without it the command prints a dry-run preview and writes nothing.
- `--json`: prints the report.

### B. Write path

Assuming Q2, Q3, Q5 and Q7 resolve as recommended, the verb runs one `BEGIN IMMEDIATE` transaction, following `areas_rename` (`src-tauri/src/db/areas_rename.rs:60-66`). Inside it:

1. It captures the given ids and classifies each against the eligibility rule in section C: **eligible**, **unchanged** (already holds the target `okf_type`, or is already NULL under `--clear`), or **refused** with a reason. An absent, soft-deleted, forgotten-event, structural or wrongly-typed id is refused.
2. Under `--yes`, any refused id refuses the **whole run** and nothing is written. The report lists every refused id with its reason. This is `areas_rename`'s all-or-nothing posture (`src-tauri/src/db/areas_rename.rs:227-233`). The dry run prints the same classification.
3. Unchanged ids are reported as "unchanged" and skipped. They get no `updated_at` bump, no outbox `Update` and no audit entry. If every id is unchanged the verb writes nothing.
4. For the eligible ids it runs `UPDATE llm_wiki_entries SET okf_type = ?, updated_at = ? WHERE id IN (captured)` and aborts if the changed-row count differs from the captured count.
5. It sets `updated_at` to `max(local clock, max stored + 1)` over the captured rows, assuming Q5 resolves as recommended.
6. It re-selects the changed rows and pushes one full-row outbox `Update` per row through `wiki_fact_outbox_payload` and `push_entries_outbox`. The payload carries the new `okf_type`, so column and payload agree, as Lane 2 requires for deposits (`src-tauri/src/db/commit.rs:4378-4447`). Assuming Q5 resolves as recommended, the verb also copies each row's stored `last_accessed_at` and `access_count` into the payload, overwriting the builder's hard-coded null and 0 (`src-tauri/src/db/commit.rs:1414-1415`). The override sits at the retag call site. The shared builder is not changed, so `areas rename` keeps its current payload.
7. It writes one `curated_agent_log` row, assuming Q4 resolves as recommended (section D).

Assuming Q4 resolves as recommended, `source_type`, `confidence`, `body`, `tags`, `source_ref`, `last_verified_*` and `lifecycle_status` are not touched.

### C. Eligibility rule

Assuming Q7 resolves as recommended, a row is taggable when all of these hold:

1. **C1.** It is in `llm_wiki_entries`. Tasks are out.
2. **C2.** `deleted_at IS NULL`.
3. **C3.** It passes `entry_not_forgotten_arm_for(conn, alias)` (`src-tauri/src/wisdom_match.rs:984`). The verb binds the arm text and never copies it. On a brain where the arm is empty (pre-v19) the verb refuses.
4. **C4.** Its current `okf_type` is NULL or already in `KIND_VOCAB`. A row holding any other slug (an ontology type, `fact`, `handoff`) is refused and listed.
5. **C5.** `id <> entity_id AND id NOT GLOB 'tier_*' AND entity_id NOT GLOB 'tier_*'`. Structural containers stay untaggable.

C3 admits a forgotten-event row only through one of the arm's four carve-outs. C5 removes three of them: the entity root, `tier_*` ids and `tier_*` entities. That leaves `source_type = 'user_stated'` as the one forgotten-event row C1–C5 admit. Whether it stays admitted is the owner's call (Q7).

### D. Provenance and audit

Assuming Q4 resolves as recommended:

- `source_type` is not changed. It is the trust tier of the row's content (`PROVENANCE_VOCAB`, `src-tauri/src/wisdom_match.rs:51-57`). CONTRIBUTING §Mechanics by rule, Rule 2, says no CLI path may stamp `user_confirmed`, and INTENT rule 5 says a machine never raises the tier of a row it received.
- The audit is one `curated_agent_log` row in the same transaction through `log_agent_access_checked_with_summary` (`src-tauri/src/db/commit.rs:90`). Client `ct-cli`, tool `wisdom_kind_set`, operation `write`. The `target` argument is `None`: a run can span several entities, and `areas_rename` could pass one hub id (`src-tauri/src/db/areas_rename.rs:310`) only because it has one. The per-id detail lives in the summary.
- Summary JSON: `{by, to, rows, from}`. `by` is `os_account()`. `from` is a map of fact id to its old `okf_type` (a slug or null). The summary holds ids and slugs, never fact text. The map keeps every previous value recoverable from the audit row, so a wrong run can be put back by hand.
- A failed insert rolls the whole write back. No vault file is written.

### E. Frontend ontology reset

Assuming Q6 resolves as recommended, `clearTierTypedData` (`src/lib/wiki.ts:97-111`) changes its two `UPDATE` statements to skip rows whose `okf_type` is in the kind vocabulary. Rows with any other slug are cleared as today. The TypeScript side holds the four slugs in one shared constant, and a test pins it equal to Rust's `KIND_VOCAB`.

Assuming Q6 resolves as recommended, the edge `DELETE` is handled by whichever candidate fix Q6 selects. Without one, kept rows lose their edges (Q6).

This section departs from the engine's reset intent, which clears every classification so none outlives a manifest that no longer declares it (`src/lib/wiki.ts:85-96`). Rule 12 treats that as a divergence from the engine's own behavior and needs an owner reading (Q3).

### F. Supersession

Assuming Q9 resolves as recommended, `wisdom_propose_supersession` gains no `kind` parameter. A correction reaches the brain as `fact_update`, or as `fact_archive` plus `fact_add` (`src-tauri/src/librarian/synthesis.rs:768`). A `fact_update` keeps the old kind (L2-Q8). A `fact_add` takes a kind only from its deposit, and supersession deposits carry none (Lane 2 §A.7). Section A's verb repairs the resulting row when needed. The plan must trace which of the two paths a supersession takes before it relies on this.

### G. Scope guards

- Assuming Q10 resolves as recommended, the operator supplies the kind. No model proposes or chooses a kind in this lane.
- Assuming Q2 resolves as recommended, no MCP tool and no Tauri command is added.
- The fast model never decides or writes a kind (INTENT rule 6).

## Owner decisions (stop for approval)

Recommendation first, then the reason. Full grounds follow the table. **Q1 is gating.**

| # | Question | Recommended default |
|---|----------|---------------------|
| Q1 | **GATING.** Under INTENT rule 1, is a retro-tag "changing a fact", or metadata maintenance like `area`? | **No default. The owner must read it.** The `areas rename` precedent rests on "metadata, not content", and `kind` reorders brief output, so it does not transfer unexamined. |
| Q2 | Which surface writes a retag: CLI, MCP tool, Tauri app command, or a deposit the Librarian applies? | **Assuming Q1 reads "metadata maintenance": CLI only, `ct wisdom kind set`, dry-run default, mirroring `areas rename`.** It is the one shipped precedent. Its only control is the audit row, since "owner-invoked" is not enforced. If Q1 reads "changing a fact", the deposit path is the only option left. |
| Q3 | Rule 12: how does the write relate to the engine's `updateOkfType`? | **Assuming Q1 and Q2 resolve as recommended: allow a CT-side UPDATE for set, retype and clear, recorded as an owner-approved §Standing exceptions reading.** The engine op covers NULL→typed only and the CLI cannot call TypeScript. The narrower option is to limit Lane 5 to NULL→typed. |
| Q4 | What marks a retag, and is there an agent-versus-human tier? | **Leave `source_type` alone. Record the retag in one `curated_agent_log` row in the same transaction. No tier pairing.** `source_type` is the trust tier of the content, and a kind change must not mint or strip trust. |
| Q5 | Live-row UPDATE only, or UPDATE plus an outbox event? And what do peers receive in the usage fields? | **UPDATE plus one full-row outbox `Update` per row, a skew-safe `updated_at` bump, and the stored `last_accessed_at` and `access_count` copied into the payload.** The `Update` verb exists; the builder's null and 0 would zero peers' usage data on every retag. |
| Q6 | Does the ontology reset keep retags, and what happens to their edges? | **Assuming Q3 resolves as recommended: `clearTierTypedData` skips `KIND_VOCAB` slugs, and the owner picks one edge fix: re-derive edges for kept rows, clear edges only for cleared rows, or accept the loss.** Without a fix, a switch away and back leaves kept rows with no edges and no restore path. |
| Q7 | Which rows are taggable? | **Live entries only; current `okf_type` NULL or in `KIND_VOCAB`; tasks out; structural containers out (C5).** Soft-deleted, forgotten and hard-deleted rows are not live, and any other slug is an engine classification a kind would destroy. Whether a forgotten `user_stated` row stays taggable is the owner's call. |
| Q8 | Can a kind be cleared back to NULL? And does a failed id sink the run? | **Yes, with `--clear`, same audit and eligibility, only on a row whose kind is in `KIND_VOCAB`. Any refused id refuses the whole `--yes` run.** A wrong tag needs an undo, and `areas rename` never commits a partial run. |
| Q9 | Does `wisdom_propose_supersession` gain `kind` now? | **No, defer again.** A kind on the update path is silently lost under L2-Q8, and the retag verb already repairs the new row. |
| Q10 | Who picks the kind: the operator, or the Librarian LLM? | **Assuming Q1 and Q2 resolve as recommended: the operator, explicit per run.** A model-proposed kind needs a new proposal item type, so a CHECK change, plus a benchmark gate. |
| Q11 | How are targets selected, and how many per run? | **Explicit `--id` list, capped at 50 per run, no filter selector.** A kind needs a judgment per row; a filter would stamp one kind on many. |
| Q12 | Reopen L2-Q8 so `fact_update` may fill a NULL kind? | **No.** It is settled and test-pinned, and a new verb serves the existing corpus without touching the update path. |

### Q1 — the INTENT rule 1 reading (gating)

- INTENT rule 1: "No agent tool may add, change, approve or archive facts in the brain." CONTRIBUTING §Mechanics by rule, Rule 1, names the MCP connection and the `ct` CLI as the agent tools.
- **Reading A, "metadata maintenance".** `areas rename` was reconciled this way: `area` re-scopes delivery and touches no body, tag, evidence or provenance (`specs/2026-11-14-areas/spec.md:135`). For `kind` the argument is that the slug is a label on a row whose content is unchanged.
- **Reading B, "changing a fact".** `kind` is not delivery scoping. It changes what `ct recall` and `ct wisdom brief` return, and it reorders the brief through `kind_tier` (`src-tauri/src/wisdom_match.rs:357`). An agent sees `rule` and `trap` rows first. Under this reading any agent-callable write is barred, and the only compliant path is a deposit the Librarian applies (Q2 option B).
- **"Owner-invoked" is not a control.** Same-user agents can run any `ct` verb (Threat model). Under reading A the only protection is the audit row written after the fact, and it is machine-local. This spec does not claim more.
- **This spec presents neither reading as compliant by default.** The owner chooses. Q2 through Q11 are written for reading A and change under reading B.

### Q2 — write surfaces

- **Surface map (from registry and dispatch code, not comments).** MCP: none retypes a row (`src-tauri/src/mcp_server.rs:19-349`, `src-tauri/src/tool_dispatch.rs:1648-1702`). CLI: `ct wisdom areas rename` is the only column rewrite (dispatch arm `tools/src/bin/ct.rs:1263`). App: `wiki_exec` and `wiki_run` run raw SQL for the webview with no audit (`src-tauri/src/lib.rs:3589`, `:3606`).
- **Options.**
  - A. CLI verb only. Same-user agents can run it, so the control is the audit row and the dry-run default, not a gate. Available only if Q1 reads "metadata maintenance".
  - B. A deposit the Librarian applies, like a supersession: an agent files a retag request and the Librarian commits it. This keeps every fact write inside the Librarian and needs a new deposit shape, a new apply path, and likely a new item type. It is the only option compliant under reading B.
  - C. An MCP tool. This adds an agent write surface that retypes facts, the kind of tool rule 1 says "must never return".
  - D. A Tauri app command for the desktop UI. No UI for it exists; this is a later lane.
- **Reason for A (assuming Q1 reads A).** It is the smallest surface with a shipped precedent.

### Q3 — rule 12 and the engine's `updateOkfType`

- CONTRIBUTING Rule 12: "The Rust side writes the engine's tables only with the engine's own states and verbs, and goes through the engine wherever the engine exposes the operation." (`CONTRIBUTING.md:231-234`).
- **NULL→typed.** The engine exposes `updateOkfType` for exactly this (Root cause). Rule 12 therefore asks whether untyped-row tagging must route through it. The boundary is plain: the engine is TypeScript in the webview, the `ct` CLI is Rust. A CLI tag cannot call it. Routing through it means an app-side path (a webview action), which is a different surface from Q2 option A.
- **Retype and clear.** The engine has no such operation. A CT-side UPDATE is a CT-invented operation. Rule 12 allows that only where `CONTRIBUTING.md` §Standing exceptions records an owner-approved divergence (`CONTRIBUTING.md:68-75`, INTENT rule 12).
- **Section E.** The reset exists to clear every classification on a manifest switch (`src/lib/wiki.ts:85-96`). Skipping kind slugs diverges from that intent. It needs the same owner reading.
- **Options.**
  - A. A CT-side UPDATE for set, retype and clear, with a new §Standing exceptions entry. Recommended, assuming Q1 and Q2 resolve as recommended. It is the only way the CLI can serve all three operations.
  - B. Limit Lane 5 to NULL→typed, routed through `updateOkfType` from the app. No exception needed for tagging, but wrong tags cannot be fixed, and section E still needs a ruling.
  - C. A hybrid: NULL→typed through the engine from the app, retype and clear through the CLI under the exception.
- **Cost of A:** a standing exception is a class-wide ruling. The owner may prefer a single-PR waiver in this spec's Errata instead. That is the owner's choice.

### Q4 — provenance

- A retag has no deposit bytes to derive a `source_type` from. The `librarian_inferred` / `user_confirmed` pairing marks who vouched for the **content** (`src-tauri/src/wisdom_match.rs:51-57`).
- Writing either value on a retag would change recall provenance output and the human-trust display. CONTRIBUTING Rule 2 says no CLI path may stamp `user_confirmed`. INTENT rule 5 says a machine never raises a received fact's tier.
- No sibling column on `llm_wiki_entries` records who set the kind, and adding one is schema work this spec rules out. `last_verified_by` means verification, so overloading it is wrong.
- **So the audit row carries it**, with the honest limit that the row is machine-local. A peer sees the new `okf_type` and `updated_at`, never who set it.
- **If the owner wants an in-row stamp:** a new column and a migration, with a number pinned from `db/schema.rs` and `db/connection.rs`. That needs its own grounds and is not drafted here.

### Q5 — sync vehicle and peer usage fields

- **Live-row UPDATE only** leaves every peer untyped. Bundles do not help: Merge skips an id the peer already holds (`src-tauri/src/db/bundle_apply.rs:448-452`).
- **A new outbox verb is not needed.** `OutboxOperation::Update` exists (`src-tauri/src/db/outbox_format.rs:17-21`) and `areas rename` pushes full-row `Update` rows (`src-tauri/src/db/areas_rename.rs:286-293`).
- **Does a peer's older untyped row re-lose the kind?** Only if the sink orders by something other than `updated_at`. CT cannot test that, because it has no inbound applier. This spec states it as an assumption about the sink, as the areas spec does. The skew-safe bump (`src-tauri/src/db/areas_rename.rs:192-207`) is the part CT controls.
- **Usage fields.** The builder hard-codes `last_accessed_at` null and `access_count` 0 (`src-tauri/src/db/commit.rs:1414-1415`). Every retag would zero those fields on any sink that applies the payload whole. Recommended: copy the stored values from the captured row into the payload, at the retag call site only.
- Lane 2's parity rule still binds: column and outbox payload carry the same `okf_type`.

### Q6 — frontend ontology reset

- `clearTierTypedData` NULLs every non-NULL `okf_type` on entries and tasks for an entity, then deletes **all** edges for that entity (`src/lib/wiki.ts:97-111`, edges at `:107-110`). It runs on every manifest switch (`src/lib/wiki.ts:150-152`). The backfill then scans only `okf_type IS NULL` rows (`src/lib/wiki.ts:76-80`, `:156-158`).
- So today a manifest switch wipes **Lane 2 deposit kinds as well as any retag**, and does it locally only (`wiki_run` has no outbox). Peers keep their kinds; this machine loses them. This gap predates Lane 5.
- The reset's stated reason is that stale types must not outlive a manifest that no longer declares them (`src/lib/wiki.ts:90-94`). That holds for ontology slugs. It does not hold for the four kinds: `kind_for` filters through `KIND_VOCAB` (`src-tauri/src/wisdom_match.rs:349`) and recall never consults the manifest. The reset has no undo, because the engine has no snapshot API (`src/lib/wiki.ts:182-189`).
- **Full cost of skipping kind slugs.** The edge `DELETE` is unconditional, and the backfill never revisits a typed row. After a switch away and back, every kept kind-typed row (Lane 2 deposits, engine-backfilled kinds, and retags) ends with **no edges**. The rollback path in the catch block reclassifies from the just-cleared state by backfill, so it does not restore them either (`src/lib/wiki.ts:182-189`). Kept rows are typed and edgeless.
- **Candidate fixes** (the owner picks one):
  - A. Re-derive edges for kept rows after the backfill. This needs an engine call this spec has not found; the plan must locate it.
  - B. Clear edges only for rows the reset clears. Edge rows are keyed by entity, not by type, so this needs a join the current statement does not have.
  - C. Accept the loss and document it.
- **Cost of the recommendation:** under a manifest that does not declare the four slugs, a row keeps a type the manifest does not know.
- **Second order:** under `schema-software-org` the engine backfill may type NULL rows with kind-vocabulary slugs on its own (manifest `:70-88`). A row an operator cleared (Q8) can be refilled by that path. This spec does not stop it.
- **Off-lane divergence.** Tracing this reset surfaced a divergence between the app's reset and the engine's intent that is not Lane 5's to fix. It is filed as issue #451. This spec takes only the keep-kinds decision, not that issue's content.

### Q7 — eligibility

- **Entries or tasks.** Recall and the brief read kind from entries only (`src-tauri/src/wisdom_match.rs:1153`). Tasks have the column (`src-tauri/src/db/okf_ddl.rs:110`) but no kind consumer. The sso9 migration retyped both tables because it moved ontology types, not kinds (`src-tauri/src/db/connection.rs:2468-2476`).
- **Liveness.** C2 drops soft-deleted rows. C3 drops forgotten-event rows except the arm's carve-outs. Hard-deleted rows are absent. Soft-deleted rows are tombstones the peers were already told to delete, so a tag there is lost work. Traced: `entry_not_forgotten_arm_for` → `forgotten_entry_arm` → `FORGOTTEN_ENTRY_ARM_SQL` (`src-tauri/src/wisdom_match.rs:984`, `:949`, `:961`).
- **Structural containers.** C5 refuses the entity root, `tier_*` ids and `tier_*` entities. They are containers, not statements.
- **The remaining carve-out.** After C5, a forgotten-event row that is `source_type = 'user_stated'` is still admitted by C3 (`src-tauri/src/wisdom_match.rs:961`). The owner decides whether a person's own forgotten row should be taggable. If not, the verb adds `source_type <> 'user_stated'` for forgotten rows.
- **Pre-v19 shape.** The arm is an empty string there (`src-tauri/src/wisdom_match.rs:950-951`). The verb refuses on such a brain rather than run unguarded.
- **Other slugs.** `okf_type` is shared with the engine ontology (INTENT rule 12). Overwriting `Person` or `handoff` with `rule` destroys an engine classification.

### Q8 — clear, and partial runs

- Recommended: `--clear` sets NULL on a row whose kind is in `KIND_VOCAB`, with the same audit and outbox as a retag, `to` null. It refuses a row holding any other slug.
- **Whole-run refusal.** Under `--yes`, one refused id refuses the run. This is `areas_rename`'s posture: it commits all captured rows or none (`src-tauri/src/db/areas_rename.rs:227-233`). The cost is that a typo in one id blocks the others. The dry run shows the whole classification first.
- **Cost of clear:** a NULL row is open to the engine backfill after a manifest switch (Q6).

### Q9 — supersession-kind linkage

- Lane 2 deferred it here (`specs/2026-11-28-deposit-kind-guidance/spec.md:61`). A supersession is a deposit under `agents/supersessions/` (`src-tauri/src/wisdom_deposit.rs:1549-1600`). The Librarian turns corrections into `fact_update` or `fact_archive` plus `fact_add` (`src-tauri/src/librarian/synthesis.rs:768`).
- Under L2-Q8 a kind on a `fact_update` is lost with no signal. Giving the parameter only makes sense if L2-Q8 reopens (Q12).
- The replacement row copies the old kind on the update path (`src-tauri/src/db/commit.rs:4549-4551`). The retag verb fixes the new row.

### Q10 — who decides the kind

- The deferral line says "Librarian kind-tagging" (`specs/2026-11-28-deposit-kind-guidance/spec.md:49`). Lane 2 rejected "the model chooses the kind" for itself and left it open for Lane 5 (same spec, Rejected alternatives).
- **Option A, the operator picks (recommended, assuming Q1 and Q2 resolve as recommended).** No model is involved. The Librarian-framed deferral is then not what this lane delivers. The owner must either name a successor lane for Librarian-driven tagging or retire the deferral explicitly.
- **Option B, the Librarian LLM proposes.** It needs a new item type, so a CHECK change on `curated_proposal_items` (`src-tauri/src/db/okf_ddl.rs:255`), a commit arm, and a recall-effect benchmark like Lane 2's. That is schema work and a separate lane. It also answers Q1 differently: a Librarian commit is the rule-1-clean path.
- INTENT rule 6 bars only the fast model, not the Librarian LLM. This is a scope call, not a rule bar.
- The engine already types NULL rows with an LLM on a manifest switch (Root cause). The owner may prefer to rely on it and keep Lane 5 to explicit tagging.

### Q11 — selection and cap

- Explicit ids come from `ct recall` and `ct wisdom brief`, which already return fact ids and kinds.
- A filter such as "all untyped rows in entity X" with one `--kind` would stamp one kind on many rows.
- The cap of 50 has no measured basis. The owner may pick another number. It bounds one transaction and one audit summary.
- A read-only `ct wisdom kind list --untyped` would help an operator find rows. It is not in the recommended scope; the owner may add it.

### Q12 — reopen L2-Q8

- A `fact_update` that fills a NULL kind would let a deposit with `kind:` repair an untyped row through the Librarian. That keeps every fact write inside the Librarian for that repair path.
- It reverses a settled, test-pinned ruling (`src-tauri/src/db/commit.rs:4531-4564`). It also covers only rows a new deposit happens to touch, not the existing corpus.
- Recommended: no. Reopening is an owner act.

## Test plan

Each test assumes the recommended resolution of the question named. Tests change with the answer.

1. **Door** (Q2, Q11). `--kind` outside `KIND_VOCAB` fails before any database read. `--kind` with `--clear` is refused. More ids than the cap are refused.
2. **Dry run** (Q2). Without `--yes` the database is byte-unchanged, including `curated_agent_log` and the outbox. The preview prints the eligible, unchanged and refused classification. A too-old brain bails with an upgrade hint and does not migrate, as `areas rename` does.
3. **Retag a NULL row** (Q7). The row ends with `okf_type = 'rule'`. `ct recall` and `ct wisdom brief` return `kind: rule`, and the brief places it at tier 0.
4. **Change a wrong kind** (Q7). `lesson` → `trap`.
5. **Untouched columns** (Q4). `source_type`, `confidence`, `body`, `tags`, `source_ref` and `lifecycle_status` are equal before and after.
6. **Eligibility refusals** (Q7). One case each: a soft-deleted row; a forgotten-event row whose `source_type` is not `user_stated` (the non-carve-out case); an entity root row; a `tier_*` row; an absent id; a row holding `fact`; a row holding an ontology slug; a task id. Each is listed with its reason.
7. **Carve-out** (Q7). A forgotten-event `user_stated` row is admitted or refused as the owner rules. The test pins that answer.
8. **Whole-run refusal** (Q8). A `--yes` run with one eligible id and one refused id writes nothing: no UPDATE, no outbox row, no audit row. The report lists the refused id.
9. **No-op retags** (Q8). A run whose ids already hold the target kind reports them "unchanged" and writes nothing. A mixed run changes only the eligible rows: no `updated_at` bump, outbox `Update` or audit entry for the unchanged ones.
10. **Atomicity** (Q5). A forced changed-row-count mismatch rolls back the UPDATE, the outbox rows and the audit row.
11. **Outbox parity** (Q5). Each retagged row has one outbox `Update` whose `okf_type` equals the column. `updated_at` rises under a skewed-back clock. The payload's `last_accessed_at` and `access_count` equal the stored values, not null and 0. `areas rename`'s payload is unchanged.
12. **Audit** (Q4). One `curated_agent_log` row with client `ct-cli`, tool `wisdom_kind_set`, a null target, and a summary holding `by`, `to`, `rows` and the per-id `from` map, with no fact text. A forced audit-insert failure rolls the write back.
13. **Clear** (Q8). `--clear` sets NULL on a kind-typed row and refuses an ontology-typed row. The audit `from` map holds the old kind.
14. **Supersession** (Q9). The replacement row carries the old kind on the update path, and the retag verb changes it.
15. **Ontology reset, round trip** (Q6). A row typed `trap` survives `clearTierTypedData`; an ontology-typed row is cleared. The test then runs switch away and back and asserts the edge outcome the owner chose: re-derived edges, edges cleared only for cleared rows, or the documented loss. A rollback case (a failing backfill) asserts the same outcome. The TypeScript and Rust vocabularies are equal.
16. **No model path** (Q10). The verb makes no provider call.
17. **No schema drift.** The migration version and the schema tests are unchanged.

## Two-machine test obligations

CONTRIBUTING §G2 (`CONTRIBUTING.md:51-53`) gates ingest and reconcile changes with the two-machine test. A retag is not an ingest, but it syncs, so this spec applies the same tests. Assuming Q5 resolves as recommended:

- A retag on machine A reaches the outbox as one `Update` per row, with the new `okf_type` and a greater `updated_at`. CT can pin its writer side only. The sink-side apply is an assumption (`specs/2026-11-14-areas/spec.md:136`).
- Machine B's bundle import does not overwrite a retagged row, and does not carry the retag onto a row it already holds (`src-tauri/src/db/bundle_apply.rs:448-452`). A test pins the skip.
- Machine B never re-types a row it received. No receive path calls the new verb.
- Two machines that retag the same row differently resolve by `updated_at` at the sink. This spec states that and does not test it.
- A retag of a soft-deleted row is refused on the machine that holds the tombstone, so no `Update` follows a `Delete` from that machine.
- Only the ingesting machine may retire a fact. This change touches no retire path. The existing retire-ownership tests must still pass.

## Privacy

The verb sends nothing to a provider. Its audit summary holds fact ids and kind slugs, never fact text. The report prints ids and slugs only.

## INTENT alignment

This section does not assert compliance where the reading is open.

- **Rule 1: open.** Whether a retro-tag is "changing a fact" is Q1, and the owner has not ruled. Under reading A the CLI verb rests on the `areas rename` precedent, with "owner-invoked" unenforced and the audit row as the only control. Under reading B only a Librarian-applied deposit is available (Q2 option B). Neither is compliant by default.
- Rule 2: assuming Q4 resolves as recommended, `source_type` is untouched, so the verb cannot mint or strip human trust.
- Rule 5: assuming Q5 resolves as recommended, a retag reaches peers through the outbox, and no machine raises a received row's tier.
- Rule 6: the fast model never decides a kind.
- Rule 12: open. Whether CT may write `okf_type` itself, given the engine's `updateOkfType`, and whether section E may diverge from the engine's reset, is Q3. Assuming Q7 resolves as recommended, the verb never overwrites a non-kind engine type.
- Rule 13: the verb reaches the live brain only through the `ct` tool.
- Gates: CONTRIBUTING §G2 and the two-machine obligations above apply. No recall matcher SQL changes, so the recall benchmark gates are not triggered. The brief's tier order does change for retagged rows; test 3 covers it.

## Files touched

Assuming Q2, Q3, Q5, Q6 and Q7 resolve as recommended:

- `tools/src/bin/ct.rs` and `tools/src/cmds.rs`: the `kind set` subcommand and its runner.
- A new `src-tauri/src/db/kind_retag.rs` (the name is a suggestion), modeled on `src-tauri/src/db/areas_rename.rs`, exported from `src-tauri/src/db/mod.rs`.
- `src/lib/wiki.ts`: `clearTierTypedData` skips `KIND_VOCAB` slugs and applies the Q6 edge fix, plus its TypeScript tests.
- `CONTRIBUTING.md` §Standing exceptions: the Q3 entry, if the owner takes option A.
- Docs: the config reference and the `ct` help text.
- Read-only dependencies: `src-tauri/src/wisdom_match.rs` (`KIND_VOCAB`, the forgotten arm) and `src-tauri/src/db/commit.rs` (`wiki_fact_outbox_payload`, `push_entries_outbox`, the audit helper).

No database migration. No schema change. `src-tauri/src/mcp_server.rs` and `src-tauri/src/tool_dispatch.rs` are untouched.

## Rejected alternatives

Rejected on settled grounds only. Open choices are in the questions above.

- **A new `kind` column.** `okf_type` already is the kind (`specs/engine-9x-adoption/spec.md:74`), and no column means no migration.
- **Extending `fact_update`.** L2-Q8 is settled and test-pinned (`src-tauri/src/db/commit.rs:4531-4564`). Only the owner can reopen it (Q12).
- **Raw SQL through `wiki_run` or direct database writes.** They bypass the outbox and the audit, and INTENT rule 13 forbids the second.

## Errata

None at draft.
