//! Transport-agnostic implementations of the five read-only vault/wiki tools shared by the
//! `--mcp` rmcp server and the Clanker cloud bridge. Both callers route through
//! `dispatch_tool_call` — one code path, two callers.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::embedder::EmbedProfile;
use crate::search::SearchResult;
use crate::wiki_graph::{
    self, TraverseDirection, WikiContextResult, WikiOntologyResult, WikiSearchHit,
    WikiTraverseResult, DEFAULT_CONTEXT_DEPTH, DEFAULT_CONTEXT_MAX_FACTS, DEFAULT_MAX_DEPTH,
};

/// Typed error for unknown tool names so callers can classify without string matching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownToolError(pub String);

impl std::fmt::Display for UnknownToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unknown tool: {}", self.0)
    }
}

impl std::error::Error for UnknownToolError {}

/// Typed caller refusal for curated read tools so JSON-RPC-facing surfaces can
/// classify it WITHOUT string matching (issue #444): refusals are caller-side
/// errors (`invalid_params` / `unknown_cursor` / `schema_too_old`) and must
/// surface as invalid_params (-32602), never internal_error (-32603).
/// Display is the same JSON error object the refusal contract has always
/// carried, so text consumers see byte-identical output. (The `ct` CLI is NOT
/// one — it matches `ReadError` directly in `tools/src/cmds.rs` and never
/// goes through `read_error`.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallerRefusal {
    code: &'static str,
    body: String,
}

impl CallerRefusal {
    /// The JSON error object (`{"error": code, "hint": ...}`) as text.
    pub fn body(&self) -> &str {
        &self.body
    }

    /// The refusal code (`invalid_params`, `unknown_cursor`, `schema_too_old`).
    pub fn code(&self) -> &'static str {
        self.code
    }
}

impl std::fmt::Display for CallerRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.body)
    }
}

impl std::error::Error for CallerRefusal {}

impl From<crate::db::contradiction_read::ReadRefusal> for CallerRefusal {
    fn from(r: crate::db::contradiction_read::ReadRefusal) -> Self {
        Self {
            code: r.code,
            body: r.to_json().to_string(),
        }
    }
}

fn normalize_path_lexically(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        use std::path::Component;
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push("..");
                }
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn safe_vault_relative_path(vault: &Path, user_path: &str) -> Option<PathBuf> {
    crate::vault::safe_vault_path(
        vault,
        user_path,
        crate::vault::READABLE_SUBDIRS,
        crate::vault::PathMode::MayCreate,
    )
    .ok()
}

/// Returns every path spelling worth trying against `documents.path` for a vault-relative or
/// absolute `doc_path`: raw input, vault-joined, canonicalized, and vault-relative forms.
pub fn build_path_candidates(doc_path: &str, vault_dir: Option<&Path>) -> Vec<String> {
    let p = Path::new(doc_path);
    let mut candidates: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !candidates.iter().any(|e| e == &s) {
            candidates.push(s);
        }
    };

    if let Some(vault) = vault_dir {
        let vault_normalized = normalize_path_lexically(vault);

        if p.is_absolute() {
            let safe_validation_available = vault.canonicalize().is_ok();
            if safe_validation_available {
                if let Ok(rel) = crate::normalize_path_argument_to_vault_relative(doc_path, vault) {
                    if let Some(safe) = safe_vault_relative_path(vault, &rel) {
                        push(doc_path.to_string());
                        let abs_candidate = vault_normalized.join(&rel);
                        push(abs_candidate.to_string_lossy().into_owned());
                        if !rel.is_empty() {
                            push(rel.clone());
                        }
                        if let Ok(canon) = safe.canonicalize() {
                            push(canon.to_string_lossy().into_owned());
                        }
                        push(safe.to_string_lossy().into_owned());
                        return candidates;
                    }

                    push(doc_path.to_string());
                    let abs_candidate = vault_normalized.join(&rel);
                    push(abs_candidate.to_string_lossy().into_owned());
                    if !rel.is_empty() {
                        push(rel.clone());
                    }
                    return candidates;
                }
            }

            if !doc_path.as_bytes().contains(&0) {
                let accepted_candidate = p
                    .canonicalize()
                    .ok()
                    .filter(|canon| canon.starts_with(&vault_normalized))
                    .or_else(|| {
                        let normalized = normalize_path_lexically(p);
                        if normalized.starts_with(&vault_normalized) {
                            Some(normalized)
                        } else {
                            None
                        }
                    });

                if let Some(candidate) = accepted_candidate {
                    let mut candidate_string = candidate.to_string_lossy().into_owned();
                    if candidate_string != std::path::MAIN_SEPARATOR.to_string()
                        && candidate_string.ends_with(std::path::MAIN_SEPARATOR)
                    {
                        candidate_string = candidate_string
                            .trim_end_matches(std::path::MAIN_SEPARATOR)
                            .to_string();
                    }
                    push(doc_path.to_string());
                    push(candidate_string.clone());
                    if let Ok(rel) =
                        std::path::Path::new(&candidate_string).strip_prefix(&vault_normalized)
                    {
                        if !rel.as_os_str().is_empty() {
                            push(rel.to_string_lossy().into_owned());
                        }
                    }
                }
            }
        } else {
            let is_safe_relative = || {
                !doc_path.as_bytes().contains(&0)
                    && p.components().all(|c| {
                        !matches!(
                            c,
                            std::path::Component::ParentDir | std::path::Component::Prefix(_)
                        )
                    })
            };

            if is_safe_relative() {
                if let Some(safe) = safe_vault_relative_path(vault, doc_path) {
                    push(doc_path.to_string());
                    if let Ok(canon) = safe.canonicalize() {
                        if canon.starts_with(&vault_normalized) {
                            push(canon.to_string_lossy().into_owned());
                        }
                    }
                    push(safe.to_string_lossy().into_owned());
                    push(vault_normalized.join(p).to_string_lossy().into_owned());
                } else {
                    let joined = vault.join(p);
                    if let Ok(canon) = joined.canonicalize() {
                        if canon.starts_with(&vault_normalized) {
                            push(doc_path.to_string());
                            push(canon.to_string_lossy().into_owned());
                        }
                    } else {
                        let normalized = normalize_path_lexically(&joined);
                        if normalized.starts_with(&vault_normalized) {
                            push(doc_path.to_string());
                            push(normalized.to_string_lossy().into_owned());
                        }
                    }
                }
            }
        }
    } else {
        push(doc_path.to_string());
    }

    candidates
}

pub fn dispatch_vault_semantic_search(
    conn: &Connection,
    query_vec: &[f32],
    limit: Option<usize>,
) -> Result<Vec<SearchResult>> {
    let limit = limit.unwrap_or(10).clamp(1, 50);
    crate::search::semantic_search(conn, query_vec, limit)
}

pub fn dispatch_vault_related_chunks(
    conn: &Connection,
    candidates: &[String],
    limit: Option<usize>,
) -> Result<Vec<SearchResult>> {
    let limit = limit.unwrap_or(5).clamp(1, 10);
    crate::search::related_chunks_try_paths(conn, candidates, limit)
}

pub fn dispatch_wiki_search(
    conn: &Connection,
    query_vec: &[f32],
    entity_ids: Option<Vec<String>>,
    tier: Option<String>,
    limit: Option<usize>,
    scheme: Option<crate::embed_scheme::Scheme>,
) -> Result<Vec<WikiSearchHit>> {
    if let Some(t) = tier.as_deref() {
        // Validate at the boundary so the caller gets a diagnostic rather than
        // an empty result set that looks like "no matches" (spec §3.1). The
        // vocabulary lives next to the V16 CHECK that enforces it, so the
        // boundary and the database can never drift apart.
        if !crate::db::schema::is_valid_tier(t) {
            anyhow::bail!(
                "tier must be one of {:?}, got {t:?}",
                crate::db::schema::VALID_TIERS
            );
        }
    }
    let limit = limit.unwrap_or(10).clamp(1, 25);
    // Pass the caller's intent through untouched. Substituting a default set
    // here is what made the default call path unable to match any row (#133).
    let refs: Option<Vec<&str>> = entity_ids
        .as_ref()
        .map(|ids| ids.iter().map(|s| s.as_str()).collect());
    // `scheme` is the request's ONE read-scheme resolution — the same value
    // the query text was prefixed under (`wiki_query_text`).
    wiki_graph::wiki_search_in_scheme(
        conn,
        query_vec,
        refs.as_deref(),
        tier.as_deref(),
        limit,
        scheme,
    )
}

/// One-call retrieval: search plus the neighborhood around what was found.
///
/// Validates `tier` at the boundary exactly as `dispatch_wiki_search` does, so
/// the two tools cannot disagree about the vocabulary. `depth` is clamped, not
/// rejected — an out-of-range depth reports `truncated: true` instead of
/// failing the call (spec §4.1).
pub fn dispatch_wiki_context(
    conn: &Connection,
    query_vec: &[f32],
    tier: Option<String>,
    depth: Option<usize>,
    max_facts: Option<usize>,
    scheme: Option<crate::embed_scheme::Scheme>,
) -> Result<WikiContextResult> {
    if let Some(t) = tier.as_deref() {
        if !crate::db::schema::is_valid_tier(t) {
            anyhow::bail!(
                "tier must be one of {:?}, got {t:?}",
                crate::db::schema::VALID_TIERS
            );
        }
    }
    wiki_graph::wiki_context_in_scheme(
        conn,
        query_vec,
        tier.as_deref(),
        depth.unwrap_or(DEFAULT_CONTEXT_DEPTH),
        max_facts.unwrap_or(DEFAULT_CONTEXT_MAX_FACTS),
        scheme,
    )
}

pub fn dispatch_wiki_get_ontology(
    conn: &Connection,
    entity_id: &str,
) -> Result<WikiOntologyResult> {
    wiki_graph::wiki_get_ontology(conn, entity_id)
}

pub fn dispatch_wiki_traverse_graph(
    conn: &Connection,
    entity_id: Option<&str>,
    source_id: &str,
    max_depth: Option<usize>,
    direction: Option<String>,
    edge_types: Option<Vec<String>>,
) -> Result<WikiTraverseResult> {
    let max_depth = max_depth
        .unwrap_or(DEFAULT_MAX_DEPTH)
        .clamp(1, DEFAULT_MAX_DEPTH);
    let direction = TraverseDirection::parse(direction.as_deref().unwrap_or("both"));
    let edge_types = edge_types.unwrap_or_default();
    let edge_type_refs: Vec<&str> = edge_types.iter().map(|s| s.as_str()).collect();
    wiki_graph::wiki_traverse_graph(
        conn,
        entity_id,
        source_id,
        max_depth,
        direction,
        &edge_type_refs,
    )
}

pub fn dispatch_vault_write_note(
    vault_dir: &Path,
    path: &str,
    frontmatter: &crate::okf::OkfFrontmatter,
    body: &str,
    allow_shrink: bool,
    allow_key_drop: bool,
) -> Result<crate::okf::WriteNoteResult> {
    // Thin adapter (spec v2): all logic lives in the `okf::write` core.
    // The MCP surface carries no separate If-Match parameter — the supplied
    // frontmatter's `updated_at` IS the If-Match token. On success the result's
    // `updated_at` field carries the NEW post-write token (issue #231).
    crate::okf::write::write_note(
        vault_dir,
        path,
        frontmatter,
        body,
        frontmatter.updated_at.as_deref(),
        allow_shrink,
        allow_key_drop,
    )
    .map_err(|e| anyhow::anyhow!("{}", e))
}

pub fn dispatch_vault_upsert_index_entry(
    vault_dir: &Path,
    index_path: &str,
    entry_name: &str,
    entry_path: &str,
    entry_type: &str,
    metadata: &Option<Value>,
) -> Result<crate::okf::UpsertResult> {
    crate::okf::write::upsert_index_entry(
        vault_dir,
        index_path,
        entry_name,
        entry_path,
        entry_type,
        metadata.as_ref(),
    )
    .map_err(|e| anyhow::anyhow!("{}", e))
}

// ---------------------------------------------------------------------------
// Curated memory read helpers — ported from tools/src/queries.rs (SQL kept
// verbatim so sidecar behavior is unchanged). These back the curated_* MCP
// tools; the `tools` crate keeps its own copies and must NOT depend on this
// crate's internals.
// ---------------------------------------------------------------------------

/// One cosine-ranked code chunk from the chunks-JOIN-embeddings recall leg.
#[derive(Debug, Clone)]
pub(crate) struct RankedChunkRow {
    pub id: i64,
    pub text: String,
    pub doc_path: String,
    pub start_line: Option<u32>,
    pub end_line: Option<u32>,
    pub symbol_name: Option<String>,
    /// Second strategy-ish column (`c.strategy` in curated_search_code).
    #[allow(dead_code)] // ported verbatim from tools/src/queries.rs; the
    // curated_recall_context leg reads strategy only
    pub language: Option<String>,
    /// Kept for parity with the tools-crate struct; unused on this ported path.
    #[allow(dead_code)]
    pub entity_id: String,
    pub score: f32,
}

/// Recall-leg SQL over real chunker strategies (ast_*). Vectors live in the
/// separate embeddings table. With the AST predicate appended this matches the
/// sidecar's `curated_recall_context` / `curated_search_code` leg exactly.
/// Pub for the cross-crate verbatim-twin parity test
/// (`tools/tests/shared_queries.rs`); the SQL is part of the MCP sidecar
/// contract.
const RECALL_CHUNKS_SQL_BODY: &str = "
    SELECT c.id, c.chunk_text, e.vector, d.path, c.start_line, c.end_line,
           c.symbol_name, c.strategy, c.entity_id
    FROM chunks c
    JOIN documents d ON c.doc_id = d.id
    JOIN embeddings e ON e.chunk_id = c.id
    WHERE d.status = 'indexed'
    AND (
      ct_folder_age_days(d.path) IS NULL
   OR (SELECT MIN(ir.run_at) FROM ingest_runs ir
        WHERE ir.doc_id = c.doc_id AND ir.outcome = 'indexed') IS NULL
   OR (unixepoch()
       - (SELECT MIN(ir.run_at) FROM ingest_runs ir
          WHERE ir.doc_id = c.doc_id AND ir.outcome = 'indexed')) / 86400
       <= ct_folder_age_days(d.path)
    )
";

/// The recall-chunk SQL base with the shared deposit-lane gate (spec §5.8,
/// Q-D5) interpolated. Single source for BOTH crates: the tools sidecar
/// bridges to this fn, so the gate text exists exactly once.
pub fn recall_chunks_sql_base(conn: &rusqlite::Connection) -> anyhow::Result<String> {
    // Shape-adaptive deposit gate (CodeRabbit round-1 Major fold): the gate
    // interpolates ONLY when the brain carries BOTH evidence tables; a
    // legacy read-only brain (plain open, no migration) gets the pre-gate
    // chunk SQL unchanged. See `search::deposit_lane_gate`. Errors
    // PROPAGATE (tier-4 fold MINOR-1): a failed gate probe is `Err`,
    // never a silently ungated SQL base.
    Ok(format!(
        "{RECALL_CHUNKS_SQL_BODY}{}",
        crate::search::deposit_lane_gate(conn)?
    ))
}

pub(crate) const RECALL_CHUNKS_AST_FILTER: &str = " AND c.strategy LIKE 'ast%'";

/// Little-endian f32 bytes -> Vec<f32> (mirrors `search::bytes_to_f32`).
fn bytes_to_f32(bytes: &[u8]) -> Vec<f32> {
    let (chunks, _) = bytes.as_chunks::<4>();
    chunks.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

/// Cosine similarity in [0-ish, 1], clamped; 0.0 on length mismatch/zero norm
/// (mirrors `search::cosine_similarity`).
fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm_a == 0.0 || norm_b == 0.0 {
        return 0.0;
    }
    (dot / (norm_a * norm_b)).clamp(-1.0, 1.0)
}

/// Coerce a stored `updated_at` cell into an integer epoch ranking key.
///
/// The live schema declares `updated_at INTEGER`, but desktop-app writes and
/// older sidecars may have produced TEXT-form values; NULL is also tolerated.
/// Any value that cannot be coerced ranks as 0 — acceptable for a sort key.
pub(crate) fn coerce_updated_at(value: Option<rusqlite::types::Value>) -> i64 {
    match value {
        Some(rusqlite::types::Value::Integer(i)) => i,
        Some(rusqlite::types::Value::Text(s)) => s.parse::<i64>().unwrap_or(0),
        _ => 0,
    }
}

/// Wisdom layer keyword ranking (ported from tools/src/queries.rs).
///
/// Term-overlap scoring over live `llm_wiki_entries` eligible for recall:
/// `deleted_at IS NULL` plus the shared temporal arms
/// ([`crate::wisdom_match::entry_recall_arms`]: not superseded, not expired,
/// not forgotten). Each matching term adds one overlap point; order is
/// (overlap desc, [`confidence_ordinal`](crate::wisdom_match::confidence_ordinal)
/// desc, numeric `updated_at` desc, `id` asc). The final `id` key makes the
/// order a pure function of the rows (owner ruling OQ-C). Doubles as the
/// keyword fallback when no query embedding is available.
pub(crate) fn rank_wiki_entries(
    conn: &Connection,
    query: &str,
    limit_wiki: usize,
) -> Result<Vec<Value>> {
    rank_wiki_entries_at(conn, query, limit_wiki, crate::wisdom_deposit::now_ms())
}

