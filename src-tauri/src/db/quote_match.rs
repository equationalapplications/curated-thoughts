//! Shared quote matcher (#410, spec §3.2 step 1).
//!
//! One implementation for the two consumers that resolve a minted evidence
//! `quote` against the current chunks:
//!
//! - the verdict path — `crate::db::commit::evidence_has_live_chunk`, the
//!   grounding contract behind the reconcile sweep, the commit gate, regrade
//!   and repair;
//! - the re-anchor path — `crate::db::evidence_reanchor::re_anchor`
//!   (`ct evidence re-anchor`), which rewrites dead anchors.
//!
//! Moved verbatim from `evidence_reanchor.rs` (match tiers, normalization,
//! the chunk index, the drift gate); see `evidence_reanchor.rs` module docs
//! for the matching rules and their adjudication history.

use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

use crate::db::chunk_hash::compute_chunk_hash;
/// One current chunk a quote matched.
#[derive(Debug, Clone)]
pub(crate) struct MatchedChunk {
    pub(crate) chunk_id: i64,
    pub(crate) content_hash: String,
    pub(crate) start_line: i64,
    pub(crate) end_line: i64,
    pub(crate) tier: MatchTier,
}

/// Which tier resolved a quote (#410 spec §3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MatchTier {
    /// Tier 1: the full normalized quote sits inside one chunk; the anchor is
    /// the containing chunk's own span.
    FullQuote,
    /// Tier 2: only the ≥60-char normalized prefix matched — the quote
    /// straddles a chunk seam, and the anchor is the prefix chunk.
    Prefix,
}

pub(crate) enum QuoteMatch {
    None,
    Ambiguous,
    HashMismatch,
    One(MatchedChunk),
}

/// Normalized text for quote matching: lowercase, every non-alphanumeric run
/// collapsed to a single space, trimmed. Line wrapping and punctuation
/// spacing change across re-chunks; the normalized form is the stable surface.
pub(crate) fn normalize_for_match(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pending_space = false;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.extend(ch.to_lowercase());
        } else {
            pending_space = true;
        }
    }
    out
}

/// Minimum normalized-prefix length for a quote match (handoff 2026-11-10:
/// measured 32/40 recovery on sampled doomed entries at this length).
pub(crate) const MATCH_PREFIX_CHARS: usize = 60;
/// Suffix length for the prefix+suffix agreement strong case.
pub(crate) const MATCH_SUFFIX_CHARS: usize = 60;

pub(crate) fn normalized_prefix(qn: &str) -> String {
    qn.chars().take(MATCH_PREFIX_CHARS).collect()
}

/// `None` when the normalized quote is too short for a suffix to add signal.
pub(crate) fn normalized_suffix(qn: &str) -> Option<String> {
    let count = qn.chars().count();
    if count > MATCH_PREFIX_CHARS + MATCH_SUFFIX_CHARS {
        Some(qn.chars().skip(count - MATCH_SUFFIX_CHARS).collect())
    } else {
        None
    }
}

/// In-memory index of the current chunks, built ONCE per pass (the matcher is
/// normalized-text search — not expressible as a SQL `instr` against raw
/// text), so each dead item consults memory, not the DB.
pub(crate) struct ChunkIndex {
    pub(crate) rows: Vec<ChunkIndexRow>,
}

pub(crate) struct ChunkIndexRow {
    pub(crate) id: i64,
    pub(crate) doc_id: i64,
    pub(crate) stored_hash: String,
    /// Normalized chunk text, PADDED with a space on each side — searches use
    /// the same padding so a needle can never match mid-word ("art" cannot
    /// match "start"; Opus tier review).
    pub(crate) norm: String,
}

