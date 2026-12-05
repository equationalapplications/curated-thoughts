# Investigation — issue #440: agent-readable read-only surface (contradiction report + pending-signature queue)

**Date:** 2026-12-05
**Session:** Tessera kanban-2 (thread 1576700037201666129)
**Issue:** equationalapplications/curated-thoughts#440
**Status:** Converged; backbone of the spec.

## 1. Problem

Issue #440 (owner-requested 2026-12-04, ruling folded into curated-thoughts-integrations#98 / PR #123) asks for a **strictly read-only** agent surface over two #346 data sets so the CTI executive digest can deliver the owner's digest where the owner works:

- the **contradiction report** (#346 W8.2),
- the **pending-signature queue** (#346 W6.2, "a person's own corrections waiting for a signature").

Scope guard from the issue (binding): reversal and human signing stay app-only — only the read half crosses to agents. The surface choice (CLI and/or MCP) is delegated: "CT's lane to choose". Consumer: the CTI digest skill ships in a follow-up CTI lane (CTI #124) **gated on this issue**.

## 2. Verified current state (live tree + live binaries, 2026-12-05)

Read logic exists today and is reachable only from the Tauri app:

| What | Where | Notes |
|---|---|---|
| `contradiction::report(&Connection, &ReportFilter) -> Result<Vec<ReportRow>>` | `src-tauri/src/db/contradiction.rs:137` | Pure read over `contradiction_log` + joined entries; the function is app-agnostic (takes `&Connection`) |
| `ReportFilter` (`since_ms`, `limit`, `before_ms`, `before_id` — keyset cursor) | `src-tauri/src/db/contradiction.rs` (struct directly above `report`) | Already supports "what is new" + pagination |
| `ReportRow` (14 fields incl. `target_title`, `incoming_title`, `proposal_status`, `can_reverse`, `can_retire_older`) | same file | `can_reverse`/`can_retire_older` are informational booleans, not write affordances |
| `signature_list(&Connection) -> Result<Vec<SignatureRow>>` | `src-tauri/src/db/queue.rs:513` | Gated by `confirmations.enabled` (returns `[]` when off, DD9); desktop-reviewer filter per PR #441 owner amendment (Q3=No); `SignatureRow` has **no timestamp field** (identity = `fact_id`/`proposal_id`) |
| App command `contradiction_report_cmd` | `src-tauri/src/timeline_api.rs:20` | Timeline tab only |
| App commands `contradiction_reverse_cmd` / `contradiction_retire_older_cmd` | `src-tauri/src/timeline_api.rs:30,38` | Write half — stays app-only (DD11), untouched by this lane |
| App command `signature_list_cmd` | `src-tauri/src/queue_api.rs:40` | QueueMode only |

Both functions already take a bare `&Connection` — an agent surface can call them verbatim, with **zero logic duplication** and zero risk of divergence from the app's list.

### Absence of any agent surface (verified on live binaries)

- **CLI** (`ct` → `ct-3.31.0`, installed 2026-12-05 12:31): `ct --help` and `ct wisdom --help` list no contradiction/signature subcommand. `git grep contradiction tools/src` on origin/main returns nothing.
- **MCP sidecar** (`/usr/bin/curated-thoughts-mcp`, live binary): tool registry in `src-tauri/src/mcp_server.rs` holds the 17 tools (`vault_*` ×4, `wiki_*` ×5, `curated_*` ×6, `wisdom_*` ×5 — registry entries at lines 19–313; no contradiction/signature entry). A `strings` sweep of the live binary finds no `curated_contradictions`/`curated_signature*` tool name — the only "contradiction" hits are librarian-guidance prompt text. (A raw stdio JSON-RPC probe of a second sidecar instance produced no response — the live sidecar for this session's brain appears to be single-instance; the `strings` sweep plus the registry read are the live-binary evidence of record.)

### Governing rulings checked (standing-ruling sweep)

- **DD11** (`specs/2026-12-03-contradiction-precedence/spec.md:477-480`): "Only the app reverses… **No agent surface (MCP or CLI) reverses.** Veto alternative: report rows are read-only." DD11 bounds the **write** half only. It never gated reads, and its veto alternative even names read-only report rows as acceptable. A read surface is compatible with DD11 as written.
- **INTENT rule 2** (`INTENT.md:90`): human trust requires app-written attestations/confirmations — a **write** property. Reading the signature queue writes no trust. The doc comment on `signature_list` ("App-only (INTENT rule 2): **no agent surface lists** or signs", `queue.rs:510`) states a stronger rule than rule 2 itself; the owner's #440 ask supersedes the "lists" half. In-lane hygiene fix: amend the comment to "signing is app-only (DD11, INTENT rule 2); listing is exposed read-only to agents per issue #440".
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

- The MCP tool count moves 17 → 19. CTI's `compat.yaml` was pinned to the "17-tool generation" in PR #123; the CTI follow-up lane must mirror the count/tool additions. CT-side doctor thresholds are `>=`-style, so no CT breakage.
- The signature queue rows carry **no timestamp** — "nothing changed since yesterday" detection must diff the identity set (`fact_id` + `proposal_id`), not timestamps. `ReportRow.id` + `created_at` + the cursor filter cover the report side.
- `SignatureRow` content is the person's own unvouched corrections; the digest presents them as "waiting for your signature", never as trusted facts (INTENT rule 2 context for the CTI skill author).

## 5. Proposed fix directions (for the spec)

1. New thin read commands `ct wisdom contradictions` / `ct wisdom signatures` in `tools/src/` (clap, `--json` output, read-only DB open, no migration, no `--yes` anywhere).
2. New MCP read tools `curated_contradictions` / `curated_signature_list` registered in `mcp_server.rs` + dispatched in `tool_dispatch.rs`, delegating to `contradiction::report` / `queue::signature_list` verbatim.
3. Hygiene: amend the stale `queue.rs:510` doc comment (see §2 rulings).
4. Tests: unit coverage for the dispatchers (mirror `dispatch_curated_queue_list` tests), CLI `--json` shape tests, and a pin that both surfaces open read-only (no migration on a stale-schema brain).
5. Docs: `docs/config-reference.md` / README command list touch-points per repo conventions.

Out of scope: reversal/retire_older (stay app-only, DD11), signing/confirm/deny (app-only, D2), the CTI digest skill itself (CTI #124), new config keys, schema changes (none needed — both reads sit on existing tables), and any write path on the new surfaces (no `--yes`, never mutates).

## 6. Open questions

- None blocking the spec. Naming variants inside §3's bounds are the spec author's call; anything outside them (e.g. a different command family) returns to the owner with the draft PR.

## 7. Resource / coordination notes

- Lane worktree: `/mnt/kv-work/build/worktrees/curated-thoughts/ct-440-read-surface`, branch `lane/440-digest-read-surface` off `origin/main` `fa76c812` (release 3.31.0 head). Fresh-worktree prereqs done: sidecar placeholder touched, `node_modules` symlinked.
- Sibling cargo build live at lane open (heavy-build.owner pid 77751, `ct` release build — sibling session's install); no cargo needed until the implementation gate, which queues behind the owner file per the resource protocol.
- Kanban card `t_091d5637` claimed (TTL 86400) on board `curated-thoughts`.