/// Clock-injectable core of [`rank_wiki_entries`]: `now_ms` (epoch ms) drives
/// the superseded/valid_to arms so tests control it.
pub(crate) fn rank_wiki_entries_at(
    conn: &Connection,
    query: &str,
    limit_wiki: usize,
    now_ms: i64,
) -> Result<Vec<Value>> {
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

    let arms = crate::wisdom_match::entry_recall_arms(conn)?;
    let mut stmt = conn.prepare(&format!(
        "SELECT e.id, e.entity_id, e.title, e.body, e.source_ref, e.confidence, e.source_type,
                e.okf_verified, e.updated_at, e.okf_type
         FROM llm_wiki_entries e
         WHERE e.deleted_at IS NULL
           AND (e.title LIKE '%' || :term || '%'
                OR e.body LIKE '%' || :term || '%'){arms}",
        arms = arms.sql
    ))?;
    // id -> (overlap_count, json_value, confidence_ordinal, updated_at)
    use std::collections::HashMap;
    let mut candidates: HashMap<String, (usize, Value, i64, i64)> = HashMap::new();
    for term in &terms {
        let map_row = |row: &rusqlite::Row<'_>| {
            Ok((
                row.get::<_, String>(0)?,                         // id (TEXT PK)
                row.get::<_, Option<String>>(1)?,                 // entity_id
                row.get::<_, Option<String>>(2)?,                 // title
                row.get::<_, Option<String>>(3)?,                 // body
                row.get::<_, Option<String>>(4)?,                 // source_ref
                row.get::<_, Option<String>>(5)?,                 // confidence (TEXT)
                row.get::<_, Option<String>>(6)?,                 // source_type (TEXT)
                row.get::<_, Option<String>>(7)?,                 // okf_verified (TEXT json)
                row.get::<_, Option<rusqlite::types::Value>>(8)?, // updated_at
                crate::wisdom_match::okf_type_text(
                    row.get::<_, Option<rusqlite::types::Value>>(9)?,
                ), // okf_type (TEXT only)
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
                stored_source_type,
                okf_verified,
                updated_at_raw,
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
                // Additive per-hit labels (spec §5 D6): provenance, verified
                // and kind are built by the shared item helper (infallible).
                let v = crate::wisdom_match::recall_item(crate::wisdom_match::RecallItemInput {
                    id: &id,
                    entity_id: entity_id.as_deref(),
                    title: title.as_deref(),
                    text: text.as_deref(),
                    source_ref: source_ref.as_deref(),
                    confidence: confidence.as_deref(),
                    source_type: stored_source_type.as_deref(),
                    okf_verified: okf_verified.as_deref(),
                    okf_type: okf_type.as_deref(),
                });
                let ordinal = crate::wisdom_match::confidence_ordinal(confidence.as_deref());
                (0, v, ordinal, updated_at)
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
/// sorted by score descending and truncated to `limit`. (Ported from
/// tools/src/queries.rs; errors adapted to anyhow.)
pub(crate) fn fetch_ranked_chunks(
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

/// Chunk-row -> JSON mapper (ported from the coding server bin's
/// `code_rows_to_json`).
pub(crate) fn code_rows_to_json(rows: Vec<RankedChunkRow>) -> Vec<Value> {
    rows.into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "text": r.text,
                "doc_path": r.doc_path,
                "start_line": r.start_line,
                "end_line": r.end_line,
                "symbol": r.symbol_name,
                "strategy": r.language,
                "score": r.score
            })
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct CuratedRecallContextParams {
    /// Coding task query to recall context for
    pub query: String,
    /// Max number of wisdom layer (wiki) entries to return (default: 5)
    #[serde(default)]
    pub limit_wiki: Option<usize>,
    /// Max number of code chunks to return (default: 10)
    #[serde(default)]
    pub limit_code: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct CuratedGetWikiEntryParams {
    /// Topic to search for in wiki entries (title/body/tags match)
    #[serde(default)]
    pub topic: Option<String>,
    /// Specific entity ID of the wiki entry to fetch
    #[serde(default)]
    pub entity_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct CuratedSearchCodeParams {
    /// Query to search code chunks
    pub query: String,
    /// Max number of code chunks to return (default: 10)
    #[serde(default)]
    pub limit: Option<usize>,
    /// Optional symbol name to filter code chunks (e.g., function name)
    #[serde(default)]
    pub symbol: Option<String>,
}

// ---------------------------------------------------------------------------
// Curated memory read dispatchers (ported from the coding server sidecar's
// handler bodies; rmcp::ErrorData -> anyhow).
// ---------------------------------------------------------------------------

/// Recall prioritized context for a coding task: keyword-ranked wisdom
/// entries plus AST-strategy code chunks ranked by cosine similarity.
pub async fn dispatch_curated_recall_context(
    ctx: &ToolDispatchContext,
    p: CuratedRecallContextParams,
) -> Result<Value> {
    let limit_wiki = p.limit_wiki.unwrap_or(5);
    let limit_code = p.limit_code.unwrap_or(10);

    // Embed OUTSIDE the DB lock (blocking network call). `None` means Strict
    // privacy refused (#393 W5): the code-chunk leg is skipped, the wiki leg
    // still runs, and the response is marked.
    let query_vec = match embed_query(&ctx.profile, p.query.clone()).await {
        Ok(vector) => Some(vector),
        Err(e) if crate::embedder::is_embed_privacy_refusal(&e) => None,
        Err(e) => return Err(e),
    };

    let conn = ctx.conn.clone();
    let query = p.query.clone();
    let vault_dir = ctx.vault_dir.clone();
    let result = tokio::task::spawn_blocking(move || -> Result<Value> {
        let conn_guard = lock_conn(&conn)?;
        let wiki_entries = rank_wiki_entries(&conn_guard, &query, limit_wiki)?;

        // Active Verification Prompting (spec §4, plan Task 6): emit AFTER
        // results are computed, BEFORE the surface returns — infallible,
        // non-human-tier matches only, vault-file only (never process
        // streams, so the `ct` replay surface is untouched). Task 7: the hit
        // list carries the pre-resolved provenance label — one batched
        // payload lookup, no per-id re-SELECT (N+1 closed).
        let hits: Vec<crate::prompt_drop::ResolvedHit> = wiki_entries
            .iter()
            .filter_map(|v| {
                let fact_id = v.get("id").and_then(|i| i.as_str())?;
                Some(crate::prompt_drop::ResolvedHit {
                    fact_id,
                    source_type: v.get("source_type").and_then(|s| s.as_str()),
                })
            })
            .collect();
        crate::prompt_drop::emit_unverified_matches(
            vault_dir.as_deref(),
            &conn_guard,
            &hits,
            &query,
            "curated_recall_context",
        );

        // Code chunks: real chunker strategies (ast_*). Vectors live in the
        // separate embeddings table.
        let code_chunks = match &query_vec {
            Some(vector) => {
                crate::register_ct_functions(&conn_guard);
                let code_sql = format!(
                    "{}{RECALL_CHUNKS_AST_FILTER}",
                    recall_chunks_sql_base(&conn_guard)?
                );
                code_rows_to_json(fetch_ranked_chunks(
                    &conn_guard,
                    &code_sql,
                    &[],
                    vector,
                    limit_code,
                )?)
            }
            None => Vec::new(),
        };

        let mut response = serde_json::json!({
            "wiki_entries": wiki_entries,
            "code_chunks": code_chunks,
            "query": query
        });
        // Only when blocked: unblocked output stays byte-identical.
        if query_vec.is_none() {
            response["privacy_blocked"] = serde_json::json!(true);
        }
        Ok(response)
    })
    .await
    .map_err(|e| anyhow::anyhow!("recall task join error: {e}"))??;
    Ok(result)
}

/// Fetch full content of wiki (wisdom layer) entries by entity_id or topic.
/// Precedence (spec §6): when both are supplied, `entity_id` wins and
/// `topic` is ignored.
pub async fn dispatch_curated_get_wiki_entry(
    ctx: &ToolDispatchContext,
    p: CuratedGetWikiEntryParams,
) -> Result<Value> {
    dispatch_curated_get_wiki_entry_at(ctx, p, crate::wisdom_deposit::now_ms()).await
}

/// Clock-injectable core of [`dispatch_curated_get_wiki_entry`] (model:
/// `rank_wiki_entries_at`): `now_ms` (epoch ms) drives the superseded and
/// `valid_to` arms so tests control it.
pub async fn dispatch_curated_get_wiki_entry_at(
    ctx: &ToolDispatchContext,
    p: CuratedGetWikiEntryParams,
    now_ms: i64,
) -> Result<Value> {
    let conn = ctx.conn.clone();
    let topic = p.topic.clone();
    let entity_id = p.entity_id.clone();
    let result = tokio::task::spawn_blocking(move || -> Result<Value> {
        let conn_guard = lock_conn(&conn)?;

        // Lane 1 Task 5: interpolate the shared temporal arms (superseded,
        // valid_to, forgotten) instead of the forgotten arm alone, so
        // superseded and expired facts hide here too. Binding rule (spec
        // §5.2): the arms interpolate `:now`, and `:now` follows `?1`, so it
        // is parameter 2 — positional binding `[topic, now]`; bind `:now` by
        // index ONLY when `needs_now` (rusqlite rejects an unused named
        // parameter).
        let t = crate::wisdom_match::temporal_columns_shape_only(&conn_guard)?;
        let arm = crate::wisdom_match::temporal_arms_sql(&t);
        let needs_now = t.needs_now();
        let bind_now = |mut params: Vec<Box<dyn rusqlite::ToSql>>| {
            if needs_now {
                params.push(Box::new(now_ms));
            }
            params
        };
        let params: Vec<Box<dyn rusqlite::ToSql>>;
        let sql = if let Some(ref eid) = entity_id {
            // The plan's precedence fixture passes the wiki ENTRY id ("w1")
            // as `entity_id`, so accept either the entity grouping id or the
            // per-entry id — entry ids are unique keys, so this only ever
            // widens the group with at most that one entry.
            params = bind_now(vec![Box::new(eid.clone())]);
            format!(
                "SELECT e.body, 0 AS position, COALESCE(e.source_ref,''), NULL, NULL,
                 e.id, e.confidence, e.updated_at
                 FROM llm_wiki_entries e
                 WHERE e.deleted_at IS NULL AND (e.entity_id = ?1 OR e.id = ?1){arm}
                 ORDER BY e.updated_at"
            )
        } else if let Some(ref topic) = topic {
            params = bind_now(vec![Box::new(topic.clone())]);
            format!(
                "SELECT e.body, 0 AS position, COALESCE(e.source_ref,''), NULL, NULL,
                 e.id, e.confidence, e.updated_at
                 FROM llm_wiki_entries e
                 WHERE e.deleted_at IS NULL
                   AND (e.title LIKE '%' || ?1 || '%'
                        OR e.body LIKE '%' || ?1 || '%'
                        OR e.tags LIKE '%' || ?1 || '%'){arm}
                 ORDER BY e.updated_at"
            )
        } else {
            anyhow::bail!("must provide either topic or entity_id");
        };
        let is_topic_query = entity_id.is_none() && topic.is_some();

        let mut stmt = conn_guard
            .prepare(&sql)
            .map_err(|e| anyhow::anyhow!("prepare wiki entry query: {e}"))?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(params.iter()), |row| {
                Ok((
                    row.get::<_, String>(0)?,         // text
                    row.get::<_, usize>(1)?,          // position
                    row.get::<_, String>(2)?,         // doc_path
                    row.get::<_, Option<u32>>(3)?,    // start_line
                    row.get::<_, Option<u32>>(4)?,    // end_line
                    row.get::<_, String>(5)?,         // id
                    row.get::<_, Option<String>>(6)?, // confidence (TEXT)
                    coerce_updated_at(row.get(7)?),
                ))
            })
            .map_err(|e| anyhow::anyhow!("execute wiki entry query: {e}"))?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| anyhow::anyhow!("read wiki entry row: {e}"))?;
        let mut rows = rows;
        if is_topic_query {
            // Q-G2 (spec §5.7): the topic query orders by `confidence_ordinal`
            // desc, then `updated_at` asc, then `id` asc. SQL cannot call
            // `confidence_ordinal`, so `e.confidence` is selected and the
            // sort happens here in Rust. The entity query keeps
            // `ORDER BY e.updated_at`.
            use crate::wisdom_match::confidence_ordinal;
            rows.sort_by(|a, b| {
                confidence_ordinal(b.6.as_deref())
                    .cmp(&confidence_ordinal(a.6.as_deref()))
                    .then(a.7.cmp(&b.7))
                    .then(a.5.cmp(&b.5))
            });
        }

        let mut full_text = String::new();
        let mut chunks = Vec::new();
        for row in rows {
            let (text, position, doc_path, start_line, end_line, _id, _confidence, _updated_at) =
                row;
            full_text.push_str(&text);
            full_text.push('\n');
            chunks.push(serde_json::json!({
                "text": text,
                "position": position,
                "doc_path": doc_path,
                "start_line": start_line,
                "end_line": end_line
            }));
        }

        Ok(serde_json::json!({
            "full_text": full_text.trim(),
            "chunks": chunks,
            "topic": topic,
            "entity_id": entity_id
        }))
    })
    .await
    .map_err(|e| anyhow::anyhow!("get_entry task join error: {e}"))??;
    Ok(result)
}

/// Search code chunks (ast_* strategies) by query embedding, optionally
/// narrowed to a symbol name.
pub async fn dispatch_curated_search_code(
    ctx: &ToolDispatchContext,
    p: CuratedSearchCodeParams,
) -> Result<Value> {
    let limit = p.limit.unwrap_or(10);

    // Embed OUTSIDE the DB lock (blocking network call).
    let query_vec = embed_query(&ctx.profile, p.query.clone()).await?;

    let conn = ctx.conn.clone();
    let result = tokio::task::spawn_blocking(move || -> Result<Value> {
        let conn_guard = lock_conn(&conn)?;
        crate::register_ct_functions(&conn_guard);
        let sql = format!(
            "{}{RECALL_CHUNKS_AST_FILTER}",
            recall_chunks_sql_base(&conn_guard)?
        );

        if let Some(ref sym) = p.symbol {
            let with_symbol = format!("{sql} AND c.symbol_name LIKE '%' || ?1 || '%'");
            // The shared helper takes the symbol as its sole parameter.
            let rows = fetch_ranked_chunks(&conn_guard, &with_symbol, &[sym], &query_vec, limit)?;
            return Ok(serde_json::json!({
                "code_chunks": code_rows_to_json(rows),
                "query": p.query,
                "symbol_filter": p.symbol
            }));
        }

        let rows = fetch_ranked_chunks(&conn_guard, &sql, &[], &query_vec, limit)?;
        Ok(serde_json::json!({
            "code_chunks": code_rows_to_json(rows),
            "query": p.query,
            "symbol_filter": p.symbol
        }))
    })
    .await
    .map_err(|e| anyhow::anyhow!("search_code task join error: {e}"))??;
    Ok(result)
}

impl ToolDispatchContext {
    /// Run `f` with the lazily-opened read-write brain connection.
    ///
    /// First call opens `db_path` with `SQLITE_OPEN_READ_WRITE` (NO create —
    /// a missing brain file is an error, never a fresh DB) plus a 5s busy
    /// timeout, and caches the connection for subsequent calls. The async
    /// surface hides the blocking open/lock behind `spawn_blocking`; callers
    /// `await` directly (there is no `run_sync` helper).
    pub async fn with_rw<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        // Get-or-open the cached RW connection.
        let existing = {
            let cache = self
                .rw_conn
                .lock()
                .map_err(|_| anyhow::anyhow!("rw_conn mutex poisoned"))?;
            cache.clone()
        };

        let conn: Arc<Mutex<Connection>> = match existing {
            Some(c) => c,
            None => {
                let db_path = self.db_path.clone();
                let opened = tokio::task::spawn_blocking(move || {
                    Connection::open_with_flags(
                        &db_path,
                        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
                    )
                    .map_err(|e| {
                        anyhow::anyhow!("read-write brain open failed ({}): {e}", db_path.display())
                    })
                    .map(|conn| {
                        let _ = conn.busy_timeout(std::time::Duration::from_secs(5));
                        Arc::new(Mutex::new(conn))
                    })
                })
                .await
                .map_err(|e| anyhow::anyhow!("rw open task join error: {e}"))??;

                // Cache only on success; a concurrent caller may have won the
                // race — either handle works, keep the first one stored.
                let mut cache = self
                    .rw_conn
                    .lock()
                    .map_err(|_| anyhow::anyhow!("rw_conn mutex poisoned"))?;
                if let Some(c) = cache.as_ref() {
                    c.clone()
                } else {
                    *cache = Some(opened.clone());
                    opened
                }
            }
        };

        tokio::task::spawn_blocking(move || {
            let mut guard = conn
                .lock()
                .map_err(|_| anyhow::anyhow!("rw connection mutex poisoned"))?;
            f(&mut guard)
        })
        .await
        .map_err(|e| anyhow::anyhow!("rw task join error: {e}"))?
    }
}

// ---------------------------------------------------------------------------
// Curated memory write dispatchers + fail-closed audit logging (spec §5/§7).
// Every DB write goes through db::wisdom; audit INSERT failures FAIL the
// tool call (fail-closed) — the existing 8 non-curated tools keep their
// best-effort path (log_agent_access) untouched.
// ---------------------------------------------------------------------------

// -- hvg Task 4 (revised): the proposals MCP surface is READ-ONLY
// (curated_proposals_list; curated_queue_list sits in the same family).
// The write-side companion `curated_proposal_decide` was REMOVED in PR
// #201 (commit `47423003`; INTENT rule 1 pins that it "must not return")
// — remaining mentions of that name are historical citations, not a
// dispatch target. The `curated_` capability gate in `dispatch_tool_call`
// already denies this family for cloud-bridge sessions (issue #187), so
// no new auth code lives here.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct CuratedProposalsListParams {
    /// Optional status filter: pending | approved | rejected | partial |
    /// superseded. Defaults to `pending` (the review queue).
    #[serde(default)]
    pub status: Option<String>,
    /// Page size; defaults to 50, clamped to 1..=200.
    #[serde(default)]
    pub limit: Option<usize>,
}

/// user-confirmation-queue plan Task 4: read-only listing of the human
/// confirmation queue. No parameters — the queue is one fixed query
/// (oldest-first); confirm/deny are app-only (Task 5, frontend-only).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct CuratedQueueListParams {}

/// Issue #440: filters of the read-only contradiction report. Narrower than
/// the app's `ReportFilter`: see `validate_report_params`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct CuratedContradictionsParams {
    /// Only rows created at or after this epoch-millisecond time.
    #[serde(default)]
    pub since_ms: Option<i64>,
    /// Page size, at least 1; defaults to 200, capped at 1000. `i64`, not
    /// `u32`, so a negative value reaches the shared validation (DD6) and
    /// returns the typed refusal instead of a serde deserialize error
    /// (T4 r1 m3).
    #[serde(default)]
    pub limit: Option<i64>,
    /// Cursor: `created_at` of the last row of the page before. Give it
    /// together with `before_id`.
    #[serde(default)]
    pub before_ms: Option<i64>,
    /// Cursor: `id` of that same row. Give it together with `before_ms`.
    #[serde(default)]
    pub before_id: Option<String>,
}

impl From<CuratedContradictionsParams> for crate::db::contradiction::ReportFilter {
    fn from(p: CuratedContradictionsParams) -> Self {
        Self {
            since_ms: p.since_ms,
            limit: p.limit,
            before_ms: p.before_ms,
            before_id: p.before_id,
        }
    }
}

/// Issue #440: the pending-signature queue takes no parameters.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct CuratedSignatureListParams {}

/// Fail-closed audit log for curated tool calls (spec §7): a failed INSERT
/// propagates and fails the tool call, unlike the best-effort
/// [`log_agent_access`] used by the eight pre-existing read tools
/// (their migration to fail-closed is tracked separately).
/// Thin delegate to the db-layer owner of the `curated_agent_log` write
/// contract, `db::commit::log_agent_access_checked` (PR #201 review finding
/// 9), so `resolve_proposal` can share the exact same INSERT without the
/// writer layer depending on the dispatch layer.
pub fn log_agent_access_checked(
    conn: &Connection,
    client: &str,
    tool: &str,
    entity_id: Option<&str>,
    operation: &str,
) -> Result<()> {
    crate::db::commit::log_agent_access_checked(conn, client, tool, entity_id, operation)
}

#[derive(Clone)]
pub struct ToolDispatchContext {
    pub conn: Arc<Mutex<Connection>>,
    pub profile: EmbedProfile,
    pub vault_dir: Option<PathBuf>,
    /// Path to the brain DB file, used to lazily open the RW connection for
    /// curated write tools. Opens must NEVER create the file.
    pub db_path: PathBuf,
    /// Lazily-opened read-write brain connection (curated write tools +
    /// fail-closed audit logging). `None` until the first `with_rw` call.
    pub rw_conn: Arc<Mutex<Option<Arc<Mutex<Connection>>>>>,
    /// Agent-log client label: "clanker-bridge" for cloud bridge, static label for local MCP (e.g. "local-mcp").
    /// The actual MCP client name is only known after the initialize handshake, which happens
    /// after this context is constructed; for now we use a static label.
    pub client: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct VaultSemanticSearchParams {
    pub query: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct VaultRelatedChunksParams {
    #[serde(rename = "docPath", alias = "doc_path")]
    pub doc_path: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct WikiSearchParams {
    pub query: String,
    #[serde(default, rename = "entityIds", alias = "entity_ids")]
    pub entity_ids: Option<Vec<String>>,
    /// Optional stored-tier filter: "fact" or "wisdom". Omit for every entry.
    #[serde(default)]
    pub tier: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct WikiContextParams {
    pub query: String,
    /// Traversal depth around each fact. Clamped to 1..=3.
    #[serde(default)]
    pub depth: Option<usize>,
    /// How many scored facts to seed the walk with.
    #[serde(default, rename = "maxFacts", alias = "max_facts")]
    pub max_facts: Option<usize>,
    /// Optional stored-tier filter: "fact" or "wisdom". Omit for every entry.
    #[serde(default)]
    pub tier: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct WikiGetOntologyParams {
    #[serde(rename = "entityId", alias = "entity_id")]
    pub entity_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct WikiTraverseGraphParams {
    /// `None` (omitted) selects cross-partition discovery mode (#190);
    /// `Some` scopes the walk to one curated namespace.
    #[serde(default, rename = "entityId", alias = "entity_id")]
    pub entity_id: Option<String>,
    #[serde(rename = "sourceId", alias = "source_id")]
    pub source_id: String,
    #[serde(default, rename = "maxDepth", alias = "max_depth")]
    pub max_depth: Option<usize>,
    #[serde(default)]
    pub direction: Option<String>,
    #[serde(default, rename = "edgeTypes", alias = "edge_types")]
    pub edge_types: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct VaultWriteNoteParams {
    pub path: String,
    pub frontmatter: crate::okf::OkfFrontmatter,
    pub body: String,
    /// Set true only when the user explicitly asked to remove most of this
    /// note's content. Never set it to retry after a refused write; re-read
    /// the note and resend the full body instead.
    #[serde(default)]
    pub allow_shrink: bool,
    /// Set true only when the user explicitly asked to remove these
    /// frontmatter keys from the note. Never set it to retry after a refused
    /// write; re-read the note and resend the complete frontmatter instead.
    #[serde(default)]
    pub allow_key_drop: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "mcp-server", derive(schemars::JsonSchema))]
pub struct VaultUpsertIndexEntryParams {
    #[serde(rename = "indexPath", alias = "index_path")]
    pub index_path: String,
    #[serde(rename = "entryName", alias = "entry_name")]
    pub entry_name: String,
    #[serde(rename = "entryPath", alias = "entry_path")]
    pub entry_path: String,
    #[serde(rename = "entryType", alias = "entry_type")]
    pub entry_type: String,
    #[serde(default)]
    pub metadata: Option<Value>,
}

/// hvg Task 4: list proposals by status (default pending — the review
/// queue). Read path on the RO connection; audit via the RW wrapper.
pub async fn dispatch_curated_proposals_list(
    ctx: ToolDispatchContext,
    p: CuratedProposalsListParams,
) -> Result<serde_json::Value> {
    let status = p.status.clone().unwrap_or_else(|| "pending".to_string());
    if !matches!(
        status.as_str(),
        "pending" | "approved" | "rejected" | "partial" | "superseded"
    ) {
        anyhow::bail!(
            "invalid status {:?} — expected pending|approved|rejected|partial|superseded",
            status
        );
    }
    let limit = p.limit.unwrap_or(50).clamp(1, 200);
    // `pending_review_queue` IS the plan's MCP shape (proposal_id /
    // proposed_name / kind / item_count / evidence_chunks / source_docs /
    // created_at) and is the same read the CLI review loop uses, so both
    // surfaces report identical numbers under identical field names — in
    // particular `evidence_chunks`, which is a SUM over each item's stored
    // evidence array, NOT a count of items by type. Re-deriving the mapping
    // here is what let the two drift.
    // PR #441 T3-tail item 1: the serialized shape now ALSO carries
    // `routed: bool` (added for the CLI card hint; the field is meaningful
    // over MCP too — it tells an agent the row is a person's decision,
    // undecidable off-app). Spec §8 documents the addition.
    //
    // The read is synchronous SQLite (with a per-proposal source-docs query),
    // so it runs on a blocking thread rather than on the Tokio worker.
    let conn = ctx.conn.clone();
    let queue_status = status.clone();
    let rows = tokio::task::spawn_blocking(move || -> Result<_> {
        let guard = conn.lock().unwrap();
        crate::db::proposals_review::pending_review_queue(&guard, &queue_status, limit)
    })
    .await
    .map_err(|e| anyhow::anyhow!("curated_proposals_list task join error: {e}"))??;
    let items = serde_json::to_value(rows)?;
    log_curated_access_rw(&ctx, "curated_proposals_list", None, "read").await?;
    Ok(items)
}

/// user-confirmation-queue plan Task 4: list the human confirmation queue —
/// live facts whose provenance is not human-tier, minus deny-suppressed rows
/// (db::queue::queue_rows). READ-ONLY: no mutation tool is registered beside
/// it (Task 5 exposes confirm/deny to the FRONTEND only).
pub async fn dispatch_curated_queue_list(ctx: ToolDispatchContext) -> Result<serde_json::Value> {
    let conn = ctx.conn.clone();
    let rows = tokio::task::spawn_blocking(move || -> Result<_> {
        let guard = lock_conn(&conn)?;
        Ok(crate::db::queue::queue_rows(&guard))
    })
    .await
    .map_err(|e| anyhow::anyhow!("curated_queue_list task join error: {e}"))??;
    let items = serde_json::to_value(rows)?;
    log_curated_access_rw(&ctx, "curated_queue_list", None, "read").await?;
    Ok(items)
}

/// A tool error for a read that served no rows. A refusal AND a failure OF
/// THE READ ITSELF both travel as the JSON error object the CLI prints
/// (refusal: its own code; failure: `read_failed` + the error chain as the
/// hint) — T4 r1 m4: free text on the failure arm was CLI/MCP divergence.
/// Outside this mapping: dispatcher-infrastructure errors (`lock_conn`,
/// task join, a failed audit write) stay free text — they are not the read
/// failing (T4 delta r2 m2).
pub(crate) fn read_error(e: crate::db::contradiction_read::ReadError) -> anyhow::Error {
    use crate::db::contradiction_read::ReadError;
    match e {
        // Issue #444: keep the refusal TYPED so the JSON-RPC surfaces (MCP,
        // Cloud Bridge) can classify it as a caller error (-32602 / BadParams)
        // without string matching. Display is the same JSON error object the
        // old string-flattening produced — text consumers see identical bytes.
        ReadError::Refused(r) => anyhow::Error::new(CallerRefusal::from(r)),
        ReadError::Failed(e) => anyhow::anyhow!(
            serde_json::json!({ "error": "read_failed", "hint": format!("{e:#}") }).to_string()
        ),
    }
}

/// Issue #440: the contradiction report, read-only. The one write is the
/// audit row of a successful call.
pub async fn dispatch_curated_contradictions(
    ctx: ToolDispatchContext,
    p: CuratedContradictionsParams,
) -> Result<serde_json::Value> {
    let conn = ctx.conn.clone();
    let rows = tokio::task::spawn_blocking(move || -> Result<_> {
        let guard = lock_conn(&conn)?;
        crate::db::contradiction_read::run_contradictions_read(&guard, &p.into())
            .map_err(read_error)
    })
    .await
    .map_err(|e| anyhow::anyhow!("curated_contradictions task join error: {e}"))??;
    let items = serde_json::to_value(rows)?;
    log_curated_access_rw(&ctx, "curated_contradictions", None, "read").await?;
    Ok(items)
}

/// Issue #440: the pending-signature queue, read-only — listing only, signing
/// stays app-only. A failed read is an error, never an empty list.
pub async fn dispatch_curated_signature_list(
    ctx: ToolDispatchContext,
) -> Result<serde_json::Value> {
    let conn = ctx.conn.clone();
    let rows = tokio::task::spawn_blocking(move || -> Result<_> {
        let guard = lock_conn(&conn)?;
        crate::db::queue::run_signatures_read(&guard).map_err(read_error)
    })
    .await
    .map_err(|e| anyhow::anyhow!("curated_signature_list task join error: {e}"))??;
    let items = serde_json::to_value(rows)?;
    log_curated_access_rw(&ctx, "curated_signature_list", None, "read").await?;
    Ok(items)
}

/// Compute a query embedding OFF the tokio worker thread (`embed_one` is a
/// blocking HTTP round-trip with a long timeout and builds a
/// `reqwest::blocking` client — it must never run on the async runtime).
async fn embed_query(profile: &EmbedProfile, query: String) -> Result<Vec<f32>> {
    let profile = profile.clone();
    tokio::task::spawn_blocking(move || crate::embedder::embed_one(&profile, query))
        .await?
        .map_err(|e| {
            // #393 W5.1: a Strict refusal leaves here bare, so the MCP text
            // starts with the constant.
            if crate::embedder::is_embed_privacy_refusal(&e) {
                anyhow::Error::new(crate::embedder::EmbedPrivacyRefused)
            } else {
                e
            }
        })
}

/// Scheme-aware query text for the wiki READ tools (spec §Decision:
/// `wiki_search`/`wiki_context` queries are prefixed with the SAME string the
/// gate uses). Resolves the read scheme ONCE per request against the locked
/// connection and routes through the SAME `query_text_for_scheme` the
/// `ct wisdom match` path uses. The query is NOT truncated: these tools
/// embedded `p.query` verbatim before #265, and the scheme change adds only
/// the prefix (the 2000-char budget is a `ct wisdom match` contract). Pre-V27
/// tables (no `embed_scheme` column) resolve to `None` and embed raw.
///
/// Returns the resolved scheme alongside the text: the caller MUST hand it to
/// `dispatch_wiki_search`/`dispatch_wiki_context` so the row filter uses this
/// same resolution — re-resolving there could straddle a cutover and score a
/// query embedded under one scheme against the other scheme's rows.
pub(crate) async fn wiki_query_text(
    conn: &Arc<Mutex<Connection>>,
    raw_query: &str,
) -> Result<(String, Option<crate::embed_scheme::Scheme>)> {
    let raw_query = raw_query.to_string();
    spawn_blocking_with_conn(conn, move |conn| {
        let scheme = crate::embed_scheme::reader_scheme(conn)?;
        let text = crate::embed_scheme::query_text_for_scheme(
            &raw_query,
            scheme.unwrap_or(crate::embed_scheme::Scheme::Raw),
        );
        Ok((text, scheme))
    })
    .await?
}
/// Run a closure against the locked connection on the blocking thread pool.
/// Clone-out helper for call sites that must derive request values from the
/// DB (e.g. scheme resolution) while keeping the lock short — the guard drops
/// before the returned values are used.
fn spawn_blocking_with_conn<T, F>(
    conn: &Arc<Mutex<Connection>>,
    f: F,
) -> tokio::task::JoinHandle<Result<T>>
where
    T: Send + 'static,
    F: FnOnce(&Connection) -> Result<T> + Send + 'static,
{
    let conn = conn.clone();
    tokio::task::spawn_blocking(move || {
        let conn_guard = lock_conn(&conn)?;
        f(&conn_guard)
    })
}

fn lock_conn(conn: &Arc<Mutex<Connection>>) -> Result<std::sync::MutexGuard<'_, Connection>> {
    conn.lock()
        .map_err(|_| anyhow::anyhow!("database mutex poisoned"))
}

/// Best-effort audit log for agent tool access. A failed log write must never fail
/// the tool call — tool availability wins over audit completeness.
///
/// Spec §7 carve-out: this best-effort policy is LEGACY-ONLY. The six curated
/// `curated_*` tools use [`log_agent_access_checked`] (fail-closed) instead;
/// the remaining non-curated tools migrate in a separate follow-up.
pub fn log_agent_access(conn: &Connection, client: &str, tool: &str, entity_id: Option<&str>) {
    let _ = conn.execute(
        "INSERT INTO curated_agent_log (client, tool, operation, entity_id, summary)
         VALUES (?1, ?2, 'read', ?3, NULL)",
        rusqlite::params![client, tool, entity_id],
    );
}

/// Single entry point for all five read-only tools. Deserializes `params`, computes any
/// embedding *before* taking the DB lock (embedding is CPU/network bound; holding the mutex
/// during it would block concurrent callers), then dispatches to the matching pure
/// `dispatch_*` function on a blocking task. Both `mcp_server.rs`'s `#[tool]` methods and
/// `cloud_bridge::CloudBridgeClient` call this — it is the one code path behind two callers.
pub async fn dispatch_tool_call(
    ctx: &ToolDispatchContext,
    tool: &str,
    params: Value,
) -> Result<Value> {
    // Extract entity_id from params for agent logging (before deserialization consumes params)
    let entity_id = params
        .get("entity_id")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let tool_owned = tool.to_string();

    let client = ctx.client.clone();
    let conn_for_log = ctx.conn.clone();

    // Cloud-bridge capability gate (hotfix for #185, Kurt's Option B + PR #187
    // review): remote clanker sessions must never reach the curated memory
    // tools. The sentinel db_path below is defense-in-depth only — filesystem
    // nonexistence is not an authorization boundary (a file could exist at the
    // sentinel path, and the curated READ tools query the real RO connection
    // before their audit insert). This explicit deny is the actual gate.
    if client == "clanker-bridge" && (tool.starts_with("curated_") || tool.starts_with("wisdom_")) {
        anyhow::bail!("curated memory tools are not available to cloud-bridge sessions: {tool}");
    }

    let result = match tool {
        "vault_semantic_search" => {
            let p: VaultSemanticSearchParams = serde_json::from_value(params)?;
            let query_vec = embed_query(&ctx.profile, p.query).await?;
            let conn = ctx.conn.clone();
            let limit = p.limit;
            let hits = tokio::task::spawn_blocking(move || {
                let conn_guard = lock_conn(&conn)?;
                dispatch_vault_semantic_search(&conn_guard, &query_vec, limit)
            })
            .await??;
            Ok(serde_json::to_value(hits)?)
        }
        "vault_related_chunks" => {
            let p: VaultRelatedChunksParams = serde_json::from_value(params)?;
            let candidates = build_path_candidates(&p.doc_path, ctx.vault_dir.as_deref());
            let conn = ctx.conn.clone();
            let limit = p.limit;
            let hits = tokio::task::spawn_blocking(move || {
                let conn_guard = lock_conn(&conn)?;
                dispatch_vault_related_chunks(&conn_guard, &candidates, limit)
            })
            .await??;
            Ok(serde_json::to_value(hits)?)
        }
        "wiki_search" => {
            let p: WikiSearchParams = serde_json::from_value(params)?;
            let conn = ctx.conn.clone();
            // Scheme-aware query text (spec §Decision): same prefix, same
            // helper as the gate path; truncation BEFORE the prefix;
            // pre-V27 tables degrade to raw.
            let (query_text, scheme) = wiki_query_text(&conn, &p.query).await?;
            // Embed OUTSIDE the DB lock (blocking network call).
            let query_vec = embed_query(&ctx.profile, query_text).await?;
            let (entity_ids, tier, limit) = (p.entity_ids, p.tier, p.limit);
            let vault_dir = ctx.vault_dir.clone();
            let drop_query = p.query.clone();
            let hits = tokio::task::spawn_blocking(move || -> Result<Vec<WikiSearchHit>> {
                let conn_guard = lock_conn(&conn)?;
                let hits =
                    dispatch_wiki_search(&conn_guard, &query_vec, entity_ids, tier, limit, scheme)?;
                // Active Verification Prompting (spec §4, plan Task 6): emit
                // AFTER results are computed, BEFORE the surface returns —
                // infallible, non-human-tier matches only, vault-file only
                // (never process streams). Task 7: pre-resolved hit labels,
                // one batched payload lookup (N+1 closed).
                let resolved: Vec<crate::prompt_drop::ResolvedHit> = hits
                    .iter()
                    .map(|h| crate::prompt_drop::ResolvedHit {
                        fact_id: &h.id,
                        source_type: h.source_type.as_deref(),
                    })
                    .collect();
                crate::prompt_drop::emit_unverified_matches(
                    vault_dir.as_deref(),
                    &conn_guard,
                    &resolved,
                    &drop_query,
                    "wiki_search",
                );
                Ok(hits)
            })
            .await??;
            Ok(serde_json::to_value(hits)?)
        }
        "wiki_context" => {
            let p: WikiContextParams = serde_json::from_value(params)?;
            let conn = ctx.conn.clone();
            // Scheme-aware query text — identical to `wiki_search` (spec
            // §Decision): one resolution, same prefix helper, raw on pre-V27.
            let (query_text, scheme) = wiki_query_text(&conn, &p.query).await?;
            // Embed OUTSIDE the DB lock (blocking network call).
            let query_vec = embed_query(&ctx.profile, query_text).await?;
            let (tier, depth, max_facts) = (p.tier, p.depth, p.max_facts);
            let vault_dir = ctx.vault_dir.clone();
            let drop_query = p.query.clone();
            let result = tokio::task::spawn_blocking(move || -> Result<WikiContextResult> {
                let conn_guard = lock_conn(&conn)?;
                let result =
                    dispatch_wiki_context(&conn_guard, &query_vec, tier, depth, max_facts, scheme)?;
                // Active Verification Prompting (spec §4, plan Task 6): emit
                // AFTER results are computed, BEFORE the surface returns —
                // infallible, non-human-tier matches only. Task 7:
                // pre-resolved hit labels, one batched payload lookup (N+1
                // closed).
                let resolved: Vec<crate::prompt_drop::ResolvedHit> = result
                    .facts
                    .iter()
                    .map(|h| crate::prompt_drop::ResolvedHit {
                        fact_id: &h.id,
                        source_type: h.source_type.as_deref(),
                    })
                    .collect();
                crate::prompt_drop::emit_unverified_matches(
                    vault_dir.as_deref(),
                    &conn_guard,
                    &resolved,
                    &drop_query,
                    "wiki_context",
                );
                Ok(result)
            })
            .await??;
            Ok(serde_json::to_value(result)?)
        }
        "wiki_get_ontology" => {
            let p: WikiGetOntologyParams = serde_json::from_value(params)?;
            let conn = ctx.conn.clone();
            let result = tokio::task::spawn_blocking(move || {
                let conn_guard = lock_conn(&conn)?;
                dispatch_wiki_get_ontology(&conn_guard, &p.entity_id)
            })
            .await??;
            Ok(serde_json::to_value(result)?)
        }
        "wiki_traverse_graph" => {
            let p: WikiTraverseGraphParams = serde_json::from_value(params)?;
            let conn = ctx.conn.clone();
            let result = tokio::task::spawn_blocking(move || {
                let conn_guard = lock_conn(&conn)?;
                dispatch_wiki_traverse_graph(
                    &conn_guard,
                    p.entity_id.as_deref(),
                    &p.source_id,
                    p.max_depth,
                    p.direction,
                    p.edge_types,
                )
            })
            .await??;
            Ok(serde_json::to_value(result)?)
        }
        "vault_write_note" => {
            let p: VaultWriteNoteParams = serde_json::from_value(params)?;
            let vault_dir = ctx
                .vault_dir
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("vault directory not configured"))?
                .clone();
            let result = tokio::task::spawn_blocking(move || {
                dispatch_vault_write_note(
                    &vault_dir,
                    &p.path,
                    &p.frontmatter,
                    &p.body,
                    p.allow_shrink,
                    p.allow_key_drop,
                )
            })
            .await??;
            Ok(serde_json::to_value(result)?)
        }
        "vault_upsert_index_entry" => {
            let p: VaultUpsertIndexEntryParams = serde_json::from_value(params)?;
            let vault_dir = ctx
                .vault_dir
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("vault directory not configured"))?
                .clone();
            let result = tokio::task::spawn_blocking(move || {
                dispatch_vault_upsert_index_entry(
                    &vault_dir,
                    &p.index_path,
                    &p.entry_name,
                    &p.entry_path,
                    &p.entry_type,
                    &p.metadata,
                )
            })
            .await??;
            Ok(serde_json::to_value(result)?)
        }
        // Curated memory tools (spec: agent-memory CRUD). All six audit
        // fail-closed through the lazy RW connection inside their dispatchers;
        // they MUST bypass the best-effort outer log below (spec §7:
        // SUPERSEDES the best-effort rule for these tools).
        "curated_recall_context" => {
            let p: CuratedRecallContextParams = serde_json::from_value(params)?;
            let result = dispatch_curated_recall_context(ctx, p).await?;
            log_curated_access_rw(ctx, "curated_recall_context", entity_id.as_deref(), "read")
                .await?;
            Ok(result)
        }
        "curated_get_wiki_entry" => {
            let p: CuratedGetWikiEntryParams = serde_json::from_value(params)?;
            let entity_id_ref = p.entity_id.clone();
            let result = dispatch_curated_get_wiki_entry(ctx, p).await?;
            log_curated_access_rw(
                ctx,
                "curated_get_wiki_entry",
                entity_id_ref.as_deref().or(entity_id.as_deref()),
                "read",
            )
            .await?;
            Ok(result)
        }
        "curated_search_code" => {
            let p: CuratedSearchCodeParams = serde_json::from_value(params)?;
            let result = dispatch_curated_search_code(ctx, p).await?;
            log_curated_access_rw(ctx, "curated_search_code", entity_id.as_deref(), "read").await?;
            Ok(result)
        }
        "curated_proposals_list" => {
            let p: CuratedProposalsListParams = serde_json::from_value(params)?;
            let result = dispatch_curated_proposals_list(ctx.clone(), p).await?;
            // Audit already recorded fail-closed inside the dispatcher (read op).
            Ok(result)
        }
        "curated_queue_list" => {
            let _p: CuratedQueueListParams = serde_json::from_value(params)?;
            let result = dispatch_curated_queue_list(ctx.clone()).await?;
            // Audit already recorded fail-closed inside the dispatcher (read op).
            Ok(result)
        }
        // Both audit inside the dispatcher, on success only.
        "curated_contradictions" => {
            let p: CuratedContradictionsParams = serde_json::from_value(params)?;
            dispatch_curated_contradictions(ctx.clone(), p).await
        }
        "curated_signature_list" => {
            let _p: CuratedSignatureListParams = serde_json::from_value(params)?;
            dispatch_curated_signature_list(ctx.clone()).await
        }
        "wisdom_deposit" => {
            let p: crate::wisdom_deposit::WisdomDepositParams = serde_json::from_value(params)?;
            crate::wisdom_deposit::dispatch_wisdom_deposit(ctx, p).await
        }
        "wisdom_deposit_status" => {
            let p: crate::wisdom_deposit::WisdomDepositStatusParams =
                serde_json::from_value(params)?;
            crate::wisdom_deposit::dispatch_wisdom_deposit_status(ctx, p).await
        }
        "wisdom_propose_supersession" => {
            let p: crate::wisdom_deposit::WisdomProposeSupersessionParams =
                serde_json::from_value(params)?;
            crate::wisdom_deposit::dispatch_wisdom_propose_supersession(ctx, p).await
        }
        "wisdom_pending" => crate::wisdom_deposit::dispatch_wisdom_pending(ctx).await,
        other => Err(UnknownToolError(other.to_string()).into()),
    };

    // Agent access log: best-effort, never fail the tool call.
    // Log both successful and failed attempts (including unknown tool).
    // Curated tools are excluded: they audit fail-closed via the RW
    // connection inside their dispatchers (spec §7), and a best-effort
    // attempt here would either double-log writes or silently swallow
    // read-audit failures on the readonly connection.
    if !tool.starts_with("curated_") && !tool.starts_with("wisdom_") {
        let _ = tokio::task::spawn_blocking(move || {
            let guard = match conn_for_log.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            log_agent_access(&guard, &client, &tool_owned, entity_id.as_deref());
        })
        .await;
    }

    result
}

/// Fail-closed audit for curated READ tools (spec §7): routed through the
/// lazy RW connection because the readonly connection cannot service
/// INSERTs; a failed log write fails the tool call.
async fn log_curated_access_rw(
    ctx: &ToolDispatchContext,
    tool: &str,
    entity_id: Option<&str>,
    operation: &str,
) -> Result<()> {
    let client = ctx.client.clone();
    let tool = tool.to_string();
    let entity_id = entity_id.map(str::to_string);
    let operation = operation.to_string();
    ctx.with_rw(move |conn| {
        log_agent_access_checked(conn, &client, &tool, entity_id.as_deref(), &operation)
    })
    .await
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;

    fn seed_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE documents (id INTEGER PRIMARY KEY, path TEXT, status TEXT);
             CREATE TABLE chunks (id INTEGER PRIMARY KEY, doc_id INTEGER, chunk_text TEXT,
                position INTEGER, start_line INTEGER, end_line INTEGER, symbol_name TEXT,
                strategy TEXT, entity_id TEXT);
             CREATE TABLE embeddings (chunk_id INTEGER PRIMARY KEY, vector BLOB);
             -- S8 deposit-lane gate tables (spec §5.8): hand-built fixtures
             -- must carry the evidence join's schema.
             CREATE TABLE librarian_evidence (
                entry_id TEXT PRIMARY KEY, proposal_id TEXT NOT NULL,
                evidence_json TEXT NOT NULL, created_at INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE curated_proposal_sources (
                proposal_id TEXT NOT NULL, doc_id INTEGER NOT NULL,
                role TEXT NOT NULL DEFAULT 'evidence');
             CREATE TABLE llm_wiki_entries (id TEXT PRIMARY KEY, deleted_at INTEGER);
             CREATE TABLE ingest_runs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                doc_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
                run_at INTEGER NOT NULL DEFAULT (unixepoch()),
                outcome TEXT NOT NULL CHECK(outcome IN ('indexed', 'error'))
            );
             INSERT INTO documents VALUES (1, 'notes/a.md', 'indexed');
             INSERT INTO chunks VALUES (1, 1, 'hello world', 0, 1, 2, NULL, 'plain', 'tier_working');
             INSERT INTO embeddings VALUES (1, x'0000803f00000000');",
        )
        .unwrap();
        conn
    }

    #[test]
    fn vault_semantic_search_clamps_limit_and_defaults() {
        let conn = seed_db();
        let hits = dispatch_vault_semantic_search(&conn, &[1.0, 0.0], None).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].doc_path, "notes/a.md");
    }

    #[test]
    fn vault_semantic_search_clamps_limit_upper_bound() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE documents (id INTEGER PRIMARY KEY, path TEXT, status TEXT);
             CREATE TABLE chunks (id INTEGER PRIMARY KEY, doc_id INTEGER, chunk_text TEXT,
                position INTEGER, start_line INTEGER, end_line INTEGER, symbol_name TEXT,
                strategy TEXT, entity_id TEXT);
             CREATE TABLE embeddings (chunk_id INTEGER PRIMARY KEY, vector BLOB);
             -- S8 deposit-lane gate tables (spec §5.8): hand-built fixtures
             -- must carry the evidence join's schema.
             CREATE TABLE librarian_evidence (
                entry_id TEXT PRIMARY KEY, proposal_id TEXT NOT NULL,
                evidence_json TEXT NOT NULL, created_at INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE curated_proposal_sources (
                proposal_id TEXT NOT NULL, doc_id INTEGER NOT NULL,
                role TEXT NOT NULL DEFAULT 'evidence');
             CREATE TABLE llm_wiki_entries (id TEXT PRIMARY KEY, deleted_at INTEGER);
             CREATE TABLE ingest_runs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                doc_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
                run_at INTEGER NOT NULL DEFAULT (unixepoch()),
                outcome TEXT NOT NULL CHECK(outcome IN ('indexed', 'error'))
            );
            ",
        )
        .unwrap();
        let hits = dispatch_vault_semantic_search(&conn, &[1.0], Some(999)).unwrap();
        assert!(hits.is_empty());
    }

    /// In-memory connection with the schema the tier-filter tests need.
    /// Mirrors the inline pattern of `wiki_search_with_no_entity_ids_searches_every_live_entry`
    /// but adds the `tier` column introduced by V16.
    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE llm_wiki_entries (id TEXT, entity_id TEXT, title TEXT,
                tier TEXT NULL, embedding_blob BLOB, deleted_at INTEGER,
                confidence TEXT NOT NULL DEFAULT 'inferred',
                source_type TEXT NOT NULL DEFAULT 'librarian_inferred',
                okf_verified TEXT);",
        )
        .unwrap();
        conn
    }

    /// Builds three live embedded entries: one 'fact', one 'wisdom', one NULL.
    fn seed_tiered_entries(conn: &Connection) {
        let blob = 1.0f32.to_le_bytes().to_vec();
        for (id, tier) in [("f1", Some("fact")), ("w1", Some("wisdom")), ("n1", None)] {
            conn.execute(
                "INSERT INTO llm_wiki_entries (id, entity_id, title, tier, embedding_blob)
                 VALUES (?1, 'ent_1', ?1, ?2, ?3)",
                rusqlite::params![id, tier, blob],
            )
            .unwrap();
        }
    }

    #[test]
    fn wiki_search_returns_tier_on_every_hit() {
        let conn = test_conn();
        seed_tiered_entries(&conn);
        let hits = dispatch_wiki_search(
            &conn,
            &[1.0],
            None,
            None,
            None,
            crate::embed_scheme::reader_scheme(&conn).unwrap(),
        )
        .unwrap();
        let mut got: Vec<_> = hits
            .iter()
            .map(|h| (h.id.as_str(), h.tier.as_deref()))
            .collect();
        got.sort();
        assert_eq!(
            got,
            vec![("f1", Some("fact")), ("n1", None), ("w1", Some("wisdom"))]
        );
    }

    #[test]
    fn wiki_search_tier_filter_returns_only_matching_entries() {
        let conn = test_conn();
        seed_tiered_entries(&conn);
        let hits = dispatch_wiki_search(
            &conn,
            &[1.0],
            None,
            Some("wisdom".into()),
            None,
            crate::embed_scheme::reader_scheme(&conn).unwrap(),
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "w1");
    }

    #[test]
    fn wiki_search_without_tier_filter_still_returns_every_live_entry() {
        // The #133 contract: omitting the filter must not narrow anything.
        let conn = test_conn();
        seed_tiered_entries(&conn);
        let hits = dispatch_wiki_search(
            &conn,
            &[1.0],
            None,
            None,
            None,
            crate::embed_scheme::reader_scheme(&conn).unwrap(),
        )
        .unwrap();
        assert_eq!(hits.len(), 3);
    }

    #[test]
    fn wiki_context_rejects_an_out_of_vocabulary_tier() {
        // Same vocabulary as wiki_search — both boundaries read the set that
        // the V16 CHECK enforces, so they cannot drift apart.
        let conn = test_conn();
        let err = dispatch_wiki_context(&conn, &[1.0], Some("anchor".into()), None, None, None)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("anchor"),
            "the diagnostic names the bad value: {err}"
        );
    }

    #[test]
    fn wiki_search_tier_filter_is_independent_of_entity_ids() {
        // Tier and partition are orthogonal — neither substitutes for the other.
        let conn = test_conn();
        seed_tiered_entries(&conn);
        let hits = dispatch_wiki_search(
            &conn,
            &[1.0],
            Some(vec!["ent_1".into()]),
            Some("fact".into()),
            None,
            crate::embed_scheme::reader_scheme(&conn).unwrap(),
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "f1");

        let none = dispatch_wiki_search(
            &conn,
            &[1.0],
            Some(vec!["ent_absent".into()]),
            Some("fact".into()),
            None,
            crate::embed_scheme::reader_scheme(&conn).unwrap(),
        )
        .unwrap();
        assert!(none.is_empty());
    }

    #[test]
    fn wiki_search_with_no_entity_ids_searches_every_live_entry() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE llm_wiki_entries (id TEXT, entity_id TEXT, title TEXT,
                tier TEXT NULL, embedding_blob BLOB, deleted_at INTEGER,
                confidence TEXT NOT NULL DEFAULT 'inferred',
                source_type TEXT NOT NULL DEFAULT 'librarian_inferred',
                okf_verified TEXT);",
        )
        .unwrap();
        let blob = crate::wiki_graph::f32_vec_to_blob(&[1.0]);
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, tier, embedding_blob, deleted_at)
             VALUES ('e1', 'ent_448a', 'Entity One', NULL, ?1, NULL)",
            rusqlite::params![blob],
        )
        .unwrap();

        let hits = dispatch_wiki_search(
            &conn,
            &[1.0],
            None,
            None,
            None,
            crate::embed_scheme::reader_scheme(&conn).unwrap(),
        )
        .unwrap();

        assert_eq!(hits.len(), 1, "the default path must reach ent_* rows");
        assert_eq!(hits[0].entity_id, "ent_448a");
    }

    #[test]
    fn wiki_traverse_graph_defaults_max_depth_and_direction() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE llm_wiki_entries (id TEXT, entity_id TEXT, title TEXT, deleted_at INTEGER);
             CREATE TABLE llm_wiki_edges (source_id TEXT, target_id TEXT, edge_type TEXT, entity_id TEXT);
             INSERT INTO llm_wiki_entries VALUES ('a', 'tier_fact', 'A', NULL);",
        )
        .unwrap();
        let result =
            dispatch_wiki_traverse_graph(&conn, Some("tier_fact"), "a", None, None, None).unwrap();
        assert_eq!(result.nodes.len(), 1);
        assert!(!result.truncated);
    }
}

