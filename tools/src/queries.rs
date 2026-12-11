//! tools/src/queries.rs
//!
//! Read-only `ct` subcommands: search, recall, code, graph, wiki list, wiki get.
//!
//! All command fns are pure: open a read-only connection, run a query, print
//! human or `--json` output, and return an exit code. No DB writes.
//!
//! `Task 4` of the phase-2 headless CLI plan moved these from `cli_common.rs`
//! verbatim. Helpers are `pub` (not `pub(crate)` or private) because `Task 5`
//! (`cmds.rs`) and the existing `curated_thoughts_mcp` sidecar consume them.
//! The duplicates that still live in `cli_common.rs` will be deleted by
//! `Task 5`; until then both modules' items coexist at different paths
//! (`crate::cli_common::*` vs `crate::queries::*`).
//!
//! Items still owned by `cli_common` (write-side `Brain`, `resolve()`,
//! `EXIT_NO_RESULTS`, `print_json`) are imported here so the command fns can
//! refer to them by short name. `Task 5` will re-home these alongside
//! `write.rs` (for `Brain` + `resolve()`) and `queries.rs` (for the
//! `EXIT_NO_RESULTS` constant). Until then the import path is correct as
//! `crate::cli_common::{...}` and the duplicates coexist.

use anyhow::{Context, Result};
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::json;
use tauri_app_lib::embedder::{
    embed_one, is_embed_privacy_refusal, EmbedPrivacyRefused, EmbedProfile,
};
use tauri_app_lib::retrieval::{self};
use tauri_app_lib::search::{bytes_to_f32, cosine_similarity};

// Items that stay in cli_common (write-side concerns, Brain, EXIT_NO_RESULTS).
// We import them here so the command fns can refer to them by short name.
use crate::paths::print_json;
use crate::write::{open_ro, open_rw, resolve, EXIT_NO_RESULTS};

// ---------------------------------------------------------------------------
// Shared types / constants re-homed from cli_common.
// ---------------------------------------------------------------------------

/// One cosine-ranked code chunk from the chunks-JOIN-embeddings recall leg.
#[derive(Debug, Clone, Serialize)]
pub struct ScoredChunk {
    pub doc_path: String,
    pub chunk_text: String,
    pub score: f32,
    pub symbol_name: Option<String>,
    pub entity_id: String,
}

/// Both recall legs for a coding-task query.
#[derive(Debug, Clone, Serialize)]
pub struct RecallLegs {
    pub wiki: Vec<serde_json::Value>,
    pub chunks: Vec<ScoredChunk>,
}

/// Full ranked row as consumed by the MCP sidecar's JSON responses (which
/// expose id/lines/strategy fields beyond what `ScoredChunk` carries).
#[derive(Debug, Clone)]
pub struct RankedChunkRow {
    pub id: i64,
    pub text: String,
    pub doc_path: String,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub symbol_name: Option<String>,
    /// Second strategy-ish column (`c.strategy` in curated_search_code).
    pub language: Option<String>,
    pub entity_id: String,
    pub score: f32,
}

/// Recall-leg SQL over real chunker strategies (ast_*). Vectors live in the
/// separate embeddings table. With the AST predicate appended this matches the
/// MCP sidecar's `curated_recall_context` / `curated_search_code` leg exactly.
pub const RECALL_CHUNKS_AST_FILTER: &str = " AND c.strategy LIKE 'ast%'";

/// The recall-chunk SQL base with the shared deposit-lane gate (spec §5.8)
/// interpolated. Single source for BOTH crates: this bridges to the app
/// crate's `recall_chunks_sql_base`, so the gate text exists exactly once.
/// Errors PROPAGATE (tier-4 fold MINOR-1, fail-closed gate probe).
pub fn recall_chunks_sql_base(conn: &rusqlite::Connection) -> Result<String> {
    tauri_app_lib::tool_dispatch::recall_chunks_sql_base(conn)
}

/// Hard neighbor cap shared with the MCP sidecar's graph tool.
pub const GRAPH_MAX_NEIGHBORS: usize = 200;

/// One row of `ct proposals list` output.
#[derive(Debug, Clone, Serialize)]
pub struct PendingProposal {
    pub id: String,
    pub source_doc_path: Option<String>,
    pub created_at: i64,
    pub item_count: usize,
}

/// Pending proposals, oldest first. item_count comes from the same
/// `get_proposal_detail` call the GUI renders (N+1 is fine at pending
/// volumes); source_doc_path is the first source doc, when any.
pub fn list_pending_proposals(conn: &Connection) -> Result<Vec<PendingProposal>> {
    let mut stmt = conn.prepare(
        "SELECT id, created_at
         FROM curated_proposals
         WHERE status = 'pending'
         ORDER BY created_at",
    )?;
    let rows: Vec<(String, i64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, created_at) in rows {
        let detail = tauri_app_lib::db::proposals::get_proposal_detail(conn, &id)?
            .with_context(|| format!("pending proposal {id} vanished mid-list"))?;
        out.push(PendingProposal {
            id,
            source_doc_path: detail.source_doc_paths.first().cloned(),
            created_at,
            item_count: detail.items.len(),
        });
    }
    Ok(out)
}

/// Full proposal JSON for `ct proposals show` — delegates entirely to
/// `get_proposal_detail`; `None` means unknown id.
pub fn show_proposal(
    conn: &Connection,
    id: &str,
) -> Result<Option<tauri_app_lib::db::proposals::ProposalDetail>> {
    tauri_app_lib::db::proposals::get_proposal_detail(conn, id)
}

/// Traversal direction for `ct graph` (validated at the clap parse level via
/// `value_enum`, mapping onto the graph module's callees/callers/both CTEs.
#[derive(Clone, Copy, Debug, clap::ValueEnum)]
pub enum GraphDir {
    Callees,
    Callers,
    Both,
}

// ---------------------------------------------------------------------------
// Shared query helpers (extracted from tools/src/bin/curated_thoughts_mcp.rs;
// SQL kept verbatim so sidecar behavior is unchanged).
// ---------------------------------------------------------------------------

/// Coerce a stored `updated_at` cell into an integer epoch ranking key.
///
/// The live schema declares `updated_at INTEGER`, but desktop-app writes and
/// older sidecars may have produced TEXT-form values; NULL is also tolerated.
/// Any value that cannot be coerced ranks as 0 — acceptable for a sort key.
pub fn coerce_updated_at(value: Option<rusqlite::types::Value>) -> i64 {
    match value {
        Some(rusqlite::types::Value::Integer(i)) => i,
        Some(rusqlite::types::Value::Text(s)) => s.parse::<i64>().unwrap_or(0),
        _ => 0,
    }
}

/// Wisdom layer: llm_wiki_entries is the librarian's synthesis destination. It
/// has no embeddings populated yet, so rank entries by title/body keyword
/// overlap with the query terms (BM25-lite); when the table is empty this leg
/// returns [] without error. Candidates are aggregated across all query terms,
/// ranked by (term overlap desc, shared confidence ordinal desc, `updated_at`
/// desc, `id` asc) and truncated to limit_wiki only at the end.
///
/// Eligibility is `deleted_at IS NULL` plus the shared temporal arms
/// (`entry_recall_arms`: not superseded, not expired, not forgotten); items are
/// built by the shared `recall_item` (provenance, verified, kind labels).
pub fn rank_wiki_entries(
    conn: &Connection,
    query: &str,
    limit_wiki: usize,
) -> Result<Vec<serde_json::Value>> {
    rank_wiki_entries_at(conn, query, limit_wiki, crate::cmds::now_ms())
}

/// Clock-injectable core of [`rank_wiki_entries`]: `now_ms` (epoch ms) drives
/// the superseded/valid_to arms so tests control it.
pub fn rank_wiki_entries_at(
    conn: &Connection,
    query: &str,
    limit_wiki: usize,
    now_ms: i64,
) -> Result<Vec<serde_json::Value>> {
    use tauri_app_lib::wisdom_match::{
        confidence_ordinal, okf_type_text, recall_item, RecallItemInput,
    };

    // Keep terms of any length >= 2; short technical terms ("sql", "rag")
    // are often the most meaningful.
    let terms: Vec<String> = query
        .split_whitespace()
        .filter(|t| t.len() >= 2)
        .map(|t| t.to_lowercase())
        .collect();
    if terms.is_empty() {
        return Ok(Vec::new());
    }

    // One shared, fail-closed probe: arm SQL + which optional columns exist.
    // The brain may be a pre-migration shape (the CLI opens read-only without
    // migrating), so an absent column is selected as NULL, never referenced.
    let arms = tauri_app_lib::wisdom_match::entry_recall_arms(conn)?;
    let col = |present: bool, name: &str| {
        if present {
            format!("e.{name}")
        } else {
            format!("NULL AS {name}")
        }
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT e.id, e.entity_id, e.title, e.body, e.source_ref, e.confidence,
                e.updated_at, {source_type}, {okf_verified}, {okf_type}
         FROM llm_wiki_entries e
         WHERE e.deleted_at IS NULL{arms}
           AND (e.title LIKE '%' || :term || '%'
                OR e.body LIKE '%' || :term || '%')",
        source_type = col(arms.has_source_type, "source_type"),
        okf_verified = col(arms.has_okf_verified, "okf_verified"),
        okf_type = col(arms.has_okf_type, "okf_type"),
        arms = arms.sql,
    ))?;
    // id -> (overlap_count, json_value, confidence_ordinal, updated_at)
    use std::collections::HashMap;
    let mut candidates: HashMap<String, (usize, serde_json::Value, i64, i64)> = HashMap::new();
    for term in &terms {
        let map_row = |row: &rusqlite::Row<'_>| {
            Ok((
                row.get::<_, String>(0)?,                         // id (TEXT PK)
                row.get::<_, Option<String>>(1)?,                 // entity_id
                row.get::<_, Option<String>>(2)?,                 // title
                row.get::<_, Option<String>>(3)?,                 // body
                row.get::<_, Option<String>>(4)?,                 // source_ref
                row.get::<_, Option<String>>(5)?,                 // confidence (TEXT)
                row.get::<_, Option<rusqlite::types::Value>>(6)?, // updated_at
                row.get::<_, Option<String>>(7)?,                 // source_type
                row.get::<_, Option<String>>(8)?,                 // okf_verified (TEXT json)
                okf_type_text(row.get::<_, Option<rusqlite::types::Value>>(9)?), // okf_type (TEXT only)
            ))
        };
        // `:now` is bound only when an arm references it (rusqlite rejects an
        // unused named parameter).
        let rows = if arms.needs_now {
            stmt.query_map(
                rusqlite::named_params! {":term": term, ":now": now_ms},
                map_row,
            )?
        } else {
            stmt.query_map(rusqlite::named_params! {":term": term}, map_row)?
        };
        for row in rows {
            // A single malformed row must never abort the whole tool call:
            // log it and skip.
            let (
                id,
                entity_id,
                title,
                text,
                source_ref,
                confidence,
                updated_at_raw,
                source_type,
                okf_verified,
                okf_type,
            ) = match row {
                Ok(row) => row,
                Err(e) => {
                    eprintln!("curated-thoughts-mcp: skipping unreadable wiki row: {e}");
                    continue;
                }
            };
            let updated_at = coerce_updated_at(updated_at_raw);
            let entry = candidates.entry(id.clone()).or_insert_with(|| {
                let v = recall_item(RecallItemInput {
                    id: &id,
                    entity_id: entity_id.as_deref(),
                    title: title.as_deref(),
                    text: text.as_deref(),
                    source_ref: source_ref.as_deref(),
                    confidence: confidence.as_deref(),
                    source_type: source_type.as_deref(),
                    okf_verified: okf_verified.as_deref(),
                    okf_type: okf_type.as_deref(),
                });
                (0, v, confidence_ordinal(confidence.as_deref()), updated_at)
            });
            entry.0 += 1; // one overlap point per matching term
        }
    }
    let mut ranked: Vec<_> = candidates.into_iter().collect();
    ranked.sort_by(|a, b| {
        b.1 .0
            .cmp(&a.1 .0) // term overlap desc
            .then_with(|| b.1 .2.cmp(&a.1 .2)) // confidence ordinal desc
            .then_with(|| b.1 .3.cmp(&a.1 .3)) // updated_at desc (numeric)
            .then_with(|| a.0.cmp(&b.0)) // id asc (deterministic, OQ-C)
    });
    Ok(ranked
        .into_iter()
        .take(limit_wiki)
        .map(|(_, (_, v, _, _))| v)
        .collect())
}

