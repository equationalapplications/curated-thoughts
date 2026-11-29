//! Semantic retrieval over chunked vault notes: cosine similarity versus every stored embedding.
//!
//! For large vaults, **[`semantic_search`]** and document-centroid paths in **[`related_chunks`]**
//! scan all indexed vectors (cosine in application code). That is simple and exact but **O(#chunks)**
//! per query. If profiling shows regressions (see `semantic_search_profile` binary), typical
//! upgrades are: **sqlite-vec** / **sqlite-vss** (SQLite loadable ANN), **[USearch](https://github.com/unum-cloud/usearch)** in-process,
//! or an external vector DB—after validating dimensionality matches the active embedder.

use anyhow::Result;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};

const VECTOR_CACHE_CAPACITY_PER_ENTITY: usize = 500;
const VECTOR_CACHE_CAPACITY_ENTITY_IDS: usize = 64;

struct EntityVectorCache {
    order: VecDeque<i64>,
    vectors: HashMap<i64, Arc<[f32]>>,
}

impl EntityVectorCache {
    fn new() -> Self {
        Self {
            order: VecDeque::new(),
            vectors: HashMap::new(),
        }
    }

    fn get(&mut self, chunk_id: i64) -> Option<Arc<[f32]>> {
        self.vectors.get(&chunk_id).cloned()
    }

    fn insert(&mut self, chunk_id: i64, vector: Arc<[f32]>) {
        if self.vectors.contains_key(&chunk_id) {
            return;
        }
        self.order.push_back(chunk_id);
        self.vectors.insert(chunk_id, vector);
        while self.order.len() > VECTOR_CACHE_CAPACITY_PER_ENTITY {
            if let Some(old_id) = self.order.pop_front() {
                self.vectors.remove(&old_id);
            }
        }
    }
}

struct EntityVectorCacheStore {
    order: VecDeque<String>,
    entities: HashMap<String, EntityVectorCache>,
}

impl EntityVectorCacheStore {
    fn new() -> Self {
        Self {
            order: VecDeque::new(),
            entities: HashMap::new(),
        }
    }

    fn get(&mut self, entity_id: &str, chunk_id: i64) -> Option<Arc<[f32]>> {
        self.entities.get_mut(entity_id)?.get(chunk_id)
    }

    fn insert(&mut self, entity_id: &str, chunk_id: i64, vector: Arc<[f32]>) {
        if let Some(entity_cache) = self.entities.get_mut(entity_id) {
            entity_cache.insert(chunk_id, vector);
            self.order.retain(|id| id.as_str() != entity_id);
            self.order.push_back(entity_id.to_string());
            return;
        }

        if self.entities.len() >= VECTOR_CACHE_CAPACITY_ENTITY_IDS {
            if let Some(old_entity_id) = self.order.pop_front() {
                self.entities.remove(&old_entity_id);
            }
        }

        self.order.push_back(entity_id.to_string());
        let mut entity_cache = EntityVectorCache::new();
        entity_cache.insert(chunk_id, vector);
        self.entities.insert(entity_id.to_string(), entity_cache);
    }
}

static VECTOR_CACHE: OnceLock<Mutex<EntityVectorCacheStore>> = OnceLock::new();

fn acquire_cache_lock() -> std::sync::MutexGuard<'static, EntityVectorCacheStore> {
    let cache = VECTOR_CACHE.get_or_init(|| Mutex::new(EntityVectorCacheStore::new()));
    cache.lock().unwrap_or_else(|e| e.into_inner())
}

