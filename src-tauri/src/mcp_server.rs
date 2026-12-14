//! MCP stdio server for vault search. Activated when the binary is launched with `--mcp`.

use std::sync::Arc;

use rmcp::{handler::server::wrapper::Parameters, tool, tool_router, ServiceExt};
use tracing::dispatcher::Dispatch;

use crate::retrieval;
use crate::tool_dispatch::{self, ToolDispatchContext};

/// Issue #444: map a dispatch error to the right JSON-RPC code BY TYPE, not
/// by substring. A [`tool_dispatch::CallerRefusal`] (invalid_params,
/// unknown_cursor, schema_too_old) is caller-side, caller-fixable state and
/// surfaces as invalid_params (-32602) with the JSON error object as the
/// message. The issue's caller-refusal list explicitly includes
/// `schema_too_old`: a local brain predating a table is a deterministic
/// refusal (run the desktop app once to migrate), not a server fault.
/// Everything else — a failed read, lock contention, IO — is a real server
/// failure and stays internal_error (-32603) with the hint layer's text.
/// (Surfaces differ on non-refusal caller mistakes: the Cloud Bridge passes
/// UNTYPED params, so the mid-dispatch typed decode is the caller's first
/// validation there and its serde_json arm maps that to BadParams — a
/// malformed frame is dropped earlier and never reaches the classifier.
/// Over MCP, rmcp has already decoded the typed params before dispatch, so
/// a mid-dispatch decode failure here is infrastructure and -32603 is right.)
fn dispatch_error_data(e: anyhow::Error) -> rmcp::ErrorData {
    if let Some(refusal) = e.downcast_ref::<tool_dispatch::CallerRefusal>() {
        rmcp::ErrorData::invalid_params(refusal.body().to_string(), None)
    } else {
        rmcp::ErrorData::internal_error(retrieval::mcp_error_hint(&e), None)
    }
}

#[derive(Clone)]
struct VaultMcpServer {
    ctx: ToolDispatchContext,
}