/// #393 W5 — Strict-refused query embeds on the MCP tools (AC5.2, AC5.3).
#[cfg(test)]
mod strict_embed_tests {
    use super::*;
    use crate::db::connection::open_app_db;
    use crate::embedder::{EmbedPrivacyRefused, EMBED_PRIVACY_REFUSAL_MSG};
    use serde_json::json;
    use tempfile::TempDir;

    /// Migrated file brain whose config is `mode` + an External profile at a
    /// closed loopback port, with one wiki entry matching "zebra". `f` runs
    /// with the brain env pointed at it and `stub` as the embed stub.
    fn with_brain(mode: &str, stub: Option<&str>, f: impl FnOnce(&ToolDispatchContext)) {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("brain.db");
        let conn = open_app_db(&db_path, None).unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, created_at, updated_at)
             VALUES ('z', 'tier_fact', 'zebra note', 'zebra body', 1, 1)",
            [],
        )
        .unwrap();
        let config = json!({
            "privacy": {"mode": mode, "chosen": true},
            "embed_profile": {"type": "external", "model": "qwen/qwen3-embedding-4b",
                              "base_url": "http://127.0.0.1:9", "api_key": "k"},
        });
        std::fs::write(dir.path().join("config.json"), config.to_string()).unwrap();
        let ctx = ToolDispatchContext {
            conn: Arc::new(Mutex::new(conn)),
            profile: serde_json::from_value(config["embed_profile"].clone()).unwrap(),
            vault_dir: None,
            client: "test".into(),
            db_path,
            rw_conn: Arc::new(Mutex::new(None)),
        };
        let brain = dir.path().to_string_lossy().into_owned();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
                ("CURATED_EMBED_STUB", stub),
            ],
            || f(&ctx),
        );
    }

    fn call(ctx: &ToolDispatchContext, tool: &str) -> Result<Value> {
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(dispatch_tool_call(ctx, tool, json!({"query": "zebra"})))
    }

    /// AC5.2 — the bare refusal, so the MCP text starts with the constant.
    #[test]
    fn pure_semantic_tools_return_the_bare_refusal() {
        with_brain("strict", None, |ctx| {
            for tool in [
                "vault_semantic_search",
                "wiki_search",
                "wiki_context",
                "curated_search_code",
            ] {
                let err = call(ctx, tool).unwrap_err();
                assert!(
                    err.downcast_ref::<EmbedPrivacyRefused>().is_some(),
                    "{tool}"
                );
                assert_eq!(format!("{err:#}"), EMBED_PRIVACY_REFUSAL_MSG, "{tool}");
                assert!(
                    crate::retrieval::mcp_error_hint(&err).starts_with(EMBED_PRIVACY_REFUSAL_MSG),
                    "{tool}"
                );
            }
        });
    }

    /// AC5.3 — mixed shape under Strict.
    #[test]
    fn recall_context_keeps_the_wiki_leg_and_marks_blocked() {
        with_brain("strict", None, |ctx| {
            let v = call(ctx, "curated_recall_context").unwrap();
            assert_eq!(v["privacy_blocked"], true, "{v}");
            assert_eq!(v["code_chunks"], json!([]));
            assert_eq!(v["wiki_entries"][0]["id"], "z", "{v}");
        });
    }

    /// AC5.3 — no marker key when the embed is not blocked.
    #[test]
    fn unblocked_recall_context_has_no_privacy_key() {
        with_brain("connected", Some("constant8"), |ctx| {
            let v = call(ctx, "curated_recall_context").unwrap();
            assert!(v.get("privacy_blocked").is_none(), "{v}");
        });
    }
}