fn get_or_insert_cached_embedding(entity_id: &str, chunk_id: i64, bytes: &[u8]) -> Arc<[f32]> {
    let mut cache = acquire_cache_lock();
    if let Some(cached) = cache.get(entity_id, chunk_id) {
        return cached;
    }
    let decoded: Arc<[f32]> = bytes_to_f32(bytes).into();
    cache.insert(entity_id, chunk_id, Arc::clone(&decoded));
    decoded
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SearchResult {
    pub doc_path: String,
    pub chunk_text: String,
    pub chunk_position: i64,
    pub score: f32,
    pub start_line: i64,
    pub end_line: i64,
    pub symbol_name: Option<String>,
    pub strategy: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structural: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rel_type: Option<String>,
    /// Tier label from `chunks.entity_id`: `tier_fact`, `tier_wisdom`, or `tier_working`.
    /// Authoritative source for frontend tier styling/weighting — avoids path heuristics.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<String>,
}

pub fn bytes_to_f32(bytes: &[u8]) -> Vec<f32> {
    let (chunks, _) = bytes.as_chunks::<4>();
    chunks.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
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

/// The shared deposit-lane eligibility gate (spec §5.8, Q-D5): exclude a
/// chunk when its document is in the deposit lane AND has no live librarian
/// evidence. Ordinary documents are untouched.
///
/// Derivation (never a third path-match rule, issue #378 class): the
/// deposit-lane test is the `tier_backfill.rs` `deposit_path_predicate`
/// two-shape SQL form, which mirrors `vault::safe_path::is_deposit_path`
/// (prefix-start OR `/<prefix>` segment, backslash-normalized). The prefix
/// literal below is `AGENTS_DEPOSIT_PREFIX`; `deposit_gate_matches_safe_path`
/// pins that derivation. "Live evidence" is the `wisdom_deposit_status`
/// evidence join: `ps.doc_id = d.id` with the fact entry not archived
/// (`e.deleted_at IS NULL`) — the evidence-join predicate wins per Q-D5; the
/// `synth_hash`/`synth_at` watermark option is rejected.
///
/// Path matching is CASE-SENSITIVE (CodeRabbit round-1 fold): SQLite `LIKE`
/// is case-insensitive for ASCII, so an uppercase-prefix path would have
/// been gated while `safe_path::is_deposit_path` (case-sensitive) keeps it.
/// The gate therefore uses `GLOB` (case-sensitive) over the four shapes:
/// prefix-start and segment-embedded, raw and backslash-normalized.
///
/// SHAPE-ADAPTIVE (controller ruling on the round-1 Major): the gate's
/// evidence join references `librarian_evidence` and
/// `curated_proposal_sources`, which a legacy read-only brain (opened plain
/// by `retrieval::open_brain_readonly`, no migration) does not carry. Like
/// the lane's established shape-adaptive pattern (`has_area`/`has_okf_type`
/// probe columns), the gate probes TABLE existence the same way and is
/// included only when BOTH tables exist; on their absence the caller emits
/// the pre-gate chunk SQL unchanged.
///
/// FAIL-CLOSED (tier-4 fold MINOR-1): the sqlite_master probes PROPAGATE
/// errors — a probe failure makes this fn return `Err`, which every caller
/// forwards, so a broken probe can no longer be read as "tables absent"
/// (the old `.unwrap_or(false)` silently fail-OPENED, skipping the gate).
/// The ONLY inert path is the probes succeeding with EITHER table absent
/// (`!(has_evidence && has_sources)` — the legacy one-present case is the
/// tier-3 ruling's actual target: `librarian_evidence` ships in the base
/// schema while `curated_proposal_sources` arrives with the later OKF DDL).
pub(crate) fn deposit_lane_gate(conn: &Connection) -> rusqlite::Result<String> {
    let table_exists = |name: &str| -> rusqlite::Result<bool> {
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |r| r.get::<_, i64>(0),
        )
        .map(|n| n > 0)
    };
    if !(table_exists("librarian_evidence")? && table_exists("curated_proposal_sources")?) {
        return Ok(String::new());
    }
    Ok(DEPOSIT_LANE_GATE_BODY.to_string())
}

const DEPOSIT_LANE_GATE_BODY: &str = "
    AND (
      NOT (
        d.path GLOB 'immutable-source-files/agents/*'
     OR d.path GLOB '*/immutable-source-files/agents/*'
     OR REPLACE(d.path, '\\', '/') GLOB 'immutable-source-files/agents/*'
     OR REPLACE(d.path, '\\', '/') GLOB '*/immutable-source-files/agents/*'
      )
   OR EXISTS (
        SELECT 1
          FROM librarian_evidence le
          JOIN curated_proposal_sources ps ON ps.proposal_id = le.proposal_id
          JOIN llm_wiki_entries e ON e.id = le.entry_id AND e.deleted_at IS NULL
         WHERE ps.doc_id = d.id
      )
    )";

#[cfg(test)]
mod deposit_gate_tests {
    use crate::vault::safe_path::{is_deposit_path, AGENTS_DEPOSIT_PREFIX};
    use rusqlite::Connection;

    /// The gate text must literally contain the prefix it claims to derive
    /// from (review fold m1): byte-stable SQL is kept, but the derivation
    /// pin is behavioral, not just a constant-equality check. The gate is
    /// shape-adaptive (CodeRabbit round-1 Major fold): with BOTH evidence
    /// tables present it emits the gated SQL; without them it emits the
    /// empty pre-gate string (legacy read-only brains).
    #[test]
    fn deposit_gate_matches_safe_path() {
        assert_eq!(AGENTS_DEPOSIT_PREFIX, "immutable-source-files/agents/");
        let conn = Connection::open_in_memory().unwrap();
        let gated = super::deposit_lane_gate(gate_db(&conn)).unwrap();
        assert!(
            gated.contains(AGENTS_DEPOSIT_PREFIX),
            "DEPOSIT_LANE_GATE must embed the safe_path deposit prefix"
        );
        let bare = Connection::open_in_memory().unwrap();
        assert!(
            super::deposit_lane_gate(&bare).unwrap().is_empty(),
            "legacy brain without the evidence tables must get the pre-gate SQL"
        );
    }

    /// Builds `conn`'s documents/evidence tables in place (the parity
    /// fixture schema, used by both pin tests).
    fn gate_db(conn: &Connection) -> &Connection {
        conn.execute_batch(
            "CREATE TABLE documents (id TEXT PRIMARY KEY, path TEXT NOT NULL);
             CREATE TABLE librarian_evidence (proposal_id TEXT, entry_id TEXT);
             CREATE TABLE curated_proposal_sources (proposal_id TEXT, doc_id TEXT);
             CREATE TABLE llm_wiki_entries (id TEXT PRIMARY KEY, deleted_at INTEGER);",
        )
        .unwrap();
        conn
    }

    /// Review fold m1: behavioral parity between the gate SQL predicate and
    /// `safe_path::is_deposit_path`. Each test path (deposit prefixes,
    /// non-deposit paths, prefix-adjacent traps, nested and backslash
    /// variants) runs through BOTH the gate SQL (with `:doc_id` bound the
    /// way the real callers bind it) and the Rust predicate — identical
    /// accept/reject for every path. The evidence join is exercised with
    /// both empty and populated evidence tables.
    #[test]
    fn deposit_gate_sql_parity_with_safe_path() {
        let paths = [
            "immutable-source-files/agents/x.md",
            "immutable-source-files/agents/",
            "notes/immutable-source-files/agents/nested.md",
            "deep/er/immutable-source-files/agents/deep.md",
            "immutable-source-files\\agents\\win.md",
            "notes\\immutable-source-files\\agents\\win.md",
            // Uppercase-prefix variants (CodeRabbit round-1 fold: the gate's
            // path match is CASE-SENSITIVE like is_deposit_path — under the
            // old case-insensitive LIKE these were gated while the Rust
            // predicate kept them).
            "IMMUTABLE-SOURCE-FILES/AGENTS/upper.md",
            "Notes/IMMUTABLE-SOURCE-FILES/AGENTS/upper-nested.md",
            // Prefix-adjacent traps: similar but NOT deposit paths.
            "immutable-source-files/agents-evil/x.md",
            "immutable-source-files/agents.md",
            "immutable-source-files/agents",
            "immutable-source-files/other/x.md",
            "docs/plain.md",
            "immutable-source-files/agents-backup/deep/x.md",
        ];

        let base = Connection::open_in_memory().unwrap();
        let conn = gate_db(&base);
        for (i, p) in paths.iter().enumerate() {
            conn.execute(
                "INSERT INTO documents (id, path) VALUES (?1, ?2)",
                rusqlite::params![format!("d{i}"), p],
            )
            .unwrap();
        }

        for with_evidence in [false, true] {
            if with_evidence {
                // Live librarian evidence attached to d0 only (the fixture's
                // first path): the evidence join must rescue it even though
                // it is a deposit path.
                conn.execute_batch(
                    "INSERT INTO llm_wiki_entries (id, deleted_at) VALUES ('e1', NULL);
                     INSERT INTO librarian_evidence VALUES ('p1', 'e1');
                     INSERT INTO curated_proposal_sources VALUES ('p1', 'd0');",
                )
                .unwrap();
            }
            let sql = format!(
                "SELECT COUNT(*) FROM documents d WHERE d.id = :doc_id {}",
                super::deposit_lane_gate(conn).unwrap()
            );
            for (i, p) in paths.iter().enumerate() {
                // Expected: the gate keeps every non-deposit path, and keeps
                // a deposit path only when live librarian evidence exists
                // (evidence is attached to d0 in this fixture).
                let expected = !is_deposit_path(p) || (with_evidence && p == &paths[0]);
                let got: i64 = conn
                    .query_row(
                        &sql,
                        rusqlite::named_params! {":doc_id": format!("d{i}")},
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(
                    got,
                    i64::from(expected),
                    "gate/is_deposit_path disagree on {p:?} (with_evidence={with_evidence})"
                );
            }
        }
    }
}

/// Ranks every indexed chunk by cosine similarity to `query_vec` (full scan).
///
/// Cost grows linearly with embedding row count; see module docs for ANN migration notes.
pub fn semantic_search(
    conn: &Connection,
    query_vec: &[f32],
    limit: usize,
) -> Result<Vec<SearchResult>> {
    let mut stmt = {
        crate::register_ct_functions(conn);
        let sql = format!(
            "SELECT e.chunk_id, e.vector, c.chunk_text, c.position, c.start_line, c.end_line, \
         COALESCE(c.symbol_name, '') as symbol_name, c.strategy, c.entity_id, d.path
         FROM embeddings e
         JOIN chunks c ON c.id = e.chunk_id
         JOIN documents d ON d.id = c.doc_id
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
         {}",
            deposit_lane_gate(conn)?
        );
        conn.prepare(&sql)?
    };

    let mut results: Vec<(f32, SearchResult)> = Vec::new();
    let mut rows = stmt.query([])?;

    while let Some(row) = rows.next()? {
        let chunk_id: i64 = row.get(0)?;
        let bytes: Vec<u8> = row.get(1)?;
        let chunk_text: String = row.get(2)?;
        let chunk_position: i64 = row.get(3)?;
        let start_line: i64 = row.get(4)?;
        let end_line: i64 = row.get(5)?;
        let symbol_str: String = row.get(6)?;
        let strategy: String = row.get(7)?;
        let entity_id: Option<String> = row.get(8)?;
        let doc_path: String = row.get(9)?;
        let cache_key = entity_id.as_deref().unwrap_or("unknown");
        let vec = get_or_insert_cached_embedding(cache_key, chunk_id, &bytes);
        let score = cosine_similarity(query_vec, &vec);
        let symbol_name = if symbol_str.is_empty() {
            None
        } else {
            Some(symbol_str)
        };
        results.push((
            score,
            SearchResult {
                doc_path,
                chunk_text,
                chunk_position,
                score,
                start_line,
                end_line,
                symbol_name,
                strategy,
                structural: None,
                rel_type: None,
                entity_id,
            },
        ));
    }

    results.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    Ok(results.into_iter().take(limit).map(|(_, r)| r).collect())
}

pub fn related_chunks(
    conn: &Connection,
    doc_path: &str,
    limit: usize,
) -> Result<Vec<SearchResult>> {
    let doc_vecs: Vec<Vec<f32>> = {
        let mut stmt = {
            crate::register_ct_functions(conn);
            let sql = format!(
                "SELECT e.vector FROM embeddings e
             JOIN chunks c ON c.id = e.chunk_id
             JOIN documents d ON d.id = c.doc_id
             WHERE d.path = ?1 AND d.status = 'indexed'
             AND (
               ct_folder_age_days(d.path) IS NULL
            OR (SELECT MIN(ir.run_at) FROM ingest_runs ir
                 WHERE ir.doc_id = c.doc_id AND ir.outcome = 'indexed') IS NULL
            OR (unixepoch()
                - (SELECT MIN(ir.run_at) FROM ingest_runs ir
                   WHERE ir.doc_id = c.doc_id AND ir.outcome = 'indexed')) / 86400
                <= ct_folder_age_days(d.path)
             )
             {}",
                deposit_lane_gate(conn)?
            );
            conn.prepare(&sql)?
        };
        let mut rows = stmt.query([doc_path])?;
        let mut vecs = Vec::new();
        while let Some(row) = rows.next()? {
            let bytes: Vec<u8> = row.get(0)?;
            vecs.push(bytes_to_f32(&bytes));
        }
        vecs
    };

    if doc_vecs.is_empty() {
        return Ok(vec![]);
    }

    let dim = doc_vecs[0].len();
    let mut avg = vec![0.0_f32; dim];
    for v in &doc_vecs {
        for (a, b) in avg.iter_mut().zip(v) {
            *a += b;
        }
    }
    let n = doc_vecs.len() as f32;
    avg.iter_mut().for_each(|x| *x /= n);

    let mut stmt = {
        crate::register_ct_functions(conn);
        let sql = format!(
            "SELECT e.chunk_id, e.vector, c.chunk_text, c.position, c.start_line, c.end_line, \
         COALESCE(c.symbol_name, '') as symbol_name, c.strategy, c.entity_id, d.path
         FROM embeddings e
         JOIN chunks c ON c.id = e.chunk_id
         JOIN documents d ON d.id = c.doc_id
         WHERE d.path != ?1 AND d.status = 'indexed'
         AND (
           ct_folder_age_days(d.path) IS NULL
        OR (SELECT MIN(ir.run_at) FROM ingest_runs ir
             WHERE ir.doc_id = c.doc_id AND ir.outcome = 'indexed') IS NULL
        OR (unixepoch()
            - (SELECT MIN(ir.run_at) FROM ingest_runs ir
               WHERE ir.doc_id = c.doc_id AND ir.outcome = 'indexed')) / 86400
            <= ct_folder_age_days(d.path)
         )
         {}",
            deposit_lane_gate(conn)?
        );
        conn.prepare(&sql)?
    };

    let mut results: Vec<(f32, SearchResult)> = Vec::new();
    let mut rows = stmt.query([doc_path])?;

    while let Some(row) = rows.next()? {
        let chunk_id: i64 = row.get(0)?;
        let bytes: Vec<u8> = row.get(1)?;
        let chunk_text: String = row.get(2)?;
        let chunk_position: i64 = row.get(3)?;
        let start_line: i64 = row.get(4)?;
        let end_line: i64 = row.get(5)?;
        let symbol_str: String = row.get(6)?;
        let strategy: String = row.get(7)?;
        let entity_id: Option<String> = row.get(8)?;
        let doc_path_r: String = row.get(9)?;
        let cache_key = entity_id.as_deref().unwrap_or("unknown");
        let vec = get_or_insert_cached_embedding(cache_key, chunk_id, &bytes);
        let score = cosine_similarity(&avg, &vec);
        let symbol_name = if symbol_str.is_empty() {
            None
        } else {
            Some(symbol_str)
        };
        results.push((
            score,
            SearchResult {
                doc_path: doc_path_r,
                chunk_text,
                chunk_position,
                score,
                start_line,
                end_line,
                symbol_name,
                strategy,
                structural: None,
                rel_type: None,
                entity_id,
            },
        ));
    }

    results.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    Ok(results.into_iter().take(limit).map(|(_, r)| r).collect())
}

/// Try [`related_chunks`] with each candidate `documents.path` key until one returns results.
///
/// Ingestion and the file watcher typically persist **canonical** absolute paths, while the UI
/// often holds **vault-relative** paths. Older rows may use other spellings; exact SQLite
/// equality would otherwise miss the document row.
pub fn related_chunks_try_paths(
    conn: &Connection,
    doc_paths: &[String],
    limit: usize,
) -> Result<Vec<SearchResult>> {
    for p in doc_paths {
        let hits = related_chunks(conn, p, limit)?;
        if !hits.is_empty() {
            return Ok(hits);
        }
    }
    Ok(vec![])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connection::open_in_memory;

    fn vec_blob2(x: f32, y: f32) -> Vec<u8> {
        [x.to_le_bytes(), y.to_le_bytes()]
            .into_iter()
            .flatten()
            .collect()
    }

    /// Two indexed documents, each with one chunk and one 2-D embedding.
    fn seed_two_doc_fixture() -> rusqlite::Connection {
        let conn = open_in_memory().expect("open in-memory db");
        conn
            .execute(
                "INSERT INTO documents (path, hash, tier, status) VALUES (?1, ?2, 'user_doc', 'indexed')",
                ["stored-a", "ha"],
            )
            .expect("insert doc a");
        let id_a: i64 = conn.last_insert_rowid();
        conn
            .execute(
                "INSERT INTO documents (path, hash, tier, status) VALUES (?1, ?2, 'user_doc', 'indexed')",
                ["stored-b", "hb"],
            )
            .expect("insert doc b");
        let id_b: i64 = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line, strategy) \
                 VALUES (?1, 'chunk-a', 0, 1, 1, 'prose')",
            [id_a],
        )
        .expect("chunk a");
        let chunk_a: i64 = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line, strategy) \
                 VALUES (?1, 'chunk-b', 0, 1, 1, 'prose')",
            [id_b],
        )
        .expect("chunk b");
        let chunk_b: i64 = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO embeddings (chunk_id, vector) VALUES (?1, ?2)",
            rusqlite::params![chunk_a, vec_blob2(1.0, 0.0)],
        )
        .expect("emb a");
        conn.execute(
            "INSERT INTO embeddings (chunk_id, vector) VALUES (?1, ?2)",
            rusqlite::params![chunk_b, vec_blob2(0.0, 1.0)],
        )
        .expect("emb b");
        conn
    }

    #[test]
    fn related_chunks_try_paths_skips_empty_candidates() {
        let conn = seed_two_doc_fixture();
        let hits =
            related_chunks_try_paths(&conn, &["no-such-doc-path".into(), "stored-a".into()], 10)
                .expect("try_paths");
        assert!(!hits.is_empty(), "expected fallback to second path");
        assert!(
            hits.iter().all(|h| h.doc_path == "stored-b"),
            "related view for stored-a should only surface other docs; got {hits:?}"
        );
    }

    #[test]
    fn related_chunks_try_paths_returns_empty_when_none_match() {
        let conn = seed_two_doc_fixture();
        let hits =
            related_chunks_try_paths(&conn, &["missing-one".into(), "missing-two".into()], 10)
                .expect("try_paths");
        assert!(hits.is_empty());
    }

    #[test]
    fn related_chunks_try_paths_returns_first_non_empty() {
        let conn = seed_two_doc_fixture();
        let limit = 10;
        let expected = related_chunks(&conn, "stored-a", limit).expect("direct related");
        let merged =
            related_chunks_try_paths(&conn, &["stored-a".into(), "stored-b".into()], limit)
                .expect("try_paths");
        assert_eq!(merged.len(), expected.len());
        for (m, e) in merged.iter().zip(expected.iter()) {
            assert_eq!(m.doc_path, e.doc_path);
            assert_eq!(m.chunk_text, e.chunk_text);
            assert_eq!(m.chunk_position, e.chunk_position);
            assert!((m.score - e.score).abs() < 1e-5);
        }
    }

    #[test]
    fn vector_cache_respects_capacity_per_entity() {
        let mut cache = EntityVectorCache::new();
        for chunk_id in 1..=501_i64 {
            cache.insert(chunk_id, Arc::from(vec![chunk_id as f32]));
        }
        assert!(cache.get(1).is_none(), "chunk 1 should be evicted");
        assert!(cache.get(2).is_some(), "chunk 2 should be retained");
        assert!(cache.get(501).is_some(), "chunk 501 should be retained");
    }

    #[test]
    fn vector_cache_respects_capacity_entity_ids() {
        let mut store = EntityVectorCacheStore::new();
        for id_index in 0..(VECTOR_CACHE_CAPACITY_ENTITY_IDS + 1) {
            let entity_id = format!("entity_{id_index}");
            store.insert(&entity_id, 1, Arc::from(vec![id_index as f32]));
        }
        assert!(
            store.get("entity_0", 1).is_none(),
            "entity_0 should be evicted"
        );
        assert!(
            store.get("entity_1", 1).is_some(),
            "entity_1 should be retained"
        );
    }

    #[test]
    fn test_cosine_identical_vectors() {
        let v = vec![1.0_f32, 2.0, 3.0];
        assert!((cosine_similarity(&v, &v) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_cosine_orthogonal_vectors() {
        let a = vec![1.0_f32, 0.0];
        let b = vec![0.0_f32, 1.0];
        assert!(cosine_similarity(&a, &b).abs() < 1e-6);
    }

    #[test]
    fn test_cosine_empty() {
        assert_eq!(cosine_similarity(&[], &[]), 0.0);
    }

    #[test]
    fn test_cosine_dimension_mismatch() {
        assert_eq!(cosine_similarity(&[1.0], &[1.0, 2.0]), 0.0);
    }

    #[test]
    fn test_bytes_to_f32_roundtrip() {
        let original = vec![1.5_f32, -2.0, 0.0, 100.0];
        let bytes: Vec<u8> = original.iter().flat_map(|f| f.to_le_bytes()).collect();
        assert_eq!(bytes_to_f32(&bytes), original);
    }

    #[test]
    fn test_bytes_to_f32_empty() {
        assert!(bytes_to_f32(&[]).is_empty());
    }

    #[test]
    fn test_bytes_to_f32_ignores_trailing_incomplete_chunk() {
        let bytes = vec![0x00, 0x00, 0x80, 0x3f, 0xff];
        let result = bytes_to_f32(&bytes);
        assert_eq!(result.len(), 1);
        assert!((result[0] - 1.0_f32).abs() < 1e-6);
    }

    #[test]
    fn search_result_json_matches_frontend_contract() {
        let r = SearchResult {
            doc_path: "/a.md".into(),
            chunk_text: "hello".into(),
            chunk_position: 2,
            score: 0.42_f32,
            start_line: 1,
            end_line: 3,
            symbol_name: Some("foo".into()),
            strategy: "prose".into(),
            structural: None,
            rel_type: None,
            entity_id: Some("tier_fact".into()),
        };
        let v = serde_json::to_value(&r).expect("serialize");
        for key in [
            "doc_path",
            "chunk_text",
            "chunk_position",
            "score",
            "start_line",
            "end_line",
            "symbol_name",
            "strategy",
        ] {
            assert!(
                v.get(key).is_some(),
                "SearchResult JSON must include `{key}` for TS/MCP parity; got {v}"
            );
        }
        let back: SearchResult = serde_json::from_value(v).expect("round-trip SearchResult serde");
        assert_eq!(back.doc_path, "/a.md");
        assert_eq!(back.symbol_name.as_deref(), Some("foo"));
        assert_eq!(back.strategy, "prose");
    }

    // --- S8 (spec §5.8): chunk search gates factless deposits ---

    /// One indexed document with one prose chunk and one 2-D embedding.
    fn seed_doc_with_chunk(conn: &rusqlite::Connection, path: &str, text: &str) -> i64 {
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status) VALUES (?1, ?2, 'user_doc', 'indexed')",
            [path, &format!("h-{}", text.len())],
        )
        .expect("insert doc");
        let doc_id: i64 = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line, strategy) \
                 VALUES (?1, ?2, 0, 1, 1, 'prose')",
            rusqlite::params![doc_id, text],
        )
        .expect("insert chunk");
        let chunk_id: i64 = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO embeddings (chunk_id, vector) VALUES (?1, ?2)",
            rusqlite::params![chunk_id, vec_blob2(1.0, 0.0)],
        )
        .expect("insert embedding");
        doc_id
    }

    /// Live librarian evidence for `doc_id`: one proposal, one fact, the
    /// evidence row, and the doc-keyed source row (`ps.doc_id = d.id`).
    fn seed_live_evidence(conn: &rusqlite::Connection, doc_id: i64) {
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, entity_id, proposed_name, proposed_type, \
                 reasoning, model, status, created_at) \
                 VALUES (?1, 'new_entity', NULL, 'P', NULL, NULL, 'fixture-model', 'pending', 1)",
            ["prop-s8"],
        )
        .expect("insert proposal");
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, created_at, updated_at) \
                 VALUES ('fact-s8', 'ent-s8', 't', 'b', 1, 1)",
            [],
        )
        .expect("insert entry");
        conn.execute(
            "INSERT INTO librarian_evidence (entry_id, proposal_id, evidence_json, created_at) \
                 VALUES ('fact-s8', 'prop-s8', '{\"evidence\":[]}', 1)",
            [],
        )
        .expect("insert evidence");
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role) \
                 VALUES ('prop-s8', ?1, 'evidence')",
            [doc_id],
        )
        .expect("insert proposal source");
    }

    #[test]
    fn semantic_search_hides_factless_deposit_and_shows_ordinary() {
        let conn = seed_two_doc_fixture();
        let deposit_path = "immutable-source-files/agents/note.md";
        seed_doc_with_chunk(&conn, deposit_path, "deposit prose");

        let hits = semantic_search(&conn, &[1.0_f32, 0.0], 10).expect("semantic_search");
        assert!(
            hits.iter()
                .all(|h| !h.doc_path.contains("immutable-source-files/agents/")),
            "factless deposit chunks must be hidden, got {hits:?}"
        );
        assert!(
            hits.iter().any(|h| h.doc_path == "stored-b"),
            "ordinary document must stay visible, got {hits:?}"
        );
    }

    #[test]
    fn semantic_search_shows_deposit_with_live_evidence() {
        let conn = seed_two_doc_fixture();
        let doc_id = seed_doc_with_chunk(
            &conn,
            "immutable-source-files/agents/note.md",
            "deposit prose",
        );
        seed_live_evidence(&conn, doc_id);

        let hits = semantic_search(&conn, &[1.0_f32, 0.0], 10).expect("semantic_search");
        assert!(
            hits.iter()
                .any(|h| h.doc_path == "immutable-source-files/agents/note.md"),
            "deposit with live evidence must stay visible, got {hits:?}"
        );
    }

    #[test]
    fn related_chunks_gates_factless_deposit_both_sides() {
        let conn = seed_two_doc_fixture();
        let deposit_path = "immutable-source-files/agents/note.md";
        let doc_id = seed_doc_with_chunk(&conn, deposit_path, "deposit prose");

        let hits = related_chunks(&conn, "stored-a", 10).expect("related_chunks");
        assert!(
            hits.iter().all(|h| h.doc_path != deposit_path),
            "factless deposit must be hidden from related view, got {hits:?}"
        );

        // Once live librarian evidence exists, the same document shows.
        seed_live_evidence(&conn, doc_id);
        let shown = related_chunks(&conn, "stored-a", 10).expect("related_chunks");
        assert!(
            shown.iter().any(|h| h.doc_path == deposit_path),
            "deposit with live evidence must appear in related view, got {shown:?}"
        );
    }
}