#[tool_router(server_handler)]
impl VaultMcpServer {
    #[tool(
        name = "vault_semantic_search",
        description = "Semantic search over vault chunks using the configured embedding profile."
    )]
    async fn vault_semantic_search(
        &self,
        args: Parameters<tool_dispatch::VaultSemanticSearchParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "vault_semantic_search", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "vault_related_chunks",
        description = "List chunks related to a vault document path. Accepts vault-relative paths (e.g. `notes/meeting.md`) or absolute paths — tries multiple path spellings for maximum compatibility."
    )]
    async fn vault_related_chunks(
        &self,
        args: Parameters<tool_dispatch::VaultRelatedChunksParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "vault_related_chunks", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "wiki_search",
        description = "Semantic search over llm_wiki_entries (Active Librarian facts). Each result carries two ids: \"id\" is the llm_wiki_entries entry id (fact_*/wisdom_*), and \"entity_id\" is the curated-entity graph endpoint (ent_*) — graph tools (wiki_traverse_graph) need the entity_id, not the entry id. Each entry includes its stored tier. Optional tier filter: \"fact\" or \"wisdom\"; omit for every live entry."
    )]
    async fn wiki_search(
        &self,
        args: Parameters<tool_dispatch::WikiSearchParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "wiki_search", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "wiki_context",
        description = "One call: semantic search over wiki facts PLUS the graph neighborhood around what it finds. Returns {facts, entities, edges, provenance, truncated}. Prefer this over wiki_search + wiki_traverse_graph — it needs no entity-id or namespace knowledge. Params: query (required); maxFacts (default 5) seed facts; depth (default 1, clamped to 3); optional tier filter \"fact\" or \"wisdom\". An unlinked corpus returns edges: [] rather than an error."
    )]
    async fn wiki_context(
        &self,
        args: Parameters<tool_dispatch::WikiContextParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "wiki_context", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "wiki_get_ontology",
        description = "Return the ontology manifest (node_types, edge_types) for a wiki entity tier."
    )]
    async fn wiki_get_ontology(
        &self,
        args: Parameters<tool_dispatch::WikiGetOntologyParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "wiki_get_ontology", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "wiki_traverse_graph",
        description = "BFS traversal of llm_wiki_edges from a source node. entityId scopes the walk to one curated namespace; omit it to discover the node's edges across all namespaces. sourceId must be a curated-entity id (ent_*); entry/fact ids are not graph endpoints — use wiki_context for fact-anchored context."
    )]
    async fn wiki_traverse_graph(
        &self,
        args: Parameters<tool_dispatch::WikiTraverseGraphParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "wiki_traverse_graph", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "vault_write_note",
        description = "Write or update a markdown note with OKF v0.1 frontmatter. Path safety: must be under vault root. If-Match semantics: on edits, frontmatter.updated_at must EXACTLY match the file's current updated_at token (mtime is never consulted); mismatch returns stale_update:{current}. If the existing file's frontmatter is unreadable, the write is refused with invalid_frontmatter:existing_unparsable:{parse|no_fence|no_token} — such notes stay refused until repaired. Refusals: shrink_refused:{old_bytes}:{new_bytes} means the body shrank below half its size (truncated-payload signature) — re-read the note and resend the full body; compaction_marker:{marker} means the payload introduces a context-compaction artifact — rephrase and resend without it; key_drop_refused:{keys} means the payload omitted frontmatter keys the note already has — re-read the note and resend the complete frontmatter; key_drop_refused:unrepresentable:{keys} means the note carries keys this tool cannot write — the note must be migrated outside this tool. On success the result carries updated_at: the NEW token written into the file; echo it back verbatim on your next edit. On create the tool stamps a fresh token for you. Atomic write via temp file + rename."
    )]
    async fn vault_write_note(
        &self,
        args: Parameters<tool_dispatch::VaultWriteNoteParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "vault_write_note", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "vault_upsert_index_entry",
        description = "Atomically upsert an entry into an EXISTING markdown index file (never auto-created; missing index returns index_not_found). Entry names: letters/digits/spaces/_/-/. only, matched by whole-line equality against '## {entry_name}' (no regex). Replaces the block through the next '## ' header or EOF; appends if absent. entry_path must exist in the vault. Atomic write via temp file + rename; repeated calls are idempotent."
    )]
    async fn vault_upsert_index_entry(
        &self,
        args: Parameters<tool_dispatch::VaultUpsertIndexEntryParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result =
            tool_dispatch::dispatch_tool_call(&self.ctx, "vault_upsert_index_entry", value)
                .await
                .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "curated_recall_context",
        description = "Recall prioritized context for a coding task: keyword-ranked wisdom layer entries plus AST-strategy code chunks ranked by embedding similarity. Reads memory and records one audit row (fails closed if the audit write fails)."
    )]
    async fn curated_recall_context(
        &self,
        args: Parameters<tool_dispatch::CuratedRecallContextParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "curated_recall_context", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "curated_get_wiki_entry",
        description = "Fetch the full content of wisdom layer (wiki) entries. Provide entity_id (exact match, wins over topic when both are supplied) or topic (substring match on title/body/tags). Reads memory and records one audit row (fails closed if the audit write fails)."
    )]
    async fn curated_get_wiki_entry(
        &self,
        args: Parameters<tool_dispatch::CuratedGetWikiEntryParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "curated_get_wiki_entry", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "curated_search_code",
        description = "Search AST-strategy code chunks by query embedding, optionally narrowed to a symbol name. Reads memory and records one audit row (fails closed if the audit write fails)."
    )]
    async fn curated_search_code(
        &self,
        args: Parameters<tool_dispatch::CuratedSearchCodeParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "curated_search_code", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "curated_proposals_list",
        description = "List curated proposals by status (default: pending — the review queue). Each item: proposal_id, proposed_name, kind, item_count, evidence chunk count, source docs, created_at. Statuses: pending|approved|rejected|partial|superseded. Empty array on a fresh brain."
    )]
    async fn curated_proposals_list(
        &self,
        args: Parameters<tool_dispatch::CuratedProposalsListParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "curated_proposals_list", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "curated_queue_list",
        description = "Read-only listing of the human confirmation queue: live brain facts whose provenance is NOT human-tier (user_stated/user_confirmed) — librarian_inferred, immutable_document, and unknown provenance all appear — excluding deny-suppressed rows. Each item: fact_id, title, body, provenance, entity_id, evidence_quote, source_document, attributed_speaker, instruction_source, age_days; ordered oldest first. No mutation surface: confirm/deny live in the desktop app only."
    )]
    async fn curated_queue_list(
        &self,
        args: Parameters<tool_dispatch::CuratedQueueListParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "curated_queue_list", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "curated_contradictions",
        description = "Read-only contradiction report: log rows, newest first, with fact titles and the proposal's live status. Optional since_ms and limit (at least 1; default 200, capped at 1000). To page, pass before_ms and before_id together, copied from the last row's created_at and id; stop when a page has fewer rows than min(limit, 1000). can_reverse / can_retire_older describe desktop-app actions only: no mutation surface here."
    )]
    async fn curated_contradictions(
        &self,
        args: Parameters<tool_dispatch::CuratedContradictionsParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "curated_contradictions", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "curated_signature_list",
        description = "Read-only listing of the pending-signature queue: a person's own corrections waiting for their signature. They are unvouched, not trusted facts. Each item: fact_id or proposal_id with item_ids, title, body, attributed_speaker, source_document. Empty when confirmations are disabled. No mutation surface: signing lives in the desktop app only."
    )]
    async fn curated_signature_list(
        &self,
        args: Parameters<tool_dispatch::CuratedSignatureListParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "curated_signature_list", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "wisdom_deposit",
        description = "Append-only deposit of a fact file under immutable-source-files/agents/. Writes the file with agent provenance, kicks the per-document ingest+librarian pipeline (vault-lock serialized), and reports honest pending state. An optional ABSOLUTE `repo_path` (the checkout the deposit concerns) is resolved at deposit time against the configured wisdom.areas_paths checkout roots and rendered as a `hub:` frontmatter key; a relative repo_path is refused, and the reply carries `hub` plus `hub_reason` (absent | wisdom_unconfigured | no_prefix | unresolved). The Active Librarian is the sole writer of brain facts (INTENT rule 1); corrections go through wisdom_propose_supersession. Paths outside the agents lane (including agents/supersessions/) are refused; an existing path is refused (append-only, INTENT rule 9). The optional `kind` param tags the fact as one of `rule`, `decision`, `lesson`, `trap` — anything else fails the deposit at the door, and an absent kind leaves the fact untyped."
    )]
    async fn wisdom_deposit(
        &self,
        args: Parameters<crate::wisdom_deposit::WisdomDepositParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "wisdom_deposit", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "wisdom_deposit_status",
        description = "Ingest state of one deposited file (by its vault-relative path), keyed to librarian_evidence via curated_proposal_sources — never a source_ref guess. States: pending | chunked | ingested | skipped | failed | no_ingest_host | queued_watcher; ingested reports fact ids and, when the migration-13 columns are readable, tier/supersession enrichment. queued_watcher is transient: the desktop app's pipeline worker advances it to ingested on successful synthesis, skipped for a skip class, failed on an ingest or synthesis error (typed or untyped — every synthesis error ends failed; there is no untyped-error exception), or, when no usable generation host is configured and the deposit is not a supersession deposit, to no_ingest_host (the fixed-rules supersession lane needs no generation host). no_ingest_host is the deposit-time seed when no usable generation host was configured; the pipeline worker also drives queued_watcher rows here on that no-host route, and the outcome writes advance it once synthesis runs. A parked chunked row is rewritten to no_ingest_host at the host-unavailable exit; when no generation host is available, a typed ingest refusal lands failed carrying the true refusal reason (the refusal arm is not reachable via the kick path today — the kick passes force=false, so the ingest funnel never refuses) — a forced pure rechunk that hits chunker drift refuses per attempt instead: the funnel resets the documents row and the pipeline worker logs one informational line — the kick-ledger row is untouched, so that refusal never lands failed or surfaces a reason — by design, per the #474 owner design pin; deposits are append-only, so re-depositing an existing path is refused as deposit_exists and never re-runs the ingest leg. A supersession deposit ends skipped, which means handled by the fixed rules, not ignored — an agent that reads skipped must not re-deposit the supersession."
    )]
    async fn wisdom_deposit_status(
        &self,
        args: Parameters<crate::wisdom_deposit::WisdomDepositStatusParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result = tool_dispatch::dispatch_tool_call(&self.ctx, "wisdom_deposit_status", value)
            .await
            .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "wisdom_propose_supersession",
        description = "Propose superseding an existing fact (INTENT rule 4): writes a supersession deposit under immutable-source-files/agents/supersessions/ with the supersedes token in frontmatter. The Active Librarian applies it automatically for agent-tier targets; human-tier targets become proposals a human resolves in the app. Exactly one of target_source_ref / target_fact_id is required."
    )]
    async fn wisdom_propose_supersession(
        &self,
        args: Parameters<crate::wisdom_deposit::WisdomProposeSupersessionParams>,
    ) -> Result<String, rmcp::ErrorData> {
        let Parameters(params) = args;
        let value = serde_json::to_value(params)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("params encode: {e}"), None))?;
        let result =
            tool_dispatch::dispatch_tool_call(&self.ctx, "wisdom_propose_supersession", value)
                .await
                .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }

    #[tool(
        name = "wisdom_pending",
        description = "Read-only listing of deposits without librarian evidence (chunked or better, including deferred supersession deposits). Never merged into recall or injection (INTENT rule 3)."
    )]
    async fn wisdom_pending(&self) -> Result<String, rmcp::ErrorData> {
        let result =
            tool_dispatch::dispatch_tool_call(&self.ctx, "wisdom_pending", serde_json::json!({}))
                .await
                .map_err(dispatch_error_data)?;
        serde_json::to_string(&result)
            .map_err(|e| rmcp::ErrorData::internal_error(format!("json encode: {e}"), None))
    }
}