#[cfg(test)]
mod path_candidate_tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn relative_path_no_vault_dir() {
        let candidates = build_path_candidates("notes/meeting.md", None);
        assert_eq!(candidates, vec!["notes/meeting.md".to_string()]);
    }

    #[cfg(unix)]
    #[test]
    fn relative_path_with_vault_dir() {
        let vault = std::path::Path::new("/home/user/vault");
        let candidates = build_path_candidates("notes/meeting.md", Some(vault));
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0], "notes/meeting.md");
        assert_eq!(candidates[1], "/home/user/vault/notes/meeting.md");
    }

    #[cfg(unix)]
    #[test]
    fn absolute_path_under_vault_dir() {
        let vault = std::path::Path::new("/home/user/vault");
        let candidates = build_path_candidates("/home/user/vault/notes/meeting.md", Some(vault));
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0], "/home/user/vault/notes/meeting.md");
        assert_eq!(candidates[1], "notes/meeting.md");
    }

    #[cfg(unix)]
    #[test]
    fn absolute_path_under_vault_dir_with_canonical_prefix_alias() {
        let temp_dir = TempDir::new().unwrap();
        let vault_real = temp_dir.path().join("vault-real");
        std::fs::create_dir_all(&vault_real).unwrap();
        let vault_real = vault_real.canonicalize().unwrap();
        let vault_alias = temp_dir.path().join("vault-alias");
        std::os::unix::fs::symlink(&vault_real, &vault_alias).unwrap();

        let doc_path = vault_alias.join("notes/meeting.md");
        let expected_canonical = vault_real.join("notes/meeting.md");

        let candidates =
            build_path_candidates(doc_path.to_string_lossy().as_ref(), Some(&vault_real));

        assert!(candidates.contains(&doc_path.to_string_lossy().into_owned()));
        assert!(candidates.contains(&expected_canonical.to_string_lossy().into_owned()));
        assert!(candidates.contains(&"notes/meeting.md".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn absolute_path_outside_vault_dir_no_strip() {
        let vault = std::path::Path::new("/home/user/vault");
        let candidates = build_path_candidates("/tmp/other/file.md", Some(vault));
        assert!(
            candidates.is_empty(),
            "Outside-vault absolute paths should not be accepted"
        );
    }

    #[cfg(unix)]
    #[test]
    fn no_duplicates_when_path_matches_joined() {
        let vault = std::path::Path::new("/home/user/vault");
        let candidates = build_path_candidates("/home/user/vault/notes/meeting.md", Some(vault));
        let count = candidates
            .iter()
            .filter(|c| c.as_str() == "/home/user/vault/notes/meeting.md")
            .count();
        assert_eq!(count, 1);
    }

    #[cfg(unix)]
    #[test]
    fn absolute_path_with_parent_segments_outside_vault_is_rejected() {
        let vault = std::path::Path::new("/vault");
        let candidates = build_path_candidates("/vault/../outside.md", Some(vault));
        assert!(
            candidates.is_empty(),
            "Paths that normalize outside the vault must not be accepted"
        );
    }

    #[cfg(unix)]
    #[test]
    fn relative_path_with_parent_segments_outside_vault_is_rejected() {
        let vault = std::path::Path::new("/vault");
        let candidates = build_path_candidates("../outside.md", Some(vault));
        assert!(
            candidates.is_empty(),
            "Relative paths that resolve outside the vault must not be accepted"
        );
    }

    #[cfg(unix)]
    #[test]
    fn absolute_path_with_invalid_vault_path_is_rejected() {
        let vault = std::path::Path::new("/home/user/vault");
        let candidates = build_path_candidates("/home/user/vault/documents/evil\0.md", Some(vault));
        assert!(
            candidates.is_empty(),
            "Paths containing invalid characters must not be accepted"
        );
    }
}

#[cfg(test)]
mod dispatch_tool_call_tests {
    use super::*;

    fn seeded_ctx() -> ToolDispatchContext {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE llm_wiki_entries (id TEXT, entity_id TEXT, title TEXT, deleted_at INTEGER);
             CREATE TABLE llm_wiki_edges (source_id TEXT, target_id TEXT, edge_type TEXT, entity_id TEXT);
             CREATE TABLE llm_wiki_entity_manifests (
                entity_id TEXT PRIMARY KEY, mode TEXT NOT NULL, manifest_json TEXT NOT NULL, updated_at INTEGER);
             INSERT INTO llm_wiki_entries VALUES ('a', 'tier_fact', 'Entry A', NULL);",
        )
        .unwrap();
        ToolDispatchContext {
            conn: Arc::new(Mutex::new(conn)),
            profile: EmbedProfile::default(),
            vault_dir: None,
            client: "test-client".into(),
            db_path: PathBuf::from("/nonexistent/brain.db"),
            rw_conn: Arc::new(Mutex::new(None)),
        }
    }

    #[tokio::test]
    async fn wiki_get_ontology_round_trips_through_json() {
        let ctx = seeded_ctx();
        let params = serde_json::json!({ "entityId": "tier_fact" });
        let result = dispatch_tool_call(&ctx, "wiki_get_ontology", params)
            .await
            .unwrap();
        assert_eq!(result["mode"], "off");
    }

    #[tokio::test]
    async fn wiki_traverse_graph_round_trips_defaults() {
        let ctx = seeded_ctx();
        let params = serde_json::json!({ "entityId": "tier_fact", "sourceId": "a" });
        let result = dispatch_tool_call(&ctx, "wiki_traverse_graph", params)
            .await
            .unwrap();
        assert_eq!(result["nodes"].as_array().unwrap().len(), 1);
    }

    /// Spec §B (MCP surface): `entityId` is optional — omitting it selects
    /// cross-partition discovery mode. The seed fixture only has entry-space
    /// rows, so the omitted-entityId call must hit the cross-partition seed
    /// resolver and return its entry-space rejection (naming wiki_context)
    /// rather than a serde "missing field" error or a silent empty.
    #[tokio::test]
    async fn wiki_traverse_graph_entity_id_is_optional_cross_partition() {
        let ctx = seeded_ctx();
        let params = serde_json::json!({ "sourceId": "a" });
        let err = dispatch_tool_call(&ctx, "wiki_traverse_graph", params)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("wiki_traverse_graph") && err.contains("wiki_context"),
            "entry-space rejection from the cross-partition resolver, got: {err}"
        );
        // Explicit null and the snake_case aliases must deserialize to the
        // same cross-partition mode.
        let params = serde_json::json!({ "entity_id": null, "source_id": "a" });
        let err = dispatch_tool_call(&ctx, "wiki_traverse_graph", params)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("wiki_context"),
            "alias path identical, got: {err}"
        );
    }

    /// `wiki_context` must be reachable through the shared dispatcher — the
    /// tool shipped in the spec but not in the `match`, so every call returned
    /// "unknown tool".
    #[tokio::test]
    async fn wiki_context_is_a_known_tool() {
        let ctx = seeded_ctx();
        let err = dispatch_tool_call(&ctx, "wiki_context", serde_json::json!({ "query": "x" }))
            .await
            .unwrap_err()
            .to_string();
        assert!(
            !err.contains("unknown tool"),
            "wiki_context must be registered; got: {err}"
        );
    }

    #[tokio::test]
    async fn unknown_tool_name_errors() {
        let ctx = seeded_ctx();
        let err = dispatch_tool_call(&ctx, "delete_everything", serde_json::json!({}))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("unknown tool"));
    }

    /// Spec §2.5 / §6 item 7: the ontology writer is NOT registered in the
    /// MCP catalog — COMPILE-TIME absence, not a runtime gate. The only
    /// supported manifest-writer surface is the `ct ontology set` CLI
    /// (spec §2.11); any agent-facing spelling must fall through to the
    /// unknown-tool error.
    #[tokio::test]
    async fn ontology_writer_is_not_in_the_mcp_catalog() {
        let ctx = seeded_ctx();
        for name in [
            "ontology_set",
            "set_ontology",
            "set_ontology_mode",
            "ontology_set_mode",
            "apply_ontology_change",
        ] {
            let err = dispatch_tool_call(&ctx, name, serde_json::json!({ "mode": "strict" }))
                .await
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("unknown tool"),
                "ontology writer {name} must NOT be registered in the MCP catalog; got: {err}"
            );
        }
    }
}