/// Fetch and rank chunk rows by cosine similarity against `query_emb`.
/// Chunks with mismatched embedding dimensions are skipped; results are
/// sorted by score descending and truncated to `limit`.
pub fn fetch_ranked_chunks(
    conn: &Connection,
    sql: &str,
    params: &[&dyn rusqlite::ToSql],
    query_emb: &[f32],
    limit: usize,
) -> Result<Vec<RankedChunkRow>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params, |row| {
        Ok((
            row.get::<_, i64>(0)?,            // id
            row.get::<_, String>(1)?,         // text
            row.get::<_, Vec<u8>>(2)?,        // embedding bytes
            row.get::<_, String>(3)?,         // doc_path
            row.get::<_, Option<u32>>(4)?,    // start_line
            row.get::<_, Option<u32>>(5)?,    // end_line
            row.get::<_, Option<String>>(6)?, // symbol (optional)
            row.get::<_, Option<String>>(7)?, // strategy/language (optional)
            row.get::<_, Option<String>>(8)?, // entity_id (optional)
        ))
    })?;

    let mut scored: Vec<RankedChunkRow> = Vec::new();
    for row in rows {
        let (id, text, emb_bytes, doc_path, start_line, end_line, symbol, language, entity_id) =
            row?;
        let chunk_emb = bytes_to_f32(&emb_bytes);
        if chunk_emb.len() != query_emb.len() {
            continue; // skip chunks with mismatched embedding dimensions
        }
        let score = cosine_similarity(query_emb, &chunk_emb);
        scored.push(RankedChunkRow {
            id,
            text,
            doc_path,
            start_line,
            end_line,
            symbol_name: symbol,
            language,
            entity_id: entity_id.unwrap_or_default(),
            score,
        });
    }

    // Sort descending by score, take top limit
    scored.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    scored.truncate(limit);
    Ok(scored)
}

/// Embed the query and run the chunks-JOIN-embeddings cosine leg.
///
/// `ast_only=true` reproduces the recall leg's `strategy LIKE 'ast%'` filter
/// (also used by `ct code`); `ast_only=false` returns every indexed chunk.
pub fn recall_chunks(
    conn: &Connection,
    profile: &EmbedProfile,
    query: &str,
    limit: usize,
    ast_only: bool,
) -> Result<Vec<ScoredChunk>> {
    let query_embedding = embed_one(profile, query.to_string()).context("failed to embed query")?;
    // Register the working-memory-age scalar before every prepare — the
    // SQL below references ct_folder_age_days (Task 4 registers at the
    // sidecar bin sites; this library entry point needs it too for the
    // shared-query gate to hold).
    tauri_app_lib::register_ct_functions(conn);
    let mut sql = recall_chunks_sql_base(conn)?;
    if ast_only {
        sql.push_str(RECALL_CHUNKS_AST_FILTER);
    }
    let rows = fetch_ranked_chunks(conn, &sql, &[], &query_embedding, limit)?;
    Ok(rows
        .into_iter()
        .map(|r| ScoredChunk {
            doc_path: r.doc_path,
            chunk_text: r.text,
            score: r.score,
            symbol_name: r.symbol_name,
            entity_id: r.entity_id,
        })
        .collect())
}

/// Best-effort canonicalization for dedup keys; falls back to the input.
fn canonicalize_best_effort(path: &str) -> String {
    std::fs::canonicalize(path)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| path.to_string())
}

/// Result-level dedup on (canonicalized doc_path, chunk_text). Ingest already
/// enforces unique (doc_id, content_hash); this catches repo/symlink
/// duplicates that surface as distinct documents with identical content.
pub fn dedup_chunks(chunks: Vec<ScoredChunk>) -> Vec<ScoredChunk> {
    use std::collections::HashSet;
    let mut seen = HashSet::new();
    chunks
        .into_iter()
        .filter(|c| seen.insert((canonicalize_best_effort(&c.doc_path), c.chunk_text.clone())))
        .collect()
}

/// Clamp k the same way the retrieval facade does (`limit.clamp(1, 50)`).
pub fn clamp_limit(k: usize) -> usize {
    k.clamp(1, 50)
}

/// Resolve a user-supplied symbol name to its definition chunk.
///
/// The name is normalized (trim + lowercase, matching how the linker stores
/// `defined_symbol`) and resolution prefers rows where `defined_symbol IS NOT
/// NULL`, falling back to `symbol_name`; lowest chunk id breaks ties. Returns
/// `(chunk_id, entity_id)` or `None` when nothing matches.
pub fn resolve_symbol(conn: &Connection, symbol: &str) -> Result<Option<(i64, String)>> {
    use rusqlite::OptionalExtension;
    let normalized = symbol.trim().to_lowercase();
    conn.query_row(
        "SELECT c.id, c.entity_id FROM chunks c
         WHERE c.defined_symbol = ?1 OR (c.defined_symbol IS NULL AND c.symbol_name = ?1)
         ORDER BY CASE WHEN c.defined_symbol IS NOT NULL THEN 0 ELSE 1 END, c.id
         LIMIT 1",
        rusqlite::params![normalized],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            ))
        },
    )
    .optional()
    .context("resolve symbol query")
}

// ---------------------------------------------------------------------------
// Search / recall / code — shared plumbing for the three semantic-query
// subcommands.
// ---------------------------------------------------------------------------

/// Resolve the brain read-only and load its embed profile.
fn open_query_brain() -> Result<(rusqlite::Connection, EmbedProfile)> {
    let brain = resolve()?;
    let conn = open_ro(&brain)?;
    let config_path = brain.paths.config_path.clone();
    let profile = retrieval::load_embed_profile(&config_path)
        .context("loading embed profile from vault config.json — point CURATED_BRAIN_DIR at the folder containing config.json and brain.db")?;
    Ok((conn, profile))
}

/// Embed + rank via recall_chunks and dedupe. The caller must have rejected a
/// blank query.
fn chunk_leg(
    conn: &Connection,
    profile: &EmbedProfile,
    query: &str,
    k: usize,
    ast_only: bool,
) -> Result<Vec<ScoredChunk>> {
    Ok(dedup_chunks(recall_chunks(
        conn,
        profile,
        query,
        clamp_limit(k),
        ast_only,
    )?))
}

/// Shared plumbing for search/code: the chunk leg plus the exit-2
/// short-circuits. A Strict refusal is an error (exit 1), never "no results".
///
/// Returns `Some((conn, chunks))` when there is at least one ranked chunk to
/// render; `None` for both the empty-query short-circuit and the no-results
/// case.
fn run_query(
    query: &str,
    k: usize,
    ast_only: bool,
) -> Result<Option<(rusqlite::Connection, Vec<ScoredChunk>)>> {
    if query.trim().is_empty() {
        return Ok(None);
    }
    let (conn, profile) = open_query_brain()?;
    let chunks = match chunk_leg(&conn, &profile, query, k, ast_only) {
        Err(e) if is_embed_privacy_refusal(&e) => {
            eprintln!(
                "hint: Strict privacy mode blocks non-loopback and external embedding endpoints; switch to a local (on-device) embed profile, point a local Ollama profile at a loopback host, or choose Ephemeral or Connected."
            );
            // Bare: drop the "failed to embed query" context.
            return Err(EmbedPrivacyRefused.into());
        }
        chunks => chunks?,
    };
    Ok(if chunks.is_empty() {
        None
    } else {
        Some((conn, chunks))
    })
}

pub fn search_cmd(query: &str, k: usize, json_mode: bool) -> Result<i32> {
    cmd_output(run_query(query, k, false)?, json_mode)
}

/// `ct code`: semantic search restricted to ast% strategy chunks.
pub fn code_cmd(query: &str, k: usize, json_mode: bool) -> Result<i32> {
    cmd_output(run_query(query, k, true)?, json_mode)
}