/// Blocking entrypoint for `--mcp` mode. Calls into a tokio runtime internally.
/// All tracing/logging must go to stderr only — stdout carries JSON-RPC frames.
pub fn run() -> anyhow::Result<()> {
    let subscriber = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .finish();
    let dispatcher = Dispatch::new(subscriber);
    if let Err(err) = tracing::dispatcher::set_global_default(dispatcher.clone()) {
        eprintln!("curated-thoughts [--mcp]: failed to set global tracing subscriber: {err}");
    }
    let _subscriber_guard = tracing::dispatcher::set_default(&dispatcher);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    rt.block_on(async_run())
}

/// Run the migration ladder over the brain database, without ever creating
/// it, and — when migration succeeds — flip the read scheme to `instr1` on a
/// fresh/eligible brain (#414 H2).
///
/// Failures are reported and swallowed: see the call site.
pub(crate) fn migrate_brain_for_mcp(db_path: &std::path::Path, config_path: &std::path::Path) {
    crate::db::connection::migrate_and_activate_brain_db(db_path, config_path);
}

async fn async_run() -> anyhow::Result<()> {
    let p = retrieval::resolve_brain_paths();

    let profile = retrieval::load_embed_profile(&p.config_path).map_err(|e| {
        eprintln!(
            "curated-thoughts [--mcp]: failed to load embed profile from {}: {e}",
            p.config_path.display()
        );
        e
    })?;

    // Bring the schema forward BEFORE serving. `--mcp` has no other migration
    // point: the read connection below is read-only and the lazy RW connection
    // (`ToolDispatchContext::with_rw`) opens the file bare, so a brain.db last
    // touched by an older build would keep every schema-dependent write failing
    // on a missing column — the removed `curated_proposal_decide` tool's
    // `reviewed_by` write (V21) was the first such write back when that tool
    // existed (removed in PR #201, commit `47423003`; INTENT rule 1 pins that
    // it "must not return") — until the desktop app or a CLI command
    // happened to open it.
    //
    // Best-effort: a genuinely read-only database (or one another process is
    // migrating right now) must still serve reads, which is most of what this
    // server does. The warning names the cause so a later write failure is not
    // a mystery.
    migrate_brain_for_mcp(&p.db_path, &p.config_path);

    let conn = retrieval::open_brain_readonly(&p.db_path).map_err(|e| {
        eprintln!("curated-thoughts [--mcp]: {e}");
        e
    })?;

    let vault_dir = crate::vault::VaultConfig::new(p.config_path.clone())
        .get_vault_path()
        .ok()
        .flatten()
        .map(std::path::PathBuf::from)
        .and_then(|path| path.canonicalize().ok());

    let server = VaultMcpServer {
        ctx: ToolDispatchContext {
            conn: Arc::new(std::sync::Mutex::new(conn)),
            profile,
            vault_dir,
            client: "local-mcp".into(), // static label; actual client name only known after initialize handshake
            db_path: p.db_path.clone(),
            rw_conn: Default::default(),
        },
    };

    let transport = rmcp::transport::stdio();
    let handle = server
        .serve(transport)
        .await
        .map_err(|e| anyhow::anyhow!("MCP server failed to start: {e}"))?;
    handle
        .waiting()
        .await
        .map_err(|e| anyhow::anyhow!("MCP server task ended with error: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod error_mapping_tests {
    use super::dispatch_error_data;
    use crate::db::contradiction_read::{ReadError, ReadRefusal};
    use crate::tool_dispatch::read_error;

    /// Issue #444: refusals — INCLUDING schema_too_old — map to invalid_params
    /// (-32602), with the JSON error object (code + hint) intact as the message
    /// so clients can still parse the machine-readable refusal.
    #[test]
    fn caller_refusals_map_to_invalid_params_with_json_body_intact() {
        let err = read_error(ReadError::Refused(ReadRefusal {
            code: "schema_too_old",
            hint: "run the desktop app once to migrate the brain".into(),
        }));
        let e = dispatch_error_data(err);
        assert_eq!(e.code, rmcp::model::ErrorCode::INVALID_PARAMS);
        assert_eq!(e.code.0, -32602);
        let parsed: serde_json::Value =
            serde_json::from_str(&e.message).expect("message stays the JSON error object");
        assert_eq!(parsed["error"], "schema_too_old");
        assert_eq!(
            parsed["hint"],
            "run the desktop app once to migrate the brain"
        );
    }

    /// Issue #444 negative control: a genuine read failure is a server fault
    /// even when its text matches a hint arm ("database is locked") — it stays
    /// internal_error (-32603) and keeps the hint-layer guidance.
    #[test]
    fn genuine_read_failures_stay_internal_error() {
        let err = read_error(ReadError::Failed(anyhow::anyhow!("database is locked")));
        let e = dispatch_error_data(err);
        assert_eq!(e.code, rmcp::model::ErrorCode::INTERNAL_ERROR);
        assert_eq!(e.code.0, -32603);
        assert!(
            e.message.contains("locked"),
            "hint-layer guidance must survive on the failure arm, got: {}",
            e.message
        );
    }
}