#[cfg(test)]
mod curated_memory_tests {
    use super::*;
    use rusqlite::Connection;

    /// File-backed brain fixture (spec §9): tests exercising BOTH the RO and RW
    /// connections must share one real DB file — bare `open_in_memory()` is
    /// per-connection-private. Table shapes mirror the live DDL in
    /// `db/schema.rs` (documents/chunks/embeddings) and `db/okf_ddl.rs`
    /// (llm_wiki_entries/curated_entities/curated_agent_log/llm_wiki_outbox).
    pub(crate) fn seed_file_db(dir: &std::path::Path) -> Connection {
        let conn = Connection::open(dir.join("brain.db")).unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE llm_wiki_entries (
                id TEXT PRIMARY KEY,
                entity_id TEXT NOT NULL,
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                tags TEXT NOT NULL DEFAULT '[]',
                confidence TEXT NOT NULL DEFAULT 'inferred',
                source_type TEXT NOT NULL DEFAULT 'user_stated',
                source_hash TEXT,
                source_ref TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                last_accessed_at INTEGER,
                access_count INTEGER NOT NULL DEFAULT 0,
                deleted_at INTEGER,
                embedding TEXT,
                embedding_blob BLOB,
                okf_type TEXT,
                ontology_checked_at INTEGER,
                heal_checked_at INTEGER,
                lifecycle_status TEXT NOT NULL DEFAULT 'stable',
                stale_after INTEGER,
                generated_by TEXT,
                last_verified_at INTEGER,
                last_verified_by TEXT,
                okf_sources TEXT,
                okf_verified TEXT,
                okf_usage_window TEXT,
                embedding_failed_at INTEGER,
                embedding_failure_kind TEXT,
                embedding_attempts INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE curated_entities (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                entity_type TEXT NOT NULL DEFAULT 'concept',
                summary TEXT NOT NULL DEFAULT '',
                summary_embedding BLOB,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                deleted_at INTEGER
            );
            -- S8 deposit-lane gate tables (spec §5.8): hand-built fixtures
            -- must carry the evidence join's schema.
            CREATE TABLE librarian_evidence (
                entry_id TEXT PRIMARY KEY, proposal_id TEXT NOT NULL,
                evidence_json TEXT NOT NULL, created_at INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE curated_proposal_sources (
                proposal_id TEXT NOT NULL, doc_id INTEGER NOT NULL,
                role TEXT NOT NULL DEFAULT 'evidence');
            CREATE TABLE curated_agent_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                client TEXT NOT NULL,
                tool TEXT NOT NULL,
                operation TEXT NOT NULL CHECK(operation IN ('read','write')),
                entity_id TEXT,
                summary TEXT,
                created_at INTEGER NOT NULL DEFAULT (unixepoch())
            );
            CREATE TABLE llm_wiki_tasks (
                id TEXT PRIMARY KEY,
                entity_id TEXT NOT NULL,
                description TEXT NOT NULL,
                status TEXT NOT NULL DEFAULT 'pending',
                priority INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                resolved_at INTEGER,
                deleted_at INTEGER
            );
            CREATE TABLE llm_wiki_events (
                id TEXT PRIMARY KEY,
                entity_id TEXT NOT NULL,
                event_type TEXT NOT NULL,
                summary TEXT,
                related_entry_id TEXT,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE llm_wiki_edges (
                id TEXT PRIMARY KEY,
                entity_id TEXT NOT NULL,
                source_id TEXT NOT NULL,
                target_id TEXT NOT NULL,
                edge_type TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                UNIQUE(entity_id, source_id, target_id, edge_type)
            );
            CREATE TABLE llm_wiki_outbox (
                id TEXT PRIMARY KEY,
                entity_id TEXT NOT NULL,
                table_name TEXT NOT NULL,
                record_id TEXT NOT NULL,
                operation TEXT NOT NULL,
                payload TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE documents (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL UNIQUE,
                hash TEXT NOT NULL,
                tier TEXT NOT NULL CHECK(tier IN ('user_doc', 'wiki')),
                folder_rules_id INTEGER,
                last_indexed INTEGER,
                status TEXT NOT NULL DEFAULT 'pending'
                    CHECK(status IN ('pending', 'pending_reindex', 'indexed', 'error', 'orphaned'))
            );
            CREATE TABLE chunks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                doc_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
                chunk_text TEXT NOT NULL,
                position INTEGER NOT NULL,
                start_line INTEGER NOT NULL DEFAULT 1,
                end_line INTEGER NOT NULL DEFAULT 1,
                symbol_name TEXT,
                strategy TEXT NOT NULL DEFAULT 'prose',
                defined_symbol TEXT,
                entity_id TEXT
            );
            CREATE TABLE embeddings (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                chunk_id INTEGER NOT NULL REFERENCES chunks(id) ON DELETE CASCADE,
                vector BLOB NOT NULL
            );
            CREATE TABLE ingest_runs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                doc_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
                run_at INTEGER NOT NULL DEFAULT (unixepoch()),
                outcome TEXT NOT NULL CHECK(outcome IN ('indexed', 'error'))
            );
            INSERT INTO curated_entities VALUES
              ('ent-1', 'Farmhouse', 'concept', '', NULL, 1756000000, 1756000000, NULL);
            INSERT INTO llm_wiki_entries
              (id, entity_id, title, body, tags, confidence, source_type, source_ref,
               created_at, updated_at, deleted_at) VALUES
              ('w1','ent-1','Repo Layout','The vault stores immutable documents.','[]','confirmed','user_stated','{"proposal_id":null,"evidence":[]}',1756000000000,1756000000000,NULL),
              ('w2','ent-1','Archived note','older body','[]','inferred','user_stated','x',1756000000000,1756000000000,1756000000001);
            INSERT INTO documents (path, hash, tier, status) VALUES
              ('src/main.rs', 'h1', 'user_doc', 'indexed'),
              ('docs/readme.md', 'h2', 'user_doc', 'indexed');
            INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line, symbol_name, strategy, entity_id) VALUES
              (1, 'fn main() {}', 0, 1, 1, 'main', 'ast_symbols', 'tier_working'),
              (2, 'plain prose chunk', 0, 1, 1, NULL, 'proximity', 'tier_working');
            INSERT INTO embeddings (chunk_id, vector) VALUES
              (1, x'0000803F00000000000000000000000000000000000000000000000000000000'),
              (2, x'0000003F00000000000000000000000000000000000000000000000000000000');
            "#,
        )
        .unwrap();
        conn
    }

    #[test]
    fn rank_wiki_entries_skips_deleted_and_ranks() {
        let dir = tempfile::TempDir::new().unwrap();
        let conn = seed_file_db(dir.path());
        let hits = rank_wiki_entries(&conn, "vault documents", 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["id"], "w1");
    }

    /// Recall-eligibility fixture: a full-shape (`open_in_memory`) brain with
    /// one matching row per call. `okf_type`/`confidence`/`updated_at` vary.
    fn recall_seed(
        conn: &Connection,
        id: &str,
        confidence: &str,
        okf_type: Option<&str>,
        updated_at: i64,
    ) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                created_at, updated_at, okf_type
             ) VALUES (?1, 'ent', ?2, 'zebra body', '[]', ?3,
                       'librarian_inferred', 100, ?4, ?5)",
            rusqlite::params![id, format!("zebra {id}"), confidence, updated_at, okf_type],
        )
        .unwrap();
    }

    fn recall_ids(conn: &Connection, now: i64) -> Vec<String> {
        rank_wiki_entries_at(conn, "zebra", 10, now)
            .unwrap()
            .iter()
            .map(|h| h["id"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn recall_excludes_superseded() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        recall_seed(&conn, "live", "inferred", None, 100);
        recall_seed(&conn, "old", "inferred", None, 100);
        recall_seed(&conn, "nullat", "inferred", None, 100);
        // superseded_at <= now: excluded.
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by='live', superseded_at=500 WHERE id='old'",
            [],
        )
        .unwrap();
        // superseded_by set, superseded_at NULL: excluded (NULL > :now is NULL).
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by='live' WHERE id='nullat'",
            [],
        )
        .unwrap();
        assert_eq!(recall_ids(&conn, 1_000), vec!["live"]);
    }

    #[test]
    fn recall_future_superseded_at_still_included() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        recall_seed(&conn, "soon", "inferred", None, 100);
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by='x', superseded_at=5000 WHERE id='soon'",
            [],
        )
        .unwrap();
        assert_eq!(recall_ids(&conn, 1_000), vec!["soon"]);
    }

    #[test]
    fn recall_excludes_expired_valid_to() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        recall_seed(&conn, "expired", "inferred", None, 100);
        conn.execute(
            "UPDATE llm_wiki_entries SET valid_to=500 WHERE id='expired'",
            [],
        )
        .unwrap();
        assert!(recall_ids(&conn, 1_000).is_empty());
    }

    #[test]
    fn recall_future_valid_to_included() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        recall_seed(&conn, "fresh", "inferred", None, 100);
        conn.execute(
            "UPDATE llm_wiki_entries SET valid_to=5000 WHERE id='fresh'",
            [],
        )
        .unwrap();
        assert_eq!(recall_ids(&conn, 1_000), vec!["fresh"]);
    }

    #[test]
    fn recall_excludes_forgotten_and_deleted() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        recall_seed(&conn, "kept", "inferred", None, 100);
        recall_seed(&conn, "gone", "inferred", None, 100);
        recall_seed(&conn, "deleted", "inferred", None, 100);
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at=1 WHERE id='deleted'",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_events
               (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
             VALUES ('ev', 'ent', 'synthesized', 's', 'gone', 100, 200)",
            [],
        )
        .unwrap();
        assert_eq!(recall_ids(&conn, 1_000), vec!["kept"]);
    }

    #[test]
    fn recall_item_carries_kind() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        recall_seed(&conn, "typed", "inferred", Some("rule"), 300);
        recall_seed(&conn, "legacy", "inferred", Some("fact"), 200);
        recall_seed(&conn, "plain", "inferred", None, 100);
        let hits = rank_wiki_entries_at(&conn, "zebra", 10, 1_000).unwrap();
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0]["id"], "typed");
        assert_eq!(hits[0]["kind"], "rule");
        assert!(hits[1].get("kind").is_none(), "legacy `fact` omitted");
        assert!(hits[2].get("kind").is_none(), "NULL okf_type omitted");
    }

    /// Spec 3.4 / OQ-B: the app copy now shares `confidence_ordinal`, so
    /// `certain` and `verified` (previously 0) rank with `confirmed` (3) above
    /// `inferred` (2) above `tentative` (0). Distinct `updated_at` values run
    /// the OPPOSITE way (older = higher ordinal) so only the ordinal can
    /// produce this order.
    #[test]
    fn recall_ranks_certain_and_verified_with_confirmed() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        recall_seed(&conn, "tent", "tentative", None, 500);
        recall_seed(&conn, "inf", "inferred", None, 400);
        recall_seed(&conn, "cer", "certain", None, 300);
        recall_seed(&conn, "ver", "verified", None, 200);
        recall_seed(&conn, "con", "confirmed", None, 100);
        // Ordinal 3 group by updated_at desc (cer 300, ver 200, con 100),
        // then inferred, then tentative.
        assert_eq!(
            recall_ids(&conn, 1_000),
            vec!["cer", "ver", "con", "inf", "tent"]
        );
    }

    /// OQ-C: three rows identical on overlap, ordinal and `updated_at`,
    /// inserted out of id order, come back id ascending.
    #[test]
    fn ties_break_by_id() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        for id in ["h", "c", "f", "a", "j", "d", "i", "b", "g", "e"] {
            recall_seed(&conn, id, "inferred", None, 100);
        }
        assert_eq!(
            recall_ids(&conn, 1_000),
            vec!["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"]
        );
    }

    /// Clock-unit pin: the 3-arg wrapper uses the REAL clock (epoch ms). A
    /// past `superseded_at` (now - 60s) is excluded and a future one
    /// (now + 60s) still served; a seconds-vs-ms slip would flip the past row.
    #[test]
    fn recall_real_clock_is_epoch_ms() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        recall_seed(&conn, "past", "inferred", None, 100);
        recall_seed(&conn, "future", "inferred", None, 100);
        let now = crate::wisdom_deposit::now_ms();
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by='x', superseded_at=?1 WHERE id='past'",
            [now - 60_000],
        )
        .unwrap();
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by='x', superseded_at=?1 WHERE id='future'",
            [now + 60_000],
        )
        .unwrap();
        let ids: Vec<String> = rank_wiki_entries(&conn, "zebra", 10)
            .unwrap()
            .iter()
            .map(|h| h["id"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(ids, vec!["future"]);
    }

    #[test]
    fn recall_blob_okf_type_row_survives_without_kind() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        recall_seed(&conn, "blobby", "inferred", None, 100);
        conn.execute(
            "UPDATE llm_wiki_entries SET okf_type = x'0102' WHERE id='blobby'",
            [],
        )
        .unwrap();
        let hits = rank_wiki_entries_at(&conn, "zebra", 10, 1_000).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].get("kind").is_none());
    }

    /// Task 7 (spec rev-4 M4): `confidence` ranks by an ORDINAL
    /// (`confirmed`=3 > `inferred`=2 > unknown=0), not by string compare —
    /// the plain string DESC ranked `confirmed` BELOW `inferred`, which D7's
    /// confidence write would have baked into the permanent recall order.
    #[test]
    fn confidence_ordinal_ranks_confirmed_above_inferred() {
        let dir = tempfile::TempDir::new().unwrap();
        let conn = seed_file_db(dir.path());
        let blob: Vec<u8> = [1.0f32; 8].iter().flat_map(|f| f.to_le_bytes()).collect();
        for (id, confidence) in [("w3", "confirmed"), ("w4", "inferred")] {
            conn.execute(
                "INSERT INTO llm_wiki_entries (
                    id, entity_id, title, body, tags, confidence, source_type,
                    created_at, updated_at, embedding_blob
                 ) VALUES (?1, 'ent-1', ?2, 'alpha beta payload', '[]', ?3,
                       'librarian_inferred', 100, 100, ?4)",
                rusqlite::params![id, format!("Note {id}"), confidence, blob],
            )
            .unwrap();
        }
        let hits = rank_wiki_entries(&conn, "alpha beta", 5).unwrap();
        assert_eq!(hits.len(), 2, "both seeded notes must surface");
        let ids: Vec<&str> = hits
            .iter()
            .filter_map(|v| v.get("id").and_then(|i| i.as_str()))
            .collect();
        assert_eq!(
            ids,
            vec!["w3", "w4"],
            "equal term overlap: CONFIRMED must rank FIRST (the old string compare ranked it below)"
        );
    }

    /// Task 7 (D6 replay surface): the `curated_recall_context` JSON gains the
    /// additive per-hit label keys while the `ct wisdom match` output — the
    /// cached message-mode surface — stays BYTE-IDENTICAL: same schema
    /// version, same field set, same bytes for the same seeded brain (no
    /// `SCHEMA_VERSION` bump). Task 4 (spec 2026-11-14-areas §10.4): the
    /// WisdomItem struct gained `band`/`area`, but BOTH are
    /// `skip_serializing_if = "Option::is_none"` and this pin runs UNSCOPED
    /// (via `wisdom_match_with_floor`, whose body passes no bindings), so
    /// the serialized bytes are unchanged — additive struct fields that never
    /// serialize do not count as a byte change. The signature itself is
    /// untouched (Task 4 threaded bindings through `wisdom_match_impl`, not
    /// through this entry point). The one exception to "never serializes" is
    /// `awaits_signature` (#346 W7), emitted only when the brain's config
    /// selects `flag_unsigned`; this pin's brain has no block, so it reads
    /// `auto` and the bytes are unchanged (GROUND-TRUTHS §5).
    #[test]
    fn message_mode_output_byte_identical() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        // Blob matches the query direction exactly (v[0]=1, rest 0), so the
        // cosine is 1.0 and the fact clears the 0.5 floor (ct seed_fact
        // convention).
        let mut v = [0f32; 8];
        v[0] = 1.0;
        let blob: Vec<u8> = v.iter().flat_map(|f| f.to_le_bytes()).collect();
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                created_at, updated_at, embedding_blob
             ) VALUES ('mm1', 'ent_t', 'Message mode fact',
                   'Stable body for the byte pin.', '[]', 'inferred',
                   'librarian_inferred', 100, 100, ?1)",
            rusqlite::params![blob],
        )
        .unwrap();

        // (a) The recall surface now carries the additive labels.
        let recalled = rank_wiki_entries(&conn, "byte pin", 5).unwrap();
        assert_eq!(recalled.len(), 1, "only mm1 matches the pin query");
        assert_eq!(
            recalled[0]["source_type"], "librarian_inferred",
            "recall JSON must gain the additive source_type key"
        );
        assert!(
            recalled[0].get("verified").is_none(),
            "inferred recall hits carry no verified key"
        );

        // (b) The message-mode replay surface is byte-identical to the
        // pre-change fixture: additive keys on OTHER tools must never leak
        // into `ct wisdom match` output.
        let out = crate::wisdom_match::wisdom_match_with_floor(
            &conn,
            &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            "message-mode-pin",
            crate::embed_scheme::Scheme::Raw,
            Some(0.5),
            5,
            &[],
            1_761_050_400_000,
        )
        .unwrap();
        let bytes = serde_json::to_string(&out).unwrap();
        assert_eq!(
            bytes,
            "{\"schema\":1,\"gate\":\"semantic-v1:message-mode-pin\",\"entries\":[{\"id\":\"mm1\",\"title\":\"Message mode fact\",\"text\":\"Stable body for the byte pin.\",\"score\":1.0,\"supersedes\":[],\"provenance\":\"librarian_inferred\"}],\"corrections\":[]}",
            "ct wisdom match output must stay byte-identical (fixture pin)"
        );
    }

    /// CodeRabbit round-1 fold (finding 4731900117): the S7 byte-identity
    /// proof must also exercise the CORRECTION path — a superseded id with
    /// a live replacement passed through `exclude` — so the correction
    /// resolver + loader run inside the pinned surface. The exact output
    /// bytes are pinned: the corrections pipeline is pre-existing,
    /// lane-unchanged code, so these bytes equal the merge-base bytes for
    /// this fixture (verified by exact string equality, same mechanism as
    /// `message_mode_output_byte_identical`).
    #[test]
    fn message_mode_excluded_superseded_head_correction_bytes_pinned() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        let mut v = [0f32; 8];
        v[0] = 1.0;
        let blob: Vec<u8> = v.iter().flat_map(|f| f.to_le_bytes()).collect();
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                created_at, updated_at, embedding_blob, superseded_by,
                superseded_at, valid_to
             ) VALUES ('mm_old', 'ent_t', 'Old fact',
                   'Old body.', '[]', 'inferred', 'librarian_inferred',
                   100, 100, ?1, 'mm_head', 50, 50)",
            rusqlite::params![blob],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                created_at, updated_at, embedding_blob
             ) VALUES ('mm_head', 'ent_t2', 'Head fact',
                   'Head body.', '[]', 'inferred', 'librarian_inferred',
                   100, 100, ?1)",
            rusqlite::params![blob],
        )
        .unwrap();
        // The superseded TAIL is excluded; the live replacement (head) is
        // exercised as a correction — resolver + loader, not entries.
        let out = crate::wisdom_match::wisdom_match_with_floor(
            &conn,
            &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            "message-mode-pin",
            crate::embed_scheme::Scheme::Raw,
            Some(0.5),
            5,
            &["mm_old".to_string()],
            1_761_050_400_000,
        )
        .unwrap();
        let bytes = serde_json::to_string(&out).unwrap();
        assert_eq!(
            bytes, "{\"schema\":1,\"gate\":\"semantic-v1:message-mode-pin\",\"entries\":[],\"corrections\":[{\"id\":\"mm_head\",\"title\":\"Head fact\",\"text\":\"Head body.\",\"score\":null,\"supersedes\":[\"mm_old\"],\"provenance\":\"librarian_inferred\"}]}",
            "excluded-superseded correction surface must stay byte-identical (merge-base pin)"
        );
    }

    /// Changed-output proof beside `message_mode_output_byte_identical`
    /// (spec 2026-11-28-read-surface-eligibility §6.2, owner-ruled Q-D6
    /// fixture proof for S7): on a brain WITH a forgotten correction head,
    /// `ct wisdom match` output changes — the head no longer appears as a
    /// correction. The blanket byte-identical claim is false here, which is
    /// why the pin was split.
    #[test]
    fn message_mode_forgotten_head_drops_correction() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        let mut v = [0f32; 8];
        v[0] = 1.0;
        let blob: Vec<u8> = v.iter().flat_map(|f| f.to_le_bytes()).collect();
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                created_at, updated_at, embedding_blob, superseded_by,
                superseded_at, valid_to
             ) VALUES ('mm_old', 'ent_t', 'Old fact',
                    'Old body.', '[]', 'inferred', 'librarian_inferred',
                    100, 100, ?1, 'mm_head', 50, 50)",
            rusqlite::params![blob],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                created_at, updated_at, embedding_blob
             ) VALUES ('mm_head', 'ent_t2', 'Head fact',
                   'Head body.', '[]', 'inferred', 'librarian_inferred',
                   100, 100, ?1)",
            rusqlite::params![blob],
        )
        .unwrap();
        // Fully forget the head: a forgotten backing event, no live one.
        conn.execute(
            "INSERT INTO llm_wiki_events
                (id, entity_id, event_type, summary, related_entry_id,
                 created_at, forgotten_at)
             VALUES ('mm_ev', 'ent_t2', 'forgotten', 'f', 'mm_head', 0, 5)",
            [],
        )
        .unwrap();

        let out = crate::wisdom_match::wisdom_match_with_floor(
            &conn,
            &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            "message-mode-pin",
            crate::embed_scheme::Scheme::Raw,
            Some(0.5),
            5,
            &["mm_old".to_string()],
            1_761_050_400_000,
        )
        .unwrap();
        assert!(
            out.corrections.is_empty(),
            "a forgotten head must not appear as a correction, got {:?}",
            out.corrections.iter().map(|c| &c.id).collect::<Vec<_>>()
        );
        assert!(
            out.entries.iter().all(|e| e.id != "mm_head"),
            "the forgotten head stays off the entries surface"
        );

        // CodeRabbit round-1 fold (finding 4731900124): the stale-fact test
        // must ALSO run a separate match WITH a floor both fixtures clear
        // (0.5; the blob above scores 1.0) and NO excluded ids, so the
        // entries surface is actually scanned — assert neither stale id
        // (`mm_old` the superseded tail, `mm_head` the forgotten head)
        // appears and a live control does.
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                created_at, updated_at, embedding_blob
             ) VALUES ('mm_live', 'ent_t3', 'Live fact',
                   'Live body.', '[]', 'inferred', 'librarian_inferred',
                   100, 100, ?1)",
            rusqlite::params![blob],
        )
        .unwrap();
        let scanned = crate::wisdom_match::wisdom_match_with_floor(
            &conn,
            &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            "message-mode-pin",
            crate::embed_scheme::Scheme::Raw,
            Some(0.5),
            5,
            &[],
            1_761_050_400_000,
        )
        .unwrap();
        let scanned_ids: Vec<&str> = scanned.entries.iter().map(|e| e.id.as_str()).collect();
        assert!(
            !scanned_ids.contains(&"mm_old") && !scanned_ids.contains(&"mm_head"),
            "neither stale id (superseded tail nor forgotten head) may appear when entries are scanned: {scanned_ids:?}"
        );
        assert!(
            scanned_ids.contains(&"mm_live"),
            "a live control must survive the scanned match: {scanned_ids:?}"
        );
    }

    /// Second byte pin (spec 3.3): same fixture as
    /// `message_mode_output_byte_identical` but with `okf_type = 'rule'`. The
    /// ONLY difference is the additive `"kind":"rule"` key, which follows
    /// `provenance` (struct order: `kind` after `area`, unscoped items carry
    /// neither `band` nor `area`).
    #[test]
    fn message_mode_typed_fact_adds_only_kind() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        let mut v = [0f32; 8];
        v[0] = 1.0;
        let blob: Vec<u8> = v.iter().flat_map(|f| f.to_le_bytes()).collect();
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                created_at, updated_at, embedding_blob, okf_type
             ) VALUES ('mm1', 'ent_t', 'Message mode fact',
                   'Stable body for the byte pin.', '[]', 'inferred',
                   'librarian_inferred', 100, 100, ?1, 'rule')",
            rusqlite::params![blob],
        )
        .unwrap();
        let out = crate::wisdom_match::wisdom_match_with_floor(
            &conn,
            &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            "message-mode-pin",
            crate::embed_scheme::Scheme::Raw,
            Some(0.5),
            5,
            &[],
            1_761_050_400_000,
        )
        .unwrap();
        assert_eq!(
            serde_json::to_string(&out).unwrap(),
            "{\"schema\":1,\"gate\":\"semantic-v1:message-mode-pin\",\"entries\":[{\"id\":\"mm1\",\"title\":\"Message mode fact\",\"text\":\"Stable body for the byte pin.\",\"score\":1.0,\"supersedes\":[],\"provenance\":\"librarian_inferred\",\"kind\":\"rule\"}],\"corrections\":[]}",
        );
    }

    /// Run an async test body with `CURATED_EMBED_STUB=constant8` scoped by
    /// `temp_env::with_vars` (globally serialized) around a manual
    /// current-thread runtime - the same discipline as `with_brain`. The
    /// tokio `#[tokio::test]` runtime owns the thread, so these tests are
    /// plain `#[test]` fns.
    fn stub_env_test<F, Fut>(f: F)
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        temp_env::with_vars([("CURATED_EMBED_STUB", Some("constant8"))], || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("test runtime")
                .block_on(f());
        });
    }

    /// ToolDispatchContext over the shared file fixture. The embed stub env
    /// (CURATED_EMBED_STUB=constant8) keeps `embed_batch` deterministic and
    /// network-free; `Local` profile is the repo default.
    fn test_ctx(conn: Connection, dir: &std::path::Path) -> ToolDispatchContext {
        // The stub env is scoped by the caller via `stub_env_test` - a raw
        // `std::env::set_var` here races every concurrent `temp_env` scope
        // (leaked into the strict_embed refusal test's closure, which then
        // built a stubbed Local embedder instead of its External profile and
        // lost its privacy refusal - T6 full-lib finding, 2026-12-09).
        ToolDispatchContext {
            conn: Arc::new(Mutex::new(conn)),
            profile: EmbedProfile::default(),
            vault_dir: Some(dir.to_path_buf()),
            client: "test".into(),
            db_path: dir.join("brain.db"),
            rw_conn: Arc::new(Mutex::new(None)),
        }
    }

    #[test]
    fn recall_context_returns_wiki_first() {
        stub_env_test(|| async {
            let dir = tempfile::TempDir::new().unwrap();
            let conn = seed_file_db(dir.path());
            let ctx = test_ctx(conn, dir.path());
            let v = dispatch_curated_recall_context(
                &ctx,
                CuratedRecallContextParams {
                    query: "vault documents".into(),
                    limit_wiki: Some(3),
                    limit_code: Some(3),
                },
            )
            .await
            .unwrap();
            assert!(v["wiki_entries"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["id"] == serde_json::json!("w1")));
            assert_eq!(v["query"], "vault documents");
        });
    }

    #[test]
    fn get_entry_requires_topic_or_entity() {
        stub_env_test(|| async {
            let dir = tempfile::TempDir::new().unwrap();
            let conn = seed_file_db(dir.path());
            let ctx = test_ctx(conn, dir.path());
            assert!(dispatch_curated_get_wiki_entry(
                &ctx,
                CuratedGetWikiEntryParams {
                    topic: None,
                    entity_id: None
                }
            )
            .await
            .is_err());
            let v = dispatch_curated_get_wiki_entry(
                &ctx,
                CuratedGetWikiEntryParams {
                    topic: Some("Repo Layout".into()),
                    entity_id: None,
                },
            )
            .await
            .unwrap();
            assert!(v["full_text"]
                .as_str()
                .unwrap()
                .contains("immutable documents"));
        });
    }

    /// Issue #378 Task 3: rank + get-entry honor the forgotten gate; the
    /// survival-guard entry (live + forgotten event) stays reachable.
    #[test]
    fn forgotten_gate_closes_rank_and_get_entry_bypass() {
        stub_env_test(|| async {
            let dir = tempfile::TempDir::new().unwrap();
            let conn = crate::db::connection::open_in_memory().unwrap();
            for (id, ev, forgotten) in [
                ("gone", "e1", Some(5)),
                ("kept", "e2", Some(5)),
                ("kept", "e3", None),
            ] {
                conn.execute(
                    "INSERT OR IGNORE INTO llm_wiki_entries
                   (id, entity_id, title, body, tags, confidence, source_type,
                    created_at, updated_at)
                 VALUES (?1, 'ent', 'zebra marker', 'zebra body', '[]', 'inferred',
                         'librarian_inferred', 100, 100)",
                    rusqlite::params![id],
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO llm_wiki_events
                   (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
                 VALUES (?1, 'ent', 'synthesized', 's', ?2, 100, ?3)",
                    rusqlite::params![ev, id, forgotten],
                )
                .unwrap();
            }
            let hits = rank_wiki_entries(&conn, "zebra", 10).unwrap();
            let ids: Vec<&str> = hits.iter().map(|h| h["id"].as_str().unwrap()).collect();
            assert_eq!(ids, vec!["kept"], "rank: {ids:?}");

            let ctx = test_ctx(conn, dir.path());
            let get = |eid: &str| {
                dispatch_curated_get_wiki_entry(
                    &ctx,
                    CuratedGetWikiEntryParams {
                        topic: None,
                        entity_id: Some(eid.into()),
                    },
                )
            };
            assert!(get("kept").await.unwrap()["full_text"]
                .as_str()
                .unwrap()
                .contains("zebra"));
            assert!(!get("gone").await.unwrap()["full_text"]
                .as_str()
                .unwrap()
                .contains("zebra"));
        });
    }

    #[test]
    fn get_entry_entity_id_wins_over_topic() {
        stub_env_test(|| async {
            // spec §6: both supplied -> entity_id takes precedence
            let dir = tempfile::TempDir::new().unwrap();
            let conn = seed_file_db(dir.path());
            let ctx = test_ctx(conn, dir.path());
            let v = dispatch_curated_get_wiki_entry(
                &ctx,
                CuratedGetWikiEntryParams {
                    topic: Some("nonexistent-topic-xyz".into()),
                    entity_id: Some("w1".into()),
                },
            )
            .await
            .unwrap();
            assert!(v["full_text"]
                .as_str()
                .unwrap()
                .contains("immutable documents"));
        });
    }

    /// Task 5 get-entry fixture: full-shape brain, rows sharing body marker
    /// `zebra` so the topic LIKE matches them all.
    fn get_entry_seed(conn: &Connection, id: &str, confidence: &str, updated_at: i64) {
        conn.execute(
            "INSERT INTO llm_wiki_entries
               (id, entity_id, title, body, tags, confidence, source_type,
                created_at, updated_at)
             VALUES (?1, 'ent', ?2, ?3, '[]', ?4, 'librarian_inferred', 100, ?5)",
            rusqlite::params![
                id,
                format!("Title {id}"),
                format!("zebra {id}"),
                confidence,
                updated_at
            ],
        )
        .unwrap();
    }

    fn get_entry_chunk_texts(v: &Value) -> Vec<String> {
        v["chunks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["text"].as_str().unwrap().to_string())
            .collect()
    }

    async fn get_entry_topic(ctx: &ToolDispatchContext, now_ms: i64) -> Value {
        dispatch_curated_get_wiki_entry_at(
            ctx,
            CuratedGetWikiEntryParams {
                topic: Some("zebra".into()),
                entity_id: None,
            },
            now_ms,
        )
        .await
        .unwrap()
    }

    /// Task 5 (spec §5.2): the app copy of `curated_get_wiki_entry` hides
    /// superseded, expired and forgotten facts and keeps the live row.
    #[test]
    fn get_entry_hides_superseded_expired_forgotten() {
        stub_env_test(|| async {
            let dir = tempfile::TempDir::new().unwrap();
            let conn = crate::db::connection::open_in_memory().unwrap();
            for id in ["sup", "exp", "gone", "live"] {
                get_entry_seed(&conn, id, "inferred", 100);
            }
            conn.execute(
                "UPDATE llm_wiki_entries SET superseded_by='x', superseded_at=500 WHERE id='sup'",
                [],
            )
            .unwrap();
            conn.execute(
                "UPDATE llm_wiki_entries SET valid_to=500 WHERE id='exp'",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO llm_wiki_events
               (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
             VALUES ('ev', 'ent', 'synthesized', 's', 'gone', 100, 900)",
                [],
            )
            .unwrap();
            let ctx = test_ctx(conn, dir.path());
            let v = get_entry_topic(&ctx, 1_000).await;
            let texts = get_entry_chunk_texts(&v);
            assert!(!texts.iter().any(|t| t.contains("zebra sup")), "{texts:?}");
            assert!(!texts.iter().any(|t| t.contains("zebra exp")), "{texts:?}");
            assert!(!texts.iter().any(|t| t.contains("zebra gone")), "{texts:?}");
            assert!(texts.iter().any(|t| t.contains("zebra live")), "{texts:?}");

            // The entity lookup (S1b: entity_id OR id) honors the same arms.
            let ctx2 = test_ctx(crate::db::connection::open_in_memory().unwrap(), dir.path());
            {
                let guard = ctx2.conn.clone();
                let conn2 = guard.lock().unwrap();
                for id in ["sup2", "live2"] {
                    get_entry_seed(&conn2, id, "inferred", 100);
                }
                conn2.execute(
                "UPDATE llm_wiki_entries SET superseded_by='x', superseded_at=500 WHERE id='sup2'",
                [],
            )
            .unwrap();
            }
            let v = dispatch_curated_get_wiki_entry_at(
                &ctx2,
                CuratedGetWikiEntryParams {
                    topic: None,
                    entity_id: Some("ent".into()),
                },
                1_000,
            )
            .await
            .unwrap();
            let texts = get_entry_chunk_texts(&v);
            assert!(!texts.iter().any(|t| t.contains("zebra sup2")), "{texts:?}");
            assert!(texts.iter().any(|t| t.contains("zebra live2")), "{texts:?}");
        });
    }

    /// Task 5 degraded shape: no `superseded_by`, no `valid_to`, no events
    /// `forgotten_at` — `:now` is not referenced, so only the topic is bound,
    /// and rows still return.
    #[test]
    fn get_entry_degraded_shape_still_returns_rows() {
        stub_env_test(|| async {
            let dir = tempfile::TempDir::new().unwrap();
            let conn = Connection::open_in_memory().unwrap();
            conn.execute_batch(
                "CREATE TABLE llm_wiki_entries (
               id TEXT PRIMARY KEY, entity_id TEXT, title TEXT, body TEXT,
               tags TEXT, confidence TEXT, source_ref TEXT, updated_at INTEGER,
               deleted_at INTEGER);
             CREATE TABLE llm_wiki_events (id TEXT PRIMARY KEY, related_entry_id TEXT);
             INSERT INTO llm_wiki_entries
               (id, entity_id, title, body, tags, confidence, source_ref, updated_at, deleted_at)
             VALUES ('d1', 'ent', 'Title d1', 'zebra d1', '[]', 'inferred', '', 100, NULL);",
            )
            .unwrap();
            let ctx = test_ctx(conn, dir.path());
            let v = get_entry_topic(&ctx, 1_000).await;
            assert_eq!(get_entry_chunk_texts(&v), vec!["zebra d1".to_string()]);
        });
    }

    /// Task 5 (spec §5.7, Q-G2): the topic query orders by
    /// `confidence_ordinal` desc, then `updated_at` asc, then `id` asc.
    /// Distinct `updated_at` values run opposite to the ordinal so only the
    /// ordinal can produce the expected sequence; the tie case is decided by
    /// `id` ascending.
    #[test]
    fn get_entry_topic_orders_by_confidence_ordinal_then_updated_at_then_id() {
        stub_env_test(|| async {
            let dir = tempfile::TempDir::new().unwrap();
            let conn = crate::db::connection::open_in_memory().unwrap();
            get_entry_seed(&conn, "con", "confirmed", 100);
            get_entry_seed(&conn, "cer", "certain", 200);
            get_entry_seed(&conn, "ver", "verified", 300);
            get_entry_seed(&conn, "inf", "inferred", 400);
            let ctx = test_ctx(conn, dir.path());
            let texts = get_entry_chunk_texts(&get_entry_topic(&ctx, 1_000).await);
            let ids: Vec<&str> = texts
                .iter()
                .map(|t| t.trim_start_matches("zebra "))
                .collect();
            assert_eq!(ids, vec!["con", "cer", "ver", "inf"]);
        });
    }

    #[test]
    fn get_entry_topic_tie_breaks_by_id_ascending() {
        stub_env_test(|| async {
            let dir = tempfile::TempDir::new().unwrap();
            let conn = crate::db::connection::open_in_memory().unwrap();
            for id in ["k", "a", "m"] {
                get_entry_seed(&conn, id, "confirmed", 100);
            }
            let ctx = test_ctx(conn, dir.path());
            let texts = get_entry_chunk_texts(&get_entry_topic(&ctx, 1_000).await);
            let ids: Vec<&str> = texts
                .iter()
                .map(|t| t.trim_start_matches("zebra "))
                .collect();
            assert_eq!(ids, vec!["a", "k", "m"]);
        });
    }

    #[test]
    fn search_code_filters_ast_only() {
        stub_env_test(|| async {
            let dir = tempfile::TempDir::new().unwrap();
            let conn = seed_file_db(dir.path());
            let ctx = test_ctx(conn, dir.path());
            let v = dispatch_curated_search_code(
                &ctx,
                CuratedSearchCodeParams {
                    query: "main".into(),
                    limit: Some(5),
                    symbol: Some("main".into()),
                },
            )
            .await
            .unwrap();
            let code = v["code_chunks"].as_array().expect("code_chunks array");
            assert!(
                !code.is_empty(),
                "fixture must produce at least one ranked hit"
            );
            for c in code {
                assert!(c["strategy"].as_str().unwrap().starts_with("ast_"));
            }
        });
    }

    #[test]
    fn with_rw_errors_when_db_missing() {
        stub_env_test(|| async {
            let dir = tempfile::TempDir::new().unwrap();
            let conn = seed_file_db(dir.path());
            let mut ctx = test_ctx(conn, dir.path());
            ctx.db_path = std::path::PathBuf::from("/nonexistent/brain.db");
            // with_rw is async — awaited directly (no run_sync helper).
            let err = ctx.with_rw(|_c| Ok(())).await;
            assert!(err.is_err()); // never creates the brain file
            assert!(
                !std::path::Path::new("/nonexistent/brain.db").exists(),
                "with_rw must never create the DB file"
            );
        });
    }

    #[test]
    fn with_rw_opens_existing_db_readwrite() {
        stub_env_test(|| async {
            let dir = tempfile::TempDir::new().unwrap();
            let db = dir.path().join("brain.db");
            Connection::open(&db)
                .unwrap()
                .execute_batch("CREATE TABLE t(x);")
                .unwrap();
            let conn = seed_file_db(dir.path());
            let mut ctx = test_ctx(conn, dir.path());
            ctx.db_path = db;
            ctx.with_rw(|c| {
                c.execute("INSERT INTO t VALUES (1)", [])
                    .map_err(|e| anyhow::anyhow!(e))?;
                Ok(())
            })
            .await
            .unwrap();
        });
    }
}

#[cfg(test)]
mod curated_proposals_tests {
    //! hvg Task 4: MCP surface tests for curated_proposals_list +
    //! curated_proposal_decide, dispatched through the shared
    //! `dispatch_tool_call` path (the one code path behind both callers).
    use super::*;
    use crate::chunker::{Chunk, ChunkStrategyTag};
    use crate::db::connection::open_app_db;
    use crate::db::proposals::{
        insert_proposal, NewProposal, NewProposalItem, NewProposalSource, ProposalKind,
        ProposalSourceRole, StoredEvidenceChunk,
    };
    use crate::db::queries::{insert_chunk, upsert_document};

    /// Full-schema, migrated, FILE-backed brain (open_app_db applies every
    /// migration incl. V21 reviewed_by). The RO conn handle and the context's
    /// db_path point at the same file, so `with_rw` materializes against the
    /// seeded state — the RW-fixture variant the write path needs.
    ///
    /// Does NOT set `CURATED_EMBED_STUB` itself (PR #201 review): a raw
    /// `set_var` here leaked the process-wide env into whichever test ran
    /// next and raced the temp_env-serialized tests that unset the var or
    /// use `constant8_short`. The stub is scoped per complete test by
    /// [`with_brain`], under temp_env's shared serialization.
    fn file_ctx() -> (tempfile::TempDir, ToolDispatchContext) {
        let dir = tempfile::TempDir::new().unwrap();
        let db_path = dir.path().join("brain.db");
        let conn = open_app_db(&db_path, None).unwrap();
        let ctx = ToolDispatchContext {
            conn: Arc::new(Mutex::new(conn)),
            profile: EmbedProfile::default(),
            vault_dir: Some(dir.path().to_path_buf()),
            client: "test".into(),
            db_path,
            rw_conn: Arc::new(Mutex::new(None)),
        };
        (dir, ctx)
    }

    /// Run an async test body with the brain paths redirected into `dir`.
    ///
    /// Approving through the review core reads `wiki.deposit_default_tier`
    /// from the resolved config, exactly as every other resolve path does, so
    /// these tests must not resolve the LIVE `~/.brain` (issue #178).
    /// `temp_env` is synchronous (and globally serialized), so the runtime is
    /// built inside the redirected scope rather than via `#[tokio::test]`.
    fn with_brain<F: std::future::Future<Output = ()>>(
        dir: &std::path::Path,
        body: impl FnOnce() -> F,
    ) {
        let brain = dir.to_string_lossy().into_owned();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                // An inherited value would override the redirected dir and
                // make the test non-hermetic (#178).
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
                // Scoped here (not in `file_ctx`) so the stub never leaks
                // process-wide — see the `file_ctx` doc comment above.
                ("CURATED_EMBED_STUB", Some("constant8")),
            ],
            || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("test runtime")
                    .block_on(body());
            },
        );
    }

    fn seed_chunk(conn: &rusqlite::Connection, doc_id: i64) -> i64 {
        let chunk = Chunk {
            text: "evidence".into(),
            start_line: 1,
            end_line: 2,
            symbol_name: None,
            defined_symbol: None,
            strategy: ChunkStrategyTag::Prose,
        };
        insert_chunk(conn, doc_id, &chunk, 0, "tier_fact", "").unwrap()
    }

    /// Seed a pending new_entity proposal with one anchored fact_add item.
    /// Distinct proposed_name + doc per id so sibling seeds never supersede
    /// each other.
    fn seed_pending(conn: &rusqlite::Connection, id: &str) {
        let doc_id = upsert_document(conn, &format!("/vault/documents/{id}.pdf"), "hash").unwrap();
        let chunk_id = seed_chunk(conn, doc_id);
        insert_proposal(
            conn,
            &NewProposal {
                id: id.into(),
                kind: ProposalKind::NewEntity,
                entity_id: None,
                proposed_name: Some(format!("Project {id}")),
                proposed_type: Some("project".into()),
                reasoning: Some("Because.".into()),
                model: "test".into(),
            },
            &[NewProposalItem {
                id: format!("item-{id}"),
                item_type: "fact_add".into(),
                target_id: None,
                payload: serde_json::json!({ "body": "A verified fact.", "tags": [], "confidence": "inferred" }),
                evidence: vec![StoredEvidenceChunk {
                    chunk_id: Some(chunk_id),
                    content_hash: String::new(),
                    quote: "evidence".into(),
                    start_line: Some(1),
                    end_line: Some(2),
                    source_kind: None,
                }],
            }],
            &[NewProposalSource { doc_id, role: ProposalSourceRole::Trigger }],
        )
        .unwrap();
    }

    #[test]
    fn curated_proposals_list_defaults_to_pending_and_handles_fresh_brain() {
        // Redirect brain-path resolution away from the live ~/.brain; the
        // fixture below opens its own database under its own temp dir.
        let env_dir = tempfile::TempDir::new().unwrap();
        with_brain(env_dir.path(), || async move {
            let (_dir, ctx) = file_ctx();
            {
                let mut guard = ctx.conn.lock().unwrap();
                seed_pending(&guard, "prop-list-1");
                seed_pending(&guard, "prop-list-2");
                // An approved proposal must NOT appear under the default filter.
                seed_pending(&guard, "prop-list-3");
                let approved = crate::db::proposals_review::review_approve(
                    &mut guard,
                    "prop-list-3",
                    "tessera",
                );
                assert!(approved.is_ok());
            }
            let v = dispatch_tool_call(&ctx, "curated_proposals_list", serde_json::json!({}))
                .await
                .unwrap();
            let items = v.as_array().expect("top-level array");
            assert_eq!(items.len(), 2, "default filter = pending only");
            for p in items {
                assert!(p["proposal_id"].is_string());
                assert!(p["proposed_name"].is_string());
                assert_eq!(p["kind"], "new_entity");
                assert!(p["item_count"].as_u64().unwrap() >= 1);
                assert!(p["evidence_chunks"].as_u64().unwrap() >= 1);
                assert!(!p["source_docs"].as_array().unwrap().is_empty());
                assert!(p["created_at"].is_i64());
            }

            // Fresh brain (no proposals at all) -> EMPTY ARRAY, not an error.
            let (_dir2, ctx2) = file_ctx();
            let v2 = dispatch_tool_call(&ctx2, "curated_proposals_list", serde_json::json!({}))
                .await
                .unwrap();
            assert!(
                v2.as_array().map(|a| a.is_empty()).unwrap_or(false),
                "fresh brain must list an empty array, got: {v2}"
            );
        });
    }
}