/// `ct recall`: chunk results plus the wiki ranking leg.
///
/// Both legs always run. Exit 0 when EITHER has hits (`results` is `[]` when
/// only wiki hits exist); exit 2 only when BOTH are empty. A blank query exits
/// 2 before anything runs.
///
/// Under a Strict refusal (#393 W5.3) the chunk leg is skipped and marked:
/// exit 0 with wiki hits, otherwise the bare refusal (exit 1, never 2).
pub fn recall_cmd(query: &str, k: usize, json_mode: bool) -> Result<i32> {
    if query.trim().is_empty() {
        return Ok(EXIT_NO_RESULTS);
    }
    let (conn, profile) = open_query_brain()?;
    let (chunks, privacy_blocked) = match chunk_leg(&conn, &profile, query, k, false) {
        Err(e) if is_embed_privacy_refusal(&e) => {
            eprintln!(
                "privacy-blocked: semantic chunk search skipped (strict privacy blocks non-loopback and external embedding)"
            );
            (Vec::new(), true)
        }
        chunks => (chunks?, false),
    };
    let wiki = rank_wiki_entries(&conn, query, 5)?;
    if chunks.is_empty() && wiki.is_empty() {
        if privacy_blocked {
            return Err(EmbedPrivacyRefused.into());
        }
        return Ok(EXIT_NO_RESULTS);
    }
    if json_mode {
        let mut out = json!({
            "results": chunks,
            "wiki": wiki,
        });
        // Only when blocked: unblocked output stays byte-identical.
        if privacy_blocked {
            out["privacy_blocked"] = json!(true);
        }
        print_json(&out);
    } else {
        for c in &chunks {
            println!(
                "{:.4} {}: {}",
                c.score,
                c.doc_path,
                first_line(&c.chunk_text)
            );
        }
        if !wiki.is_empty() {
            println!("--- wiki ---");
            for w in &wiki {
                let title = w["title"].as_str().unwrap_or("");
                println!("wiki: {title}");
            }
        }
    }
    Ok(0)
}

