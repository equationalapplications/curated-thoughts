# Investigation — issue #440: agent-readable read-only surface (contradiction report + pending-signature queue)

**Date:** 2026-12-05
**Session:** Tessera kanban-2 (thread 1576700037201666129)
**Issue:** equationalapplications/curated-thoughts#440
**Status:** Converged; backbone of the spec.

## 1. Problem

Issue #440 (owner-requested 2026-12-04, ruling folded into curated-thoughts-integrations#98 / PR #123) asks for a **strictly read-only** agent surface over two #346 data sets so the CTI executive digest can deliver the owner's digest where the owner works:

- the **contradiction report** (#346 W8.2),
- the **pending-signature queue** (#346 W6.2, "a person's own corrections waiting for a signature"). "Read-only" throughout this doc means *no brain-content mutation* — the MCP reads' one by-design write is their fail-closed access-audit row (§4).

Scope guard from the issue (binding): reversal and human signing stay app-only — only the read half crosses to agents. The surface choice (CLI and/or MCP) is delegated: "CT's lane to choose". Consumer: the CTI digest skill ships in a follow-up CTI lane (CTI #124) **gated on this issue**.

## 2. Verified current state (live tree + live binaries, 2026-12-05)

Read logic exists today and is reachable only from the Tauri app:

| What | Where | Notes |
|---|---|---|
| `contradiction::report(&Connection, &ReportFilter) -> Result<Vec<ReportRow>>` | `src-tauri/src/db/contradiction.rs:137` | Pure read over `contradiction_log` + joined entries; the function is app-agnostic (takes `&Connection`). `ReportRow.reason` is reduced to its code only (`contradiction.rs:173`, via `reason_code` `:81`) — the stored remainder JSON never reaches agents |
| `ReportFilter` (`since_ms`, `limit`, `before_ms`, `before_id` — keyset cursor) | `src-tauri/src/db/contradiction.rs` (struct directly above `report`) | Already supports "what is new" + pagination |
| `ReportRow` (15 fields incl. `target_title`, `incoming_title`, `proposal_status`, `can_reverse`, `can_retire_older`) | same file (`:60-77`) | `can_reverse`/`can_retire_older` are informational booleans, not write affordances |
| `signature_list(&Connection) -> Result<Vec<SignatureRow>>` | `src-tauri/src/db/queue.rs:513` | Gated by `confirmations.enabled` (returns `[]` when off, DD9); desktop-reviewer filter per PR #441 owner amendment (Q3=No); `SignatureRow` has **no timestamp field** (identity = `fact_id`/`proposal_id`) |
| App command `contradiction_report_cmd` | `src-tauri/src/timeline_api.rs:20` | Timeline tab only |
| App commands `contradiction_reverse_cmd` / `contradiction_retire_older_cmd` | `src-tauri/src/timeline_api.rs:30,38` | Write half — stays app-only (DD11), untouched by this lane |
| App command `signature_list_cmd` | `src-tauri/src/queue_api.rs:40` | QueueMode only |

Both functions already take a bare `&Connection` — an agent surface can call them verbatim, with **zero logic duplication** and zero risk of divergence from the app's list.

### Absence of any agent surface (verified on live binaries)

- **CLI** (`ct` → `ct-3.31.0`, installed 2026-12-05 12:31): `ct --help` and `ct wisdom --help` list no contradiction/signature subcommand. `git grep contradiction tools/src` on origin/main returns nothing.
- **MCP sidecar** (`/usr/bin/curated-thoughts-mcp`, live binary): tool registry in `src-tauri/src/mcp_server.rs` holds the 17 tools — vault ×4 (`semantic_search`, `related_chunks`, `write_note`, `upsert_index_entry`), wiki ×4 (`search`, `context`, `get_ontology`, `traverse_graph`), curated ×5 (`recall_context`, `get_wiki_entry`, `search_code`, `proposals_list`, `queue_list`), wisdom ×4 (`deposit`, `deposit_status`, `propose_supersession`, `pending`) — registry entries at `mcp_server.rs:19-313` (last `#[tool(` attribute at `:312`, `wisdom_pending` entry at `:313`). A `strings` sweep of the live binary finds no `curated_contradictions`/`curated_signature*` tool name — the only "contradiction" hits are librarian-guidance prompt text. (A raw stdio JSON-RPC probe of a second sidecar instance produced no response — the live sidecar for this session's brain appears to be single-instance; the `strings` sweep plus the registry read are the live-binary evidence of record.)

### Governing rulings checked (standing-ruling sweep)

- **DD11** (`specs/2026-12-03-contradiction-precedence/spec.md:477-480`): "Only the app reverses… **No agent surface (MCP or CLI) reverses.** Veto alternative: report rows are read-only." DD11 bounds the **write** half only. It never gated reads, and its veto alternative even names read-only report rows as acceptable. A read surface is compatible with DD11 as written.
- **#346 W6.2 item 5 — the binding read rule this lane amends** (`specs/2026-12-03-contradiction-precedence/spec.md:836`): "**No agent surface lists or signs (INTENT rule 2).**" The #346 spec's status is `Implemented` (`:4`), so this is a binding spec rule, not just the mirrored code comment at `queue.rs:510`. **The owner's #440 ruling (issue #440, 2026-12-04, folded into CTI #98 / CTI PR #123) amends the *listing* half of W6.2 item 5**: the issue explicitly asks for an agent-readable read of the pending-signature queue under a binding strictly-read-only scope guard, and reading writes no trust (INTENT rule 2 governs app-written attestations/confirmations — write properties). The *signing* half stands unchanged: signing stays app-only. Consequences the spec MUST carry:
  - The #440 spec states the amendment explicitly: "supersedes #346 W6.2 item 5's *listing* half; the *signing* half is unchanged."
  - The same PR adds a dated errata line to the #346 spec's W6.2 section noting the listing half's amendment by issue #440.
  - The stale code comment (`queue.rs:510`, "App-only (INTENT rule 2): no agent surface lists or signs") is amended in the same commit to match: "Signing is app-only (INTENT rule 2, DD11); listing is exposed read-only to agents per issue #440."
- **INTENT rule 2** (`INTENT.md:90`): human trust requires app-written attestations/confirmations — a **write** property. Reading the signature queue writes no trust.
- **D2 / confirm-deny FRONTEND-ONLY** (`queue.rs:632-635`): governs confirm/deny **writes** ("NO MCP tool, NO CLI wrapper, NO dispatch registration") — unaffected by a read surface.
- **PR #441 owner amendment** (referenced `queue.rs:518-524`): CLI approvals resolve at agent tier and never count as the person's confirmation — the signing boundary survives any read surface; this lane adds no approval path.

## 3. Surface recommendation (CT's lane to choose)

**Recommend BOTH surfaces, as thin shells over the same db functions** — matching the repo's dual-surface precedent for agent reads (`curated_proposals_list` MCP + `ct proposals list` CLI; `curated_queue_list` MCP):

- **MCP**: `curated_contradictions` (params mirroring `ReportFilter`: optional `since_ms`/`limit`/`before_ms`/`before_id`) and `curated_signature_list` (no params). Follow the `curated_queue_list` pattern end-to-end: rmcp `#[tool]` registry entry (`mcp_server.rs`), empty-params struct + match arm in `tool_dispatch.rs` (`CuratedQueueListParams` at `tool_dispatch.rs:1059`, arm at `:1581`, dispatcher `dispatch_curated_queue_list` at `:1246`), fail-closed read access logging (`log_curated_access_rw(…, "read")`).
- **CLI**: `ct wisdom contradictions [--json] [--since-ms N] [--limit N] [--before-ms N] [--before-id S]` and `ct wisdom signatures [--json]`. Read-only DB open per the `ct proposals harvest`/`areas check` precedent — `SQLITE_OPEN_READ_ONLY`, never migrates (precedent sites: `tools/src/cmds.rs:2738,2917,3036,3078`).

Rejected alternatives:
- *MCP-only*: the `ct` CLI is INTENT's canonical agent surface and reaches ports that never configure the sidecar; the digest consumer (CTI) serves five ports.
- *CLI-only*: agents' programmatic path is MCP; a schema-less text read forces every port to parse CLI output, and the digest wants structured JSON (CLI carries `--json` too, but MCP gives tool schemas).

The issue's example name `curated_contradictions` and `ct wisdom contradictions --json` are adopted as-is. Final naming is the spec author's call within these bounds.

## 4. Consumer-facing facts the digest lane needs (record here, act in CTI #124)

- The MCP tool count moves 17 → 19 (curated ×5 → ×7; vault/wiki/wisdom unchanged at 4/4/4). The CTI-side compatibility mechanism is tier-minimum based, controller-verified live 2026-12-05: `curated-thoughts-integrations/shared/compat.yaml` tier `v2.5-full` sets `tools: 14` as "the tier MINIMUM (the doctor's >= threshold)", and the tier is "detected from the live tool count, not from a version string" — 19 ≥ 14 stays green; the CTI follow-up lane should mirror the new count/notes in `compat.yaml` (its notes block already documents generation counts, e.g. "current CT builds (3.29.x) ship 17"). CT's own doctor (`src-tauri/src/doctor/mod.rs`) carries no tool-count check.
- The signature queue rows carry **no timestamp** — "nothing changed since yesterday" detection must diff the identity set (`fact_id` + `proposal_id`), not timestamps. `ReportRow.id` + `created_at` + the cursor filter cover the report side.
- Both MCP reads, like every curated read tool, write one fail-closed **access-audit row** (`log_curated_access_rw`, `tool_dispatch.rs:1625-1641` — routed through the lazy RW connection because the readonly connection cannot INSERT; a failed log write fails the tool call). "Read-only" for these surfaces means *no brain-content mutation*; the audit row is by-design and desirable (the digest's reads are visible in the agent-access audit).
- `SignatureRow` content is the person's own unvouched corrections; the digest presents them as "waiting for your signature", never as trusted facts (INTENT rule 2 context for the CTI skill author).

## 5. Proposed fix directions (for the spec)

1. New thin read commands `ct wisdom contradictions` / `ct wisdom signatures` in `tools/src/` (clap, `--json` output, read-only DB open — `SQLITE_OPEN_READ_ONLY`, never migrates —, canonical `brain.db` path from the config so the DD9 gate and flag-unsigned mode read real config: `signature_list` reads `confirmation_enabled_for_db(conn.path())` and `contradiction_config_for_db(conn.path())`, `queue.rs:514,546`). No `--yes` anywhere; no write path.
2. New MCP read tools `curated_contradictions` / `curated_signature_list` registered in `mcp_server.rs` + dispatched in `tool_dispatch.rs`, delegating to `contradiction::report` / `queue::signature_list` verbatim. Each read's only write is its fail-closed access-audit row (§4).
3. Amendment records (not just comment hygiene): the #440 spec carries the explicit W6.2-item-5 amendment; the same PR adds the dated errata line to the #346 spec and fixes the mirrored `queue.rs:510` comment (§2, ruling bullet for exact wording).
4. Old-schema behavior, specified per surface (not blanket): a brain predating `contradiction_log` makes the **report** read fail with a raw "no such table" from `prepare` — both the CLI (`ct wisdom contradictions`) and the MCP tool (`curated_contradictions`) refuse structured: the CLI with the engine's `UPGRADE_HINT` plus a JSON error object and exit `Ok(1)` (mirroring `wisdom_areas_check_cmd`, `tools/src/cmds.rs:3036-3037`); MCP with a tool error carrying `UPGRADE_HINT`. The **signatures** read is conditional: `signature_list` queries `contradiction_log` only in flag mode (`queue.rs:549-551`, gated by `contradiction_config_for_db`) — in default `auto` mode it succeeds on old brains, so the CLI test pins THAT behavior (success on a pre-#346 brain in `auto` mode; structured refusal in flag mode). Tests in item 5 cover all three cases + the MCP error shape.
5. Tests: dispatch unit tests mirroring the `dispatch_curated_queue_list` battery; CLI `--json` shape tests (report rows: 15 fields per §2); a pin that the MCP dispatcher runs on the readonly `ctx.conn` and writes only via `log_curated_access_rw`; a CLI test that `confirmations.enabled=false` makes `ct wisdom signatures --json` output `[]` (DD9); the §5.4 old-schema battery (report refusal CLI+MCP, signatures auto-mode success, signatures flag-mode refusal).
6. Docs: `docs/config-reference.md` / README command list touch-points per repo conventions.

Out of scope: reversal/retire_older (stay app-only, DD11), signing/confirm/deny (app-only, D2), the CTI digest skill itself (CTI #124), new config keys, schema changes (none needed — both reads sit on existing tables), and any brain-content write path on the new surfaces (no `--yes`; the access-audit row per §4 is the only write).

## Revision history

- **Rev 3 (2026-12-05):** folded the two APPROVE-WITH-NITS deltas from the Opus r2 delta review ($0.38, session 6dbf302c): §5.4 now specifies MCP old-schema behavior (tool error carrying `UPGRADE_HINT` + dispatch test) and corrects the signatures-read premise — `signature_list` touches `contradiction_log` only in flag mode (`queue.rs:549-551`), so old-brain behavior is pinned per mode (auto: success; flag: structured refusal), replacing the blanket "refusal for both".
- **Rev 2 (2026-12-05):** folded Opus step-0 review r1 ($0.70, session 5db26fff): M1 — the listing ban is a binding #346 spec rule (W6.2 item 5, `spec.md:836`), not just a code comment; §2 now carries the ruling analysis and §5 item 3 the amendment mechanics (spec amendment + dated #346 errata + comment fix). m1 — tool family counts corrected to 4/4/5/4 (curated ×7 after). m2 — ReportRow is 15 fields; added the reason-code reduction note. m3 — old-schema refusal path specified (UPGRADE_HINT + JSON error, exit Ok(1)). m4 — "never mutates" precision: the fail-closed access-audit row is the only write on the MCP path. m5 — canonical brain.db path requirement + DD9-empty CLI test added. Doctor claim replaced with the controller-verified `compat.yaml` tier-minimum cite.
- **Rev 1 (2026-12-05):** initial investigation, committed `442f4f5e`.

## 6. Open questions

- None blocking the spec. Naming variants inside §3's bounds are the spec author's call; anything outside them (e.g. a different command family) returns to the owner with the draft PR.

## 7. Resource / coordination notes

- Lane worktree: `/mnt/kv-work/build/worktrees/curated-thoughts/ct-440-read-surface`, branch `lane/440-digest-read-surface` off `origin/main` `fa76c812` (release 3.31.0 head). Fresh-worktree prereqs done: sidecar placeholder touched, `node_modules` symlinked.
- Sibling cargo build live at lane open (heavy-build.owner pid 77751, `ct` release build — sibling session's install); no cargo needed until the implementation gate, which queues behind the owner file per the resource protocol.
- Kanban card `t_091d5637` claimed (TTL 86400) on board `curated-thoughts`.