/// Issue #265 review fix: the MCP wiki READ tools must prefix their queries
/// with the SAME scheme-derived string the `ct wisdom match` path uses
/// (spec §Decision, option (a)). `wiki_query_text` is the shared helper both
/// `wiki_search` and `wiki_context` route their query text through.
#[cfg(test)]
mod wiki_query_prefix_tests {
    use super::*;
    use crate::db::connection::open_app_db;
    use tempfile::TempDir;

    /// Full-schema migrated FILE brain (same fixture shape as
    /// `curated_proposals_tests::file_ctx`) — has `llm_wiki_meta` and the V27
    /// `embed_scheme` column.
    fn file_ctx() -> (TempDir, ToolDispatchContext) {
        let dir = TempDir::new().unwrap();
        let db_path = dir.path().join("brain.db");
        let conn = open_app_db(&db_path, None).unwrap();
        let ctx = ToolDispatchContext {
            conn: Arc::new(Mutex::new(conn)),
            profile: EmbedProfile::default(),
            vault_dir: Some(dir.path().to_path_buf()),
            client: "test".into(),
            db_path,
            rw_conn: Arc::new(Mutex::new(None)),
        };
        (dir, ctx)
    }

    fn set_active_scheme(conn: &Connection, value: &str) {
        conn.execute(
            "INSERT INTO llm_wiki_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![crate::embed_scheme::ACTIVE_SCHEME_META_KEY, value],
        )
        .unwrap();
    }