fn cmd_output(
    chunks: Option<(rusqlite::Connection, Vec<ScoredChunk>)>,
    json_mode: bool,
) -> Result<i32> {
    let (_, chunks) = match chunks {
        Some(c) => c,
        None => return Ok(EXIT_NO_RESULTS),
    };
    if json_mode {
        print_json(&json!({ "results": chunks }));
    } else {
        for c in &chunks {
            println!(
                "{:.4} {}: {}",
                c.score,
                c.doc_path,
                first_line(&c.chunk_text)
            );
        }
    }
    Ok(0)
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

// ---------------------------------------------------------------------------
// Graph traversal — `ct graph`.
// ---------------------------------------------------------------------------

/// Serialize one graph traversal as
/// `{"root": {chunk_id, entity_id}, "neighbors": [{chunk_id, depth, rel_type,
/// entity_id}], "truncated": bool}`, joining `chunks.entity_id` for each
/// NeighborRow.chunk_id.
pub fn graph_json(
    conn: &Connection,
    root_chunk_id: i64,
    root_entity_id: &str,
    neighbors: &[tauri_app_lib::graph::NeighborRow],
) -> serde_json::Value {
    let entity_of = |chunk_id: i64| -> String {
        conn.query_row(
            "SELECT COALESCE(entity_id, '') FROM chunks WHERE id = ?1",
            rusqlite::params![chunk_id],
            |r| r.get::<_, String>(0),
        )
        .unwrap_or_default()
    };
    let truncated = neighbors.len() > GRAPH_MAX_NEIGHBORS;
    let listed: Vec<serde_json::Value> = neighbors
        .iter()
        .take(GRAPH_MAX_NEIGHBORS)
        .map(|n| {
            json!({
                "chunk_id": n.chunk_id,
                "depth": n.depth,
                "rel_type": n.rel_type,
                "entity_id": entity_of(n.chunk_id),
            })
        })
        .collect();
    json!({
        "root": { "chunk_id": root_chunk_id, "entity_id": root_entity_id },
        "neighbors": listed,
        "truncated": truncated,
    })
}

/// `ct graph`: resolve the symbol, run the traversal, render JSON or text.
pub fn graph_cmd(symbol: &str, dir: GraphDir, hops: u32, json_mode: bool) -> Result<i32> {
    let brain = resolve()?;
    let conn = open_ro(&brain)?;
    let (root_chunk_id, root_entity_id) = match resolve_symbol(&conn, symbol)? {
        Some(pair) => pair,
        None => {
            eprintln!("symbol not found: {symbol}");
            return Ok(EXIT_NO_RESULTS);
        }
    };
    let neighbors = match dir {
        GraphDir::Callees => {
            tauri_app_lib::graph::get_callees(&conn, root_chunk_id, &root_entity_id, hops)?
        }
        GraphDir::Callers => {
            tauri_app_lib::graph::get_callers(&conn, root_chunk_id, &root_entity_id, hops)?
        }
        GraphDir::Both => {
            tauri_app_lib::graph::get_both(&conn, root_chunk_id, &root_entity_id, hops)?
        }
    };
    if json_mode {
        print_json(&graph_json(
            &conn,
            root_chunk_id,
            &root_entity_id,
            &neighbors,
        ));
    } else {
        println!("root: {} ({root_entity_id})", symbol.trim().to_lowercase());
        for n in neighbors.iter().take(GRAPH_MAX_NEIGHBORS) {
            println!(
                "{:>2} {:<8} {} {}",
                n.depth,
                n.rel_type,
                n.chunk_id,
                entity_lookup(&conn, n.chunk_id)
            );
        }
    }
    Ok(0)
}

fn entity_lookup(conn: &Connection, chunk_id: i64) -> String {
    conn.query_row(
        "SELECT COALESCE(entity_id, '') FROM chunks WHERE id = ?1",
        rusqlite::params![chunk_id],
        |r| r.get::<_, String>(0),
    )
    .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Wiki — `ct wiki list` / `ct wiki get`.
// ---------------------------------------------------------------------------

/// SQL for the MCP sidecar's `curated_get_wiki_entry`: lookup by entity id
/// (`by_entity = true`) or by topic LIKE. The SQL text is clock-free — the
/// caller binds the actual `now` value as parameter 2 when the returned
/// `needs_now` flag is true (see [`wiki_entry_rows_at`]).
///
/// Binding rule (spec §5.2): the shared temporal arms (superseded, valid_to,
/// forgotten — via `entry_recall_arms`) interpolate `:now`, and `:now`
/// follows `?1`, so it is parameter 2 — positional binding `[topic, now]`;
/// bind `:now` by index ONLY when `needs_now` (rusqlite rejects an unused
/// named parameter).
pub fn wiki_entry_sql_at(conn: &Connection, by_entity: bool) -> Result<(String, bool)> {
    // Lane 1 Task 5: interpolate the shared temporal arms so superseded and
    // expired facts hide (the forgotten arm already hid). The SQL body stays
    // SEPARATE from the app copy and keeps its existing difference: this
    // sidecar copy matches `e.entity_id = ?1` only. `?1` must appear in the
    // text BEFORE `:now` (the arms sit after the LIKE group): SQLite assigns
    // a named parameter the next index in order of first appearance, so a
    // leading `:now` would collide with `?1` at index 1.
    let arms = tauri_app_lib::wisdom_match::entry_recall_arms(conn)?;
    let arms_sql = arms.sql;
    let arms_sql_needs = arms.needs_now;
    let sql = if by_entity {
        format!(
            "SELECT e.body, 0 AS position, COALESCE(e.source_ref,''), NULL, NULL,
                    e.id, e.confidence, e.updated_at
             FROM llm_wiki_entries e
             WHERE e.deleted_at IS NULL AND e.entity_id = ?1{arms_sql}
             ORDER BY e.updated_at"
        )
    } else {
        format!(
            "SELECT e.body, 0 AS position, COALESCE(e.source_ref,''), NULL, NULL,
                    e.id, e.confidence, e.updated_at
             FROM llm_wiki_entries e
             WHERE e.deleted_at IS NULL
               AND (e.title LIKE '%' || ?1 || '%'
                    OR e.body LIKE '%' || ?1 || '%'
                    OR e.tags LIKE '%' || ?1 || '%'){arms_sql}
             ORDER BY e.updated_at"
        )
    };
    Ok((sql, arms_sql_needs))
}

/// One `curated_get_wiki_entry` row as the sidecar handler reads it.
pub struct WikiEntryRow {
    pub text: String,
    pub position: usize,
    pub doc_path: String,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub id: String,
    pub confidence: Option<String>,
    pub updated_at: i64,
}

/// Clock-injectable rows for the sidecar's `curated_get_wiki_entry`: builds
/// [`wiki_entry_sql_at`], binds `[arg, now]` per the binding rule there, and
/// on the topic query applies the Q-G2 order (spec §5.7):
/// `confidence_ordinal` desc, then `updated_at` asc, then `id` asc. SQL
/// cannot call `confidence_ordinal`, so `e.confidence` is selected and the
/// sort happens here in Rust. The entity query keeps `ORDER BY e.updated_at`.
pub fn wiki_entry_rows_at(
    conn: &Connection,
    by_entity: bool,
    arg: &str,
    now_ms: i64,
) -> Result<Vec<WikiEntryRow>> {
    let (sql, needs_now) = wiki_entry_sql_at(conn, by_entity)?;
    let mut stmt = conn.prepare(&sql)?;
    let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<WikiEntryRow> {
        Ok(WikiEntryRow {
            text: row.get(0)?,
            position: row.get(1)?,
            doc_path: row.get(2)?,
            start_line: row.get(3)?,
            end_line: row.get(4)?,
            id: row.get(5)?,
            confidence: row.get(6)?,
            updated_at: coerce_updated_at(row.get::<_, Option<rusqlite::types::Value>>(7)?),
        })
    };
    let mut rows: Vec<WikiEntryRow> = if needs_now {
        stmt.query_map(rusqlite::params![arg, now_ms], map_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?
    } else {
        stmt.query_map([arg], map_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?
    };
    if !by_entity {
        use tauri_app_lib::wisdom_match::confidence_ordinal;
        rows.sort_by(|a, b| {
            confidence_ordinal(b.confidence.as_deref())
                .cmp(&confidence_ordinal(a.confidence.as_deref()))
                .then(a.updated_at.cmp(&b.updated_at))
                .then(a.id.cmp(&b.id))
        });
    }
    Ok(rows)
}

/// Read mode for [`wiki_rows`] (spec §5.3, owner ruling Q-D2).
/// - `Live` — interpolates the full shared recall arms
///   ([`tauri_app_lib::wisdom_match::entry_recall_arms`]); superseded,
///   expired and forgotten rows hide. Used by `wiki_list_cmd`.
/// - `History` — the outer query interpolates ONLY the forgotten arm; the
///   temporal states stay visible and each row carries a SQL-derived
///   `state` label. Used by `wiki_get_cmd`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WikiRowsMode {
    Live,
    History,
}

/// Shape-only column probe for the History SELECT list and the superseded
/// guard (mirror of the core's `temporal_columns_shape_only`, which is
/// `pub(crate)` and invisible to this crate). This probes COLUMN PRESENCE
/// only — the state logic itself lives in SQL below, never in Rust.
fn table_has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let cols = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(cols.iter().any(|c| c == column))
}

/// `rusqlite::types::Value` → `serde_json::Value`. `superseded_by` and
/// `valid_to` are read as `Value` on purpose (spec §5.3 TEXT-leak case): a
/// non-numeric TEXT cell flows through as a JSON string instead of
/// crashing the read; the `state` label itself is still derived in SQL.
fn sql_value_to_json(v: Option<rusqlite::types::Value>) -> serde_json::Value {
    use rusqlite::types::Value as V;
    match v {
        Some(V::Integer(i)) => json!(i),
        Some(V::Real(f)) => json!(f),
        Some(V::Text(t)) => json!(t),
        _ => serde_json::Value::Null,
    }
}

/// Wiki rows as JSON objects (`ct wiki list --json`, eval-C2 gap; `ct wiki
/// get` filters and prints these rows). Every row gains the additive keys
/// `state`, `superseded_by`, `valid_to` (spec §5.3, Q-D2 "Label"); in Live
/// mode `state` is always `live` because the arms already hid the rest.
///
/// Binding rule (Task 5's rule, spec §5.2/§5.3): this statement has no `?N`
/// positional parameters, so the arms' `:now` is parameter 1 — bound by
/// index ONLY when `arms.needs_now` (rusqlite rejects an unused named
/// parameter); the arms interpolate after any existing `?N` usage.
///
/// State derivation (spec §5.3 — never a Rust re-computation of the arms):
/// the `live` flag comes from SQL, `e.id IN (SELECT e.id FROM
/// llm_wiki_entries e WHERE 1=1{arms})`, so it reuses the shared arm text
/// byte-for-byte. Superseded wins when both temporal states apply: a row
/// that fails the arms with `superseded_by` set reads `superseded`, else
/// `expired` (spec §3 pin; a `superseded_by` set with `superseded_at` NULL
/// fails the arm and counts as superseded, matching the arm text). The
/// guard mirrors the core's dual probe (`superseded_by` AND `superseded_at`
/// present) and fires only when supersession is IN EFFECT — `superseded_at`
/// NULL or `<= :now`; a future `superseded_at` row that fails the arms
/// reads `expired` (task 6 review folds).
pub fn wiki_rows(conn: &Connection, mode: WikiRowsMode) -> Result<Vec<serde_json::Value>> {
    // CodeRabbit round-2 fold: the schema probes, recall-arm resolution and
    // the final query must run against ONE snapshot — a concurrent writer
    // between the separate prepares could classify state from a different
    // shape than the rows returned. `unchecked_transaction` (not
    // `transaction`, which needs write privileges and would break
    // `open_brain_readonly` users) works on a read-only connection; the
    // Transaction derefs to `Connection` for every probe/arm call below.
    let tx = conn.unchecked_transaction()?;
    let conn = &*tx;
    // Issue #378 ruling #1: shared arms (aliases `e.`), fail-closed. The
    // arms interpolate once per mode below — never copied.
    let arms = tauri_app_lib::wisdom_match::entry_recall_arms(conn)?;
    // History hides ONLY forgotten rows here (spec §5.3): temporal states
    // stay visible, labeled. The forgotten arm text is the shared arm.
    let outer_arm = match mode {
        WikiRowsMode::Live => arms.sql.clone(),
        WikiRowsMode::History => tauri_app_lib::wisdom_match::entry_not_forgotten_arm(conn)?,
    };
    let has_superseded_by = table_has_column(conn, "llm_wiki_entries", "superseded_by")?;
    let has_superseded_at = table_has_column(conn, "llm_wiki_entries", "superseded_at")?;
    let has_valid_to = table_has_column(conn, "llm_wiki_entries", "valid_to")?;
    // Task 6 review folds: the core's superseded arm is gated on BOTH
    // `superseded_by` AND `superseded_at` (V24 adds them one ALTER at a
    // time), so the non-live label probes the same dual shape — on a
    // half-migrated brain the arms emit no superseded arm and the label
    // must agree (finding 1). And the label fires only when supersession
    // is IN EFFECT: `superseded_by` set with `superseded_at` NULL or
    // `<= :now` (finding 2).
    let has_superseded_shape = has_superseded_by && has_superseded_at;
    // CodeRabbit round-1 folds: (1) `superseded_by` is PROJECTED whenever
    // its column exists — the two-column (`superseded_by` AND `superseded_at`)
    // guard stays only for the STATE calculation, so a half-migrated brain
    // still surfaces the `superseded_by` value it carries; (2) `:now` is
    // bound whenever the EMITTED SQL references it — the CASE guard's
    // `superseded_in_effect` text contains `:now` on `has_superseded_shape`
    // even when `arms.needs_now` is false (a narrow read-only probe race:
    // the arms were resolved from a shape probe that saw fewer columns than
    // this fn's probes), and binding an unused named parameter is a
    // rusqlite error, so the bind decision must read the final SQL.
    let extra_cols = match (has_superseded_by, has_valid_to) {
        (true, true) => "e.superseded_by, e.valid_to,",
        (true, false) => "e.superseded_by, NULL,",
        (false, true) => "NULL, e.valid_to,",
        (false, false) => "NULL, NULL,",
    };
    let superseded_guard = if has_superseded_shape {
        // Tier-4 fold MINOR-2: DERIVED from the shared superseded arm
        // clause (`SUPERSEDED_ARM_CLAUSE`, the exact text the arms
        // interpolate) via `superseded_in_effect_sql` — never a hand-typed
        // copy (#378 class).
        tauri_app_lib::wisdom_match::superseded_in_effect_sql()
    } else {
        "0".to_string()
    };
    let sql_uses_now = arms.needs_now || has_superseded_shape;
    let mut stmt = conn.prepare(&format!(
        "SELECT e.id, e.entity_id, e.title, e.body, e.confidence, e.updated_at,
                {extra_cols}
                CASE WHEN e.id IN (SELECT e.id FROM llm_wiki_entries e WHERE 1=1{arms_sql})
                     THEN 'live'
                     WHEN {superseded_guard} THEN 'superseded'
                     ELSE 'expired' END AS state
         FROM llm_wiki_entries e
         WHERE e.deleted_at IS NULL{outer_arm}
         ORDER BY e.updated_at DESC",
        arms_sql = arms.sql,
    ))?;
    let out: Vec<serde_json::Value> = if sql_uses_now {
        stmt.query_map(rusqlite::params![crate::cmds::now_ms()], |row| {
            map_wiki_row(row, has_superseded_by || has_valid_to)
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?
    } else {
        stmt.query_map([], |row| {
            map_wiki_row(row, has_superseded_by || has_valid_to)
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?
    };
    // ORDER BY e.updated_at DESC stays in SQL; collect preserves it.
    Ok(out)
}

fn map_wiki_row(
    row: &rusqlite::Row<'_>,
    temporal_columns: bool,
) -> rusqlite::Result<serde_json::Value> {
    let (superseded_by, valid_to, state) = if temporal_columns {
        (
            sql_value_to_json(row.get::<_, Option<rusqlite::types::Value>>(6)?),
            sql_value_to_json(row.get::<_, Option<rusqlite::types::Value>>(7)?),
            json!(row.get::<_, String>(8)?),
        )
    } else {
        // Degraded shape: no temporal columns exist, so no row can be
        // superseded or expired — the label is constant `live` (matching
        // the empty arms; no Rust arm re-computation).
        (
            serde_json::Value::Null,
            serde_json::Value::Null,
            json!("live"),
        )
    };
    Ok(json!({
        "id": row.get::<_, String>(0)?,
        "entity_id": row.get::<_, Option<String>>(1)?,
        "title": row.get::<_, Option<String>>(2)?,
        "body": row.get::<_, Option<String>>(3)?,
        "confidence": row.get::<_, Option<String>>(4)?,
        "updated_at": row.get::<_, Option<rusqlite::types::Value>>(5)
            .ok()
            .and_then(|v| v)
            .map(|v| coerce_updated_at(Some(v))),
        "superseded_by": superseded_by,
        "valid_to": valid_to,
        "state": state,
    }))
}

fn wiki_text_line(w: &serde_json::Value) -> String {
    format!(
        "{}  {}",
        w["id"].as_str().unwrap_or(""),
        w["title"].as_str().unwrap_or("")
    )
}

/// `ct wiki list`: all non-deleted entries.
pub fn wiki_list_cmd(json_mode: bool) -> Result<i32> {
    let brain = resolve()?;
    let conn = open_ro(&brain)?;
    let rows = wiki_rows(&conn, WikiRowsMode::Live)?;
    if rows.is_empty() {
        eprintln!("no wiki entries");
        return Ok(EXIT_NO_RESULTS);
    }
    if json_mode {
        print_json(&rows);
    } else {
        for w in &rows {
            println!("{}", wiki_text_line(w));
        }
    }
    Ok(0)
}

/// `ct wiki get <entity_id>`: full row(s), body included.
pub fn wiki_get_cmd(entity_id: &str, json_mode: bool) -> Result<i32> {
    let brain = resolve()?;
    let conn = open_ro(&brain)?;
    let rows: Vec<serde_json::Value> = wiki_rows(&conn, WikiRowsMode::History)?
        .into_iter()
        .filter(|w| w["entity_id"] == *entity_id)
        .collect();
    if rows.is_empty() {
        eprintln!("wiki entry not found: {entity_id}");
        return Ok(EXIT_NO_RESULTS);
    }
    if json_mode {
        print_json(&rows);
    } else {
        for w in &rows {
            println!("{}", serde_json::to_string_pretty(w).expect("serialize"));
        }
    }
    Ok(0)
}

/// `ct wiki sweep`: retroactive sweep of edges whose `edge_type` is not in
/// the entity's strict ontology manifest (issue #158). Requires `--yes` so a
/// mistyped intent never silently deletes live rows — mirrors the refusal
/// pattern at `bin/ct.rs::librarian_run_cmd`. Spec §4 trigger (c): operator
/// surface for the same sweep that `applyOntologyChange` runs automatically.
pub fn wiki_sweep_cmd(yes: bool) -> Result<i32> {
    if !yes {
        let brain = resolve()?;
        let conn = open_ro(&brain)?;
        let edges_total: i64 =
            conn.query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))?;
        eprintln!(
            "refusing: `ct wiki sweep` would scan {edges_total} edge(s) in {} \
             (a write). Pass --yes to proceed.",
            brain.paths.db_path.display()
        );
        // §2.10 node-type extension, report-only arm: the read-only preview
        // of the SAME retype-only pass `--yes` runs (no ensure promise,
        // nothing retyped, no watermark). Human-readable census/drift text
        // comes from inside the pass on STDERR; the summary line below is
        // the sweep's own display of it.
        if let Ok(mut ro) = tauri_app_lib::retrieval::open_brain_readonly(&brain.paths.db_path) {
            let report = tauri_app_lib::db::ontology_repair::ontology_retype_pass_preview(&mut ro);
            print_ontology_pass_summary(&report, true);
        }
        return Ok(1);
    }
    let brain = resolve()?;
    let mut conn = open_rw(&brain)?;
    // plan-p9-M3 symmetry (final-review Minor 5): `open_rw` is
    // migration-free by design, but the `--yes` apply arm runs the retyping
    // pass against tables the headless binary may be the FIRST thing to
    // open after a schema bump — bring the DB up to the current schema on
    // the same connection, exactly like `ct reconcile` / `ct wiki
    // merge-duplicates` / `ct ontology set --yes` do. Ungated and
    // idempotent (CREATE ... IF NOT EXISTS), so a no-op on a current brain.
    // The refusal arm above stays read-only ("schema pending (read-only)"
    // census behavior unchanged).
    tauri_app_lib::db::connection::migrate_open_db(&conn, brain.paths.db_path.parent())?;
    let removed = tauri_app_lib::db::edge_purge::purge_off_manifest_edges_all(&conn)?;
    println!("purged {removed} off-manifest edge(s)");
    // §2.10 node-type extension, apply arm: the RETYPING-ONLY pass
    // (`ontology_retype_pass`, controller ruling R10) — alias retypes with
    // the same vocabulary + alias table and the same degraded/drift
    // refusals, but NONE of reconcile's bookkeeping: no §2.4.4 ensure, no
    // watermark stamp (reconcile stays the sole watermark writer), no
    // alias_remap_completed marker. The edge half already ran above; a
    // refusal here prints, never masks it.
    let report = tauri_app_lib::db::ontology_repair::ontology_retype_pass(&mut conn);
    print_ontology_pass_summary(&report, false);
    // Same exit contract as `ct reconcile`: a faulted pass (e.g. a census DB
    // error) OR a refused one (unconfirmed drift / degraded config — the
    // retypes never applied) reports failure to the calling script instead
    // of a silent 0, so `ct wiki sweep --yes && …` chains stop. The
    // edge-purge line above already printed; a non-zero exit does not mask
    // it. Drift is cleared only by `ct reconcile --yes --confirm-drift` (§2.2.8).
    let refused = matches!(
        report.skipped_reason.as_deref(),
        Some("unconfirmed_drift") | Some("degraded_config")
    );
    Ok(if report.error.is_some() || refused {
        1
    } else {
        0
    })
}

/// One-line human display of the ontology pass result for `ct wiki sweep`
/// (§2.10 census display; Task 8 owns the display only — the flags/exit
/// contract stays `ct reconcile`'s). Human text on STDERR; the sweep's stdout
/// stays the edge-purge line.
fn print_ontology_pass_summary(
    report: &tauri_app_lib::db::ontology_repair::OntologyRepairReport,
    read_only: bool,
) {
    let scope = if read_only { " (read-only)" } else { "" };
    eprintln!(
        "ontology node-type pass{scope}: retyped {}, queued {}, report-only {}",
        report.retyped, report.queued, report.report_only
    );
    if let Some(reason) = &report.skipped_reason {
        eprintln!("ontology node-type pass: skipped ({reason})");
    }
    if let Some(err) = &report.error {
        eprintln!("ontology node-type pass: error: {err}");
    }
}

// ---------------------------------------------------------------------------
// Tests — moved verbatim from cli_common's pre-extracted region (these only
// exercise the local helpers in this module; integration tests live in
// tools/tests/).
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// `ct wisdom match` — issue #265 (consumer: CTI live wisdom delivery);
// two-stage wiring issue #271 (plan Task 5).
// ---------------------------------------------------------------------------

use tauri_app_lib::wisdom_match as wm;

/// Which retrieval path `ct wisdom match` takes (issue #271 §5). `Auto` is
/// the plain v1 behavior until flip-to-default (Task 15) — the flag is
/// opt-in, the env var is the off-switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WisdomStageMode {
    /// No stage flag given: plain v1 until an explicit flip changes the
    /// default (§5 opt-in; pr283-review finding 15).
    Auto,
    /// `--two-stage` requested.
    TwoStage,
    /// `--single-stage` requested (or `CURATED_WISDOM_SINGLE_STAGE=1`).
    SingleStage,
}

/// The seven-field `wisdom_two_stage_audit` stderr line (§6 pin, plan Step 3):
/// `wisdom_two_stage_audit rule=<i|ii|none> open=<0|1> top=<score|none>
/// v1merged=<n> floor=<key> k=<k> stale_embed_key=<n>` — token + EXACTLY
/// seven space-separated fields, in this order, ONE line. Emitted on EVERY
/// path where two-stage was requested, including fallbacks and uncalibrated
/// no-opens (r29-m4).
pub fn print_two_stage_audit(o: &wm::TwoStageOutcome) {
    let rule = match o.rule {
        Some(r) => match r {
            wm::TwoStageRule::RestrictedCosine => "i",
            wm::TwoStageRule::ChunkHop => "ii",
        },
        None => "none",
    };
    let open = if o.open { "1" } else { "0" };
    let top = match o.top {
        Some(t) => format!("{t:.4}"),
        None => "none".to_string(),
    };
    eprintln!(
        "wisdom_two_stage_audit rule={rule} open={open} top={top} v1merged={} floor={} k={} stale_embed_key={}",
        o.v1merged, o.floor_key_used, o.k, o.stale_embed_key
    );
}

/// Relevance-gated wisdom match (spec 2026-10-06-issue265). Writes no facts;
/// appends one best-effort audit row to `curated_agent_log` when it delivers.
/// Exit 0 on success including zero matches and an uncalibrated gate;
/// every error propagates (exit 1). Never returns EXIT_NO_RESULTS.
#[allow(clippy::too_many_arguments)]
pub fn wisdom_match_cmd(
    text: &str,
    kind: wm::QueryKind,
    max: usize,
    exclude: &[String],
    json_mode: bool,
    stage_mode: WisdomStageMode,
    path: Option<&str>,
    target_kind: &str,
) -> Result<i32> {
    let started = std::time::Instant::now();
    let brain = resolve()?;
    let conn = open_ro(&brain)?;
    // Active Verification Prompting root (issue #344 OQ1): the same vault the
    // app's drain reads — VaultConfig over this brain's config.json. `None`
    // (no vault configured) degrades to no prompts, never an error.
    let vault_root =
        tauri_app_lib::vault::config::VaultConfig::new(brain.paths.config_path.clone())
            .vault_root()
            .ok()
            .flatten();
    let profile = retrieval::load_embed_profile(&brain.paths.config_path)
        .context("loading embed profile from vault config.json")?;
    let stub = std::env::var("CURATED_EMBED_STUB").ok();
    let text = wm::truncate_text(text);
    // The read scheme resolves ONCE, here: the floor key below and the query
    // prefix are both tuple members of this one value (spec §Scheme
    // architecture). The prefix lands AFTER truncation — it never consumes
    // the 2000-char budget — and only under `instr1`.
    let read_scheme = tauri_app_lib::embed_scheme::read_scheme_for_reader(&conn)?;
    let scheme_key = wm::gate_model_key_for_scheme(&profile, stub.as_deref(), read_scheme);
    let query_text = tauri_app_lib::embed_scheme::query_text_for_scheme(text, read_scheme);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    // The gate takes the SAME resolved scheme the query was prefixed under
    // (unsuffixed key in, `floor_key_for` inside) instead of re-reading the
    // meta: a cutover landing during the embed round-trip can never pair
    // this query with the other scheme's floor or rows.
    let key = wm::gate_model_key(&profile, stub.as_deref());
    let kill = tauri_app_lib::embedder::single_stage_env_kill();

    // ---- The §9.3 SCOPED resolution (--path= only; CLI-ONLY surface — no
    // sidecar SCOPED entry point exists, §9.3). The Task 3 resolver returns
    // the THREE-WAY ScopedResolution:
    //   * `NoPrefix` → the §9.8 byte-identical UNSCOPED call (no
    //     diagnostic);
    //   * `Bound(m)` → `BandBindings` (borrowing the match, which stays in
    //     scope for the whole call) → the SCOPED call;
    //   * `Unresolved(reason)` → the reason PRINTED LOUDLY in the
    //     `print_gate_decision` house form, then the BYTE-IDENTICAL
    //     UNSCOPED call (query bytes unchanged — §3.3 "loudly" is the
    //     printed reason, not a different query).
    // The resolver's relative-path rule resolves `--path=` against the
    // cwd; the target itself is passed VERBATIM (§9.3: no normalization,
    // no quoting repair). Diagnostics are DATA in the lib; the CLI prints
    // them (tier-3 r3 MAJOR-3).
    // Fix-round-1 MAJOR-1 (controller ruling): the load result is KEPT, not
    // discarded — when `load_lenient` produced diagnostics (e.g. the
    // fail-closed duplicate-directory or relative-path wisdom-block drops)
    // or returned `Err`, EVERY line is printed through the SAME
    // `print_scoped_diagnostic` channel BEFORE the resolution/fallback
    // logic, so a `--path=` call whose wisdom block was dropped is LOUD on
    // stderr while the query stays byte-identical UNSCOPED. A clean load
    // (no diagnostics, no Err) prints nothing.
    let resolution = path.filter(|p| !p.trim().is_empty()).and_then(|p| {
        match tauri_app_lib::config::BrainConfig::load_lenient(&brain.paths) {
            Ok(report) => {
                for d in &report.diagnostics {
                    print_scoped_diagnostic(d);
                }
                report
                    .config
                    .wisdom
                    .map(|cfg| tauri_app_lib::config::hub_resolver::resolve_scoped(&conn, &cfg, p))
            }
            Err(e) => {
                print_scoped_diagnostic(&format!("brain config load failed: {e}"));
                None
            }
        }
    });
    use tauri_app_lib::config::hub_resolver::ScopedResolution;
    if let Some(r) = &resolution {
        match r {
            ScopedResolution::Unresolved(reason) => print_scoped_diagnostic(reason),
            ScopedResolution::Bound(m) => {
                for d in &m.diagnostics {
                    print_scoped_diagnostic(d);
                }
            }
            ScopedResolution::NoPrefix => {}
        }
    }
    let bindings = resolution.as_ref().and_then(|r| match r {
        ScopedResolution::Bound(m) => Some(wm::BandBindings {
            repo_group: &m.repo_group,
            org_group: m.org_group.as_deref(),
            area: m.area.as_deref(),
        }),
        ScopedResolution::NoPrefix | ScopedResolution::Unresolved(_) => None,
    });
    let bindings = bindings.as_ref();

    // ---- The ACTIVITY path (issue #282): active ONLY on the fully healthy
    // two-stage cell (cell 4 — spec §3.3); EVERY other state is the
    // never-worse fallback: the message call with the SAME stage flags (§4),
    // computed below. No v1 `:activity` row ships in this PR (rev-4 M2′), so
    // there is no activity v1 arm.
    let activity_two_stage_selected = match stage_mode {
        WisdomStageMode::TwoStage => !kill,
        WisdomStageMode::SingleStage => false,
        // Absent a flag an activity target prefers two-stage; the env
        // kill-switch dominates (parity with message mode, rev-7 m1).
        WisdomStageMode::Auto => !kill,
    };
    if kind == wm::QueryKind::Activity && activity_two_stage_selected {
        // rev-6 M2: an empty target or `--max 0` delegates to the message
        // call with NO activity precheck — that call's own embed
        // short-circuit applies (no embed on either arm), exit 0.
        let skip_no_query = text.trim().is_empty() || max == 0;
        if !skip_no_query {
            let pre = wm::two_stage_pre_embed_check(
                &conn,
                &key,
                read_scheme,
                now_ms,
                wm::QueryKind::Activity,
            )?;
            if pre.projected_cell == 4 {
                // THE attempt: RawAndSchemed embeds (spec rev-3 I-3).
                let (raw_vec, schemed_vec) =
                    match embed_raw_and_schemed(&profile, text, &query_text, read_scheme) {
                        Err(e) if is_embed_privacy_refusal(&e) => {
                            return Ok(finish_privacy_blocked(
                                vault_root.as_deref(),
                                conn,
                                text,
                                json_mode,
                                started,
                                &brain.paths.db_path,
                                target_kind,
                            ));
                        }
                        vectors => vectors?,
                    };
                let run = wm::wisdom_match_two_stage_with_v1(
                    &conn,
                    &raw_vec,
                    &schemed_vec,
                    read_scheme,
                    max,
                    exclude,
                    now_ms,
                    &key,
                    wm::QueryKind::Activity,
                    bindings,
                )?;
                if run.ran {
                    // The ACTIVE path's whole stderr: any scoped-diagnostic
                    // lines (if the load or resolution produced them) come
                    // first, then the audit line and the pinned
                    // gate-decision line
                    // (rev-4 B1′ audit suppression).
                    print_two_stage_audit(&run.outcome);
                    print_gate_decision(read_scheme, &run.result);
                    print_wisdom_match(&run.result, json_mode);
                    finish_match_delivery(
                        vault_root.as_deref(),
                        conn,
                        text,
                        &run.result,
                        started,
                        &brain.paths.db_path,
                        target_kind,
                    );
                    return Ok(0);
                }
                // Post-embed degradation (rev-8/9/10 M1): the attempt's
                // `TwoStageRun.result` is DISCARDED, never printed; the
                // fallback re-runs the message path the stage flags select
                // on the REUSED vectors (raw: schemed == raw clone).
                let (fallback_result, _) = run_message_path(
                    &conn,
                    &key,
                    read_scheme,
                    &raw_vec,
                    &schemed_vec,
                    max,
                    exclude,
                    now_ms,
                    matches!(stage_mode, WisdomStageMode::TwoStage),
                    json_mode,
                    bindings,
                )?;
                finish_match_delivery(
                    vault_root.as_deref(),
                    conn,
                    text,
                    &fallback_result,
                    started,
                    &brain.paths.db_path,
                    target_kind,
                );
                return Ok(0);
            }
            // Cell != 4 (uncalibrated / degraded BEFORE any embed): fall
            // through — the message call below embeds for itself per its own
            // plan, so output stays byte-identical to the reference.
        }
        // Empty target / --max 0: fall through (see above).
    }
    // v1-arm selection (--single-stage, or the kill-switch) ALWAYS falls
    // back to the message call below: the activity v1 arm does not exist in
    // this PR.

    // ---- The MESSAGE path (byte-identical to pre-#282; the fallback
    // target for every activity state). ----
    let two_stage_requested = match stage_mode {
        WisdomStageMode::TwoStage => true,
        WisdomStageMode::SingleStage => false,
        WisdomStageMode::Auto => false,
    };
    let two_stage_active = two_stage_requested && !kill;
    // Every planned message-path embed runs inside this closure, so one match
    // below catches a Strict refusal from any arm (#393 W5.4).
    let embed_planned = || -> Result<(Vec<f32>, Vec<f32>)> {
        let skip_for_no_query = text.trim().is_empty() || max == 0;
        if !two_stage_active {
            // ---- The v1 path: embed only when entries can actually be
            // produced (uncalibrated gate, --max 0, empty text never need
            // the embedding backend).
            let schemed = if skip_for_no_query || wm::gate_floor(&scheme_key).is_none() {
                Vec::new()
            } else {
                embed_one(&profile, query_text).context("failed to embed query")?
            };
            return Ok((Vec::new(), schemed));
        }
        // ---- Two-stage requested (§3 embed-skip, §4, §6 coverage-first):
        // the PUB precheck runs FIRST — floor resolution AND the §6 coverage
        // probe BEFORE any embed (fix-round Important #1).
        let pre = wm::two_stage_pre_embed_check(
            &conn,
            &key,
            read_scheme,
            now_ms,
            wm::QueryKind::Message,
        )?;
        if skip_for_no_query {
            return Ok((Vec::new(), Vec::new()));
        }
        Ok(match pre.embed_plan {
            wm::TwoStageEmbedPlan::None => (Vec::new(), Vec::new()),
            wm::TwoStageEmbedPlan::SchemedOnly => (
                Vec::new(),
                embed_one(&profile, query_text).context("failed to embed query")?,
            ),
            wm::TwoStageEmbedPlan::RawAndSchemed => {
                embed_raw_and_schemed(&profile, text, &query_text, read_scheme)?
            }
        })
    };
    let (raw_vec, schemed_vec) = match embed_planned() {
        Err(e) if is_embed_privacy_refusal(&e) => {
            return Ok(finish_privacy_blocked(
                vault_root.as_deref(),
                conn,
                text,
                json_mode,
                started,
                &brain.paths.db_path,
                target_kind,
            ));
        }
        vectors => vectors?,
    };
    let (message_result, _) = run_message_path(
        &conn,
        &key,
        read_scheme,
        &raw_vec,
        &schemed_vec,
        max,
        exclude,
        now_ms,
        two_stage_active,
        json_mode,
        bindings,
    )?;
    finish_match_delivery(
        vault_root.as_deref(),
        conn,
        text,
        &message_result,
        started,
        &brain.paths.db_path,
        target_kind,
    );
    Ok(0)
}

/// The two-stage `RawAndSchemed` embed pair. Under the raw scheme the schemed
/// vector is the raw one, so only one embed runs.
fn embed_raw_and_schemed(
    profile: &EmbedProfile,
    text: &str,
    query_text: &str,
    read_scheme: tauri_app_lib::embed_scheme::Scheme,
) -> Result<(Vec<f32>, Vec<f32>)> {
    let raw = embed_one(profile, text.to_string()).context("failed to embed query")?;
    let schemed = match read_scheme {
        tauri_app_lib::embed_scheme::Scheme::Raw => raw.clone(),
        tauri_app_lib::embed_scheme::Scheme::Instr1 => {
            embed_one(profile, query_text.to_string()).context("failed to embed query")?
        }
    };
    Ok((raw, schemed))
}

/// DD4 (#393 W5.4): a Strict-refused embed makes `wisdom match` abstain. No
/// entries, so the shared tail writes no `prompt_drop` match file and logs
/// the delivery like an uncalibrated abstention. Returns the exit code.
fn finish_privacy_blocked(
    vault_root: Option<&std::path::Path>,
    conn: Connection,
    query: &str,
    json_mode: bool,
    started: std::time::Instant,
    db_path: &std::path::Path,
    target_kind: &str,
) -> i32 {
    let result = wm::WisdomMatch {
        schema: wm::SCHEMA_VERSION,
        gate: wm::GATE_PRIVACY_BLOCKED.to_string(),
        entries: Vec::new(),
        corrections: Vec::new(),
    };
    eprintln!(
        "privacy-blocked: wisdom match abstained (strict privacy blocks non-loopback and external embedding)"
    );
    print_wisdom_match(&result, json_mode);
    finish_match_delivery(
        vault_root,
        conn,
        query,
        &result,
        started,
        db_path,
        target_kind,
    );
    0
}

/// The shared tail of every `wisdom_match_cmd` exit, in the order the spec
/// requires: `emit_wisdom_unverified` (needs the connection), flush stdout
/// (CTI reads it only at exit), drop the connection, then the best-effort
/// delivery row. Takes the connection by value so it cannot be used after.
fn finish_match_delivery(
    vault_root: Option<&std::path::Path>,
    conn: Connection,
    query: &str,
    result: &wm::WisdomMatch,
    started: std::time::Instant,
    db_path: &std::path::Path,
    target_kind: &str,
) {
    emit_wisdom_unverified(vault_root, &conn, query, result);
    let _ = std::io::Write::flush(&mut std::io::stdout());
    drop(conn);
    let ids: Vec<String> = result.entries.iter().map(|e| e.id.clone()).collect();
    let corrections: Vec<String> = result
        .corrections
        .iter()
        .take(crate::delivery_log::MAX_IDS)
        .map(|c| c.id.clone())
        .collect();
    crate::delivery_log::record_delivery_since(
        started,
        db_path,
        "wisdom_match",
        None,
        crate::delivery_log::summary(
            "match",
            &ids,
            vec![
                ("target", json!(target_kind)),
                ("corrections", json!(corrections)),
            ],
        ),
    );
}

/// `ct wisdom brief` (spec 2026-11-28-wisdom-brief 3.1, 3.6): the standing
/// statements for a project plus the covered-topics index. No query, no
/// embedding profile, no network. Exit 0 on success including "nothing to
/// say"; every error propagates (exit 1). `repo_path` is never printed.
pub fn wisdom_brief_cmd(json_mode: bool, repo_path: &str, max_chars: usize) -> Result<i32> {
    use tauri_app_lib::wisdom_brief as wb;
    let started = std::time::Instant::now();
    anyhow::ensure!(
        (600..=8000).contains(&max_chars),
        "--max-chars must be between 600 and 8000"
    );
    let brain = resolve()?;
    let conn = open_ro(&brain)?;
    conn.busy_timeout(std::time::Duration::from_secs(1))?;
    let cfg = match tauri_app_lib::config::BrainConfig::load_lenient(&brain.paths) {
        Ok(report) => {
            for d in &report.diagnostics {
                print_brief_diagnostic(&tauri_app_lib::config::redact_wisdom_dup_drop_dir(d));
            }
            report.config.wisdom
        }
        Err(e) => {
            print_brief_diagnostic(&format!("brain config load failed: {e}"));
            None
        }
    };
    let abs = tauri_app_lib::config::canonicalize_lenient(repo_path);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let (scope, brief) = wb::resolve_and_build_brief(
        &conn,
        cfg.as_ref(),
        &abs,
        &wb::BriefOpts { max_chars },
        now_ms,
    )?;
    for d in &scope.diagnostics {
        print_brief_diagnostic(d);
    }
    if json_mode {
        print_json(&brief);
    } else {
        print_brief_human(&brief);
    }
    // CTI reads stdout only at exit, so the log write is on the critical
    // path: flush first, drop the read connection (a rollback-journal brain
    // would block our own writer), then log. Never changes output or exit.
    let _ = std::io::Write::flush(&mut std::io::stdout());
    drop(conn);
    let ids: Vec<String> = brief
        .statements
        .iter()
        .filter_map(|s| s["id"].as_str().map(str::to_string))
        .collect();
    let hub = scope
        .repo_group
        .as_ref()
        .and_then(|g| g.first())
        .or_else(|| scope.org_group.as_ref().and_then(|g| g.first()));
    crate::delivery_log::record_delivery_since(
        started,
        &brain.paths.db_path,
        "wisdom_brief",
        hub.map(String::as_str),
        crate::delivery_log::summary("brief", &ids, Vec::new()),
    );
    Ok(0)
}

/// `wisdom_brief_diagnostic\t<text>` on stderr (the `wisdom_scoped_diagnostic`
/// house form). Callers pass entity ids and reasons, never the repo path.
/// A failed stderr write is ignored (`eprintln!` would panic).
fn print_brief_diagnostic(text: &str) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "wisdom_brief_diagnostic\t{text}");
}

fn print_brief_human(b: &tauri_app_lib::wisdom_brief::Brief) {
    println!("scope: {}", b.scope);
    if let Some(r) = b.scope_reason {
        println!("scope_reason: {r}");
    }
    for s in &b.statements {
        let band = s["band"].as_str().unwrap_or("");
        let title = s["title"].as_str().unwrap_or("");
        let text = s["text"].as_str().unwrap_or("");
        let id = s["id"].as_str().unwrap_or("");
        println!("[{band}] {title} ({id})\n  {text}");
    }
    if !b.index.text.is_empty() {
        println!("{}", b.index.text);
    }
}

/// Active Verification Prompting from the `ct wisdom match` surface (issue
/// #344 OQ1, owner ruling: the prompt IS wired in). One prompt per delivered
/// non-human fact — entries and corrections (the exactly-once skip set keeps
/// the two lists disjoint, so each delivered id emits exactly once). Infallible
/// end to end; the confirmations.enabled switch (Task 5) gates it inside
/// `emit_unverified_matches` — flag off touches NOTHING on disk.
fn emit_wisdom_unverified(
    vault_root: Option<&std::path::Path>,
    conn: &rusqlite::Connection,
    query: &str,
    result: &wm::WisdomMatch,
) {
    use tauri_app_lib::prompt_drop::{emit_unverified_matches, ResolvedHit};
    let Some(root) = vault_root else {
        return;
    };
    if result.entries.is_empty() && result.corrections.is_empty() {
        return;
    }
    let mut hits: Vec<ResolvedHit> = result
        .entries
        .iter()
        .map(|e| ResolvedHit {
            fact_id: &e.id,
            source_type: e.provenance.as_deref(),
        })
        .collect();
    hits.extend(result.corrections.iter().map(|c| ResolvedHit {
        fact_id: &c.id,
        source_type: c.provenance.as_deref(),
    }));
    emit_unverified_matches(Some(root), conn, &hits, query, "wisdom_match");
}

/// The SCOPED diagnostic line (spec 2026-11-14-areas §9.3/§3.3, tier-3 r3
/// MAJOR-3): diagnostics are DATA in the lib; the CLI prints them at match
/// start in the `print_gate_decision` house form — ONE tab-separated stderr
/// line per reason, `wisdom_scoped_diagnostic` token + the reason as the
/// single field. The pinned `wisdom_gate_decision` line's four-field shape
/// is tripwire-cron contract and gains NO fields.
fn print_scoped_diagnostic(reason: &str) {
    eprintln!("wisdom_scoped_diagnostic\t{reason}");
}

/// The pinned gate-decision stderr line (four fields — spec §3.1: it carries
/// no gate label and gains none).
fn print_gate_decision(read_scheme: tauri_app_lib::embed_scheme::Scheme, result: &wm::WisdomMatch) {
    let ts = DateTime::<Utc>::from(std::time::SystemTime::now())
        .to_rfc3339_opts(SecondsFormat::Secs, true);
    eprintln!(
        "wisdom_gate_decision\t{}\t{}\t{}\t{}",
        ts,
        read_scheme.as_str(),
        if result.entries.is_empty() {
            "closed"
        } else {
            "open"
        },
        result.entries.len(),
    );
}

/// The MESSAGE-path executor (spec §8 step 4 — rev-5 m4 / rev-13 M2 /
/// rev-14 m2): the SINGLE owner of all message-path printing, so
/// byte-identical stderr has exactly one print site to test. Takes
/// pre-computed vectors and NEVER embeds (`embed_one` is not called here);
/// the caller — `wisdom_match_cmd` — owns the brain, the clock and every
/// embed decision. Returns the `WisdomMatch` it printed plus the
/// `Option<TwoStageOutcome>` for the audit line (print + return, NOT a bare
/// exit code — a unit test cannot read `println!` back), so the helper test
/// compares the returned `WisdomMatch` against the direct library call with
/// byte-identical inputs. `pub` for that test via
/// `curated_thoughts_tools::queries` (rev-13 m1).
#[allow(clippy::too_many_arguments)]
pub fn run_message_path(
    conn: &Connection,
    key: &str,
    read_scheme: tauri_app_lib::embed_scheme::Scheme,
    raw_vec: &[f32],
    schemed_vec: &[f32],
    max: usize,
    exclude: &[String],
    now_ms: i64,
    two_stage_active: bool,
    json_mode: bool,
    bindings: Option<&wm::BandBindings>,
) -> Result<(wm::WisdomMatch, Option<wm::TwoStageOutcome>)> {
    if !two_stage_active {
        let result = wm::wisdom_match_in_scheme(
            conn,
            schemed_vec,
            key,
            read_scheme,
            max,
            exclude,
            now_ms,
            bindings,
        )?;
        print_gate_decision(read_scheme, &result);
        print_wisdom_match(&result, json_mode);
        return Ok((result, None));
    }
    // The audit line on EVERY two-stage-requested path (r29-m4) — BEFORE the
    // pinned gate-decision line so each line type stays greppable in order.
    let run = wm::wisdom_match_two_stage_with_v1(
        conn,
        raw_vec,
        schemed_vec,
        read_scheme,
        max,
        exclude,
        now_ms,
        key,
        wm::QueryKind::Message,
        bindings,
    )?;
    print_two_stage_audit(&run.outcome);
    print_gate_decision(read_scheme, &run.result);
    print_wisdom_match(&run.result, json_mode);
    Ok((run.result, Some(run.outcome)))
}

/// Shared stdout rendering (JSON contract or the human lines) — identical
/// under both paths so `--two-stage` output shape never drifts from v1.
fn print_wisdom_match(result: &wm::WisdomMatch, json_mode: bool) {
    if json_mode {
        print_json(result);
    } else {
        println!("gate: {}", result.gate);
        for c in &result.corrections {
            println!(
                "correction {} (supersedes {}): {}",
                c.id,
                c.supersedes.join(", "),
                c.title
            );
        }
        for e in &result.entries {
            println!("{:.4} {}: {}", e.score.unwrap_or(0.0), e.id, e.title);
        }
    }
}

// ---------------------------------------------------------------------------
// `ct wisdom scheme` — issue #265 cutover admin (plan Task 4).
// ---------------------------------------------------------------------------

/// Resolve the brain for a `ct wisdom scheme` command and bring it to the V27
/// shape first. These are the commands an operator runs DURING the upgrade
/// window, possibly before the new desktop app ever opened the brain, so they
/// migrate-first like the other `ct wisdom` commands (`migrate_brain_db` is
/// best-effort and warns on a read-only or contended DB).
fn scheme_admin_brain() -> Result<crate::write::Brain> {
    let brain = resolve()?;
    tauri_app_lib::db::connection::migrate_brain_db(&brain.paths.db_path);
    Ok(brain)
}

/// The active read scheme, or an actionable error when the brain is still on
/// the pre-V27 shape (no `embed_scheme` column) because the migrate-first
/// step could not run — instead of a raw `no such column` from the counts.
fn require_v27_scheme(conn: &Connection) -> Result<tauri_app_lib::embed_scheme::Scheme> {
    tauri_app_lib::embed_scheme::reader_scheme(conn)?.ok_or_else(|| {
        anyhow::anyhow!(
            "brain.db predates the V27 embed-scheme migration and could not be \
             migrated (see the warning above); make it writable or open it once \
             with the desktop app, then retry"
        )
    })
}

/// `ct wisdom scheme status`: per-`embed_scheme` counts over live entries and
/// the active read scheme. The counts are what the operator checks before
/// (and the remaining raw count during) the migration window.
pub fn wisdom_scheme_status_cmd(json_mode: bool) -> Result<i32> {
    use tauri_app_lib::embed_sweep::{scheme_counts, SchemeCounts};

    let brain = scheme_admin_brain()?;
    let conn = open_ro(&brain)?;
    let read_scheme = require_v27_scheme(&conn)?;
    let counts = scheme_counts(&conn)?;
    if json_mode {
        print_json(&json!({
            "active_scheme": read_scheme.as_str(),
            "raw": counts.raw,
            "instr1": counts.instr1,
            "other": counts.other,
            "null_blob": counts.null_blob,
        }));
    } else {
        let SchemeCounts {
            raw,
            instr1,
            other,
            null_blob,
        } = counts;
        println!("active read scheme: {}", read_scheme.as_str());
        println!("raw:    {raw}");
        println!("instr1: {instr1}");
        println!("other:  {other}");
        println!("null:   {null_blob}");
    }
    Ok(0)
}

/// `ct wisdom scheme activate instr1`: the cutover. Precondition (raw
/// non-null count = 0) and the atomic meta flip live in the library
/// (`embed_scheme::activate_instr1`); this surface prints the refusal with
/// the outstanding count (exit 1) or the flip outcome (exit 0, idempotent).
pub fn wisdom_scheme_activate_cmd(target: &str) -> Result<i32> {
    use tauri_app_lib::embed_scheme::{activate_instr1, ActivateOutcome};

    let brain = scheme_admin_brain()?;
    let conn = open_rw(&brain)?;
    require_v27_scheme(&conn)?;
    match activate_instr1(&conn, target)? {
        ActivateOutcome::Activated => {
            println!("active read scheme flipped to {target}");
            Ok(0)
        }
        ActivateOutcome::AlreadyActive => {
            println!("already active: {target} (no-op)");
            Ok(0)
        }
        ActivateOutcome::Refused { outstanding } => {
            eprintln!(
                "refusing: {outstanding} live non-null row(s) not stamped '{target}' — \
                 run `ct wisdom scheme sweep` to re-embed them first"
            );
            Ok(1)
        }
    }
}

/// `ct wisdom scheme sweep`: re-embed live rows whose blob is not stamped
/// with the WRITE scheme (spec §Migration window semantics, mechanism 1) — the
/// operator step that empties the cutover precondition count. Bounded by
/// `max_batches` provider calls per run and resumable (the workset filter
/// skips rows already re-stamped), so it can simply be re-run until
/// `remaining_raw` is 0. Exit 1 when a batch failed to embed (provider down
/// or mismatched response); the failed rows keep their stamp for the next run.
pub fn wisdom_scheme_sweep_cmd(max_batches: usize, json_mode: bool) -> Result<i32> {
    use tauri_app_lib::embed_sweep::sweep_scheme_embeddings;

    let brain = scheme_admin_brain()?;
    let conn = open_rw(&brain)?;
    require_v27_scheme(&conn)?;
    let profile = retrieval::load_embed_profile(&brain.paths.config_path)
        .context("loading embed profile from vault config.json")?;
    let report = sweep_scheme_embeddings(&conn, &profile, max_batches)?;
    if json_mode {
        print_json(&json!({
            "reembedded": report.reembedded,
            "failed": report.failed,
            "remaining_raw": report.remaining_raw,
        }));
    } else {
        println!("re-embedded:   {}", report.reembedded);
        println!("failed:        {}", report.failed);
        println!("remaining raw: {}", report.remaining_raw);
        if report.remaining_raw == 0 {
            println!("workset empty — `ct wisdom scheme activate instr1` can now run");
        }
    }
    if report.failed > 0 {
        eprintln!(
            "scheme sweep: {} row(s) failed to embed and keep their old stamp; re-run to retry",
            report.failed
        );
        return Ok(1);
    }
    Ok(0)
}

// The historic cli_common.rs does not carry a `mod tests` block for the
// read-side fns; integration coverage lives under tools/tests/. We keep the
// file self-contained but only assert on the units that are cheap to test
// without a seeded brain: `clamp_limit`, `coerce_updated_at`, the constant
// and enum shape, and `first_line` / `wiki_text_line` formatting. Higher
// coverage runs through the integration tests via the compiled `ct` binary.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_limit_clamps_to_one_to_fifty() {
        assert_eq!(clamp_limit(0), 1);
        assert_eq!(clamp_limit(1), 1);
        assert_eq!(clamp_limit(25), 25);
        assert_eq!(clamp_limit(50), 50);
        assert_eq!(clamp_limit(500), 50);
    }

    #[test]
    fn coerce_updated_at_handles_int_text_null() {
        assert_eq!(
            coerce_updated_at(Some(rusqlite::types::Value::Integer(42))),
            42
        );
        assert_eq!(
            coerce_updated_at(Some(rusqlite::types::Value::Text("7".into()))),
            7
        );
        assert_eq!(
            coerce_updated_at(Some(rusqlite::types::Value::Text("garbage".into()))),
            0
        );
        assert_eq!(coerce_updated_at(None), 0);
    }

    #[test]
    fn first_line_returns_first_line_or_empty() {
        assert_eq!(first_line("alpha\nbeta\ngamma"), "alpha");
        assert_eq!(first_line(""), "");
        assert_eq!(first_line("only line"), "only line");
    }

    #[test]
    fn graph_max_neighbors_is_200() {
        assert_eq!(GRAPH_MAX_NEIGHBORS, 200);
    }

    #[test]
    fn recall_chunks_sql_base_and_ast_filter_are_distinct() {
        // Sanity: the SQL base + AST filter must concatenate cleanly into a
        // valid WHERE clause without overlap. The exact strings are part of
        // the contract with the MCP sidecar.
        let conn = gated_scratch_conn();
        assert!(recall_chunks_sql_base(&conn)
            .expect("recall base sql")
            .contains("WHERE d.status = 'indexed'"));
        assert!(RECALL_CHUNKS_AST_FILTER.starts_with(" AND "));
        assert!(!RECALL_CHUNKS_AST_FILTER.contains("indexed"));
        let joined = format!(
            "{}{RECALL_CHUNKS_AST_FILTER}",
            recall_chunks_sql_base(&conn).expect("recall base sql")
        );
        // 4 WHEREs since Task 8: the base WHERE plus the two age-fragment
        // subqueries, plus the deposit gate's evidence-join subquery
        // (spec §5.8).
        assert!(joined.matches("WHERE").count() == 4);
    }

    /// An in-memory conn carrying BOTH evidence tables, so the
    /// shape-adaptive deposit gate interpolates (CodeRabbit round-1 Major
    /// fold: without them the base emits the pre-gate SQL).
    fn gated_scratch_conn() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE librarian_evidence (proposal_id TEXT, entry_id TEXT);
             CREATE TABLE curated_proposal_sources (proposal_id TEXT, doc_id TEXT);",
        )
        .unwrap();
        conn
    }

    #[test]
    fn recall_chunks_sql_base_carries_the_age_out_fragment() {
        // The working-memory-age predicate (spec 2026-11-13): both NULL
        // arms mandatory, `outcome = 'indexed'` only. The exact text is
        // part of the verbatim-twin contract with src-tauri's copy.
        let conn = gated_scratch_conn();
        assert!(recall_chunks_sql_base(&conn)
            .expect("recall base sql")
            .contains("ct_folder_age_days(d.path) IS NULL"));
        assert!(recall_chunks_sql_base(&conn).expect("recall base sql").contains(
            "(SELECT MIN(ir.run_at) FROM ingest_runs ir\n        WHERE ir.doc_id = c.doc_id AND ir.outcome = 'indexed') IS NULL"
        ));
        assert!(recall_chunks_sql_base(&conn)
            .expect("recall base sql")
            .contains("<= ct_folder_age_days(d.path)"));
        assert!(recall_chunks_sql_base(&conn)
            .expect("recall base sql")
            .contains("unixepoch()"));
    }

    /// Tier-4 fold MINOR-2 parity pin: the non-live label guard is the
    /// DERIVED negation of the SHARED superseded arm clause — the same
    /// source the arms interpolate — so the superseded/expired split can
    /// never drift from the arm (#378 class). Pins the exact 3VL text
    /// (including the NULL-`superseded_at` IS NULL OR-arm) against the
    /// shared clause's disjuncts.
    #[test]
    fn superseded_guard_is_derived_negation_of_shared_arm_clause() {
        use tauri_app_lib::wisdom_match::SUPERSEDED_ARM_CLAUSE;
        let guard = tauri_app_lib::wisdom_match::superseded_in_effect_sql();
        // Negation of each shared disjunct, joined by AND:
        assert_eq!(
            guard,
            "e.superseded_by IS NOT NULL AND (e.superseded_at IS NULL OR \
             typeof(e.superseded_at) NOT IN ('integer','real') OR e.superseded_at <= :now)"
        );
        // The guard mentions every column the shared arm clause does (same
        // source), and binds the same `:now`.
        for token in ["superseded_by", "superseded_at", ":now"] {
            assert!(
                guard.contains(token) && SUPERSEDED_ARM_CLAUSE.contains(token),
                "guard/shared-arm token mismatch: {token}"
            );
        }
    }

    #[test]
    fn wiki_text_line_renders_id_and_title() {
        let v = serde_json::json!({"id": "wiki-1", "title": "Helper facts"});
        assert_eq!(wiki_text_line(&v), "wiki-1  Helper facts");
        // Missing fields render as empty strings, not panics.
        let v = serde_json::json!({});
        assert_eq!(wiki_text_line(&v), "  ");
    }

    /// Test-plan 2 (§A.8 surface): the `ct recall` wiki leg surfaces
    /// `kind` for a typed fact and no kind for an untyped one.
    #[test]
    fn wiki_recall_surfaces_kind_for_typed_fact() {
        let conn = tauri_app_lib::db::connection::open_in_memory().unwrap();
        for (id, okf) in [("wiki_typed", Some("rule")), ("wiki_plain", None)] {
            conn.execute(
                "INSERT INTO llm_wiki_entries (
                    id, entity_id, title, body, tags, confidence, source_type,
                    source_hash, source_ref, okf_type, created_at, updated_at,
                    last_accessed_at, access_count, deleted_at
                 ) VALUES (?1, 'ent_kind', 'Helper facts', 'A helper body', '[]',
                           'inferred', 'librarian_inferred', NULL, NULL, ?2,
                           100, 100, NULL, 0, NULL)",
                rusqlite::params![id, okf],
            )
            .unwrap();
        }
        let rows = rank_wiki_entries_at(&conn, "helper", 10, 1_000_000).unwrap();
        assert_eq!(rows.len(), 2, "both rows match the query");
        let typed = rows.iter().find(|r| r["id"] == "wiki_typed").unwrap();
        let plain = rows.iter().find(|r| r["id"] == "wiki_plain").unwrap();
        assert_eq!(typed["kind"], serde_json::json!("rule"));
        assert!(
            plain.get("kind").is_none(),
            "an untyped fact carries no kind: {plain}"
        );
    }

    #[test]
    fn graph_dir_value_enum_variants_cover_callees_callers_both() {
        // Just confirm the variants exist; clap derive macros convert them
        // to/from strings at the CLI boundary.
        let _ = GraphDir::Callees;
        let _ = GraphDir::Callers;
        let _ = GraphDir::Both;
    }

    // Suppress dead-code lints for items that exist for completeness but are
    // not exercised by these unit tests (they are exercised by integration
    // tests against a seeded brain).
    use crate::paths::BrainPaths;
    use crate::write::Brain;
    #[allow(dead_code)]
    fn _suppress_unused_for_helper_types(_b: Brain, _bp: BrainPaths) {}
}