pub(crate) fn load_chunk_index(conn: &Connection) -> rusqlite::Result<ChunkIndex> {
    // Memory note (T3 m8): this keeps the NORMALIZED TEXT of every chunk in
    // RAM for the whole pass, and matching cost is dead_items × chunks —
    // fine at the current brain size (~413 docs), but a brain an order of
    // magnitude larger needs a bounded/LRU index or a SQL-side candidate
    // prefilter before calling re_anchor on it.
    let mut stmt = conn.prepare(
        "SELECT c.id, c.doc_id, c.chunk_text, c.content_hash
           FROM chunks c
           JOIN documents d ON d.id = c.doc_id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(index_from_rows(rows))
}

/// Build the normalized index from `(id, doc_id, chunk_text, content_hash)`.
fn index_from_rows(rows: Vec<(i64, i64, String, String)>) -> ChunkIndex {
    ChunkIndex {
        rows: rows
            .into_iter()
            .map(|(id, doc_id, text, stored_hash)| ChunkIndexRow {
                id,
                doc_id,
                stored_hash,
                norm: format!(" {} ", normalize_for_match(&text)),
            })
            .collect(),
    }
}

/// The chunk index for the given documents only — the verdict path's quote
/// fallback loads it per call, so its cost is bounded by the entry's own
/// documents, not the whole brain.
pub(crate) fn load_chunk_index_for_docs(
    conn: &Connection,
    doc_ids: &[i64],
) -> rusqlite::Result<ChunkIndex> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.doc_id, c.chunk_text, c.content_hash
           FROM chunks c
           JOIN documents d ON d.id = c.doc_id
          WHERE c.doc_id = ?1",
    )?;
    let mut rows = Vec::new();
    for doc_id in doc_ids {
        let part = stmt
            .query_map([doc_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.extend(part);
    }
    Ok(index_from_rows(rows))
}

/// Raw chunk text + path + position for the drift guard — fetched only for
/// the few textual candidates of one item, not the whole index.
pub(crate) fn chunk_hash_inputs(
    conn: &Connection,
    id: i64,
) -> rusqlite::Result<Option<(String, i64, String)>> {
    let mut stmt = conn.prepare(
        "SELECT c.chunk_text, c.position, d.path
           FROM chunks c
           JOIN documents d ON d.id = c.doc_id
          WHERE c.id = ?1",
    )?;
    stmt.query_row([id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?,
        ))
    })
    .optional()
}

/// Match `quote` against the current chunks in two tiers (spec §3, both Kurt
/// adjudications harmonized):
///
/// - **Tier 1 — full-quote containment (any length).** The FULL normalized
///   quote inside exactly one chunk anchors (round-1 ruling: verbatim
///   containment of the whole quote is real provenance, never a guess);
///   contained in several chunks → ambiguous (the suffix adds nothing there).
/// - **Tier 2 — ≥60-char normalized prefix**, for long quotes that no longer
///   fit any chunk, narrowed by the normalized SUFFIX when several chunks
///   share the prefix.
///
/// Uniqueness counts ALL textual candidates BEFORE the drift gate — a drifted
/// sibling makes the match ambiguous, never silently anchorable. The
/// surviving candidate's stored hash must equal the recomputed hash
/// (chunker-drift guard); the anchor carries the RECOMPUTED hash, never the
/// row's stored value.
pub(crate) fn match_quote_prefix(
    conn: &Connection,
    index: &ChunkIndex,
    quote: &str,
    scope: &DocScope,
) -> rusqlite::Result<QuoteMatch> {
    let qn = normalize_for_match(quote);
    if qn.is_empty() {
        return Ok(QuoteMatch::None);
    }

    // Word-boundary padding (Opus tier review): search `" {qn} "` inside the
    // padded chunk norms so a quote can never match mid-word.
    let padded_qn = format!(" {} ", qn);

    // Tier 1: full normalized quote in exactly one chunk — any length.
    let mut full: Vec<&ChunkIndexRow> = index
        .rows
        .iter()
        .filter(|r| scope.admits(r.doc_id) && r.norm.contains(padded_qn.as_str()))
        .collect();
    if full.len() == 1 {
        return drift_checked(conn, full.remove(0), MatchTier::FullQuote);
    }
    if full.len() > 1 {
        // Every full-match also contains any prefix/suffix of the quote, so
        // the prefix tier can never separate them — refuse now.
        return Ok(QuoteMatch::Ambiguous);
    }

    // Tier 2: >=60-char normalized prefix, suffix-narrowed. REQUIRES the
    // normalized quote to reach 60 chars (spec §3): a shorter quote is
    // tier-1 territory only — a short UNPADDED substring match is exactly
    // the fabricated-provenance case (Opus M2: "art" inside "starts").
    //
    // Word boundaries (T3 m1): the prefix must START on a word boundary
    // (chunk norms are space-padded at both ends, so ` {prefix}` also works
    // when the prefix reaches the chunk's very start); its right end is cut
    // mid-word by design and stays unpadded. Symmetrically the suffix must
    // END on a word boundary (`{suffix} `); its left edge stays unpadded.
    if qn.chars().count() < MATCH_PREFIX_CHARS {
        return Ok(QuoteMatch::None);
    }
    let prefix = normalized_prefix(&qn);
    let suffix = normalized_suffix(&qn);
    let padded_prefix = format!(" {}", prefix);

    // Textual candidates by normalized prefix (distinct chunk ids).
    let mut candidates: Vec<&ChunkIndexRow> = Vec::new();
    for row in &index.rows {
        if scope.admits(row.doc_id)
            && row.norm.contains(padded_prefix.as_str())
            && !candidates.iter().any(|c| c.id == row.id)
        {
            candidates.push(row);
        }
    }
    if candidates.is_empty() {
        return Ok(QuoteMatch::None);
    }

    // Uniqueness FIRST (drifted siblings count), then the drift gate on the
    // single survivor only.
    let survivor: &ChunkIndexRow = if candidates.len() == 1 {
        candidates[0]
    } else {
        match &suffix {
            Some(suffix) => {
                let padded_suffix = format!("{} ", suffix);
                let narrowed: Vec<&ChunkIndexRow> = candidates
                    .iter()
                    .copied()
                    .filter(|r| r.norm.contains(padded_suffix.as_str()))
                    .collect();
                if narrowed.len() == 1 {
                    narrowed[0]
                } else {
                    return Ok(QuoteMatch::Ambiguous);
                }
            }
            None => return Ok(QuoteMatch::Ambiguous),
        }
    };
    drift_checked(conn, survivor, MatchTier::Prefix)
}