    #[tokio::test]
    async fn wiki_query_text_is_raw_by_default() {
        let (_dir, ctx) = file_ctx();
        let text = wiki_query_text(&ctx.conn, "vault documents")
            .await
            .unwrap()
            .0;
        assert_eq!(text, "vault documents");
    }

    #[tokio::test]
    async fn wiki_query_text_is_prefixed_under_active_instr1() {
        let (_dir, ctx) = file_ctx();
        set_active_scheme(&lock_conn(&ctx.conn).unwrap(), "instr1");
        let text = wiki_query_text(&ctx.conn, "vault documents")
            .await
            .unwrap()
            .0;
        assert_eq!(
            text,
            format!(
                "{}vault documents",
                crate::embed_scheme::QUERY_INSTRUCTION_PREFIX
            ),
            "wiki READ queries must carry the SAME byte-exact prefix as the gate"
        );
        // And it is exactly `query_text_for_scheme`'s output — one helper, no
        // per-site format!.
        assert_eq!(
            text,
            crate::embed_scheme::query_text_for_scheme(
                "vault documents",
                crate::embed_scheme::Scheme::Instr1
            )
        );
    }

    #[tokio::test]
    async fn wiki_query_text_never_truncates_the_query() {
        // wiki_search/wiki_context embedded `p.query` verbatim before #265;
        // the scheme change adds only the prefix. The `ct wisdom match`
        // 2000-char budget must not leak onto these MCP surfaces.
        let (_dir, ctx) = file_ctx();
        let long = "é".repeat(crate::wisdom_match::MAX_TEXT_CHARS + 5);
        let raw = wiki_query_text(&ctx.conn, &long).await.unwrap().0;
        assert_eq!(raw, long, "raw scheme embeds the query verbatim");
        set_active_scheme(&lock_conn(&ctx.conn).unwrap(), "instr1");
        let text = wiki_query_text(&ctx.conn, &long).await.unwrap().0;
        assert_eq!(
            text.strip_prefix(crate::embed_scheme::QUERY_INSTRUCTION_PREFIX),
            Some(long.as_str()),
            "instr1 adds the prefix and nothing else"
        );
    }

    #[tokio::test]
    async fn wiki_query_text_unknown_scheme_fails_closed() {
        let (_dir, ctx) = file_ctx();
        set_active_scheme(&lock_conn(&ctx.conn).unwrap(), "bogus-scheme");
        let err = wiki_query_text(&ctx.conn, "q").await.unwrap_err();
        assert!(
            err.to_string().contains("bogus-scheme"),
            "error should name the scheme: {err}"
        );
    }
}

/// S8d (spec §5.8): the app recall chunk twin gates factless deposits.
#[cfg(test)]
mod recall_deposit_gate_tests {
    use super::*;
    use crate::db::connection::open_in_memory;

    /// One indexed document with one chunk (given strategy) and one 2-D embedding.
    fn seed_doc_with_chunk(
        conn: &rusqlite::Connection,
        path: &str,
        text: &str,
        strategy: &str,
    ) -> i64 {
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status) VALUES (?1, ?2, 'user_doc', 'indexed')",
            [path, &format!("h-{}", text.len())],
        )
        .expect("insert doc");
        let doc_id: i64 = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line, strategy) \
                 VALUES (?1, ?2, 0, 1, 1, ?3)",
            rusqlite::params![doc_id, text, strategy],
        )
        .expect("insert chunk");
        let chunk_id: i64 = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO embeddings (chunk_id, vector) VALUES (?1, ?2)",
            rusqlite::params![
                chunk_id,
                [1.0_f32, 0.0]
                    .into_iter()
                    .flat_map(|f| f.to_le_bytes())
                    .collect::<Vec<u8>>()
            ],
        )
        .expect("insert embedding");
        doc_id
    }

    /// Live librarian evidence for `doc_id`, matching `wisdom_deposit_status`'s
    /// join (`ps.doc_id = d.id`, entry `deleted_at IS NULL`).
    fn seed_live_evidence(conn: &rusqlite::Connection, doc_id: i64) {
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, entity_id, proposed_name, proposed_type, \
                 reasoning, model, status, created_at) \
                 VALUES (?1, 'new_entity', NULL, 'P', NULL, NULL, 'fixture-model', 'pending', 1)",
            ["prop-s8d"],
        )
        .expect("insert proposal");
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, created_at, updated_at) \
                 VALUES ('fact-s8d', 'ent-s8d', 't', 'b', 1, 1)",
            [],
        )
        .expect("insert entry");
        conn.execute(
            "INSERT INTO librarian_evidence (entry_id, proposal_id, evidence_json, created_at) \
                 VALUES ('fact-s8d', 'prop-s8d', '{\"evidence\":[]}', 1)",
            [],
        )
        .expect("insert evidence");
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role) \
                 VALUES ('prop-s8d', ?1, 'evidence')",
            [doc_id],
        )
        .expect("insert proposal source");
    }

    /// Run the twin recall SQL (base + AST filter) and return the doc paths.
    fn twin_sql_paths(conn: &rusqlite::Connection) -> anyhow::Result<Vec<String>> {
        crate::register_ct_functions(conn);
        let sql = format!(
            "{}{RECALL_CHUNKS_AST_FILTER}",
            recall_chunks_sql_base(conn)?
        );
        let mut stmt = conn.prepare(&sql).expect("prepare twin sql");
        let mut rows = stmt.query([]).expect("query twin sql");
        let mut paths = Vec::new();
        while let Some(row) = rows.next().expect("row") {
            let p: String = row.get(3).expect("path col");
            paths.push(p);
        }
        Ok(paths)
    }

    #[test]
    fn recall_twin_gates_factless_ast_deposit_and_shows_ordinary() {
        let conn = open_in_memory().expect("db");
        seed_doc_with_chunk(&conn, "wiki/page.rs", "fn wiki_fn() {}", "ast_symbol_rust");
        let doc_id = seed_doc_with_chunk(
            &conn,
            "immutable-source-files/agents/patch.rs",
            "fn deposited() {}",
            "ast_symbol_rust",
        );

        let paths = twin_sql_paths(&conn).expect("twin sql");
        assert!(
            !paths
                .iter()
                .any(|p| p.contains("immutable-source-files/agents/")),
            "factless deposit must be hidden from the recall twin, got {paths:?}"
        );
        assert!(
            paths.iter().any(|p| p == "wiki/page.rs"),
            "ordinary document must stay visible, got {paths:?}"
        );

        seed_live_evidence(&conn, doc_id);
        let paths = twin_sql_paths(&conn).expect("twin sql");
        assert!(
            paths
                .iter()
                .any(|p| p == "immutable-source-files/agents/patch.rs"),
            "deposit with live evidence must stay visible, got {paths:?}"
        );
    }

    #[test]
    fn recall_twin_hides_deposit_whose_facts_are_all_archived() {
        let conn = open_in_memory().expect("db");
        seed_doc_with_chunk(&conn, "wiki/page.rs", "fn wiki_fn() {}", "ast_symbol_rust");
        let doc_id = seed_doc_with_chunk(
            &conn,
            "immutable-source-files/agents/patch.rs",
            "fn deposited() {}",
            "ast_symbol_rust",
        );
        seed_live_evidence(&conn, doc_id);
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at = 2 WHERE id = 'fact-s8d'",
            [],
        )
        .expect("archive fact");

        let paths = twin_sql_paths(&conn).expect("twin sql");
        assert!(
            !paths
                .iter()
                .any(|p| p.contains("immutable-source-files/agents/")),
            "deposit whose only facts are archived must be hidden, got {paths:?}"
        );
        assert!(
            paths.iter().any(|p| p == "wiki/page.rs"),
            "ordinary document must stay visible, got {paths:?}"
        );
    }
}

/// Issue #440: the two read-only tools over a file brain, served from a
/// READ-ONLY connection as the MCP server does.
#[cfg(test)]
mod digest_read_tests {
    use super::*;
    use crate::db::connection::open_app_db;
    use serde_json::json;
    use tempfile::TempDir;

    /// A migrated brain with `config`, one waiting correction and one log row,
    /// then `sql`.
    fn brain(config: &str, sql: &str) -> (TempDir, ToolDispatchContext) {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("config.json"), config).unwrap();
        let db_path = dir.path().join("brain.db");
        let rw = open_app_db(&db_path, None).unwrap();
        rw.execute_batch(
            "INSERT INTO llm_wiki_entries
                (id, entity_id, title, body, source_type, created_at, updated_at)
             VALUES ('fact_t', 'ent', 'Port', 'old', 'user_confirmed', 1, 1);
             INSERT INTO documents (id, path, hash, tier) VALUES (900, '/v/r.md', 'h', 'user_doc');
             INSERT INTO curated_proposals (id, kind, model, status, reasoning, created_at)
             VALUES ('prop_r', 'update_entity', 'precedence-rules', 'pending',
                     'route/human_target: r', 1);
             INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES ('prop_r', 900, 'trigger');
             INSERT INTO deposit_attribution
                (document_path, speaker, kind, source, deposited_at)
             VALUES ('/v/r.md', 'kurt', 'verbatim', 'discord:1', 'now');
             INSERT INTO curated_proposal_items (id, proposal_id, item_type, target_id, payload)
             VALUES ('item_r', 'prop_r', 'fact_update', 'fact_t', '{\"body\":\"9090\"}');
             INSERT INTO contradiction_log
                (id, created_at, verdict, reason, detector, target_id, incoming_id)
             VALUES ('clog_a', 10, 'retire', 'r', 'synthesis', 'fact_t', 'i');",
        )
        .unwrap();
        rw.execute_batch(sql).unwrap();
        drop(rw);
        let conn =
            Connection::open_with_flags(&db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .unwrap();
        let ctx = ToolDispatchContext {
            conn: Arc::new(Mutex::new(conn)),
            profile: EmbedProfile::default(),
            vault_dir: Some(dir.path().to_path_buf()),
            client: "test".into(),
            db_path,
            rw_conn: Arc::new(Mutex::new(None)),
        };
        (dir, ctx)
    }

    fn audit_rows(ctx: &ToolDispatchContext) -> i64 {
        ctx.conn
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM curated_agent_log", [], |r| r.get(0))
            .unwrap()
    }

    async fn refused(ctx: &ToolDispatchContext, tool: &str, params: Value) -> Value {
        let err = dispatch_tool_call(ctx, tool, params).await.unwrap_err();
        // Issue #444 (T4 r1 m3): EVERY refusal must stay typed through the
        // chain, not just schema_too_old — a future re-wrap to
        // `anyhow!("...: {e}")` would silently regress the wire back to
        // internal_error (-32603).
        assert!(
            err.downcast_ref::<CallerRefusal>().is_some(),
            "refusal must stay typed (CallerRefusal) for the -32602 mapping: {err}"
        );
        serde_json::from_str(&err.to_string()).expect("refusal is the JSON error object")
    }

    /// Scoped-env wrapper for this module: config resolution honors
    /// `CURATED_BRAIN_CONFIG`/`CURATED_BRAIN_DB`
    /// (`retrieval::brain_paths_for`), so an inherited value would override
    /// the temp brain's config.json and make these reads non-hermetic (PR
    /// #443 bot review). `temp_env` is synchronous (and globally
    /// serialized), so the runtime is built inside the redirected scope
    /// rather than via `#[tokio::test]` — the [`with_brain`] pattern.
    fn with_digest_brain<F: std::future::Future<Output = ()>>(body: impl FnOnce() -> F) {
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("test runtime")
                    .block_on(body());
            },
        );
    }

    const OLD: &str = "DROP TABLE contradiction_log";
    const FLAG: &str = r#"{"contradiction":{"mode":"flag_unsigned"}}"#;

    #[test]
    fn successful_reads_return_rows_and_write_one_audit_row_each() {
        let (_dir, ctx) = brain("{}", "");
        with_digest_brain(|| async {
            let report = dispatch_tool_call(&ctx, "curated_contradictions", json!({}))
                .await
                .unwrap();
            assert_eq!(report[0]["id"], "clog_a");
            assert_eq!(audit_rows(&ctx), 1);
            let list = dispatch_tool_call(&ctx, "curated_signature_list", json!({}))
                .await
                .unwrap();
            assert_eq!(list[0]["proposal_id"], "prop_r");
            assert_eq!(audit_rows(&ctx), 2);
        });
    }

    #[test]
    fn bad_params_and_cursors_are_refused_without_audit() {
        let (_dir, ctx) = brain("{}", "");
        with_digest_brain(|| async {
            for (params, code) in [
                (json!({ "before_ms": 10 }), "invalid_params"),
                (json!({ "before_id": "clog_a" }), "invalid_params"),
                (json!({ "limit": 0 }), "invalid_params"),
                // T4 r1 m3: a negative limit deserializes (i64) and is caught
                // by the shared validation, not by serde.
                (json!({ "limit": -1 }), "invalid_params"),
                (
                    json!({ "before_id": "nope", "before_ms": 10 }),
                    "unknown_cursor",
                ),
                (
                    json!({ "before_id": "clog_a", "before_ms": 11 }),
                    "unknown_cursor",
                ),
            ] {
                let got = refused(&ctx, "curated_contradictions", params.clone()).await;
                assert_eq!(got["error"], code, "{params}");
            }
            assert_eq!(audit_rows(&ctx), 0);
        });
    }

    #[test]
    fn old_brain_refuses_the_report_and_serves_signatures_in_auto_mode() {
        let (_dir, ctx) = brain("{}", OLD);
        with_digest_brain(|| async {
            let got = refused(&ctx, "curated_contradictions", json!({})).await;
            assert_eq!(got["error"], "schema_too_old");
            assert_eq!(
                got["hint"],
                crate::db::contradiction_read::CONTRADICTION_LOG_HINT
            );
            assert_eq!(audit_rows(&ctx), 0);
            dispatch_tool_call(&ctx, "curated_signature_list", json!({}))
                .await
                .unwrap();
            assert_eq!(audit_rows(&ctx), 1);
        });
    }

    #[test]
    fn old_brain_in_flag_mode_refuses_signatures() {
        let (_dir, ctx) = brain(FLAG, OLD);
        with_digest_brain(|| async {
            let got = refused(&ctx, "curated_signature_list", json!({})).await;
            assert_eq!(got["error"], "schema_too_old");
            assert_eq!(audit_rows(&ctx), 0);
        });
    }

    /// Issue #444 RED pin: a caller refusal must survive dispatch as a TYPED
    /// error (downcast-able), not a flattened string, so the JSON-RPC surfaces
    /// can emit invalid_params (-32602) instead of internal_error (-32603).
    #[test]
    fn caller_refusals_downcast_through_the_dispatch_error_chain() {
        let (_dir, ctx) = brain(FLAG, OLD);
        with_digest_brain(|| async {
            let err = dispatch_tool_call(&ctx, "curated_signature_list", json!({}))
                .await
                .unwrap_err();
            let refusal = err
                .downcast_ref::<CallerRefusal>()
                .expect("refusal must stay typed through the dispatch error chain");
            let got: Value = serde_json::from_str(refusal.body())
                .expect("refusal body stays the JSON error object");
            assert_eq!(got["error"], "schema_too_old");
            assert_eq!(
                got["hint"],
                crate::db::contradiction_read::CONTRADICTION_LOG_HINT
            );
            assert_eq!(refusal.code(), "schema_too_old");
        });
    }

    /// Issue #444 negative control: a genuine read FAILURE is a server fault
    /// even when its text matches a hint arm ("database is locked") — it must
    /// NOT downcast to CallerRefusal, so wrappers keep internal_error (-32603).
    #[test]
    fn genuine_read_failures_stay_server_errors_not_caller_refusals() {
        let failed = read_error(crate::db::contradiction_read::ReadError::Failed(
            anyhow::anyhow!("database is locked"),
        ));
        assert!(
            failed.downcast_ref::<CallerRefusal>().is_none(),
            "a Failed read must not classify as a caller refusal"
        );
    }

    /// T4 r1 m4 / delta r3 m1+m5 (#444 r2): the hint layer's own contract —
    /// a structured error object stays parseable JSON with any matched
    /// hint-arm guidance folded INTO its `hint` value (never appended), a
    /// free-text failure carries the same object shape the CLI prints, and a
    /// no-arm failure passes through byte-identical. Since #444, caller
    /// REFUSALS bypass this layer on the MCP surface (typed -> invalid_params,
    /// pinned by `error_mapping_tests` + the typed `refused()` helper), so
    /// the refusal half here pins the hint layer's pass-through property, not
    /// the production MCP wire; the `read_failed` half is still the live wire.
    #[test]
    fn mcp_wire_shape_is_the_json_error_object_through_the_hint_layer() {
        let (_dir, ctx) = brain(FLAG, OLD);
        with_digest_brain(|| async {
            let err = dispatch_tool_call(&ctx, "curated_signature_list", json!({}))
                .await
                .unwrap_err();
            let hinted = crate::retrieval::mcp_error_hint(&err);
            let parsed: Value = serde_json::from_str(&hinted).expect(
                "the hint layer keeps a structured refusal parseable JSON (pass-through property; \
                 production MCP maps refusals typed — see mcp_server::error_mapping_tests)",
            );
            assert_eq!(parsed["error"], "schema_too_old");
            assert_eq!(
                hinted,
                err.to_string(),
                "no arm matches a refusal: byte-identical"
            );
            // The likeliest REAL failure (T4 delta r2 M1): a locked-DB chain
            // matches mcp_error_hint's "database is locked" arm — the object
            // must stay parseable with the guidance folded into its hint.
            let failed = read_error(crate::db::contradiction_read::ReadError::Failed(
                anyhow::anyhow!("could not read rows: database is locked"),
            ));
            let hinted = crate::retrieval::mcp_error_hint(&failed);
            let parsed: Value = serde_json::from_str(&hinted).expect(
                "a locked-DB failure must stay the JSON error object through the hint layer",
            );
            assert_eq!(parsed["error"], "read_failed");
            assert!(
                parsed["hint"]
                    .as_str()
                    .unwrap()
                    .contains("Another process may be writing"),
                "lock guidance folded into the object's hint: {parsed}"
            );
            assert!(!hinted.contains("\n\nHint:"));
            // A free-text failure carries the same object shape as the CLI,
            // byte-identical (no arm matches "boom").
            let failed = read_error(crate::db::contradiction_read::ReadError::Failed(
                anyhow::anyhow!("boom"),
            ));
            let parsed: Value = serde_json::from_str(&crate::retrieval::mcp_error_hint(&failed))
                .expect("the MCP failure text must be the JSON error object");
            assert_eq!(parsed["error"], "read_failed");
            assert!(parsed["hint"].as_str().unwrap().contains("boom"));
            assert_eq!(
                crate::retrieval::mcp_error_hint(&failed),
                failed.to_string(),
                "no arm matches \"boom\": byte-identical"
            );
        });
    }

    #[test]
    fn confirmations_off_on_an_old_brain_lists_nothing() {
        let config = r#"{"confirmations":{"enabled":false},
                         "contradiction":{"mode":"flag_unsigned"}}"#;
        let (_dir, ctx) = brain(config, OLD);
        with_digest_brain(|| async {
            let got = dispatch_tool_call(&ctx, "curated_signature_list", json!({}))
                .await
                .unwrap();
            assert_eq!(got, json!([]));
        });
    }

    #[test]
    fn signature_list_failure_propagates_without_audit() {
        let (_dir, ctx) = brain("{}", "DROP TABLE deposit_attribution");
        with_digest_brain(|| async {
            dispatch_tool_call(&ctx, "curated_signature_list", json!({}))
                .await
                .unwrap_err();
            assert_eq!(audit_rows(&ctx), 0);
        });
    }
}