/// The drift gate on a single surviving candidate: the stored hash must
/// reproduce from the chunk's CURRENT text + path + position; the anchor
/// carries the recomputed hash.
pub(crate) fn drift_checked(
    conn: &Connection,
    row: &ChunkIndexRow,
    tier: MatchTier,
) -> rusqlite::Result<QuoteMatch> {
    let Some((text, position, path)) = chunk_hash_inputs(conn, row.id)? else {
        return Ok(QuoteMatch::None);
    };
    let recomputed = compute_chunk_hash(&text, &path, position as usize);
    if recomputed != row.stored_hash {
        return Ok(QuoteMatch::HashMismatch);
    }
    let mut stmt = conn.prepare("SELECT start_line, end_line FROM chunks WHERE id = ?1")?;
    let (start_line, end_line) =
        stmt.query_row([row.id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
    Ok(QuoteMatch::One(MatchedChunk {
        chunk_id: row.id,
        content_hash: recomputed,
        start_line,
        end_line,
        tier,
    }))
}

/// The documents an evidence blob's QUOTE may resolve in (#410, spec §3.2/§3.4
/// as amended by the owner ruling 2026-12-12). The hash probes are GLOBAL for
/// every blob (spec §3.1 as amended); this scope confines only the
/// quote-fallback search space and the re-anchor quote match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DocScope {
    /// The blob names no proposal with recorded source documents. The
    /// verdict path runs no quote fallback (global quote resolution is
    /// rejected, spec §7), and the re-anchor match is unconfined (today's
    /// behavior for unlinked rows).
    Global,
    /// The `curated_proposal_sources.doc_id` set of the blob's proposal.
    Docs(Vec<i64>),
}

impl DocScope {
    /// True when a chunk of `doc_id` is inside the scope.
    pub(crate) fn admits(&self, doc_id: i64) -> bool {
        match self {
            DocScope::Global => true,
            DocScope::Docs(ids) => ids.contains(&doc_id),
        }
    }
}

/// Derive the scope from the blob's top-level `proposal_id` key (the same
/// value `librarian_evidence.proposal_id` carries — both are written by
/// `evidence_json_with_hashes`).
pub(crate) fn doc_scope_for(conn: &Connection, evidence: &Value) -> rusqlite::Result<DocScope> {
    let Some(proposal_id) = evidence
        .get("proposal_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    else {
        return Ok(DocScope::Global);
    };
    let mut stmt = conn.prepare(
        "SELECT doc_id FROM curated_proposal_sources WHERE proposal_id = ?1 ORDER BY doc_id",
    )?;
    let ids = stmt
        .query_map([proposal_id], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(if ids.is_empty() {
        DocScope::Global
    } else {
        DocScope::Docs(ids)
    })
}
