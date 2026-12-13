//! Proposal resolution — commits accepted items to `llm_wiki_*` + outbox in one transaction.

use crate::db::contradiction::ReplacedSchedule;
use crate::db::outbox_format::{self, OutboxOperation, OutboxPushParams};
use crate::db::proposals::{ItemDecision, ItemDecisionKind, ProposalKind, StoredEvidenceChunk};
use crate::embedder::EmbedProfile;
use anyhow::{bail, Context, Result};
use rand::Rng;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::entity_gate::ImmediateTx;

#[derive(Debug, Clone, Default)]
pub struct ResolveOptions {
    /// When true, summary-update conflicts are skipped silently (auto-approve path).
    pub auto_approve: bool,
    /// Human-tier gate (spec §3.7-A): `user_confirmed` provenance is stamped
    /// ONLY when this flag is `true` AND `auto_approve` is `false`. Set ONLY
    /// by the desktop app's resolve path (`proposals_api.rs`); CLI, MCP, and
    /// internal-API approvals resolve at agent tier (`librarian_inferred`)
    /// and write an `approved_at_agent_tier` event — UNLESS the Path B
    /// attested-source arm stamped `user_stated` (human tier from the app's
    /// attestation table), which suppresses the event (Task-8 verdict E5,
    /// choice (a)). Never derived from a string — `reviewed_by` is a label,
    /// not the predicate.
    pub human_surface: bool,
    /// When `Some`, entry embeddings are computed before the commit transaction
    /// opens and stored with the new facts. `None` disables write-time
    /// embedding — rows land with NULL and the sweep fills them later. Either
    /// way the fact is committed; this only affects how soon it is searchable.
    pub embed_profile: Option<EmbedProfile>,
    /// Pre-computed entry embeddings keyed by `LoadedItem::id`. When `Some`,
    /// the resolver skips its internal `precompute_entry_embeddings` call and
    /// uses this map directly. Used by callers that want to compute the
    /// embeddings OUTSIDE an app-level mutex (the provider round-trip is
    /// blocking and must not run while the lock is held). A missing key means
    /// "no embedding available" — the entry inserts with NULL and the sweep
    /// fills it later, matching the internal-compute contract.
    pub entry_embeddings: Option<EntryEmbeddings>,
    /// Tier stamped on entries whose evidence is certainly deposit-origin
    /// (spec §3.2). `None` falls back to the shipped default rather than
    /// skipping classification: a caller that forgets to plumb config through
    /// still gets spec-correct behaviour, and only an explicit
    /// `wiki.deposit_default_tier` changes the value.
    pub deposit_default_tier: Option<String>,
    /// Human Verification Gate (hvg): reviewer identity recorded on the
    /// proposal row when a human resolves it. `None` on the auto path keeps
    /// the column NULL (characterized by the auto-approve test).
    pub reviewed_by: Option<String>,
    /// Audit row written INSIDE the resolution transaction, so a curated tool's
    /// mutation and its `curated_agent_log` row commit or roll back together
    /// (spec §7 fail-closed audit). The `curated_*` write tools each log inside
    /// their own transaction; a resolve reached from one of them must do the
    /// same, or a crash between the two writes leaves a durable decision with
    /// no record of who made it. `None` on paths that log elsewhere or not at
    /// all (the desk, the librarian, the MCP read family). CLI surfaces that
    /// resolve proposals attach their own row (T3 review item 2):
    /// `ct proposals review` (`proposals_review`, both decision paths) and,
    /// per the areas-rename precedent (spec §12.5 rev 12), `ct wisdom areas
    /// rename`.
    pub audit: Option<ResolveAudit>,
}

/// One `curated_agent_log` row, written in the resolution transaction.
///
/// Plain data rather than a callback so [`ResolveOptions`] stays `Clone` +
/// `Debug` and the audit cannot capture connection state.
#[derive(Debug, Clone)]
pub struct ResolveAudit {
    /// Calling client label (`ToolDispatchContext::client`).
    pub client: String,
    /// Tool name recorded in the log (e.g. `proposals_review`,
    /// `wisdom_areas_rename`).
    pub tool: String,
    /// `read` or `write` — the audit table CHECKs this.
    pub operation: String,
}

/// Fail-closed curated-agent-log INSERT — the db-layer owner of the
/// `curated_agent_log` write contract (PR #201 review finding 9).
///
/// Lives here rather than in `tool_dispatch` so the writer layer
/// (`resolve_proposal`, via `ResolveOptions::audit`) does not reach UP into
/// the MCP dispatch layer for a schema it does not own; the dispatch-side
/// `log_agent_access_checked` is a thin delegate. Accepts `&Connection` or
/// `&Transaction` (deref coercion) so write tools audit inside the same
/// transaction as the mutation. A failed INSERT propagates: fail-closed,
/// unlike the best-effort legacy logger used by the pre-existing read tools.
pub fn log_agent_access_checked_with_summary(
    conn: &Connection,
    client: &str,
    tool: &str,
    entity_id: Option<&str>,
    operation: &str,
    summary: Option<&str>,
) -> Result<()> {
    conn.execute(
        "INSERT INTO curated_agent_log (client, tool, operation, entity_id, summary)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![client, tool, operation, entity_id, summary],
    )
    .map_err(|e| anyhow::anyhow!("audit log insert failed for {tool}: {e}"))?;
    Ok(())
}

/// The pre-Task-9 delegate: same row shape with `summary = NULL`. The one
/// summary-carrying caller today is `ct wisdom areas rename` (spec §12.5
/// rev 12), which goes through [`log_agent_access_checked_with_summary`]
/// INSIDE its rename transaction.
pub fn log_agent_access_checked(
    conn: &Connection,
    client: &str,
    tool: &str,
    entity_id: Option<&str>,
    operation: &str,
) -> Result<()> {
    log_agent_access_checked_with_summary(conn, client, tool, entity_id, operation, None)
}

/// A precomputed entry embedding together with the exact text it was derived
/// from.
///
/// The text is carried so the commit path can verify it before persisting.
/// `resolve_proposal_cmd` loads items, drops the `DbState` mutex to embed, then
/// re-acquires the mutex and re-loads items — so the body the commit is about
/// to write is not guaranteed to be the body that was embedded. Without the
/// check, a payload edited between those phases would persist a vector
/// describing the *old* text, and semantic search would surface the entry for
/// queries matching text it no longer contains. On a mismatch the vector is
/// discarded and the row lands NULL for the sweep to re-embed correctly.
#[derive(Debug, Clone, PartialEq)]
pub struct PrecomputedEmbedding {
    /// Exactly what was fed to the embedder — `embed_text_for_entry(title, body)`.
    pub embed_text: String,
    pub vector: Vec<f32>,
}

/// Precomputed entry embeddings keyed by `LoadedItem::id`.
pub type EntryEmbeddings = std::collections::HashMap<String, PrecomputedEmbedding>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommittedRef {
    pub item_id: String,
    pub table: String,
    pub record_id: String,
    /// The scheduled succession this write overwrote (#346).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced_schedule: Option<ReplacedSchedule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitResult {
    pub committed: Vec<CommittedRef>,
    pub conflicts: Vec<String>,
    pub dropped_edges: Vec<String>,
    pub proposal_status: String,
    /// Phase-2 (spec §2.4): fact_add items skipped at insert time because
    /// their evidence anchored no surviving chunk.
    pub skipped_unanchored: usize,
}

pub(crate) struct LoadedProposal {
    pub(crate) id: String,
    pub(crate) kind: ProposalKind,
    pub(crate) entity_id: Option<String>,
    pub(crate) proposed_name: Option<String>,
    pub(crate) proposed_type: Option<String>,
    pub(crate) created_at: i64,
    pub(crate) status: String,
}

pub(crate) struct LoadedItem {
    pub(crate) id: String,
    pub(crate) item_type: String,
    pub(crate) target_id: Option<String>,
    pub(crate) payload: serde_json::Value,
    pub(crate) evidence: Vec<StoredEvidenceChunk>,
    pub(crate) edited_payload: Option<serde_json::Value>,
}

/// `pub(crate)` so the E2 purge probe ([`edge_write_gate_would_skip`]) can
/// hold ONE context across a whole sweep — the fields stay module-private.
pub(crate) struct CommitContext {
    proposal_id: String,
    proposal_created_at: i64,
    entity_id: String,
    entity_name: String,
    source_type: &'static str,
    now_secs: i64,
    now_ms: i64,
    /// Read once the write transaction is open. `now_ms` predates the
    /// embedding wait, so duplicate eligibility is judged against this.
    /// Eligibility checks only — timestamps (created_at, valid_from,
    /// outbox times) keep `now_ms`.
    write_now_ms: i64,
    committed: Vec<CommittedRef>,
    conflicts: Vec<String>,
    dropped_edges: Vec<String>,
    accepted_count: usize,
    rejected_count: usize,
    facts_added: usize,
    facts_updated: usize,
    facts_archived: usize,
    tasks_added: usize,
    facts_duplicated: usize,
    /// Phase-2 (spec §2.4): fact_add items skipped because their evidence
    /// anchored no surviving chunk. Counted so the resolution event can
    /// surface the drop rate even though nothing was written.
    skipped_unanchored: usize,
    /// #424 (spec §3.2): ids of the fact_add items skipped as unanchored —
    /// written to the resolution event's `skipped_item_ids` with reason
    /// `"unanchored"` so the event carries identity, not just counts.
    skipped_unanchored_ids: Vec<String>,
    /// #424 (spec §3.2): ids of the fact_add items skipped as duplicates —
    /// written to the resolution event's `skipped_item_ids` with reason
    /// `"duplicate"`.
    skipped_duplicate_ids: Vec<String>,
    /// Entry embeddings computed before the transaction opened, keyed by
    /// `LoadedItem::id`. A missing key means "no embedding available" — the
    /// entry is inserted with NULL and the sweep retries it. A key whose
    /// `embed_text` no longer matches the text being written is treated the
    /// same way; see [`PrecomputedEmbedding`].
    entry_embeddings: EntryEmbeddings,
    /// The tier a deposit-origin entry is stamped with in this commit. Already
    /// resolved against the shipped default, so it is never empty.
    deposit_default_tier: String,
    /// R2.3.0 per-proposal memo (spec: edge gating "resolves the endpoints'
    /// sources once per proposal, not per edge"): endpoint entity id → the
    /// strict edge vocabulary that endpoint's §2.3 ladder resolved to
    /// (`None` = the endpoint resolves not-strict / strict-with-no-vocabulary
    /// and contributes no gate). Populated lazily by the first `edge_add`
    /// item that names the endpoint and reused by every later edge in the
    /// SAME proposal.
    edge_endpoint_strict: std::collections::HashMap<String, Option<EdgeVocabulary>>,
    /// Per-proposal memo of rung-1a opt-out lookups for edge endpoints
    /// (review finding: each edge re-ran the cluster-closed recursive CTE
    /// for both endpoints and their owners inside the write lock). Only
    /// SUCCESSFUL lookups are memoized — a fault is re-tried, never cached.
    edge_endpoint_optout: std::collections::HashMap<String, bool>,
    /// The proposal entity's OWN strict edge vocabulary — the one the read
    /// filter and the off-manifest purge judge an edge row by, since the
    /// row is anchored to the proposal entity. Memoized once per proposal
    /// (`None` = not yet resolved).
    owner_edge_vocabulary: Option<Option<EdgeVocabulary>>,
    /// Human Verification Gate (hvg): reviewer identity to stamp on the
    /// proposal's final guarded UPDATE. Mirrored from `ResolveOptions` so
    /// `finalize_proposal_status_guarded` reads it from the ctx it already
    /// receives; `None` leaves the column NULL (auto path).
    reviewed_by: Option<String>,
}

/// The manifest edge-type vocabulary, keyed for case-insensitive lookup while
/// retaining each type's canonical spelling.
///
/// The lowercase-and-trim rule that decides membership lives here and nowhere
/// else. Before issue #189 this was a bare `HashSet<String>` of lowercased
/// names, and every one of the six call sites repeated
/// `vocab.contains(&edge_type.trim().to_lowercase())` — which is how the
/// writer came to match case-insensitively and then store the candidate's own
/// casing, producing case-variant duplicate rows under
/// `UNIQUE(entity_id, source_id, target_id, edge_type)`.
#[derive(Clone)]
pub(crate) struct EdgeVocabulary {
    /// lowercased+trimmed name → the manifest's canonical spelling
    by_key: std::collections::HashMap<String, String>,
}

impl EdgeVocabulary {
    /// The membership rule, in one place. `wiki_graph::WikiManifest` defers to
    /// it so a manifest never answers "is this declared?" by a different rule
    /// than the writer that gates on the answer.
    pub(crate) fn key(candidate: &str) -> String {
        candidate.trim().to_lowercase()
    }

    /// The single construction point for a vocabulary.
    ///
    /// Manifest order decides the winner when a manifest declares two
    /// case-variants of one type (`Knows` before `knows` keeps `Knows`):
    /// first-declared is the canonical spelling, matching
    /// `WikiManifest::edge_type_names`.
    pub(crate) fn from_manifest(manifest: &crate::wiki_graph::WikiManifest) -> Self {
        let mut by_key: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        for edge in &manifest.edge_types {
            by_key
                .entry(Self::key(&edge.type_name))
                .or_insert_with(|| edge.type_name.trim().to_string());
        }
        Self { by_key }
    }

    /// Whether `candidate` names a declared edge type, ignoring case and
    /// surrounding whitespace.
    pub(crate) fn contains(&self, candidate: &str) -> bool {
        self.by_key.contains_key(&Self::key(candidate))
    }

    /// The manifest's spelling of `candidate`, or `None` when it is not
    /// declared. Callers write the returned value rather than the candidate.
    pub(crate) fn canonicalize(&self, candidate: &str) -> Option<&str> {
        self.by_key.get(&Self::key(candidate)).map(String::as_str)
    }

    /// Declared spellings, sorted — for diagnostics only.
    pub(crate) fn declared_sorted(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.by_key.values().map(String::as_str).collect();
        v.sort_unstable();
        v
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }
}

/// The manifest edge-type vocabulary to gate writes against, or `None` when
/// writes are not gated for this entity.
///
/// Returns `None` — no gate — in three cases, each deliberate:
///
/// * **Mode is not `strict`.** `emergent` and `off` admit any edge type by
///   definition.
/// * **The ontology could not be read.** A manifest that fails to load is a
///   degraded brain, not a licence to reject the librarian's whole output; PR
///   #78's graceful-degradation contract says the wiki keeps working. Logged.
///
///   Readers degrade the same way, deliberately (#190 review): the
///   cross-partition walker once skipped an unresolvable partition instead,
///   which made the writer fail OPEN while the reader failed CLOSED — a
///   corrupt `tier_fact` would keep accepting edges while hiding the entire
///   graph from traversal. One contract for both sides is what makes that
///   class of divergence unrepresentable rather than merely absent (#158).
/// * **Strict mode declares zero edge types.** A gate needs a vocabulary to be
///   a gate. Mode `strict` with an empty `edge_types` is far more likely a
///   half-finished seed than a deliberate "no edges permitted" policy, and
///   silently dropping every edge of every proposal on such a brain would be a
///   severe and very hard-to-diagnose failure. Logged, and deliberately the
///   most permissive reading — a reviewer who disagrees should flip this one
///   branch, not the whole gate.
///
/// The proposal's `entity_id` is a **curated** id (`ent_<hash>`), not a
/// partition id (`tier_fact`, `tier_wisdom`, `tier_working::*`); manifests
/// are seeded against partitions, so a direct lookup against a curated id
/// almost always misses and would silently disable the gate on every
/// production proposal. The curated entity inherits its manifest from the
/// partition, so `wiki_get_ontology` is called against `tier_fact` — the
/// canonical seeded partition — **as the fallback when the curated-id
/// lookup does NOT find a strict manifest** (the typical production case).
/// Tests that install a manifest for a specific curated id (e.g. `ent-1`)
/// are unaffected: the curated-id lookup wins and the partition lookup is
/// skipped.
pub(crate) fn resolve_strict_edge_vocabulary(
    conn: &Connection,
    entity_id: &str,
) -> Option<EdgeVocabulary> {
    let mut cache = StrictVocabCache::default();
    resolve_strict_edge_vocabulary_with(conn, entity_id, &mut cache)
}

/// One leg of the two-lookup cascade, with the outcome the caller needs to
/// keep the original fall-through semantics exact.
enum OntologyLeg {
    /// `strict` resolved — `Some(vocab)`, or `None` for a strict manifest
    /// that declares zero edge types (already warned: the gate disarms).
    Strict(Option<EdgeVocabulary>),
    /// Present but not `strict` (or strict with no manifest row): fall
    /// through to the next lookup id. See the LATENT-ambiguity note in
    /// [`resolve_strict_edge_vocabulary_with`].
    NotStrict,
    Err(String),
}

fn ontology_leg(conn: &Connection, entity_id: &str, lookup: &str) -> OntologyLeg {
    match crate::wiki_graph::wiki_get_ontology(conn, lookup) {
        Ok(o) if o.mode == "strict" => match o.manifest {
            Some(manifest) => {
                let vocabulary = EdgeVocabulary::from_manifest(&manifest);
                if vocabulary.is_empty() {
                    warn_strict_manifest_declares_no_edge_types(entity_id, lookup);
                    OntologyLeg::Strict(None)
                } else {
                    OntologyLeg::Strict(Some(vocabulary))
                }
            }
            None => OntologyLeg::Strict(None),
        },
        Ok(_) => OntologyLeg::NotStrict,
        Err(e) => OntologyLeg::Err(format!("{lookup}: {e}")),
    }
}

/// Memoized variant of [`resolve_strict_edge_vocabulary`] for read paths that
/// resolve MANY entity ids in one pass (`cross_partition_traverse`, PR #201
/// review finding 7).
///
/// Every production partition id is a curated `ent_<hash>` with no manifest
/// row of its own, so each cascades to the SAME `tier_fact` manifest — an
/// uncached walk of a K-partition hub re-reads and re-parses that manifest
/// up to twice per partition (~2K `wiki_get_ontology` round-trips). The
/// writer already memoizes this per commit (`CommitContext::edge_endpoint_strict`,
/// whose comment calls per-item re-parsing "pure waste"); this gives readers
/// the same treatment.
///
/// Semantics are unchanged: the entity's own manifest row is ALWAYS looked
/// up fresh (a per-entity strict manifest still wins), only the shared
/// `tier_fact` fallback leg is memoized — including its `None` results, so
/// an unresolvable or non-strict partition fallback is computed once per
/// traversal instead of once per partition. An unreadable `tier_fact`
/// manifest consequently warns once per traversal rather than K times.
#[derive(Default)]
pub(crate) struct StrictVocabCache {
    tier_fact: Option<Option<EdgeVocabulary>>,
}

pub(crate) fn resolve_strict_edge_vocabulary_with(
    conn: &Connection,
    entity_id: &str,
    cache: &mut StrictVocabCache,
) -> Option<EdgeVocabulary> {
    if entity_id.is_empty() {
        return None;
    }
    // Leg 1 — the entity's own manifest row, always a fresh lookup.
    match ontology_leg(conn, entity_id, entity_id) {
        OntologyLeg::Strict(v) => return v,
        // An entity leg that is missing or non-strict must NOT short-circuit
        // (e.g. the curated-id row is `mode: "off"` because manifests are
        // seeded against partitions, not curated ids) — fall through to the
        // partition fallback. Only the fallback failing to find a strict
        // manifest anywhere means "no gate".
        OntologyLeg::NotStrict | OntologyLeg::Err(_) => {}
    }
    // Leg 2 — the canonical `tier_fact` fallback, memoized per traversal.
    if cache.tier_fact.is_none() {
        cache.tier_fact = Some(match ontology_leg(conn, entity_id, "tier_fact") {
            OntologyLeg::Strict(v) => v,
            OntologyLeg::NotStrict => None,
            OntologyLeg::Err(e) => {
                warn_ontology_unreadable(entity_id, &[entity_id, "tier_fact"], &e);
                None
            }
        });
    }
    cache.tier_fact.clone().flatten()
}

/// Strict mode with an empty vocabulary disables the gate. Both variants below
/// keep the message text identical; the repo pattern is a `tracing` event under
/// the `mcp-server` feature (where a subscriber exists) and `eprintln!` in the
/// Tauri build, which has none — see `warn_source_ref_parse_error`.
#[cfg(feature = "mcp-server")]
fn warn_strict_manifest_declares_no_edge_types(entity_id: &str, lookup: &str) {
    tracing::warn!(
        target: "ct::commit",
        entity_id = %entity_id,
        via = %lookup,
        "ontology mode is 'strict' but the manifest declares no edge types; \
         edge types are not gated for this commit"
    );
}

#[cfg(not(feature = "mcp-server"))]
fn warn_strict_manifest_declares_no_edge_types(entity_id: &str, lookup: &str) {
    eprintln!(
        "[ct::commit WARN] entity {entity_id} (via {lookup}) is ontology mode 'strict' but \
         its manifest declares no edge types; edge types are not gated for this commit"
    );
}

/// An unreadable ontology also disables the gate (PR #78 graceful degradation).
#[cfg(feature = "mcp-server")]
fn warn_ontology_unreadable(entity_id: &str, lookup_ids: &[&str], last_error: &str) {
    tracing::warn!(
        target: "ct::commit",
        entity_id = %entity_id,
        fallback = ?lookup_ids,
        last_error = %last_error,
        "ontology unreadable; edge types are not gated"
    );
}

#[cfg(not(feature = "mcp-server"))]
fn warn_ontology_unreadable(entity_id: &str, lookup_ids: &[&str], last_error: &str) {
    eprintln!(
        "[ct::commit WARN] ontology unreadable for entity {entity_id} (fallback {lookup_ids:?}, \
         last error: {last_error}); edge types are not gated"
    );
}

/// A fact_add whose evidence anchored no surviving chunk was skipped, not
/// written (Phase-2 default, spec §2.4).
#[cfg(feature = "mcp-server")]
fn warn_unanchored_fact_skipped(proposal_id: &str, fact_title: &str) {
    tracing::warn!(
        target: "ct::commit",
        proposal_id = %proposal_id,
        fact_title = %fact_title,
        "fact_add skipped: evidence anchors no surviving chunk"
    );
}

#[cfg(not(feature = "mcp-server"))]
fn warn_unanchored_fact_skipped(proposal_id: &str, fact_title: &str) {
    eprintln!(
        "[ct::commit WARN] fact_add skipped for proposal {proposal_id}: evidence anchors no \
         surviving chunk (fact: {fact_title})"
    );
}

pub(crate) fn generate_llm_id(prefix: &str) -> String {
    let mut bytes = [0u8; 12];
    rand::rng().fill_bytes(&mut bytes);
    format!("{prefix}{}", hex::encode(bytes))
}

/// Normalizer-idempotent `source_ref` for a librarian-inferred entry.
///
/// The JS engine rewrites any `source_ref` its five-predicate selector matches
/// (dist/index.js:1454-1467) through `normalizeSourceRef`, which strips every
/// character outside `[A-Za-z0-9._- ]` and truncates to 255. This token is a
/// fixed point of that function, so the rewrite is a no-op for CT rows.
///
/// Derived by **hashing the entry id**, not by slicing the proposal id: the
/// old JSON refs differed between facts of one proposal (different evidence
/// subsets), so a per-proposal token would silently change dedupe/supersede
/// collision semantics. Spec §2.2.
pub fn librarian_source_ref_token(entry_id: &str) -> String {
    format!(
        "librarian-{}",
        &crate::hasher::hash_bytes(entry_id.as_bytes())[..32]
    )
}

/// Strict token-shape test: `^librarian-[0-9a-f]{32}$` (spec §2.2), the Rust
/// counterpart of `evidence_repair::TOKEN_GLOB`. Every `source_ref` routing
/// decision (`source_ref_is_still_grounded`, `source_docs_from_ref`,
/// `chunk_ids_for_entry`) must use this, not a `starts_with` prefix test — a
/// legacy vault path like `librarian-notes.md` shares the prefix but must keep
/// taking the document branch or it can never be purged.
pub(crate) fn is_librarian_source_ref_token(source_ref: &str) -> bool {
    let Some(hex) = source_ref.strip_prefix("librarian-") else {
        return false;
    };
    hex.len() == 32 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Insert the CT-owned evidence row for an entry. Callers must run this in the
/// same transaction as the `llm_wiki_entries` INSERT (spec §2.1) so a failure
/// rolls the fact back with it.
pub fn insert_librarian_evidence(
    conn: &Connection,
    entry_id: &str,
    proposal_id: &str,
    evidence_json: &str,
    unanchored: bool,
    now_ms: i64,
) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO librarian_evidence
             (entry_id, proposal_id, evidence_json, unanchored, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            entry_id,
            proposal_id,
            evidence_json,
            if unanchored { 1i64 } else { 0i64 },
            now_ms
        ],
    )?;
    Ok(())
}

/// Explicit paired delete. FK CASCADE is NOT relied upon — SQLite enforces
/// foreign keys only with `PRAGMA foreign_keys=ON` per connection, and
/// brain.db has connections (Rust `DbState`, engine `wiki_exec`/`wiki_run`)
/// whose pragma state we cannot guarantee. Every path that deletes
/// `llm_wiki_entries` rows calls this alongside. Spec §2.1.
pub fn delete_librarian_evidence(conn: &Connection, entry_ids: &[String]) -> Result<usize> {
    if entry_ids.is_empty() {
        return Ok(0);
    }
    // Bounded batches: one `IN (...)` over every doomed id blows past
    // SQLITE_LIMIT_VARIABLE_NUMBER (32,766 by default) on a large forget and
    // fails the whole transaction. Same chunk shape as
    // `purge_edges_for_hard_deleted`, but additionally clamped to what THIS
    // connection allows — the limit is per-connection, and tests lower it.
    //
    // SAFETY: `sqlite3_limit` with a negative value queries without mutating;
    // `conn.handle()` is valid for the borrow of `conn`.
    let conn_limit = unsafe {
        rusqlite::ffi::sqlite3_limit(
            conn.handle(),
            rusqlite::ffi::SQLITE_LIMIT_VARIABLE_NUMBER,
            -1,
        )
    };
    let chunk_size = crate::db::edge_purge::BATCH_PURGE_CHUNK
        .min(usize::try_from(conn_limit).unwrap_or(1).max(1));

    let mut removed = 0;
    for chunk in entry_ids.chunks(chunk_size) {
        let placeholders: String = std::iter::repeat_n("?", chunk.len())
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!("DELETE FROM librarian_evidence WHERE entry_id IN ({placeholders})");
        removed += conn.execute(&sql, rusqlite::params_from_iter(chunk.iter()))?;
    }
    Ok(removed)
}

/// The ONE hard-delete ceremony for `llm_wiki_entries` rows (PR #201 review
/// finding 8): per doomed id, an `OutboxOperation::Delete` push (keyed on the
/// entity the row itself names), the paired `librarian_evidence` delete and
/// the entry hard-DELETE, then a single batched
/// `purge_edges_for_hard_deleted` sweep — all inside the caller's open
/// transaction, so the arms commit or roll back together.
///
/// This exact four-step shape was hand-rolled in `evidence_repair`,
/// `wiki_forget`, the lib.rs prune and `evidence_regrade` before this fn
/// existed, cross-referenced only by "same shape as" comments — and the one
/// time the ceremony grew an arm (the outbox Delete, issue #132), a missed
/// copy left prisma-outbox replicas serving "forgotten" facts forever. When
/// the ceremony grows another arm (new joined table, read-marker cleanup),
/// it grows HERE once; every hard-delete site gets it by calling this.
///
/// The edge sweep must follow the deletes: edges anchored on a hard-deleted
/// id can never come back, and `purge_edges_for_entries` (the SOFT-delete
/// sweep) deliberately retains a half-live edge, which would strand them
/// forever (#158 contract).
///
/// `doomed` carries `(entry_id, entity_id)` pairs selected by the caller
/// under the same transaction — the outbox is keyed on entity, so pushing
/// the wrong partition would mis-attribute the delete.
pub fn hard_delete_entries(
    conn: &Connection,
    doomed: &[(String, String)],
    now_ms: i64,
) -> Result<()> {
    if doomed.is_empty() {
        return Ok(());
    }
    for (id, entity_id) in doomed {
        push_entries_outbox(
            conn,
            entity_id,
            id,
            crate::db::outbox_format::OutboxOperation::Delete,
            serde_json::json!({ "id": id }),
            now_ms,
        )?;
        conn.execute("DELETE FROM llm_wiki_entries WHERE id = ?1", [id])?;
    }
    let doomed_ids: Vec<String> = doomed.iter().map(|(id, _)| id.clone()).collect();
    delete_librarian_evidence(conn, &doomed_ids)?;
    crate::db::edge_purge::purge_edges_for_hard_deleted(conn, &doomed_ids)?;
    Ok(())
}

/// The evidence blob for an entry, or `None` when no row exists.
///
/// SQLite errors propagate (review round 5): `bundle_io::load_facts` sits on
/// the export path, and swallowing a transient `SQLITE_BUSY` here wrote
/// bundles whose librarian facts carry bare tokens with no paired evidence —
/// importing one elsewhere yields permanently provenance-less rows. Read-only
/// UI callers may degrade defensively, same policy as
/// [`evidence_has_live_chunk`]'s doc contract.
pub fn evidence_json_for_entry(
    conn: &Connection,
    entry_id: &str,
) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT evidence_json FROM librarian_evidence WHERE entry_id = ?1",
        [entry_id],
        |r| r.get::<_, String>(0),
    )
    .optional()
}

/// Strict `proposal_id` extraction from an evidence blob: `Some` only when the
/// blob parses and carries a non-null, non-empty string `proposal_id`.
///
/// Single source of truth for the salvage-vs-drop routing decision (V18 repair
/// paths 4a/4b and bundle apply's legacy-ref salvage — review round 5, finding
/// 10): a JSON-null or absent id resolves by no path, and the strict posture
/// is export-and-delete — never a `proposal_id = ''` evidence row that no
/// retraction could ever match and no proposal could ever be re-attributed
/// through.
pub fn proposal_id_from_evidence_json(evidence_json: &str) -> Option<String> {
    let value = serde_json::from_str::<serde_json::Value>(evidence_json).ok()?;
    let pid = value.get("proposal_id")?.as_str()?.trim();
    if pid.is_empty() {
        None
    } else {
        Some(pid.to_string())
    }
}

/// How an evidence blob is grounded. [`evidence_has_live_chunk`] collapses
/// this to a boolean; commit-time deposit-tier classification (§3.3) needs
/// more — #491 CodeRabbit major: a fact admitted through the quote fallback
/// must still carry `wiki.deposit_default_tier`, so the fallback's matched
/// chunk identities have to survive the gate instead of being discarded at
/// a bare `Ok(true)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvidenceAnchor {
    /// Nothing live — the Phase-1 `unanchored` condition.
    None,
    /// An original entry's own `content_hash` or `chunk_id` resolved.
    Original,
    /// The quote fallback matched at least one chunk uniquely; carries every
    /// matched chunk's rowid (round 2: ALL uniquely grounded quotes, so an
    /// ordinary-document match resolving first cannot mask a later
    /// deposit-document match during tier classification).
    QuoteChunks(Vec<i64>),
}

impl EvidenceAnchor {
    /// The [`evidence_has_live_chunk`] reading of this verdict.
    pub fn is_grounded(&self) -> bool {
        !matches!(self, EvidenceAnchor::None)
    }
}

/// The grounding verdict behind [`evidence_has_live_chunk`], keeping the
/// quote fallback's matched chunk identity for the caller.
///
/// True grounding rules (unchanged): prefers `content_hash` (stable across
/// re-chunks) and falls back to the legacy `chunk_id` rowid **only when the
/// entry carries no usable hash** — a hash lookup that merely finds no row
/// means the content is gone, and falling through to the rowid there would
/// false-positive on rowid reuse. Empty evidence is **not** anchored — that
/// is the Phase-1 `unanchored` condition, not an error. Spec §2.4.
///
/// SQLite errors propagate: callers on destructive paths (the V18 repair)
/// must halt on a DB fault rather than read it as "no live chunk", and the
/// reconcile path in `source_ref_is_still_grounded` downgrades the error to
/// its own fail-safe policy.
///
/// When no anchor is live and the scope is known, a unique quote match inside
/// the scope grounds the blob (#410, spec §3.2) and carries the matched
/// chunk's rowid. #491 CodeRabbit quick win: the doc-scope lookup happens
/// only AFTER the anchor probes miss — a scope-query fault must not fail a
/// blob the global hash probe already grounds.
pub fn evidence_live_anchor(
    conn: &Connection,
    evidence_json: &str,
) -> rusqlite::Result<EvidenceAnchor> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(evidence_json) else {
        return Ok(EvidenceAnchor::None);
    };
    let Some(evidence) = value.get("evidence").and_then(|v| v.as_array()) else {
        return Ok(EvidenceAnchor::None);
    };
    for entry in evidence {
        let hash = entry
            .get("content_hash")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        if let Some(hash) = hash {
            let found: Option<i64> = conn
                .query_row(
                    "SELECT 1 FROM chunks WHERE content_hash = ?1 LIMIT 1",
                    [hash],
                    |r| r.get(0),
                )
                .optional()?;
            if found.is_some() {
                return Ok(EvidenceAnchor::Original);
            }
        } else if let Some(cid) = entry.get("chunk_id").and_then(|v| v.as_i64()) {
            let found: Option<i64> = conn
                .query_row("SELECT 1 FROM chunks WHERE id = ?1 LIMIT 1", [cid], |r| {
                    r.get(0)
                })
                .optional()?;
            if found.is_some() {
                return Ok(EvidenceAnchor::Original);
            }
        }
    }
    // #410 spec §3.2 (owner ruling 2026-12-12): the scope feeds ONLY the
    // quote fallback below. The hash probe above stays global (spec §3.1
    // as amended).
    // #410 spec §3.2: no hash is live under the global probe — try quote
    // resolution against the entry's own document set (never the whole
    // brain: global quote resolution is rejected, spec §7). A unique tier-1
    // or tier-2 match grounds the entry; ambiguous, drifted and unmatched
    // quotes do not (never a silent rescue). An unlinked blob
    // (DocScope::Global) gets no fallback and keeps the global-probe-only
    // behavior.
    let scope = crate::db::quote_match::doc_scope_for(conn, &value)?;
    if let crate::db::quote_match::DocScope::Docs(doc_ids) = &scope {
        let quotes: Vec<&str> = evidence
            .iter()
            .filter_map(|e| e.get("quote").and_then(|v| v.as_str()))
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .collect();
        if !quotes.is_empty() {
            let index = crate::db::quote_match::load_chunk_index_for_docs(conn, doc_ids)?;
            let mut matched = Vec::new();
            for quote in quotes {
                if let crate::db::quote_match::QuoteMatch::One(m) =
                    crate::db::quote_match::match_quote_prefix(conn, &index, quote, &scope)?
                {
                    // Collect EVERY unique match (#491 round 2): the gate is
                    // satisfied by any grounded quote, but tier
                    // classification below must see all of them.
                    matched.push(m.chunk_id);
                }
            }
            if !matched.is_empty() {
                return Ok(EvidenceAnchor::QuoteChunks(matched));
            }
        }
    }
    Ok(EvidenceAnchor::None)
}

/// True iff the evidence blob anchors at least one chunk that still exists.
/// The boolean collapse of [`evidence_live_anchor`]; commit-time tier
/// classification calls the richer verdict directly.
pub fn evidence_has_live_chunk(conn: &Connection, evidence_json: &str) -> rusqlite::Result<bool> {
    Ok(evidence_live_anchor(conn, evidence_json)?.is_grounded())
}

pub(crate) fn now_timestamps() -> (i64, i64) {
    let dur = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    (dur.as_secs() as i64, dur.as_millis() as i64)
}

/// Millisecond-precision "now" used by the two `llm_wiki_entries.deleted_at`
/// reconcile writers (`lib.rs:400` and `lib.rs:1414`) so they match the convention
/// every other writer in the schema uses for this column. Returns `0` if the
/// system clock is somehow before the Unix epoch (would only happen on a
/// pathological test harness).
pub fn ms_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Returns true iff `source_ref` represents a chunk/fact that still exists in
/// the vault. `source_ref` can be either a vault-relative path (legacy
/// producer contract) or the JSON `{"proposal_id":..., "evidence":[...]}`
/// shape produced by `evidence_json_with_hashes` since commit c30f141.
///
/// Empty / null / parse-error → returns `true` (no-op). The reconcile policy is
/// "soft-delete if the reference is *demonstrably* stale", and a row that
/// can't be parsed isn't demonstrably stale — it's a legacy path or a future
/// producer we don't know about yet. Logging is the right response, not
/// deletion. Same defensive policy applies to DB lookup errors — a failing
/// lookup is *not* the same thing as a demonstrably-stale reference, and
/// silently soft-deleting on a broken DB would amplify outages. (This is the
/// contract that the six D-tests in commit.rs lock in.)
/// True while the V20 re-grade's destructive phase has not completed.
///
/// `migrate()` deliberately leaves version 20 unstamped when the re-grade
/// skips its destructive phase (blocked export dir, brain-incomplete), so
/// `MAX(version) < 20` doubles as the durable "recovery pending" marker the
/// reconcile path defers to. A failing lookup is treated as pending — a broken
/// read is not a demonstrably-stale reference (the same defensive policy as
/// every other DB-error branch in `source_ref_is_still_grounded`).
fn v20_regrade_pending(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT COALESCE(MAX(version), 0) < 20 FROM schema_version",
        [],
        |r| r.get(0),
    )
    .unwrap_or(true)
}

pub fn source_ref_is_still_grounded(conn: &Connection, source_ref: &str) -> bool {
    let trimmed = source_ref.trim();
    if trimmed.is_empty() {
        return true;
    }
    // Token rows (librarian_inferred): evidence lives in `librarian_evidence`,
    // not in the ref. Spec §2.3. Strict shape match — see
    // `is_librarian_source_ref_token` for why a prefix test is not enough.
    if is_librarian_source_ref_token(trimmed) {
        let entry_id: Option<String> = conn
            .query_row(
                "SELECT id FROM llm_wiki_entries WHERE source_ref = ?1 LIMIT 1",
                [trimmed],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        let Some(entry_id) = entry_id else {
            warn_source_ref_missing_evidence(trimmed, "no entry for token");
            return true;
        };
        let row: Option<(String, i64, i64)> = conn
            .query_row(
                "SELECT evidence_json, unanchored,
                        COALESCE(adjudication_hold, 0)
                   FROM librarian_evidence WHERE entry_id = ?1",
                [&entry_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .unwrap_or(None);
        return match row {
            // Missing evidence row: defensive, same as the parse-error and
            // DB-error branches below. Never auto-purge. Spec §2.3.
            None => {
                warn_source_ref_missing_evidence(trimmed, "no librarian_evidence row");
                true
            }
            // Phase-1 carve-out REMOVED (Phase-2, spec §2.3): flagged rows
            // are grounded strictly by live-chunk evidence again — EXCEPT
            // while the V20 recovery is pending (PR #201 review finding 1):
            // a flagged row whose exporting purge has not completed must not
            // be soft-deleted here, or the doomed stock disappears from
            // regrade's `deleted_at IS NULL` selection before the export
            // that is its only provenance backup can run (the 7-day prune
            // would then hard-delete it un-exported). migrate() deliberately
            // leaves version 20 unstamped on a skipped destructive phase, so
            // `MAX(version) < 20` is the durable pending marker. Once the
            // regrade settles (or on a brain already at 20+), flagged rows
            // ground strictly again, exactly as §2.3 specifies — EXCEPT rows
            // under adjudication hold (PR #336 T3 M1): `ct evidence re-anchor`
            // marks ambiguous/hash_mismatch-class rows that must not take ANY
            // destructive path (regrade's purge OR this reconcile's soft-delete)
            // until a person adjudicates them.
            Some((json, unanchored, hold)) => {
                // CodeRabbit #336 thread 4539690136: the hold blocks the reconcile
                // INDEPENDENTLY of the flag — regrade's hold-blind re-grounding
                // clear plus the scan/re-anchor race can leave hold = 1 with
                // unanchored = 0 (D7 pins it). The V20 exception stays
                // conditional on the flag: an unheld unflagged row grounds
                // strictly, per §2.3.
                if hold == 1 || (unanchored == 1 && v20_regrade_pending(conn)) {
                    return true;
                }
                match evidence_has_live_chunk(conn, &json) {
                    Ok(live) => live,
                    // Same defensive policy as every other DB-error branch in
                    // this function: a failing lookup is not a demonstrably-stale
                    // reference, so the reconcile path treats it as still-grounded.
                    Err(err) => {
                        warn_source_ref_db_error(trimmed, "librarian_evidence", &err);
                        true
                    }
                }
            }
        };
    }
    // Legacy contract: a plain vault-relative path. Existence-check against
    // `documents.path = ?1` with `status='indexed'`. The legacy producer never
    // started its value with `{`, so the leading-byte test is sufficient.
    //
    // Defensive error handling: if the lookup itself errors (DB I/O,
    // corrupted schema, lock contention), we treat the reference as
    // *still-grounded* — same policy as the parse-error branch below. A DB
    // failure is not the same thing as a demonstrably-stale reference; the
    // reconcile policy is "soft-delete iff the reference is *demonstrably*
    // stale", and silently soft-deleting on a broken DB would amplify
    // outages. `unwrap_or(None)` previously collapsed the two cases
    // (NoRows vs Err) and could over-delete during DB faults. The operator
    // sees a warning either way.
    if !trimmed.starts_with('{') {
        match conn.query_row(
            "SELECT 1 FROM documents WHERE path = ?1 AND status = 'indexed' LIMIT 1",
            [trimmed],
            |r| r.get::<_, i64>(0),
        ) {
            Ok(_) => return true,
            Err(rusqlite::Error::QueryReturnedNoRows) => return false,
            Err(err) => {
                warn_source_ref_db_error(trimmed, "documents.path", &err);
                return true;
            }
        }
    }
    // New contract: JSON shape. Defensive parse — see comment above.
    let value: serde_json::Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(err) => {
            warn_source_ref_parse_error(trimmed, &err);
            return true;
        }
    };
    let evidence = match value.get("evidence").and_then(|v| v.as_array()) {
        Some(arr) => arr,
        None => return true,
    };
    // Collect chunk_ids; if the entry has no evidence (e.g. an empty-evidence
    // JSON blob — user_stated facts now carry NULL refs instead) it's not
    // librarian-grounded and we leave it alone.
    let chunk_ids: Vec<i64> = evidence
        .iter()
        .filter_map(|entry| entry.get("chunk_id").and_then(|v| v.as_i64()))
        .collect();
    if chunk_ids.is_empty() {
        return true;
    }
    // Any surviving chunk keeps the fact partially grounded; the soft-delete
    // policy only fires when *every* underlying chunk is gone. Same
    // defensive-on-error rule as the legacy branch above.
    for chunk_id in &chunk_ids {
        match conn.query_row(
            "SELECT 1 FROM chunks WHERE id = ?1 LIMIT 1",
            [chunk_id],
            |r| r.get::<_, i64>(0),
        ) {
            Ok(_) => return true,
            Err(rusqlite::Error::QueryReturnedNoRows) => continue,
            Err(err) => {
                warn_source_ref_db_error(&format!("chunk_id={chunk_id}"), "chunks.id", &err);
                return true;
            }
        }
    }
    false
}

#[cfg(feature = "mcp-server")]
fn warn_source_ref_parse_error(source_ref: &str, err: &serde_json::Error) {
    tracing::warn!(
        target: "ct::reconcile",
        source_ref = %source_ref,
        error = %err,
        "source_ref is JSON-looking but unparseable; treating as still-grounded (defensive)"
    );
}

#[cfg(not(feature = "mcp-server"))]
fn warn_source_ref_parse_error(source_ref: &str, err: &serde_json::Error) {
    eprintln!(
        "[ct::reconcile WARN] source_ref is JSON-looking but unparseable; treating as still-grounded: source_ref={source_ref:?} error={err}"
    );
}

#[cfg(feature = "mcp-server")]
fn warn_source_ref_missing_evidence(source_ref: &str, reason: &str) {
    tracing::warn!(
        target: "ct::reconcile",
        source_ref = %source_ref,
        reason = %reason,
        "librarian token has no evidence row; treating as still-grounded (defensive)"
    );
}

#[cfg(not(feature = "mcp-server"))]
fn warn_source_ref_missing_evidence(source_ref: &str, reason: &str) {
    eprintln!(
        "[ct::reconcile WARN] librarian token has no evidence row; treating as still-grounded: \
         source_ref={source_ref:?} reason={reason}"
    );
}

/// Logs a reconcile-path DB lookup failure so operators can see when the
/// grounding check ran into an error (vs. a definitive NoRows). Same
/// defensive "still-grounded" policy as the parse-error branch — we
/// refuse to soft-delete when the lookup itself didn't succeed.
#[cfg(feature = "mcp-server")]
fn warn_source_ref_db_error(source_ref: &str, lookup: &str, err: &rusqlite::Error) {
    tracing::warn!(
        target: "ct::reconcile",
        source_ref = %source_ref,
        lookup = %lookup,
        error = %err,
        "source_ref DB lookup failed; treating as still-grounded (defensive)"
    );
}

#[cfg(not(feature = "mcp-server"))]
fn warn_source_ref_db_error(source_ref: &str, lookup: &str, err: &rusqlite::Error) {
    eprintln!(
        "[ct::reconcile WARN] source_ref DB lookup failed; treating as still-grounded: source_ref={source_ref:?} lookup={lookup:?} error={err}"
    );
}

fn effective_payload(item: &LoadedItem, decision: &ItemDecision) -> serde_json::Value {
    decision
        .edited_payload
        .clone()
        .or(item.edited_payload.clone())
        .unwrap_or_else(|| item.payload.clone())
}

pub(crate) fn load_proposal(conn: &Connection, proposal_id: &str) -> Result<LoadedProposal> {
    let row = conn
        .query_row(
            "SELECT kind, entity_id, proposed_name, proposed_type, created_at, status
             FROM curated_proposals WHERE id = ?1",
            [proposal_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                ))
            },
        )
        .optional()?
        .context("proposal not found")?;
    let (kind_str, entity_id, proposed_name, proposed_type, created_at, status) = row;
    Ok(LoadedProposal {
        id: proposal_id.to_string(),
        kind: ProposalKind::from_db(&kind_str)?,
        entity_id,
        proposed_name,
        proposed_type,
        created_at,
        status,
    })
}

pub(crate) fn load_items(conn: &Connection, proposal_id: &str) -> Result<Vec<LoadedItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, item_type, target_id, payload, evidence, edited_payload
         FROM curated_proposal_items
         WHERE proposal_id = ?1
         ORDER BY rowid ASC",
    )?;
    let rows = stmt.query_map([proposal_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, Option<String>>(5)?,
        ))
    })?;

    let mut items = Vec::new();
    for row in rows {
        let (id, item_type, target_id, payload_raw, evidence_raw, edited_raw) = row?;
        let payload: serde_json::Value = serde_json::from_str(&payload_raw)
            .with_context(|| format!("invalid payload JSON on item {id}"))?;
        let evidence: Vec<StoredEvidenceChunk> = serde_json::from_str(&evidence_raw)
            .with_context(|| format!("invalid evidence JSON on item {id}"))?;
        let edited_payload = edited_raw
            .map(|s| serde_json::from_str(&s))
            .transpose()
            .with_context(|| format!("invalid edited_payload JSON on item {id}"))?;
        items.push(LoadedItem {
            id,
            item_type,
            target_id,
            payload,
            evidence,
            edited_payload,
        });
    }
    Ok(items)
}

/// CodeRabbit c4139826 (Minor, Data Integrity — concurrent rename): re-read
/// each item's `payload` + `edited_payload` through the OPEN WRITE
/// transaction and update `items` in place, so the commit loop applies the
/// CURRENT payload instead of the pre-tx cached read. `resolve_proposal_with`
/// calls this right after BEGIN IMMEDIATE: a concurrent areas rename holds
/// the write lock across its pending-payload sweep and can commit between
/// the resolver's pre-tx read and the resolver's own transaction (desktop
/// handlers hold the app lock; the CLI review path does not) — without the
/// reload, the fact lands in the retired area after the rename already
/// reported success. The rename's sweep rewrites only the top-level `area`
/// token (the body is untouched), so the pre-tx embedding precompute still
/// matches the reloaded body; an `edited_payload` mentioning `area` refused
/// the rename outright (`sweep_rewrite_payload`), so a surviving edit cannot
/// be stale in this dimension. A row that vanished between load and
/// transaction fails closed.
fn reload_items_payloads(
    tx: &rusqlite::Transaction,
    proposal_id: &str,
    items: &mut [LoadedItem],
) -> Result<()> {
    let mut reload = tx.prepare(
        "SELECT payload, edited_payload FROM curated_proposal_items
         WHERE id = ?1 AND proposal_id = ?2",
    )?;
    for item in items {
        let (payload_raw, edited_raw): (String, Option<String>) = reload
            .query_row(rusqlite::params![item.id, proposal_id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(|e| {
                anyhow::anyhow!(
                    "item {} vanished or became unreadable between load and transaction: {e}",
                    item.id
                )
            })?;
        item.payload = serde_json::from_str(&payload_raw)
            .with_context(|| format!("invalid payload JSON on item {} at reload", item.id))?;
        item.edited_payload = edited_raw
            .map(|s| serde_json::from_str(&s))
            .transpose()
            .with_context(|| {
                format!("invalid edited_payload JSON on item {} at reload", item.id)
            })?;
    }
    Ok(())
}

fn entity_display_name(conn: &Connection, entity_id: &str) -> Result<String> {
    let name: Option<String> = conn
        .query_row(
            "SELECT name FROM curated_entities WHERE id = ?1",
            [entity_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(name.unwrap_or_else(|| entity_id.to_string()))
}

/// The `curated_entities` names for both endpoints of one edge, `None` for an
/// id that names no curated entity — which includes every `llm_wiki_entries`
/// endpoint, since an edge endpoint may live in either space
/// (`resolve_edge_ref`).
///
/// Tombstones are deliberately INCLUDED, as defence in depth. Since the
/// endpoint-liveness check in `resolve_edge_ref`, a tombstoned endpoint is
/// dropped before it ever reaches this guard, so on the commit path the
/// filter would make no difference today. It stays permissive anyway:
/// filtering tombstones out here would return `(None, None)` for a same-name
/// pair of soft-deleted entities and let the #189 guard fall through on
/// exactly the rows it exists to catch, which is the wrong failure mode to
/// build in if a future caller reaches this helper by another route. A
/// same-name pair is a dedupe artifact whether or not either half is
/// tombstoned.
///
/// Both endpoints are read in one statement: the guard always probes both,
/// and a self-edge (`source == target`) legitimately matches a single row,
/// which both names then take.
fn curated_entity_names(
    conn: &Connection,
    source_id: &str,
    target_id: &str,
) -> Result<(Option<String>, Option<String>)> {
    let mut stmt = conn.prepare("SELECT id, name FROM curated_entities WHERE id IN (?1, ?2)")?;
    let mut by_id: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let rows = stmt.query_map(params![source_id, target_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (id, name) = row?;
        by_id.insert(id, name);
    }
    Ok((by_id.get(source_id).cloned(), by_id.get(target_id).cloned()))
}

fn trigger_source_label(conn: &Connection, proposal_id: &str) -> Result<String> {
    let basename = |p: &str| p.rsplit('/').next().unwrap_or(p).to_string();
    let path: Option<String> = conn
        .query_row(
            "SELECT d.path
             FROM curated_proposal_sources s
             JOIN documents d ON d.id = s.doc_id
             WHERE s.proposal_id = ?1 AND s.role = 'trigger'
             LIMIT 1",
            [proposal_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(p) = path {
        return Ok(basename(&p));
    }
    let fallback: Option<String> = conn
        .query_row(
            "SELECT d.path
             FROM curated_proposal_sources s
             JOIN documents d ON d.id = s.doc_id
             WHERE s.proposal_id = ?1
             LIMIT 1",
            [proposal_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(p) = fallback {
        return Ok(basename(&p));
    }
    // Issue #211 spec D3: a source deleted while the proposal was pending is
    // still named before giving up. The shared helper orders trigger first.
    Ok(
        crate::db::proposals::deleted_source_paths_for_proposal(conn, proposal_id)?
            .first()
            .map(|p| basename(p))
            .unwrap_or_else(|| "unknown source".into()),
    )
}

pub(crate) fn fact_title_from_body(body: &str) -> String {
    let line = body.lines().next().unwrap_or(body).trim();
    if line.is_empty() {
        return "Untitled fact".into();
    }
    if line.chars().count() > 120 {
        let truncated: String = line.chars().take(117).collect();
        format!("{truncated}...")
    } else {
        line.to_string()
    }
}

/// Build a `source_ref` payload where each evidence entry's `content_hash`
/// is resolved from the `chunks` table. The chunk row is the authoritative
/// source of truth — the proposal's in-memory value (which may be empty for
/// legacy fixtures) is preferred only when non-empty, otherwise we look up
/// the chunk row. Returns an empty string when the chunk row is missing so
/// stale proposals don't surface a bogus hash. Real SQLite errors from the
/// lookup propagate as `Err` rather than being silently swallowed — a
/// poisoned connection or schema drift should fail the commit, not write
/// an empty hash into `source_ref`.
/// The tier to stamp on an entry with this evidence, or `None` to leave it
/// unclassified (the working-entry posture).
///
/// Deposit provenance is the only classification a writer can make with
/// certainty, matching the backfill's scope (spec §3.3): an entry is
/// deposit-origin when any evidence chunk resolves to a document under the
/// agent deposit directory. Anything else stays NULL rather than guessing.
///
/// Evidence resolves by `content_hash` when present and by `chunk_id`
/// otherwise, mirroring `evidence_json_with_hashes`'s own precedence — a
/// post-migration write may carry only the hash, and a `chunk_id` surviving
/// a rechunk can be stale while the content_hash is what the source_ref
/// actually persists. Hash-first keeps write-time classification consistent
/// with the persisted provenance.
fn deposit_origin_tier(
    conn: &Connection,
    evidence: &[StoredEvidenceChunk],
    deposit_tier: &str,
) -> Result<Option<String>> {
    for e in evidence {
        let path: Option<String> = if !e.content_hash.is_empty() {
            conn.query_row(
                "SELECT d.path FROM chunks c
                   JOIN documents d ON d.id = c.doc_id
                  WHERE c.content_hash = ?1",
                [&e.content_hash],
                |r| r.get(0),
            )
            .optional()?
        } else if let Some(cid) = e.chunk_id {
            conn.query_row(
                "SELECT d.path FROM chunks c
                   JOIN documents d ON d.id = c.doc_id
                  WHERE c.id = ?1",
                [cid],
                |r| r.get(0),
            )
            .optional()?
        } else {
            None
        };
        if path
            .as_deref()
            .is_some_and(crate::vault::safe_path::is_deposit_path)
        {
            return Ok(Some(deposit_tier.to_string()));
        }
    }
    Ok(None)
}

/// #491 CodeRabbit major: deposit-tier classification for a fact admitted
/// through the quote fallback. The fallback's matched chunk is the only live
/// anchor such a fact has — its document decides the deposit classification
/// by the same rule [`deposit_origin_tier`] applies to original anchors.
fn quote_chunk_deposit_tier(
    conn: &Connection,
    chunk_id: i64,
    deposit_tier: &str,
) -> Result<Option<String>> {
    let path: Option<String> = conn
        .query_row(
            "SELECT d.path FROM chunks c
               JOIN documents d ON d.id = c.doc_id
              WHERE c.id = ?1",
            [chunk_id],
            |r| r.get(0),
        )
        .optional()?;
    if path
        .as_deref()
        .is_some_and(crate::vault::safe_path::is_deposit_path)
    {
        Ok(Some(deposit_tier.to_string()))
    } else {
        Ok(None)
    }
}

fn evidence_json_with_hashes(
    conn: &Connection,
    proposal_id: &str,
    item: &LoadedItem,
) -> Result<String> {
    let evidence = &item.evidence;
    let mut entries = Vec::with_capacity(evidence.len());
    for e in evidence {
        // Always prefer the chunk row's content_hash (truth on disk)
        // over the proposal's in-memory value (which may be empty).
        let resolved_hash: String = if !e.content_hash.is_empty() {
            e.content_hash.clone()
        } else if let Some(cid) = e.chunk_id {
            // `.optional()` collapses the "row missing" case to `Ok(None)`
            // (legitimate — stale proposals reference chunks that no
            // longer exist) while letting rusqlite errors propagate so a
            // poisoned connection or schema drift fails the commit.
            let from_row: Option<String> = conn
                .query_row(
                    "SELECT content_hash FROM chunks WHERE id = ?1",
                    [cid],
                    |r| r.get(0),
                )
                .optional()?;
            from_row.unwrap_or_default()
        } else {
            String::new()
        };
        entries.push(serde_json::json!({
            "chunk_id": e.chunk_id,
            "content_hash": resolved_hash,
            "quote": e.quote,
            "start_line": e.start_line,
            "end_line": e.end_line,
            "source_kind": e.source_kind,
        }));
    }
    let mut blob = serde_json::json!({
        "proposal_id": proposal_id,
        "evidence": entries,
    });
    // Which document versions the evidence was read from, as the producer
    // recorded them at read time. The disk may have moved on since, so there
    // is no commit-time fallback: unrecorded suppresses nothing.
    if let Some(docs) = item.payload["source_docs"]
        .as_array()
        .filter(|docs| !docs.is_empty())
    {
        blob["source_docs"] = docs.clone().into();
    }
    Ok(blob.to_string())
}

/// The temporal columns a fact outbox payload carries (#346 W2): the
/// receiver must see a row's statement date and supersession link, and a
/// producer that re-publishes a retired row must not send the link as null.
#[derive(Debug, Clone, Default)]
pub(crate) struct FactTemporal {
    pub(crate) valid_from: Option<i64>,
    pub(crate) superseded_by: Option<String>,
    /// A number, not `i64`: a fractional REAL publishes as stored.
    pub(crate) superseded_at: Option<serde_json::Number>,
}

impl FactTemporal {
    /// Read the columns of `entry_id`. The numeric columns are read untyped:
    /// a malformed value publishes as null rather than failing the writer
    /// (issue #413).
    pub(crate) fn load(conn: &Connection, entry_id: &str) -> rusqlite::Result<Self> {
        conn.query_row(
            "SELECT valid_from, superseded_by, superseded_at
               FROM llm_wiki_entries WHERE id = ?1",
            [entry_id],
            |r| Self::from_row(r, 0),
        )
    }

    /// [`Self::load`] for a bulk producer: one query per batch of ids, not one
    /// per row. An id with no row has no key.
    pub(crate) fn load_many(
        conn: &Connection,
        entry_ids: &[String],
    ) -> rusqlite::Result<std::collections::HashMap<String, Self>> {
        let mut out = std::collections::HashMap::with_capacity(entry_ids.len());
        // Under SQLite's bound-variable limit.
        for batch in entry_ids.chunks(500) {
            let placeholders = vec!["?"; batch.len()].join(",");
            let mut stmt = conn.prepare(&format!(
                "SELECT valid_from, superseded_by, superseded_at, id
                   FROM llm_wiki_entries WHERE id IN ({placeholders})"
            ))?;
            let rows = stmt.query_map(rusqlite::params_from_iter(batch), |r| {
                Ok((r.get::<_, String>(3)?, Self::from_row(r, 0)?))
            })?;
            for row in rows {
                let (id, temporal) = row?;
                out.insert(id, temporal);
            }
        }
        Ok(out)
    }

    /// The loaders' one decoding rule; `first` is the `valid_from` column,
    /// followed by `superseded_by` and `superseded_at`.
    pub(crate) fn from_row(r: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            valid_from: integer_or_absent(r, first)?,
            superseded_by: r.get(first + 1)?,
            superseded_at: match r.get_ref(first + 2)? {
                rusqlite::types::ValueRef::Integer(i) => Some(i.into()),
                rusqlite::types::ValueRef::Real(f) => serde_json::Number::from_f64(f),
                _ => None,
            },
        })
    }
}

/// An INTEGER temporal column, else absent. Classified on the borrowed value:
/// converting invalid UTF-8 TEXT to an owned `Value` panics.
pub(crate) fn integer_or_absent(
    r: &rusqlite::Row<'_>,
    index: usize,
) -> rusqlite::Result<Option<i64>> {
    Ok(match r.get_ref(index)? {
        rusqlite::types::ValueRef::Integer(i) => Some(i),
        _ => None,
    })
}

#[allow(clippy::too_many_arguments)]
/// Carry struct for the columns a fact snapshot must replay verbatim: the
/// OKF v0.3 storage pair (`stale_after_raw`, `okf_extra`; engine migration
/// v20, CT V34) and the stored usage pair (`last_accessed_at`,
/// `access_count`; issue #459). Deliberately NO `Default` impl and PRIVATE
/// fields — every value comes from one of four constructors, each legal at
/// exactly one class of site (spec 2026-12-08-access-pair-carry §3.1):
///
/// - `absent_at_writer()` — v0.3 `None`, usage `{None, 0}`: fresh-id
///   INSERTs only (`commit_fact_add`, `supersede_with_new_row`'s new row,
///   `commit_task_add`, `create_task`, the bundle task import).
/// - `from_row(r, first)` — reads all four columns, `first..first+3`, in
///   the order `stale_after_raw, okf_extra, last_accessed_at,
///   access_count`: fact snapshot emitters only.
/// - `from_task_row(r, first)` — reads the two v0.3 columns, binds usage
///   `{None, 0}`: the task emitters (the task payload carries
///   no usage keys).
/// - `from_bundle_profile(last_accessed_at, access_count)` — v0.3 `None`,
///   the parsed usage pair: the bundle fact import only.
///
/// Never mint a NULL / zero value any other way at a snapshot emitter — it
/// fabricates an explicit clear on the wire.
pub(crate) struct OkfV03Cols {
    stale_after_raw: Option<String>,
    okf_extra: Option<String>,
    last_accessed_at: Option<i64>,
    access_count: i64,
}

impl OkfV03Cols {
    /// The writer is the authority for the row's full content and holds
    /// no access data: a fresh-id INSERT (fact or task) or a bundle
    /// task-import row. Task SNAPSHOT emitters are NOT legal sites —
    /// they take `from_task_row` (the Q1 ruling). It binds the access
    /// pair `{None, 0}`. NEVER legal at a fact snapshot emitter (spec
    /// §2.3) — there it fabricates an explicit clear on the wire.
    pub(crate) const fn absent_at_writer() -> Self {
        Self {
            stale_after_raw: None,
            okf_extra: None,
            last_accessed_at: None,
            access_count: 0,
        }
    }

    /// Read all four carried columns from a fact row whose SELECT appends
    /// `stale_after_raw, okf_extra, last_accessed_at, access_count`
    /// starting at column `first`.
    pub(crate) fn from_row(r: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            stale_after_raw: r.get(first)?,
            okf_extra: r.get(first + 1)?,
            last_accessed_at: r.get(first + 2)?,
            access_count: r.get(first + 3)?,
        })
    }

    /// Read the v0.3 pair from a task row whose SELECT appends
    /// `stale_after_raw, okf_extra` starting at column `first`. Tasks carry
    /// no usage pair on the wire, so usage binds `{None, 0}` (never read).
    pub(crate) fn from_task_row(r: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            stale_after_raw: r.get(first)?,
            okf_extra: r.get(first + 1)?,
            last_accessed_at: None,
            access_count: 0,
        })
    }

    /// A bundle fact import: the llm-wiki/1|2 profile cannot carry v0.3
    /// fields (writer-authoritative `None`), but it does carry the usage
    /// pair — bind the parsed values.
    pub(crate) const fn from_bundle_profile(
        last_accessed_at: Option<i64>,
        access_count: i64,
    ) -> Self {
        Self {
            stale_after_raw: None,
            okf_extra: None,
            last_accessed_at,
            access_count,
        }
    }

    pub(crate) fn stale_after_raw(&self) -> Option<&str> {
        self.stale_after_raw.as_deref()
    }

    pub(crate) fn okf_extra(&self) -> Option<&str> {
        self.okf_extra.as_deref()
    }

    pub(crate) const fn last_accessed_at(&self) -> Option<i64> {
        self.last_accessed_at
    }

    pub(crate) const fn access_count(&self) -> i64 {
        self.access_count
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn wiki_fact_outbox_payload(
    id: &str,
    entity_id: &str,
    title: &str,
    body: &str,
    tags: &[String],
    confidence: &str,
    source_type: &str,
    source_hash: Option<&str>,
    source_ref: &str,
    okf_type: Option<&str>,
    okf_sources: Option<&str>,
    okf_verified: Option<&str>,
    okf_usage_window: Option<&str>,
    created_at: i64,
    updated_at: i64,
    deleted_at: Option<i64>,
    lifecycle_status: Option<&str>,
    stale_after: Option<i64>,
    generated_by: Option<&str>,
    last_verified_at: Option<i64>,
    last_verified_by: Option<&str>,
    area: Option<&str>,
    temporal: &FactTemporal,
    okf_v03: &OkfV03Cols,
) -> serde_json::Value {
    serde_json::json!({
        "valid_from": temporal.valid_from,
        "superseded_by": temporal.superseded_by,
        "superseded_at": temporal.superseded_at,
        "id": id,
        "entity_id": entity_id,
        "title": title,
        "body": body,
        "tags": tags,
        "confidence": confidence,
        "source_type": source_type,
        "source_hash": source_hash,
        "source_ref": source_ref,
        "okf_type": okf_type,
        "okf_sources": okf_sources,
        "okf_verified": okf_verified,
        "okf_usage_window": okf_usage_window,
        "lifecycle_status": lifecycle_status,
        "stale_after": stale_after,
        "generated_by": generated_by,
        "last_verified_at": last_verified_at,
        "last_verified_by": last_verified_by,
        "area": area,
        "created_at": created_at,
        "updated_at": updated_at,
        "last_accessed_at": okf_v03.last_accessed_at(),
        "access_count": okf_v03.access_count(),
        "stale_after_raw": okf_v03.stale_after_raw(),
        "okf_extra": okf_v03.okf_extra(),
        "deleted_at": deleted_at,
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn wiki_task_outbox_payload(
    id: &str,
    entity_id: &str,
    description: &str,
    status: &str,
    priority: i64,
    created_at: i64,
    updated_at: i64,
    resolved_at: Option<i64>,
    deleted_at: Option<i64>,
    okf_type: Option<&str>,
    okf_sources: Option<&str>,
    okf_verified: Option<&str>,
    okf_usage_window: Option<&str>,
    lifecycle_status: Option<&str>,
    stale_after: Option<i64>,
    generated_by: Option<&str>,
    last_verified_at: Option<i64>,
    last_verified_by: Option<&str>,
    okf_v03: &OkfV03Cols,
) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "entity_id": entity_id,
        "description": description,
        "status": status,
        "priority": priority,
        "created_at": created_at,
        "updated_at": updated_at,
        "resolved_at": resolved_at,
        "deleted_at": deleted_at,
        "okf_type": okf_type,
        "okf_sources": okf_sources,
        "okf_verified": okf_verified,
        "okf_usage_window": okf_usage_window,
        "lifecycle_status": lifecycle_status,
        "stale_after": stale_after,
        "generated_by": generated_by,
        "last_verified_at": last_verified_at,
        "last_verified_by": last_verified_by,
        "stale_after_raw": okf_v03.stale_after_raw(),
        "okf_extra": okf_v03.okf_extra(),
    })
}

pub(crate) fn push_entries_outbox(
    conn: &Connection,
    entity_id: &str,
    record_id: &str,
    operation: OutboxOperation,
    payload: serde_json::Value,
    created_at_ms: i64,
) -> Result<()> {
    outbox_format::push_outbox_row(
        conn,
        &OutboxPushParams {
            entity_id: entity_id.into(),
            table_name: "entries".into(),
            record_id: record_id.into(),
            operation,
            payload,
        },
        Some(created_at_ms),
    )?;
    Ok(())
}

pub(crate) fn push_tasks_outbox(
    conn: &Connection,
    entity_id: &str,
    record_id: &str,
    operation: OutboxOperation,
    payload: serde_json::Value,
    created_at_ms: i64,
) -> Result<()> {
    outbox_format::push_outbox_row(
        conn,
        &OutboxPushParams {
            entity_id: entity_id.into(),
            table_name: "tasks".into(),
            record_id: record_id.into(),
            operation,
            payload,
        },
        Some(created_at_ms),
    )?;
    Ok(())
}

fn parse_string_field(payload: &serde_json::Value, field: &str) -> Result<String> {
    payload
        .get(field)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .with_context(|| format!("missing or invalid `{field}` in payload"))
}

fn parse_tags(payload: &serde_json::Value) -> Vec<String> {
    payload
        .get("tags")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn create_entity_if_needed(
    tx: &crate::db::entity_gate::ImmediateTx<'_>,
    policy: &crate::config::IngestPolicy,
    proposal: &LoadedProposal,
    accepted_any: bool,
    now_secs: i64,
) -> Result<(Option<String>, bool)> {
    if !accepted_any || proposal.kind != ProposalKind::NewEntity {
        return Ok((proposal.entity_id.clone(), false));
    }
    if proposal.entity_id.is_some() {
        return Ok((proposal.entity_id.clone(), false));
    }
    let name = proposal
        .proposed_name
        .clone()
        .context("new_entity proposal missing proposed_name")?;
    let proposed_type = proposal.proposed_type.clone();
    let entity_id = generate_llm_id("ent_");

    // Resolve the gate for this NEW-entity mint (LLM synthesis path,
    // spec R2.4.2 / §2.5). Source paths come from the proposal's
    // `curated_proposal_sources` rows; rung 2's `folder_ontology` lookup
    // walks every path and strict-wins across them (R2.3.3).
    let conn: &Connection = tx;
    let source_paths = load_proposal_source_paths(conn, &proposal.id)?;
    let (decision, gate) =
        crate::db::entity_gate::resolve_production_gate(tx, policy, &entity_id, &source_paths);
    let proposed_label = proposed_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    // The helper does the gate check + the insert (or refusal). For the
    // LLM synthesis path the SKIP-path behavior is today's: the proposed
    // label lands verbatim (no vocabulary to violate, r2-M2a — the
    // `'concept'` literal only for a label-less proposal) AND a
    // `gate_skipped` ledger row records the origin (R2.4.6 r21). The
    // helper does NOT insert on Skip — we land the row ourselves here so
    // the proposal's `entity_id` is stamped and the existing flow
    // proceeds.
    let outcome = crate::db::entity_gate::shared_insert_entity(
        tx,
        Some(&entity_id),
        &name,
        proposed_label,
        "",
        now_secs,
        decision.clone(),
        false,
    )?;

    match &outcome {
        crate::db::entity_gate::AdmitOutcome::Skipped { .. } => {
            // SKIP path: no gate ran, so there is no vocabulary to
            // violate — today's behavior stands: the proposed label lands
            // verbatim, the `'concept'` literal only when there is none.
            // The helper did NOT insert; land the row so the proposal flow
            // proceeds. The ledger row goes after (the SKIP branch of
            // `write_origin_ledger_for_outcome`).
            crate::db::entity_gate::land_skipped_entity(
                tx,
                &entity_id,
                &name,
                proposed_label,
                "",
                now_secs,
            )?;
        }
        crate::db::entity_gate::AdmitOutcome::Held { reason, .. } => {
            // SG6 (spec §2.4.5): a Held mint FAILS the resolution with a
            // Held-specific error naming the ontology-gate cause. The
            // erroring `?`/return drops the `ImmediateTx`, whose rollback
            // undoes anything this resolution wrote — so the proposal
            // STAYS `pending` and its facts are NOT dropped (they re-enter
            // when the manifest names a fallback / declares node types).
            // Important-3 (final review): the pre-fix code returned
            // `Ok((None, false))` and relied on the generic
            // "proposal has no entity_id" bail further down — safety by
            // accident, with no §2.4.5 diagnostic.
            bail!(
                "ontology gate held (§2.4.5) the new-entity mint for proposal {} ({}): {reason}. \
                 The proposal stays pending and its facts are kept; retry once the \
                 cause is fixed",
                proposal.id,
                proposal.proposed_name.as_deref().unwrap_or("unnamed")
            );
        }
        _ => {
            // Helper inserted (AdmittedDeclared / Aliased / DegradedToFallback).
        }
    }

    // Ledger row — first-origin-wins via INSERT OR IGNORE. The skip row's
    // `source_directory` is the `off` folder when rung 2 caused the SKIP
    // (R2.4.6 r21), carried on the ladder's NodeGateDecision.
    crate::db::entity_gate::write_gate_origin_ledger(
        tx,
        &entity_id,
        &outcome,
        decision,
        gate.source_directory.as_deref(),
    )?;

    tx.execute(
        "UPDATE curated_proposals SET entity_id = ?1 WHERE id = ?2",
        params![entity_id, proposal.id],
    )?;
    Ok((Some(entity_id), true))
}

/// Load the source document paths for an LLM proposal. The gate walks every
/// path and strict-wins across them (R2.3.3 — same asymmetry as edges).
fn load_proposal_source_paths(conn: &Connection, proposal_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT d.path
         FROM curated_proposal_sources s
         JOIN documents d ON d.id = s.doc_id
         WHERE s.proposal_id = ?1",
    )?;
    let rows: Vec<String> = stmt
        .query_map([proposal_id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn resolve_edge_ref(
    conn: &Connection,
    value: &serde_json::Value,
    entity_id: &str,
) -> Result<Option<String>> {
    if value == "self" || value.as_str() == Some("self") {
        // `"self"` names the entity the commit is writing to, but that entity
        // is not automatically live. `ctx.entity_id` falls back to
        // `proposal.entity_id` — the id stored on the pending proposal row —
        // and nothing between the proposal being raised and being resolved
        // keeps that entity alive. A proposal that outlives a soft-delete of
        // its own entity therefore reaches here naming a tombstone.
        //
        // Returning it verbatim minted exactly the edge the `existing_id`
        // branch below refuses: paired with a live endpoint it is half-live,
        // and `edge_purge` retains a half-live edge on purpose (module docs),
        // so no later cascade ever collects it.
        //
        // `unwrap_or_default()` at the `CommitContext` construction also makes
        // `entity_id` the empty string when a proposal carries no entity at
        // all; no row has that id, so the same check drops those too.
        if !crate::db::edge_purge::endpoint_is_live(conn, entity_id)? {
            eprintln!(
                "[commit] edge endpoint \"self\" resolves to entity {entity_id:?}, which names \
                 no live row in llm_wiki_entries, curated_entities, or llm_wiki_tasks; dropping \
                 the edge item. A dangling endpoint is never written."
            );
            return Ok(None);
        }
        return Ok(Some(entity_id.to_string()));
    }
    if let Some(id) = value.get("existing_id").and_then(|v| v.as_str()) {
        // An endpoint the purge path would call dead must not be written.
        //
        // This branch used to return the id verbatim — no existence check, no
        // `deleted_at` check — while the `new_name` branch below has always
        // refused a missing-or-tombstoned name. That asymmetry let a proposal
        // naming a hallucinated or soft-deleted endpoint mint an edge, and
        // `edge_purge` retains a **half-live** edge on purpose (module docs),
        // so such an edge dangles for as long as its live partner survives —
        // no later cascade ever collects it. The okf-backend-migration design
        // states the contract this restores: "an unresolved ref auto-rejects
        // that item with a recorded reason — a dangling id is never written."
        //
        // `None` drops the item into `dropped_edges`, matching every other
        // unresolvable-endpoint branch; the log makes the drop attributable,
        // since a dead id is otherwise indistinguishable from a live one in
        // the proposal payload.
        // Task 7 (r15-m4): a candidate echoed back by id may name a
        // merged-away loser — resolve to the survivor first so the edge
        // anchors on the entity recall shows.
        let resolved_id = crate::db::entities::resolve_entity_id(conn, id)?;
        if !crate::db::edge_purge::endpoint_is_live(conn, &resolved_id)? {
            eprintln!(
                "[commit] edge endpoint {id:?} names no live row in llm_wiki_entries, \
                 curated_entities, or llm_wiki_tasks; dropping the edge item for entity \
                 {entity_id}. A dangling endpoint is never written."
            );
            return Ok(None);
        }
        return Ok(Some(resolved_id));
    }
    if let Some(name) = value.get("new_name").and_then(|v| v.as_str()) {
        // Deterministic (review finding: a bare `LIMIT 1` let SQLite pick
        // any of several same-name duplicates). An exact-case match wins;
        // otherwise a case-insensitive one (the merge scan case-folds names,
        // so "Adrian"/"adrian" are the same duplicate group). Ties break on
        // the byte-wise lowest id — the survivor the merge pass itself
        // would pick (R2.7.3), so the edge anchors where the merge lands.
        let resolved: Option<String> = conn
            .query_row(
                "SELECT id FROM live_entities
                 WHERE name = ?1 COLLATE NOCASE AND deleted_at IS NULL
                 ORDER BY (name = ?1) DESC, id
                 LIMIT 1",
                [name],
                |r| r.get(0),
            )
            .optional()?;
        return Ok(resolved);
    }
    bail!("unsupported edge endpoint reference: {value}");
}

/// A RETIRED copy of the body suppresses a re-statement only when it came
/// from the same unchanged source: same document, same document hash. A row
/// whose evidence records no source suppresses nothing.
fn retired_copy_of_same_source(
    conn: &Connection,
    ctx: &CommitContext,
    normalized: &str,
    evidence_json: &str,
) -> Result<bool> {
    let incoming = source_docs_of(evidence_json);
    if incoming.is_empty() {
        return Ok(false);
    }
    let cluster = crate::db::entities::cluster_ids(conn, &ctx.entity_id)?;
    // The ids are positional, `:now` follows them.
    let retired = crate::wisdom_match::superseded_in_effect_sql()
        .replace(":now", &format!("?{}", cluster.len() + 1));
    let mut stmt = conn.prepare(&format!(
        "SELECT e.body, l.evidence_json
           FROM llm_wiki_entries e
           JOIN librarian_evidence l ON l.entry_id = e.id
          WHERE e.entity_id IN ({}) AND e.deleted_at IS NULL AND ({retired})",
        crate::db::entities::in_placeholders(&cluster)
    ))?;
    let mut binds: Vec<rusqlite::types::Value> =
        cluster.iter().map(|id| id.clone().into()).collect();
    binds.push(ctx.write_now_ms.into());
    let mut rows = stmt.query(rusqlite::params_from_iter(binds))?;
    while let Some(row) = rows.next()? {
        if normalize_fact_body(&row.get::<_, String>(0)?) == normalized
            && source_docs_of(&row.get::<_, String>(1)?)
                .iter()
                .any(|doc| incoming.contains(doc))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The `source_docs` of an evidence blob (see [`evidence_json_with_hashes`]).
fn source_docs_of(evidence_json: &str) -> Vec<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(evidence_json)
        .ok()
        .and_then(|v| v["source_docs"].as_array().cloned())
        .unwrap_or_default()
}

fn commit_fact_add(
    conn: &Connection,
    ctx: &mut CommitContext,
    item: &LoadedItem,
    payload: &serde_json::Value,
) -> Result<FactAddOutcome> {
    let body = parse_string_field(payload, "body")?;
    let confidence = payload
        .get("confidence")
        .and_then(|v| v.as_str())
        .unwrap_or("inferred");
    let tags = parse_tags(payload);

    // Phase-1 dedupe: exact match on normalized body, scoped to the target
    // entity's redirect cluster (a merge moves no facts, so a pre-merge fact
    // can still be keyed to a loser — R2.7.5, same closure as fact
    // update/archive). No fuzzy/similarity matching.
    let normalized = normalize_fact_body(&body);
    // Evidence is CT-owned and lives in `librarian_evidence`.
    let evidence_json = evidence_json_with_hashes(conn, &ctx.proposal_id, item)?;
    // TODO(pr-followup): loading every non-deleted body for the entity into
    // memory is O(N) per fact_add and unbounded as the entity grows. Consider
    // a precomputed index or `SELECT body WHERE normalized_body = ?1` if
    // entities routinely accumulate hundreds of facts. Flagged by
    // aws-cloud-agent-pr-review on PR #84 as a theoretical perf concern;
    // not blocking this PR. Filed in procedures/curated-thoughts-improvement-backlog.md.
    let existing_bodies: Vec<String> = {
        let cluster = crate::db::entities::cluster_ids(conn, &ctx.entity_id)?;
        // A replaced or expired fact is no copy of what is being added. A
        // forgotten one still is: forgetting must not invite it back.
        let mut temporal = crate::wisdom_match::temporal_columns_shape_only(conn)?;
        temporal.has_forgotten_at = false;
        let arms = crate::wisdom_match::temporal_arms_sql(&temporal);
        // The ids are positional, `:now` follows them.
        let now_arm = arms.replace(":now", &format!("?{}", cluster.len() + 1));
        let mut stmt = conn.prepare(&format!(
            "SELECT e.body FROM llm_wiki_entries e
             WHERE e.entity_id IN ({}) AND e.deleted_at IS NULL{now_arm}",
            crate::db::entities::in_placeholders(&cluster)
        ))?;
        let mut binds: Vec<rusqlite::types::Value> =
            cluster.iter().map(|id| id.clone().into()).collect();
        if temporal.needs_now() {
            binds.push(ctx.write_now_ms.into());
        }
        let rows = stmt.query_map(rusqlite::params_from_iter(binds), |r| r.get::<_, String>(0))?;
        rows.collect::<std::result::Result<Vec<_>, _>>()?
    };
    if existing_bodies
        .iter()
        .any(|existing| normalize_fact_body(existing) == normalized)
    {
        return Ok(FactAddOutcome::Duplicate);
    }
    if retired_copy_of_same_source(conn, ctx, &normalized, &evidence_json)? {
        return Ok(FactAddOutcome::Duplicate);
    }

    let fact_id = generate_llm_id("fact_");
    let title = fact_title_from_body(&body);
    // `source_ref` carries only a normalizer-idempotent token so the engine's
    // setup-time rewrite (dist/index.js:7782-7791) is a no-op for our rows.
    // Spec §2.2.
    let source_ref = librarian_source_ref_token(&fact_id);

    // Phase-2 strict gate (spec §2.4): a fact whose evidence anchors no
    // surviving chunk is NOT written. The skip is logged (cfg-gated warn
    // helper) and counted so the resolution summary can surface the drop
    // rate. Fail-closed: an unreadable evidence payload counts as unanchored.
    // Computed once here and reused for the evidence-row flag below (plan
    // Task 1 Step 3: no duplicate evaluation).
    let anchor = evidence_live_anchor(conn, &evidence_json)?;
    if !anchor.is_grounded() {
        warn_unanchored_fact_skipped(&ctx.proposal_id, &title);
        ctx.skipped_unanchored += 1;
        ctx.skipped_unanchored_ids.push(item.id.clone());
        return Ok(FactAddOutcome::SkippedUnanchored);
    }

    // Use the precomputed vector only if it describes the text we are about
    // to write — see `PrecomputedEmbedding`. A stale vector is worse than no
    // vector: NULL is retried by the sweep, a wrong vector is not. The
    // comparison is against the WRITE-scheme text function — the same
    // function the phase-2 pre-embed fed the provider (spec §4).
    let embedding_blob: Option<Vec<u8>> = ctx
        .entry_embeddings
        .get(&item.id)
        .filter(|e| e.embed_text == crate::embed_sweep::embed_text_for_entry(&title, &body))
        .map(|e| crate::wiki_graph::f32_vec_to_blob(&e.vector));

    // Stored tier (spec §3.2). Deposit-origin evidence takes the configured
    // deposit default; everything else stays NULL, which is the
    // working/unclassified posture the librarian falls back to chunk
    // heuristics for.
    let mut tier = deposit_origin_tier(conn, &item.evidence, &ctx.deposit_default_tier)?;
    if tier.is_none() {
        // #491 CodeRabbit major + round 2: a fact admitted through the quote
        // fallback has no live ORIGINAL anchor for `deposit_origin_tier` to
        // resolve — classify it from the chunks the fallback matched. Every
        // grounded quote is inspected (parity with `deposit_origin_tier`'s
        // any-deposit-item rule): the first match must not mask a later
        // deposit-document match.
        if let EvidenceAnchor::QuoteChunks(chunk_ids) = &anchor {
            for chunk_id in chunk_ids {
                if let Some(t) =
                    quote_chunk_deposit_tier(conn, *chunk_id, &ctx.deposit_default_tier)?
                {
                    tier = Some(t);
                    break;
                }
            }
        }
    }

    // V30 (PR #352 Task 1, spec 2026-11-14-areas §5): the INSERT carries the
    // `area` scope column. Task 6 (§6): the value rides the fact_add payload —
    // bound verbatim, NULL on absent/empty. NO re-validation against the
    // areas file here: the synthesis validate pass owns the §6.6 vocabulary
    // check; commit is a dumb transport for an already-checked value.
    let area: Option<&str> = payload
        .get("area")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    // Spec §A.6: the payload's `kind` binds the `okf_type` column, NULL on
    // absent/empty. Same dumb-transport posture as `area`: synthesis owns the
    // vocabulary check (deposit_kind_from_content), commit binds verbatim.
    let okf_type: Option<&str> = payload
        .get("kind")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    // #346 W5: the source-given statement date, same dumb-transport posture;
    // NULL when the source gave none (read as "since created_at").
    let valid_from: Option<i64> = payload.get("valid_from").and_then(|v| v.as_i64());
    conn.execute(
        "INSERT INTO llm_wiki_entries (
            id, entity_id, title, body, tags, confidence, source_type,
            source_hash, source_ref, okf_type, created_at, updated_at, last_accessed_at,
            access_count, deleted_at, embedding_blob, embed_scheme, embedding, tier, area,
            valid_from, stale_after_raw, okf_extra
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8, ?9, ?10, ?10, NULL, 0, NULL, ?11, ?12, NULL, ?13, ?14, ?15, ?16, ?17)",
        params![
            fact_id,
            ctx.entity_id,
            title,
            body,
            serde_json::to_string(&tags)?,
            confidence,
            ctx.source_type,
            source_ref,
            okf_type,
            ctx.now_ms,
            embedding_blob,
            crate::embed_scheme::WRITE_SCHEME,
            tier,
            area,
            valid_from,
            // Fresh-id INSERT: writer-authoritative, engine holds nothing.
            OkfV03Cols::absent_at_writer().stale_after_raw(),
            OkfV03Cols::absent_at_writer().okf_extra(),
        ],
    )?;

    // Same transaction as the entry INSERT: if this fails the fact is not
    // written. Fail-closed, consistent with the json_valid CHECK. Spec §5.
    //
    // Phase 2 policy (spec §2.4): unanchored facts are skipped above, so a
    // written fact always has a live anchor and this flag is 0 for new rows.
    // The column stays populated (0) to keep the schema and the historic
    // Phase-1 rows meaningful. The binding is the gate's computation above.
    insert_librarian_evidence(
        conn,
        &fact_id,
        &ctx.proposal_id,
        &evidence_json,
        !anchor.is_grounded(),
        ctx.now_ms,
    )?;

    push_entries_outbox(
        conn,
        &ctx.entity_id,
        &fact_id,
        OutboxOperation::Insert,
        wiki_fact_outbox_payload(
            &fact_id,
            &ctx.entity_id,
            &title,
            &body,
            &tags,
            confidence,
            ctx.source_type,
            None,
            &source_ref,
            // Task 3 (§A.6): the payload carries the SAME kind the INSERT
            // bound — column and payload can never disagree.
            okf_type,
            None,
            None,
            None,
            ctx.now_ms,
            ctx.now_ms,
            None,
            // Proposal-created facts default to the stable lifecycle; the
            // OKF v0.2 fields populate on import / verified annotation.
            Some("stable"),
            None,
            None,
            None,
            None,
            // Task 7: the payload carries the SAME area the INSERT bound —
            // column and payload can never disagree.
            area,
            &FactTemporal {
                valid_from,
                ..Default::default()
            },
            &OkfV03Cols::absent_at_writer(),
        ),
        ctx.now_ms,
    )?;

    ctx.committed.push(CommittedRef {
        item_id: item.id.clone(),
        table: "entries".into(),
        record_id: fact_id,
        replaced_schedule: None,
    });
    ctx.facts_added += 1;
    Ok(FactAddOutcome::Applied)
}

fn commit_fact_update(
    conn: &Connection,
    ctx: &mut CommitContext,
    item: &LoadedItem,
    payload: &serde_json::Value,
) -> Result<()> {
    let fact_id = item
        .target_id
        .as_deref()
        .context("fact_update requires target_id")?;
    let body = parse_string_field(payload, "body")?;
    let confidence = payload
        .get("confidence")
        .and_then(|v| v.as_str())
        .unwrap_or("inferred");
    let tags = parse_tags(payload);

    // (source_ref, created_at, body, source_hash, okf_type, okf_sources,
    //  okf_verified, okf_usage_window, lifecycle_status, stale_after,
    //  generated_by, last_verified_at, last_verified_by, area,
    //  OkfV03Cols) — the v0.3 pair read via from_row(r, 14) (spec §4 Task 1).
    type WikiFactRow = Option<(
        String,
        i64,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        Option<i64>,
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<String>,
        OkfV03Cols,
    )>;

    // Transitive fact closure (r13-m3, review finding): the target row may
    // still be keyed to a redirected loser from before a merge — candidate
    // facts include loser-keyed ids, so match the CLUSTER (same rule as
    // `update_wisdom_in_tx`) and rekey the row to the survivor in the same
    // UPDATE. A bare `entity_id = ?` bail here would roll back the whole
    // resolution and wedge the auto-approve retry loop on every later run.
    let cluster = crate::db::entities::cluster_ids(conn, &ctx.entity_id)?;
    let cluster_placeholders = crate::db::entities::in_placeholders(&cluster);
    let survivor = ctx.entity_id.clone();

    let existing: WikiFactRow = conn
        .query_row(
            &format!(
                // COALESCE handles imported facts with a NULL source_ref so
                // the r.get::<_, String>(0) deserializer doesn't bail before
                // the update and outbox write can proceed.
                "SELECT COALESCE(source_ref, ''), created_at,
                        body,
                        source_hash, okf_type, okf_sources, okf_verified, okf_usage_window,
                        lifecycle_status, stale_after, generated_by,
                        last_verified_at, last_verified_by, area, stale_after_raw, okf_extra,
                        last_accessed_at, access_count
                 FROM llm_wiki_entries
                 WHERE id = ? AND entity_id IN ({cluster_placeholders}) AND deleted_at IS NULL"
            ),
            rusqlite::params_from_iter(
                std::iter::once(fact_id.to_string()).chain(cluster.iter().cloned()),
            ),
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                    r.get(12)?,
                    r.get(13)?,
                    OkfV03Cols::from_row(r, 14)?,
                ))
            },
        )
        .optional()?;
    let Some((
        existing_source_ref,
        created_at,
        previous_body,
        existing_source_hash,
        existing_okf_type,
        existing_okf_sources,
        existing_okf_verified,
        existing_okf_usage_window,
        existing_lifecycle_status,
        existing_stale_after,
        existing_generated_by,
        existing_last_verified_at,
        existing_last_verified_by,
        existing_area,
        existing_okf_v03,
    )) = existing
    else {
        bail!("fact_update target not found: {fact_id}");
    };
    let body_changed = previous_body != body;

    let title = fact_title_from_body(&body);

    // Write the freshly computed embedding if the pre-pass produced one for
    // exactly this text; otherwise NULL so the sweep re-embeds — never leave a
    // vector describing text the entry no longer contains. The text check
    // matters here specifically: the caller embeds a body loaded before the
    // `DbState` mutex was dropped, and `resolve_proposal` re-loads items after
    // re-acquiring it (see `PrecomputedEmbedding`). The comparison is against
    // the WRITE-scheme text function — the same function the pre-embed fed
    // the provider (spec §4).
    let embedding_blob: Option<Vec<u8>> = ctx
        .entry_embeddings
        .get(&item.id)
        .filter(|e| e.embed_text == crate::embed_sweep::embed_text_for_entry(&title, &body))
        .map(|e| crate::wiki_graph::f32_vec_to_blob(&e.vector));

    // Issue #265: the scheme stamp rides in the same statement as the blob —
    // a vector must never exist under a stale or unknown scheme. It binds as
    // ?9 below; the body-unchanged arm stamps via CASE, only when a fresh
    // blob actually lands (never blind-write the stamp over a blob we did
    // not write).
    //
    // #346 W2 (INTENT rule 4): a changed body never overwrites. It lands as
    // a new row and the target is linked to it.
    if body_changed {
        return supersede_with_new_row(
            conn,
            ctx,
            item,
            payload,
            fact_id,
            NewRowContent {
                title: &title,
                body: &body,
                tags: &tags,
                confidence,
                embedding_blob,
                okf_type: existing_okf_type.as_deref(),
                area: existing_area.as_deref(),
            },
        );
    }

    // Metadata-only update, in place. ?1..?5 common SET columns, ?6 the
    // (possibly COALESCEd) embedding, ?7 the fact id, ?8 the survivor rekey,
    // ?9 the embed-scheme stamp, ?10.. the cluster `IN` list. Positional
    // binding keeps the numbered and anonymous placeholders aligned (the
    // anonymous tail starts past the highest explicit number).
    let mut update_params: Vec<Box<dyn rusqlite::types::ToSql>> = vec![
        Box::new(title.clone()),
        Box::new(body.clone()),
        Box::new(serde_json::to_string(&tags)?),
        Box::new(confidence.to_string()),
        Box::new(ctx.now_ms),
        Box::new(embedding_blob),
        Box::new(fact_id.to_string()),
        Box::new(survivor.clone()),
        Box::new(crate::embed_scheme::WRITE_SCHEME),
    ];
    for id in &cluster {
        update_params.push(Box::new(id.clone()));
    }
    let param_refs: Vec<&dyn rusqlite::types::ToSql> =
        update_params.iter().map(|p| p.as_ref()).collect();

    // Body unchanged, so any stored vector still describes this text and
    // must be preserved — but if the row is NULL (an earlier write-time
    // embed failed and the sweep has not run yet) this is the moment to
    // fill it: we already paid for the vector and it matches the body.
    // COALESCE does both: overwrite when we have one, keep otherwise. The
    // scheme stamp follows the blob: a fresh vector re-stamps, an
    // untouched row keeps whatever scheme its surviving blob was written
    // under (never blind-write the stamp over a blob we did not write).
    conn.execute(
        &format!(
            "UPDATE llm_wiki_entries
             SET title = ?1, body = ?2, tags = ?3, confidence = ?4, updated_at = ?5,
                 embedding_blob = COALESCE(?6, embedding_blob),
                 embed_scheme = CASE WHEN ?6 IS NOT NULL THEN ?9 ELSE embed_scheme END,
                 entity_id = ?8
             WHERE id = ?7 AND entity_id IN ({cluster_placeholders})"
        ),
        param_refs.as_slice(),
    )?;

    push_entries_outbox(
        conn,
        &ctx.entity_id,
        fact_id,
        OutboxOperation::Update,
        wiki_fact_outbox_payload(
            fact_id,
            &ctx.entity_id,
            &title,
            &body,
            &tags,
            confidence,
            ctx.source_type,
            existing_source_hash.as_deref(),
            &existing_source_ref,
            existing_okf_type.as_deref(),
            existing_okf_sources.as_deref(),
            existing_okf_verified.as_deref(),
            existing_okf_usage_window.as_deref(),
            created_at,
            ctx.now_ms,
            None,
            Some(existing_lifecycle_status.as_str()),
            existing_stale_after,
            existing_generated_by.as_deref(),
            existing_last_verified_at,
            existing_last_verified_by.as_deref(),
            existing_area.as_deref(),
            &FactTemporal::load(conn, fact_id)?,
            &existing_okf_v03,
        ),
        ctx.now_ms,
    )?;

    ctx.committed.push(CommittedRef {
        item_id: item.id.clone(),
        table: "entries".into(),
        record_id: fact_id.to_string(),
        replaced_schedule: None,
    });
    ctx.facts_updated += 1;
    Ok(())
}

/// What the replacement row of a body-changing `fact_update` is made of.
struct NewRowContent<'a> {
    title: &'a str,
    body: &'a str,
    tags: &'a [String],
    confidence: &'a str,
    embedding_blob: Option<Vec<u8>>,
    /// Carried from the target, like `area` and the stored tier.
    okf_type: Option<&'a str>,
    area: Option<&'a str>,
}

/// Retire `old_id` in favour of `new_id` with the engine's `supersede` column
/// writes (see [`supersede_with_new_row`]). The one writer of a supersession
/// link: the commit step and the app's reversal (W8.3) both use it.
///
/// `entity_id` rekeys a loser-keyed target to the survivor, so both ends of the
/// link share one entity (the engine refuses a cross-entity link).
pub(crate) fn link_superseded(
    conn: &Connection,
    entity_id: &str,
    old_id: &str,
    new_id: &str,
    now_ms: i64,
) -> rusqlite::Result<()> {
    link_superseded_at(conn, entity_id, old_id, new_id, now_ms)
}

/// [`link_superseded`] with the clock supplied, so tests can pin the
/// ordering token.
#[doc(hidden)]
pub fn link_superseded_at(
    conn: &Connection,
    entity_id: &str,
    old_id: &str,
    new_id: &str,
    now_ms: i64,
) -> rusqlite::Result<()> {
    // Retirement closes the interval, never extends it, and `updated_at` (the
    // remote ordering token, which a rename may have pushed ahead of the
    // clock) only moves forward. A malformed value in either is overwritten.
    conn.execute(
        "UPDATE llm_wiki_entries
            SET prior_valid_to = valid_to,
                valid_to = CASE WHEN typeof(valid_to) IN ('integer','real')
                                 AND valid_to < ?1 THEN valid_to ELSE ?1 END,
                superseded_by = ?2, superseded_at = ?1,
                updated_at = CASE WHEN typeof(updated_at) = 'integer'
                                   AND updated_at >= ?1 THEN updated_at + 1 ELSE ?1 END,
                entity_id = ?3
          WHERE id = ?4",
        params![now_ms, new_id, entity_id, old_id],
    )?;
    Ok(())
}

/// Keep-and-link (#346 W2): insert the replacement row and retire `old_id`,
/// mirroring the column writes of the engine's `supersede` (core-llm-wiki
/// 9.20.1 `dist/index.js` `supersedeInTx`, lines 9889-9915): the old row gets
/// `valid_to`, `superseded_by`, `superseded_at` and `prior_valid_to`; the
/// replacement gets `valid_from` when it has none. Never `deleted_at`.
fn supersede_with_new_row(
    conn: &Connection,
    ctx: &mut CommitContext,
    item: &LoadedItem,
    payload: &serde_json::Value,
    old_id: &str,
    new: NewRowContent<'_>,
) -> Result<()> {
    // The judge's P2 rule: only a supersession IN EFFECT refuses. A scheduled
    // one is overwritten by this correction, and captured for reversal.
    type Text = Option<String>;
    type Millis = Option<i64>;
    let (tier, replaced_by, scheduled_by, scheduled_at, prior_valid_to): (
        Text,
        Text,
        Text,
        Millis,
        Millis,
    ) = conn.query_row(
        &format!(
            "SELECT e.tier, CASE WHEN {} THEN e.superseded_by END, e.superseded_by,
                    CASE WHEN typeof(e.superseded_at) IN ('integer','real')
                          AND e.superseded_at > :now
                         THEN CAST(e.superseded_at AS INTEGER) END,
                    CASE WHEN typeof(e.prior_valid_to) IN ('integer','real')
                         THEN CAST(e.prior_valid_to AS INTEGER) END
               FROM llm_wiki_entries e WHERE e.id = :id",
            crate::wisdom_match::superseded_in_effect_sql()
        ),
        // Read here, inside the write: `ctx.now_ms` predates the embedding
        // wait, and a supersession may have taken effect since.
        rusqlite::named_params! { ":id": old_id, ":now": ctx.write_now_ms },
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    let scheduled = |(superseded_by, superseded_at)| ReplacedSchedule {
        superseded_by,
        superseded_at,
        prior_valid_to,
    };
    // A second link would orphan the first replacement.
    if let Some(successor) = replaced_by {
        return Err(anyhow::Error::new(TargetAlreadyReplaced {
            old_id: old_id.to_string(),
            successor,
        }));
    }

    let new_id = generate_llm_id("fact_");
    let source_ref = librarian_source_ref_token(&new_id);
    let evidence_json = evidence_json_with_hashes(conn, &ctx.proposal_id, item)?;
    let valid_from = payload
        .get("valid_from")
        .and_then(|v| v.as_i64())
        .unwrap_or(ctx.now_ms);

    conn.execute(
        "INSERT INTO llm_wiki_entries (
            id, entity_id, title, body, tags, confidence, source_type,
            source_hash, source_ref, okf_type, created_at, updated_at, last_accessed_at,
            access_count, deleted_at, embedding_blob, embed_scheme, embedding, tier, area,
            valid_from, stale_after_raw, okf_extra
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, ?8, ?9, ?10, ?10, NULL, 0, NULL, ?11, ?12, NULL, ?13, ?14, ?15, ?16, ?17)",
        params![
            new_id,
            ctx.entity_id,
            new.title,
            new.body,
            serde_json::to_string(new.tags)?,
            new.confidence,
            ctx.source_type,
            source_ref,
            new.okf_type,
            ctx.now_ms,
            new.embedding_blob,
            crate::embed_scheme::WRITE_SCHEME,
            tier,
            new.area,
            valid_from,
            // Q1 (do-not-inherit): the replacement row binds absent, same
            // as the other v0.2 columns (owner ruling, 2026-12-08).
            OkfV03Cols::absent_at_writer().stale_after_raw(),
            OkfV03Cols::absent_at_writer().okf_extra(),
        ],
    )?;
    let unanchored = !evidence_has_live_chunk(conn, &evidence_json)?;
    insert_librarian_evidence(
        conn,
        &new_id,
        &ctx.proposal_id,
        &evidence_json,
        unanchored,
        ctx.now_ms,
    )?;

    link_superseded(conn, &ctx.entity_id, old_id, &new_id, ctx.now_ms)?;

    for (id, operation) in [
        (new_id.as_str(), OutboxOperation::Insert),
        (old_id, OutboxOperation::Update),
    ] {
        let row = crate::db::drafts::fact_row_outbox_payload(conn, id, &ctx.entity_id)?;
        push_entries_outbox(conn, &ctx.entity_id, id, operation, row, ctx.now_ms)?;
    }

    ctx.committed.push(CommittedRef {
        item_id: item.id.clone(),
        table: "entries".into(),
        record_id: new_id,
        replaced_schedule: scheduled_by.zip(scheduled_at).map(scheduled),
    });
    ctx.facts_updated += 1;
    Ok(())
}

fn commit_fact_archive(
    conn: &Connection,
    ctx: &mut CommitContext,
    item: &LoadedItem,
) -> Result<()> {
    let fact_id = item
        .target_id
        .as_deref()
        .context("fact_archive requires target_id")?;

    // Transitive fact closure (r13-m3, review finding): the target row may
    // still be keyed to a redirected loser from before a merge — match the
    // cluster (same rule as `archive_wisdom_in_tx`) instead of bailing,
    // which would roll back the whole resolution — and rekey the row to the
    // survivor in the same UPDATE, so the archived row and the Delete
    // outbox payload (`entity_id` = survivor) agree on the owner (#132).
    let cluster = crate::db::entities::cluster_ids(conn, &ctx.entity_id)?;
    let cluster_placeholders = crate::db::entities::in_placeholders(&cluster);
    // ?1 timestamp, ?2 fact id, ?3 survivor rekey, ?4.. the cluster list.
    let mut archive_params: Vec<Box<dyn rusqlite::types::ToSql>> = vec![
        Box::new(ctx.now_ms),
        Box::new(fact_id.to_string()),
        Box::new(ctx.entity_id.clone()),
    ];
    for id in &cluster {
        archive_params.push(Box::new(id.clone()));
    }
    let archive_param_refs: Vec<&dyn rusqlite::types::ToSql> =
        archive_params.iter().map(|p| p.as_ref()).collect();
    let changes = conn.execute(
        &format!(
            "UPDATE llm_wiki_entries
             SET deleted_at = ?1, updated_at = ?1, entity_id = ?3
             WHERE id = ?2 AND entity_id IN ({cluster_placeholders}) AND deleted_at IS NULL"
        ),
        archive_param_refs.as_slice(),
    )?;
    if changes == 0 {
        bail!("fact_archive target not found: {fact_id}");
    }

    // Edges die with their endpoints, in the same transaction (design spec §2).
    // No outbox rows: edges are not replicated.
    crate::db::edge_purge::purge_edges_for_entry(conn, fact_id)?;

    push_entries_outbox(
        conn,
        &ctx.entity_id,
        fact_id,
        OutboxOperation::Delete,
        serde_json::json!({
            "id": fact_id,
            "entity_id": ctx.entity_id,
            "deleted_at": ctx.now_ms,
        }),
        ctx.now_ms,
    )?;

    ctx.committed.push(CommittedRef {
        item_id: item.id.clone(),
        table: "entries".into(),
        record_id: fact_id.to_string(),
        replaced_schedule: None,
    });
    ctx.facts_archived += 1;
    Ok(())
}

fn commit_summary_update(
    conn: &Connection,
    ctx: &mut CommitContext,
    item: &LoadedItem,
    payload: &serde_json::Value,
    auto_approve: bool,
) -> Result<SummaryUpdateOutcome> {
    let summary = parse_string_field(payload, "summary")?;
    let entity_updated_at: i64 = conn.query_row(
        "SELECT updated_at FROM curated_entities WHERE id = ?1 AND deleted_at IS NULL",
        [&ctx.entity_id],
        |r| r.get(0),
    )?;

    if entity_updated_at > ctx.proposal_created_at {
        if auto_approve {
            return Ok(SummaryUpdateOutcome::SkippedSilent);
        }
        ctx.conflicts.push(item.id.clone());
        return Ok(SummaryUpdateOutcome::Conflict);
    }

    conn.execute(
        "UPDATE curated_entities SET summary = ?1, updated_at = ?2 WHERE id = ?3",
        params![summary, ctx.now_secs, ctx.entity_id],
    )?;

    ctx.committed.push(CommittedRef {
        item_id: item.id.clone(),
        table: "entities".into(),
        record_id: ctx.entity_id.clone(),
        replaced_schedule: None,
    });
    Ok(SummaryUpdateOutcome::Applied)
}

enum SummaryUpdateOutcome {
    Applied,
    Conflict,
    SkippedSilent,
}

enum ItemCommitOutcome {
    Applied,
    Rejected,
}

enum FactAddOutcome {
    Applied,
    /// Normalized body exactly matches an existing fact on the same entity.
    Duplicate,
    /// Phase-2 (spec §2.4): the evidence anchored no surviving chunk, so the
    /// fact was not written. Logged via the cfg-gated warn helper and counted
    /// in `CommitContext::skipped_unanchored`.
    SkippedUnanchored,
}

/// Normalize a fact body for exact-match dedupe: trim edges and collapse
/// internal whitespace runs to single spaces.
pub(crate) fn normalize_fact_body(body: &str) -> String {
    body.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn commit_task_add(
    conn: &Connection,
    ctx: &mut CommitContext,
    item: &LoadedItem,
    payload: &serde_json::Value,
) -> Result<()> {
    let description = parse_string_field(payload, "description")?;
    let priority = payload
        .get("priority")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let task_id = generate_llm_id("task_");

    conn.execute(
        "INSERT INTO llm_wiki_tasks (
            id, entity_id, description, status, priority,
            created_at, updated_at, resolved_at, deleted_at, stale_after_raw, okf_extra
         ) VALUES (?1, ?2, ?3, 'pending', ?4, ?5, ?5, NULL, NULL, ?6, ?7)",
        params![
            task_id,
            ctx.entity_id,
            description,
            priority,
            ctx.now_ms,
            // Fresh-id INSERT: writer-authoritative.
            OkfV03Cols::absent_at_writer().stale_after_raw(),
            OkfV03Cols::absent_at_writer().okf_extra(),
        ],
    )?;

    push_tasks_outbox(
        conn,
        &ctx.entity_id,
        &task_id,
        OutboxOperation::Insert,
        wiki_task_outbox_payload(
            &task_id,
            &ctx.entity_id,
            &description,
            "pending",
            priority,
            ctx.now_ms,
            ctx.now_ms,
            None,
            None,
            None,
            None,
            None,
            None,
            // Proposal-created tasks default to the stable lifecycle; the
            // OKF v0.2 fields populate on import / verified annotation.
            Some("stable"),
            None,
            None,
            None,
            None,
            &OkfV03Cols::absent_at_writer(),
        ),
        ctx.now_ms,
    )?;

    ctx.committed.push(CommittedRef {
        item_id: item.id.clone(),
        table: "tasks".into(),
        record_id: task_id,
        replaced_schedule: None,
    });
    ctx.tasks_added += 1;
    Ok(())
}

fn commit_edge_add(
    conn: &Connection,
    gate: &crate::db::entity_gate::GateResolutionContext<'_>,
    ctx: &mut CommitContext,
    item: &LoadedItem,
    payload: &serde_json::Value,
) -> Result<()> {
    let edge_type = parse_string_field(payload, "edge_type")?;
    let source_ref = payload
        .get("source")
        .context("edge_add payload missing source")?;
    let target_ref = payload
        .get("target")
        .context("edge_add payload missing target")?;

    let source_id = match resolve_edge_ref(conn, source_ref, &ctx.entity_id)? {
        Some(id) => id,
        None => {
            ctx.dropped_edges.push(item.id.clone());
            return Ok(());
        }
    };
    let target_id = match resolve_edge_ref(conn, target_ref, &ctx.entity_id)? {
        Some(id) => id,
        None => {
            ctx.dropped_edges.push(item.id.clone());
            return Ok(());
        }
    };

    // Strict-mode write boundary (spec §2.3). `llm_wiki_edges` is the semantic
    // knowledge graph, so in strict mode an `edge_type` absent from the
    // manifest is not written.
    //
    // Dropped rather than raised, matching the unresolvable-endpoint branches
    // above: an off-manifest edge type is one bad item in an otherwise good
    // proposal, and failing the commit would make a single hallucinated type
    // discard a batch of good facts. The item is marked rejected and reported
    // in `dropped_edges`, so the drop is visible rather than silent.
    //
    // Reads stay untyped-tolerant: this is a write-time gate only, and rows
    // written before the manifest existed remain readable and traversable.
    //
    // R2.3.0 (Task 3, final wave): strict-wins across ENDPOINTS. If either
    // endpoint resolves strict (its own strict manifest row, or its source
    // path rung-2/3 strict verdict), the EDGE is gated under the strict
    // vocabulary that fires FIRST. The §2.3 rung-1a's entity-level opt-out
    // (a deliberate `ct_entity_optouts` row) short-circuits the edge gate
    // on that endpoint (§2.1, r12-M1 restated).
    let proposal_entity_id = ctx.entity_id.clone();
    let resolved_vocabulary = resolve_edge_endpoint_vocabulary(
        conn,
        &proposal_entity_id,
        &source_id,
        &target_id,
        ctx,
        gate,
    )?;
    let edge_type = match resolved_vocabulary {
        Some(vocabulary) => match vocabulary.canonicalize(&edge_type) {
            // Issue #189: write the manifest's spelling, not the candidate's.
            Some(canonical) => {
                // The row is anchored to the proposal entity, and the read
                // filter and the off-manifest purge judge it by THAT
                // entity's strict vocabulary. When the endpoint gate fired
                // under a different (endpoint-owner) vocabulary, the type
                // must also be admissible under the anchor's, or the write
                // gate admits an edge that is hidden on read and destroyed
                // by the next sweep. Conjunctive: never loosens the gate.
                let owner = ctx.owner_edge_vocabulary.get_or_insert_with(|| {
                    resolve_strict_edge_vocabulary(conn, &proposal_entity_id)
                });
                if let Some(owner) = owner {
                    if owner.canonicalize(canonical).is_none() {
                        eprintln!(
                            "[commit] edge_type {canonical:?} is declared by an endpoint's \
                             ontology manifest but not by the anchoring entity {entity}'s \
                             (declared: {declared:?}); dropping edge item {item}",
                            entity = ctx.entity_id,
                            declared = owner.declared_sorted(),
                            item = item.id,
                        );
                        ctx.dropped_edges.push(item.id.clone());
                        return Ok(());
                    }
                }
                canonical.to_string()
            }
            None => {
                let declared = vocabulary.declared_sorted();
                eprintln!(
                    "[commit] edge_type {edge_type:?} is not declared by the ontology manifest \
                     for entity {entity}; dropping edge item {item}. Declared types: {declared:?}",
                    entity = ctx.entity_id,
                    item = item.id,
                );
                ctx.dropped_edges.push(item.id.clone());
                return Ok(());
            }
        },
        // No strict vocabulary: nothing to canonicalize against, write
        // verbatim. R2.3.0: both endpoints off / no-manifest (or a rung-1a
        // opt-out) → SKIP. The r22 anchor-vocabulary conjunction applies
        // only when the endpoint gate FIRES (the Some arm above); applying
        // it here would re-gate opted-out and all-off edges under
        // `tier_fact`, undoing D8. That such SKIP rows are still judged by
        // the anchor's vocabulary on read and purge is the open E2 design
        // call, not a write-gate bug.
        None => edge_type,
    };

    // Issue #189: the librarian's dedupe artifacts arrive as edges between
    // two curated entities that render as the same name — three `supersedes`
    // self-edges on "Curated Thoughts" in the Sep 6 run. They carry no
    // semantic value, and the duplication they encode is the entity-merge
    // pass's problem, not the graph's.
    //
    // Ordered AFTER the strict gate deliberately: an off-manifest edge_type
    // between two same-name endpoints is BOTH a dedupe artifact and a
    // manifest violation, and the manifest violation is the one an operator
    // must see — it is the signal that the librarian is inventing types.
    // Running the cheap in-memory gate first also spares the two endpoint
    // lookups below for every edge the gate already rejects.
    //
    // Both endpoints must be curated entities for the comparison to mean
    // anything: an `llm_wiki_entries` endpoint has no `curated_entities` row,
    // and two facts sharing a title is ordinary. Dropped and reported,
    // matching the unresolvable-endpoint branches above.
    let (source_name, target_name) = curated_entity_names(conn, &source_id, &target_id)?;
    if let (Some(s), Some(t)) = (&source_name, &target_name) {
        if s.trim() == t.trim() {
            eprintln!(
                "[commit] same-name curated endpoints {source_id:?} and {target_id:?} \
                 (both named {s:?}); dropping {edge_type:?} edge item {item}. \
                 Duplicate entities are resolved by the entity-merge pass, not by edges.",
                item = item.id,
            );
            ctx.dropped_edges.push(item.id.clone());
            return Ok(());
        }
    }

    let edge_id = generate_llm_id("edge_");
    let inserted = conn.execute(
        "INSERT OR IGNORE INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            edge_id,
            ctx.entity_id,
            source_id,
            target_id,
            edge_type,
            ctx.now_ms,
        ],
    )?;

    if inserted > 0 {
        ctx.committed.push(CommittedRef {
            item_id: item.id.clone(),
            table: "edges".into(),
            record_id: edge_id,
            replaced_schedule: None,
        });
    }
    Ok(())
}

/// R2.3.0 (Task 3): strict-wins across EDGE endpoints. If EITHER
/// `source_id` or `target_id` has a deliberate `ct_entity_optouts` row,
/// the edge cascade short-circuits (§2.1, r12-m1 restated) and the gate
/// disarms (return `None` → no vocabulary → write verbatim). Otherwise
/// EACH endpoint's §2.3 mode is resolved — rung 1b (its own manifest row),
/// rungs 2–3 (its source directories via `folder_ontology` /
/// `ontology_default`), rung 4 (`tier_fact`) — and the edge is GATED if
/// EITHER endpoint resolves strict, under the strict side's vocabulary:
/// the endpoint's own manifest row when that row is the strict rung, else
/// the `tier_fact` vocabulary (the mode-vs-vocabulary rule, r9-M1 — rungs
/// 2–3 supply a mode, never a vocabulary). The SOURCE endpoint's strict
/// vocabulary fires first when both are strict.
///
/// Per-proposal memoization (spec R2.3.0: "resolves the endpoints' sources
/// once per proposal, not per edge"): each endpoint's ladder — including
/// the source-document resolution rung 2 walks — runs at most once per
/// proposal, memoized in [`CommitContext::edge_endpoint_strict`].
/// E2 resolution (controller ruling 2026-10-08, spec r24): would the
/// WRITE gate write an edge between these endpoints verbatim today — i.e.
/// does [`resolve_edge_endpoint_vocabulary`] resolve NO strict vocabulary
/// (both endpoints off / no-manifest, a rung-1a opt-out, or a strict
/// manifest that declares no edge types)? The retroactive off-manifest
/// purge must not destroy rows that are the write gate's deliberate
/// output ("off means off", D8): such rows stay hidden by the
/// anchor-vocabulary read filter but are RECOVERABLE (declare the type /
/// change the mode), which deletion is not.
///
/// Purely a read probe: the caller supplies the (shareable) probe context
/// ([`CommitContext::purge_probe`]), `entity_id` is `""` (never a real
/// ladder id, so the mid-commit proposal-source fallback cannot fire) and
/// `proposal_id` matches no proposal row. One context may serve MANY
/// probes: the memo maps key on ladder ids and nothing a purge mutates
/// (`llm_wiki_edges` rows only) feeds the ladders, so the per-endpoint
/// walks memoize across a whole sweep instead of re-running per doomed
/// edge (review finding: the write gate memoizes per proposal for exactly
/// this reason).
pub(crate) fn edge_write_gate_would_skip(
    conn: &Connection,
    source_id: &str,
    target_id: &str,
    gate: &crate::db::entity_gate::GateResolutionContext<'_>,
    probe: &mut CommitContext,
) -> Result<bool> {
    Ok(resolve_edge_endpoint_vocabulary(conn, "", source_id, target_id, probe, gate)?.is_none())
}

impl CommitContext {
    /// Fresh read-probe context for the E2 purge spare check (see
    /// [`edge_write_gate_would_skip`]): no proposal, no entity, empty memo
    /// maps. Callers probing many edges share ONE context so each
    /// endpoint's ladder — manifest reads, cluster expansion, per-fact
    /// source resolution — runs once per distinct endpoint, not once per
    /// edge.
    pub(crate) fn purge_probe() -> Self {
        CommitContext {
            proposal_id: String::new(),
            proposal_created_at: 0,
            entity_id: String::new(),
            entity_name: String::new(),
            source_type: "purge_probe",
            now_secs: 0,
            now_ms: 0,
            write_now_ms: 0,
            committed: Vec::new(),
            conflicts: Vec::new(),
            dropped_edges: Vec::new(),
            accepted_count: 0,
            rejected_count: 0,
            facts_added: 0,
            facts_updated: 0,
            facts_archived: 0,
            tasks_added: 0,
            facts_duplicated: 0,
            skipped_unanchored: 0,
            skipped_unanchored_ids: Vec::new(),
            skipped_duplicate_ids: Vec::new(),
            entry_embeddings: std::collections::HashMap::new(),
            deposit_default_tier: crate::config::DEFAULT_DEPOSIT_TIER.to_string(),
            edge_endpoint_strict: std::collections::HashMap::new(),
            edge_endpoint_optout: std::collections::HashMap::new(),
            owner_edge_vocabulary: None,
            reviewed_by: None,
        }
    }
}

fn resolve_edge_endpoint_vocabulary(
    conn: &Connection,
    entity_id: &str,
    source_id: &str,
    target_id: &str,
    ctx: &mut CommitContext,
    gate: &crate::db::entity_gate::GateResolutionContext<'_>,
) -> Result<Option<EdgeVocabulary>> {
    // Rung 1a — explicit opt-out on either endpoint → skip the gate. A read
    // FAULT never reads as "no row" in the disarming direction (D8): the
    // pre-#390 fall-through kept the ladder armed (fail-SAFE — a fault never
    // disarmed the gate). Propagating the error (#390 item 3, owner-
    // directed R2.3.2a posture) trades availability for loudness: one
    // broken lookup now aborts the whole resolve instead of continuing
    // armed.
    //
    // A fact/task endpoint's opt-out lives on its OWNING entity (the same
    // mapping the ladder below walks), so check the owner as well as the
    // raw endpoint id. Each endpoint's ladder id is computed ONCE here and
    // reused by the vocabulary walk below (review finding: the loop and
    // `endpoint_edge_vocabulary` each ran `endpoint_ladder_id` — one to
    // three queries — per endpoint, per edge, inside the write lock).
    let source_ladder = endpoint_ladder_id(conn, source_id)?;
    let target_ladder = endpoint_ladder_id(conn, target_id)?;
    for (eid, ladder_id) in [
        (source_id, source_ladder.as_str()),
        (target_id, target_ladder.as_str()),
    ] {
        let mut ids = vec![eid];
        if ladder_id != eid {
            ids.push(ladder_id);
        }
        for id in ids {
            let lookup = match ctx.edge_endpoint_optout.get(id) {
                Some(&cached) => Ok(cached),
                None => crate::db::entity_gate::entity_has_optout(conn, id).inspect(|&v| {
                    ctx.edge_endpoint_optout.insert(id.to_string(), v);
                }),
            };
            match lookup {
                Ok(true) => return Ok(None),
                Ok(false) => {}
                Err(e) => {
                    // #390 item 3 (R2.3.2a posture): a DB fault must NOT read
                    // as "no opt-out" — that would disarm the gate on a
                    // broken lookup. Propagate like the other edge-gate
                    // lookups (`endpoint_fact_source_paths`): one lookup
                    // fault aborts the whole resolve — louder than the old
                    // fall-through, which kept the gate armed.
                    return Err(anyhow::anyhow!(
                        "opt-out lookup failed for endpoint {id}: {e}"
                    ));
                }
            }
        }
    }
    let source = endpoint_edge_vocabulary_for(conn, &source_ladder, entity_id, gate, ctx)?;
    if source.is_some() {
        // Strict-wins across endpoints: the strict source side gates, under
        // its own vocabulary.
        return Ok(source);
    }
    // The source endpoint resolves not-strict; a STRICT target still gates
    // (an off directory shields its own entities from CONTRIBUTING
    // obligations but never downgrades an edge the strict side makes
    // checkable — same asymmetry as §2.3.3).
    endpoint_edge_vocabulary_for(conn, &target_ladder, entity_id, gate, ctx)
}

/// Resolve ONE endpoint's §2.3 ladder to the edge vocabulary it contributes
/// (`None` = not-strict / no usable vocabulary → contributes no gate), with
/// the per-proposal memo. `ladder_id` is the endpoint's precomputed
/// [`endpoint_ladder_id`] (the owning entity for a fact/task endpoint).
fn endpoint_edge_vocabulary_for(
    conn: &Connection,
    ladder_id: &str,
    proposal_entity_id: &str,
    gate: &crate::db::entity_gate::GateResolutionContext<'_>,
    ctx: &mut CommitContext,
) -> Result<Option<EdgeVocabulary>> {
    // Memoized on the LADDER id (the owning entity for a fact/task
    // endpoint): N fact endpoints of one hub entity resolve its ladder —
    // and walk its facts' sources — once, not N times inside the write lock.
    if let Some(cached) = ctx.edge_endpoint_strict.get(ladder_id) {
        return Ok(cached.clone());
    }
    let resolved =
        resolve_endpoint_ladder(conn, ladder_id, proposal_entity_id, gate, &ctx.proposal_id)?;
    ctx.edge_endpoint_strict
        .insert(ladder_id.to_string(), resolved.clone());
    Ok(resolved)
}

/// The per-endpoint §2.3 ladder, edge flavor:
///
///   * rung 1b — the endpoint's own manifest row. A STRICT row gates under
///     ITS edge vocabulary (a strict row declaring zero edge types disarms,
///     per §2.1's warn-and-disarm; `ontology_leg` owns the warning). An
///     unmarked row climbs; an UNREADABLE row falls through WITHOUT a
///     warning — §2.3 rung 1(c) keeps today's edge behavior (only nodes
///     and reconcile get report-or-hold).
///   * rungs 2–3 — the endpoint's source directories. The vocabulary comes
///     from `tier_fact` (the mode-vs-vocabulary rule). Strict-wins across
///     paths; an `off` path loses to any strict path, but when EVERY
///     path resolves off the endpoint is off (`None`) — a strict rung-4
///     tier_fact never overrides it (R2.3.0 / §2.3). A rung-2/3 strict
///     verdict with no strict `tier_fact` vocabulary disarms (mode = GATE +
///     no vocabulary row → SKIP + census warning, mirroring §2.1).
///   * rung 4 — `tier_fact` itself (unmarked/off row → `None`, §2.3.1).
///
/// `ladder_id` is the endpoint's [`endpoint_ladder_id`] — review finding
/// (fact/task endpoints): edge endpoints are frequently
/// `llm_wiki_entries`/`llm_wiki_tasks` ids, not entity ids, and the
/// ladder's rungs are ENTITY-keyed, so running them against a fact id finds
/// no manifest row and no source paths and falls to rung 4, ungating edges
/// the old proposal-entity gate refused. The caller maps a fact/task
/// endpoint to its OWNING entity (resolved to the merge survivor); the
/// owner's fact source paths subsume the endpoint fact's.
fn resolve_endpoint_ladder(
    conn: &Connection,
    ladder_id: &str,
    proposal_entity_id: &str,
    gate: &crate::db::entity_gate::GateResolutionContext<'_>,
    proposal_id: &str,
) -> Result<Option<EdgeVocabulary>> {
    let ladder_id = ladder_id.to_string();

    // Rung 1b — the endpoint's own manifest row.
    match ontology_leg(conn, &ladder_id, &ladder_id) {
        OntologyLeg::Strict(v) => return Ok(v),
        // Unmarked (rung 1d) climbs; Err keeps today's edge fall-through.
        OntologyLeg::NotStrict | OntologyLeg::Err(_) => {}
    }

    // Rungs 2–3 — the endpoint's source directories. For an EXISTING
    // entity these are its live facts' resolved document paths (the same
    // shared core, `resolve_source_core`, the reconcile pass walks). The
    // proposal's OWN entity is mid-commit — its facts may not have landed
    // yet — so when it has no resolvable fact sources its rung-2 inputs
    // are the proposal's TRIGGER document paths, the same paths the mint
    // gate walked for it (R2.3.4).
    let mut paths = endpoint_fact_source_paths(conn, &ladder_id)?;
    if paths.is_empty() && ladder_id == proposal_entity_id {
        // DB faults PROPAGATE (review finding / R2.3.2a, same rule as
        // `endpoint_fact_source_paths`): swallowing one here would leave
        // the proposal entity's rung-2 inputs empty and silently disarm the
        // strict edge gate.
        paths = load_proposal_source_paths(conn, proposal_id)?;
    }
    // §2.3 "first hit decides" / R2.3.0: an endpoint whose EVERY source
    // resolves `off` is off — a strict rung-4 tier_fact never overrides it.
    // Any climbing (or held) source reaches rung 4, so strict-wins there.
    //
    // R2.3.4: an endpoint with NO resolvable sources climbs from rung 3
    // (the host default) — the same pathless resolution the node gate's
    // GUI/bundle mint arm uses — so a host-wide `ontology_default: "off"`
    // shields a fact-less endpoint exactly as it shields the mint.
    let lookups = gate.source_lookups(&paths);
    let mut off_found = false;
    let mut reaches_rung_4 = false;
    for (_, lookup) in lookups {
        match lookup {
            crate::config::OntologyLookup::Mode(crate::config::OntologyMode::Strict) => {
                // Vocabulary from `tier_fact` (mode-vs-vocabulary rule).
                return Ok(match ontology_leg(conn, &ladder_id, "tier_fact") {
                    OntologyLeg::Strict(v) => v,
                    OntologyLeg::NotStrict => None,
                    OntologyLeg::Err(e) => {
                        warn_ontology_unreadable(&ladder_id, &[&ladder_id, "tier_fact"], &e);
                        None
                    }
                });
            }
            crate::config::OntologyLookup::Mode(crate::config::OntologyMode::Off) => {
                // Off loses to a strict rung (R2.3.3) — keep looking.
                off_found = true;
                continue;
            }
            // Degraded-config Hold: the edge gate keeps today's posture
            // (edges never consulted the degraded state pre-R2.3.0); the
            // §2.2.4 scoped hold is the node gate's. Falls through to
            // rung 4, which still gates under `tier_fact` when strict.
            crate::config::OntologyLookup::Hold | crate::config::OntologyLookup::Climb => {
                reaches_rung_4 = true;
                continue;
            }
        }
    }
    if off_found && !reaches_rung_4 {
        return Ok(None);
    }

    // Rung 4 — tier_fact itself.
    Ok(match ontology_leg(conn, &ladder_id, "tier_fact") {
        OntologyLeg::Strict(v) => v,
        OntologyLeg::NotStrict => None,
        OntologyLeg::Err(e) => {
            warn_ontology_unreadable(&ladder_id, &[&ladder_id, "tier_fact"], &e);
            None
        }
    })
}

/// The entity id an edge endpoint's §2.3 ladder (and rung-1a opt-out) is
/// keyed on: a fact/task endpoint maps to its owning entity, resolved to the
/// merge survivor; any other id is used as-is.
fn endpoint_ladder_id(conn: &Connection, endpoint_id: &str) -> Result<String> {
    Ok(match endpoint_owner_entity(conn, endpoint_id)? {
        Some(owner) => crate::db::entities::resolve_entity_id(conn, &owner)?,
        None => endpoint_id.to_string(),
    })
}

/// A fact/task endpoint id → its owning entity id, or `Ok(None)` when the id
/// is not a fact/task row (an entity id — the normal case). DB faults
/// PROPAGATE (R2.3.2a): swallowing one here would silently disarm the strict
/// edge gate, the exact silent-mutation direction the spec forbids.
fn endpoint_owner_entity(conn: &Connection, endpoint_id: &str) -> Result<Option<String>> {
    let owner: Option<String> = conn
        .query_row(
            "SELECT entity_id FROM llm_wiki_entries WHERE id = ?1
             UNION ALL
             SELECT entity_id FROM llm_wiki_tasks WHERE id = ?1
             LIMIT 1",
            [endpoint_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(owner)
}

/// An EXISTING endpoint entity's rung-2 source paths: every live fact's
/// `source_ref` resolved through the shared core, deduplicated by path.
/// DB faults PROPAGATE (review finding / R2.3.2a): `.unwrap_or_default()`
/// here turned a transient fault (e.g. SQLITE_BUSY) into empty rung-2
/// source paths and silently disarmed the strict edge gate. An unresolvable
/// SOURCE still contributes no path — that is a data state, not a fault (the
/// R2.3.2 report-only rule scopes to reconcile; for a write-time edge gate an
/// unresolvable source can only ever REMOVE a checkable strict folder — the
/// direction that drops a visible `dropped_edges` item, never a silent
/// mutation).
fn endpoint_fact_source_paths(conn: &Connection, endpoint_id: &str) -> Result<Vec<String>> {
    // After a merge, facts can stay keyed to the LOSER id (the survivor's
    // ladder must see them) — expand to the whole redirect cluster, the same
    // coverage `commit_fact_update`/`commit_fact_archive`/`get_entity` use.
    let cluster = crate::db::entities::cluster_ids(conn, endpoint_id)?;
    let cluster_placeholders = crate::db::entities::in_placeholders(&cluster);
    let mut stmt = conn.prepare(&format!(
        "SELECT id, source_ref FROM llm_wiki_entries
         WHERE entity_id IN ({cluster_placeholders}) AND deleted_at IS NULL"
    ))?;
    let facts: Vec<(String, Option<String>)> = stmt
        .query_map(rusqlite::params_from_iter(cluster.iter()), |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    // Ordered output + a HashSet shadow for O(1) dedup (review finding: a
    // `Vec::contains` scan made this quadratic inside the IMMEDIATE tx).
    let mut paths: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (entry_id, source_ref) in &facts {
        if let crate::db::entities::SourceResolution::Resolved(resolved) =
            crate::db::entities::resolve_source_core(conn, entry_id, source_ref.as_deref())?
        {
            for (path, _) in resolved {
                if seen.insert(path.clone()) {
                    paths.push(path);
                }
            }
        }
    }
    Ok(paths)
}

/// The single place the final proposal status write lives (hvg Task 2).
///
/// The `WHERE ... AND status = 'pending'` clause is the in-transaction half of
/// the double-resolve defence: `resolve_proposal`'s :2023 pre-check runs
/// before `BEGIN IMMEDIATE`, so a second resolver that passed the pre-check
/// while another commit held the write lock would otherwise silently overwrite
/// the winner's resolution. Racing on the pending row itself makes exactly one
/// resolution land; any loser sees `rows_affected == 0` and bails before
/// `tx.commit()`, so its resolution event, item updates and edges roll back.
///
/// `ctx` is `&mut` only so the loser branch can be extended with counters
/// without touching every call site.
fn finalize_proposal_status_guarded(
    tx: &rusqlite::Transaction,
    ctx: &mut CommitContext,
    proposal_status: &str,
    now_secs: i64,
    reject_reason: Option<&str>,
    proposal_id: &str,
) -> Result<()> {
    let changed = tx.execute(
        "UPDATE curated_proposals
         SET status = ?1, resolved_at = ?2, reject_reason = ?3, reviewed_by = ?4
         WHERE id = ?5 AND status = 'pending'",
        params![
            proposal_status,
            now_secs,
            reject_reason,
            ctx.reviewed_by,
            proposal_id
        ],
    )?;
    if changed != 1 {
        bail!("proposal {proposal_id} already resolved (concurrent or repeated decision)");
    }
    Ok(())
}

fn write_resolution_event(
    conn: &Connection,
    ctx: &CommitContext,
    proposal_status: &str,
    source_label: &str,
) -> Result<()> {
    let event_type = match proposal_status {
        "rejected" => "rejected",
        _ => "approved",
    };
    let mut parts = Vec::new();
    if ctx.facts_added > 0 {
        parts.push(format!("{} fact(s) added", ctx.facts_added));
    }
    if ctx.facts_updated > 0 {
        parts.push(format!("{} fact(s) updated", ctx.facts_updated));
    }
    if ctx.facts_archived > 0 {
        parts.push(format!("{} fact(s) archived", ctx.facts_archived));
    }
    if ctx.tasks_added > 0 {
        parts.push(format!("{} task(s) added", ctx.tasks_added));
    }
    if ctx.facts_duplicated > 0 {
        parts.push(format!(
            "{} duplicate fact(s) skipped",
            ctx.facts_duplicated
        ));
    }
    if ctx.skipped_unanchored > 0 {
        parts.push(format!(
            "{} unanchored fact(s) skipped",
            ctx.skipped_unanchored
        ));
    }

    let summary = if proposal_status == "rejected" {
        if parts.is_empty() {
            format!(
                "Rejected proposal for *{}* from *{}*",
                ctx.entity_name, source_label
            )
        } else {
            format!(
                "Rejected proposal for *{}* from *{}*: {}",
                ctx.entity_name,
                source_label,
                parts.join(", ")
            )
        }
    } else if parts.is_empty() {
        format!(
            "Approved proposal for *{}* from *{}*",
            ctx.entity_name, source_label
        )
    } else {
        format!(
            "Approved: {} to *{}* from *{}*",
            parts.join(", "),
            ctx.entity_name,
            source_label
        )
    };

    // #424 (spec §3.2): skipped-item identity rides the event as
    // `[{"id","reason"}]` objects — self-describing provenance for harvest
    // and human inspection; NULL when nothing was skipped.
    let mut skipped: Vec<serde_json::Value> = Vec::new();
    for id in &ctx.skipped_unanchored_ids {
        skipped.push(serde_json::json!({ "id": id, "reason": "unanchored" }));
    }
    for id in &ctx.skipped_duplicate_ids {
        skipped.push(serde_json::json!({ "id": id, "reason": "duplicate" }));
    }
    let skipped_item_ids = if skipped.is_empty() {
        None
    } else {
        Some(serde_json::to_string(&skipped)?)
    };

    let event_id = generate_llm_id("evt_");
    conn.execute(
        "INSERT INTO llm_wiki_events (id, entity_id, event_type, summary, related_entry_id, created_at, skipped_item_ids)
         VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6)",
        params![event_id, ctx.entity_id, event_type, summary, ctx.now_ms, skipped_item_ids],
    )?;
    Ok(())
}

fn finalize_proposal_status(accepted: usize, rejected: usize) -> &'static str {
    if accepted == 0 {
        "rejected"
    } else if rejected == 0 {
        "approved"
    } else {
        "partial"
    }
}

/// Spec §3.7-A arm 2: the `approved_at_agent_tier` event, written when a
/// manual (non-`auto_approve`) resolution arrived WITHOUT the desktop
/// `human_surface` flag and content actually landed. Summary deliberately
/// avoids the `Approved`/`Rejected` prefixes so `resolution_events_use_approved_rejected_types`-style
/// event_type lookups keep resolving to the regular resolution event.
fn write_agent_tier_event(
    conn: &Connection,
    ctx: &CommitContext,
    source_label: &str,
) -> Result<()> {
    let event_id = generate_llm_id("evt_");
    let summary = format!(
        "Agent-tier approval for *{}* from *{}* — no desktop human_surface flag (spec §3.7-A)",
        ctx.entity_name, source_label
    );
    conn.execute(
        "INSERT INTO llm_wiki_events (id, entity_id, event_type, summary, related_entry_id, created_at)
         VALUES (?1, ?2, 'approved_at_agent_tier', ?3, NULL, ?4)",
        params![event_id, ctx.entity_id, summary, ctx.now_ms],
    )?;
    Ok(())
}

/// Embed the bodies of every accepted `fact_add` in one batch.
///
/// Returns an empty map when no profile is configured or the provider fails —
/// an embedding is a derived artifact and must never fail a commit. The
/// null-embedding sweep picks up whatever is missing.
///
/// `pub(crate)` so the Tauri commands in `proposals_api.rs` can hoist this
/// call outside the app-level `DbState` mutex. Inside `resolve_proposal`
/// itself, the precompute runs while holding the SQLite IMMEDIATE
/// transaction (acquired a few lines later), but the OUTER app-level mutex
/// is what blocks other Tauri commands — and that is what this helper
/// exists to escape.
pub(crate) fn precompute_entry_embeddings(
    items: &[LoadedItem],
    decisions: &[ItemDecision],
    profile: Option<&EmbedProfile>,
) -> EntryEmbeddings {
    use std::collections::HashMap;

    let Some(profile) = profile else {
        return HashMap::new();
    };

    let accepted: std::collections::HashSet<&str> = decisions
        .iter()
        .filter(|d| d.decision == ItemDecisionKind::Accept)
        .map(|d| d.item_id.as_str())
        .collect();

    let mut ids: Vec<String> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for item in items {
        if !matches!(item.item_type.as_str(), "fact_add" | "fact_update")
            || !accepted.contains(item.id.as_str())
        {
            continue;
        }
        let decision = decisions.iter().find(|d| d.item_id == item.id);
        let payload = match decision {
            Some(d) => effective_payload(item, d),
            None => continue,
        };
        let Some(body) = payload.get("body").and_then(|v| v.as_str()) else {
            continue;
        };
        let title = fact_title_from_body(body);
        ids.push(item.id.clone());
        texts.push(crate::embed_sweep::embed_text_for_entry(&title, body));
    }

    if ids.is_empty() {
        return HashMap::new();
    }

    // Cap the batch the same way the sweep does.
    let mut out = HashMap::new();
    for (id_chunk, text_chunk) in ids
        .chunks(crate::embed_sweep::SWEEP_BATCH_SIZE)
        .zip(texts.chunks(crate::embed_sweep::SWEEP_BATCH_SIZE))
    {
        match crate::embedder::embed_batch(profile, text_chunk.to_vec()) {
            Ok(vectors) => {
                // R6 zip-truncation guard: a provider that drops a row would
                // silently mis-pair the surviving vectors with the wrong ids
                // via the zip below. Skip this chunk — those rows land with
                // NULL embeddings and the sweep fills them later.
                if vectors.len() != id_chunk.len() {
                    // codeql[rust/cleartext-logging]: vectors.len() and id_chunk.len()
                    // are local usize counts; the API key resolved inside
                    // embed_batch never reaches this string. Collapsed to a single
                    // line so CodeQL doesn't flag a per-argument sub-sink.
                    eprintln!(
                        "precompute_entry_embeddings: provider returned a mismatched \
                         number of vectors; skipping chunk to avoid mis-pairing"
                    );
                    continue;
                }
                for ((id, embed_text), vector) in
                    id_chunk.iter().zip(text_chunk.iter()).zip(vectors)
                {
                    out.insert(
                        id.clone(),
                        PrecomputedEmbedding {
                            embed_text: embed_text.clone(),
                            vector,
                        },
                    );
                }
            }
            Err(e) if crate::embedder::is_embed_privacy_refusal(&e) => {
                eprintln!(
                    "commit: entry embedding gated (strict privacy), leaving NULL for the sweep"
                );
            }
            Err(e) => {
                eprintln!(
                    "commit: entry embedding failed for {} items, leaving NULL for the sweep: {e}",
                    id_chunk.len()
                );
            }
        }
    }
    out
}

/// Path B's attested-source predicate (spec §7.5, user-confirmation-queue
/// Task 8): the proposal has AT LEAST ONE source document AND EVERY source
/// document has a `stated_attestations` row whose `content_hash` matches the
/// version the producer READ (`read_sources` on the item payloads), never the
/// one current at commit: a version that arrived since was not seen. A source
/// with no recorded read version is not attested. THE TABLE is the only
/// attestation authority (spec §3.3) — a source file's attestation-shaped
/// frontmatter proves nothing, so this predicate never reads the file.
///
/// Deleted sources are handled UPSTREAM: `curated_proposal_sources.doc_id`
/// is `REFERENCES documents(id) ON DELETE CASCADE` (okf_ddl.rs), so
/// `delete_document` (issue #211 D3 records the deletion, then deletes the
/// row) removes the source from this set atomically — this predicate only
/// ever sees live sources. (CodeRabbit round-2 claimed the row survives and
/// the INNER JOIN fails open; the cascade makes that premise false — pinned
/// by `deleted_source_document_cascades_out_of_attested_set`.)
fn all_sources_attested(
    conn: &Connection,
    proposal_id: &str,
    items: &[LoadedItem],
) -> Result<bool> {
    let doc_ids: Vec<i64> = conn
        .prepare("SELECT doc_id FROM curated_proposal_sources WHERE proposal_id = ?1")?
        .query_map([proposal_id], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    // Zero sources can never be human-tier (spec §7.5).
    if doc_ids.is_empty() {
        return Ok(false);
    }
    for doc_id in doc_ids {
        let mut read = items
            .iter()
            .filter_map(|item| item.payload["read_sources"].as_array())
            .flatten()
            .filter(|doc| doc["doc_id"].as_i64() == Some(doc_id))
            .peekable();
        if read.peek().is_none() {
            return Ok(false);
        }
        for doc in read {
            let Some(hash) = doc["doc_hash"].as_str() else {
                return Ok(false);
            };
            if !version_attested(conn, doc_id, hash)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// Whether version `hash` of a document is attested. Shared by
/// [`all_sources_attested`] (a stored proposal) and the precedence
/// detectors (#346 W1.1: `incoming_human`, before any proposal exists).
pub(crate) fn version_attested(conn: &Connection, doc_id: i64, hash: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM documents d
           JOIN stated_attestations a
             ON a.document_path = d.path AND a.content_hash = ?2
          WHERE d.id = ?1)",
        params![doc_id, hash],
        |r| r.get(0),
    )?)
}

/// Typed D1 refusal (issue #299, Tier-1.5 rung 4, Kurt option A): an
/// AUTO-approve resolve refuses to commit facts whose source document has
/// vanished — the proposal stays pending with its D3 provenance for human
/// decision. The librarian's arbiter treats this error as a benign skip.
#[derive(Debug)]
pub struct SourceVanished {
    pub proposal_id: String,
}

impl std::fmt::Display for SourceVanished {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "auto-approve refused: a source of proposal {} was deleted; D1 keeps it pending for human review",
            self.proposal_id
        )
    }
}

impl std::error::Error for SourceVanished {}

/// Typed refusal of a `fact_update` whose target already has a successor in
/// effect. A retried supersession treats it as a final judgment.
#[derive(Debug)]
pub struct TargetAlreadyReplaced {
    pub old_id: String,
    pub successor: String,
}

impl std::fmt::Display for TargetAlreadyReplaced {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "fact_update target already replaced: {} -> {}",
            self.old_id, self.successor
        )
    }
}

impl std::error::Error for TargetAlreadyReplaced {}

/// Resolve a pending proposal inside `BEGIN IMMEDIATE` — all mutations and outbox rows roll back together on failure.
pub fn resolve_proposal(
    conn: &mut Connection,
    proposal_id: &str,
    decisions: &[ItemDecision],
    reject_reason: Option<&str>,
    options: ResolveOptions,
) -> Result<CommitResult> {
    resolve_proposal_with(
        conn,
        proposal_id,
        decisions,
        reject_reason,
        options,
        |_, _| Ok(()),
    )
}

/// [`resolve_proposal`] with a last write inside its transaction: `in_tx` sees
/// the committed rows, and its error rolls the whole resolution back.
pub(crate) fn resolve_proposal_with(
    conn: &mut Connection,
    proposal_id: &str,
    decisions: &[ItemDecision],
    reject_reason: Option<&str>,
    options: ResolveOptions,
    in_tx: impl FnOnce(&Connection, &[CommittedRef]) -> Result<()>,
) -> Result<CommitResult> {
    let proposal = load_proposal(conn, proposal_id)?;
    if proposal.status != "pending" {
        bail!("proposal is not pending: {}", proposal.status);
    }

    let mut items = load_items(conn, proposal_id)?;
    if items.is_empty() {
        bail!("proposal has no items");
    }

    let decisions_by_id: std::collections::HashMap<&str, &ItemDecision> =
        decisions.iter().map(|d| (d.item_id.as_str(), d)).collect();

    // Cheap NON-AUTHORITATIVE completeness pre-check (Fable T4 r1 m5): the
    // in-transaction check below is the authority, but a subset decision
    // set otherwise pays for the pre-transaction embedding precompute before
    // being refused. `load_items` and the in-tx live-ids query use the same
    // unfiltered item set, so a subset here fails the authoritative check
    // too — refuse early, same shape.
    let missing: Vec<&str> = items
        .iter()
        .filter(|i| !decisions_by_id.contains_key(i.id.as_str()))
        .map(|i| i.id.as_str())
        .collect();
    if !missing.is_empty() {
        anyhow::bail!(
            "resolve_proposal: decision set missing live item(s) {} (pre-transaction \
             check; the authoritative in-transaction check re-reads the live set)",
            missing.join(", ")
        );
    }

    let accepted_any = items.iter().any(|item| {
        decisions_by_id
            .get(item.id.as_str())
            .is_some_and(|d| d.decision == ItemDecisionKind::Accept)
    });

    let (now_secs, now_ms) = now_timestamps();
    // Provenance arms (spec §3.7-A + §7.5): Path B FIRST — a proposal with
    // at least one source document where EVERY source document carries an
    // app-written `stated_attestations` row (content-hash matched) stamps
    // `user_stated` with no queue step ("instant confirm"). Then the
    // Task-3 arms: (1) desktop-surface manual decision → `user_confirmed`;
    // (2) manual decision without the desktop surface (CLI, MCP, internal
    // API) → agent tier + `approved_at_agent_tier` event; (3)
    // `auto_approve` → agent tier, unchanged, no event.
    // CR-1 (spec §3.7-A): the Path B arm fires ONLY when no accepted decision
    // carries an edit — caller-supplied on the decision OR stored on the
    // proposal item row. The production review paths (`review_approve`,
    // `review_approve_with`) build decision sets with
    // `edited_payload: None`, so the stored `curated_proposal_items
    // .edited_payload` is what the commit applies via `effective_payload`;
    // both carriers must gate. Edited text was never seen by the person whose
    // attestations Path B leans on, so an edited resolve falls through to the
    // ordinary arms below (human surface → `user_confirmed`, else agent tier
    // + `approved_at_agent_tier` event).
    let has_accepted_edit = items
        .iter()
        .any(|item| match decisions_by_id.get(item.id.as_str()) {
            Some(d) if d.decision == ItemDecisionKind::Accept => {
                d.edited_payload.is_some() || item.edited_payload.is_some()
            }
            _ => false,
        });
    let source_type = if !options.human_surface
        && !has_accepted_edit
        && all_sources_attested(conn, proposal_id, &items)?
    {
        "user_stated"
    } else if !options.auto_approve && options.human_surface {
        "user_confirmed"
    } else {
        "librarian_inferred"
    };
    // Arm 2's durable marker: a manual approval that did NOT happen on the
    // desktop surface resolves at agent tier, and the resolution says so.
    // Task-8 E5 closeout — choice (a), suppress-event-on-attested: when the
    // arms above stamped `user_stated` via the Path B attested-source arm,
    // the tier is HUMAN (it derives from the app-written attestation table
    // over the person's own statements, §2/§7.5 — not from the approval),
    // so the "approved at agent tier" event is suppressed: writing it beside
    // a human-tier stamp was semantically mixed (Task-8 verdict E5).
    let approved_at_agent_tier =
        !options.auto_approve && !options.human_surface && source_type != "user_stated";

    // Compute entry embeddings BEFORE opening the transaction: embed_batch is a
    // blocking network call and must never run while a write lock is held.
    //
    // This necessarily happens before the dedupe check (which needs the
    // transaction), so a duplicate fact_add burns a provider call. Accepted:
    // batches are small, duplicates are rare, and hoisting dedupe out of the
    // transaction would trade that for a TOCTOU race.
    //
    // When the caller supplies `entry_embeddings`, the work was already done
    // outside the app-level `DbState` mutex — used by `resolve_proposal_cmd`
    // so the blocking round-trip does not gate every other Tauri command.
    let entry_embeddings = options.entry_embeddings.clone().unwrap_or_else(|| {
        precompute_entry_embeddings(&items, decisions, options.embed_profile.as_ref())
    });

    // r21 hold-time rule (R15/R14): the ingest policy is FILESYSTEM I/O —
    // load it BEFORE the IMMEDIATE transaction opens. One load serves both
    // the new-entity mint gate (`create_entity_if_needed`) and the R2.3.0
    // per-endpoint edge gate (`commit_edge_add`).
    let gate_policy = crate::config::ingest_policy_for_db(conn.path());
    let gate_degraded = gate_policy.ontology_degraded_state();
    let gate_ctx = crate::db::entity_gate::GateResolutionContext {
        ingest: &gate_policy.tiers,
        degraded: &gate_degraded,
        schema: gate_policy.ontology_selection,
        schema_unparseable: gate_policy.ontology_unparseable,
        vault_root: gate_policy.vault_root.as_deref(),
    };

    let tx = ImmediateTx::begin(conn)?;

    // #423 (spec §3.1): require a decision per live item, read INSIDE the
    // transaction so a concurrent state change cannot slip between check and
    // write. The pre-tx `load_items`/`load_proposal` reads are stale by
    // construction; this check re-reads the live item ids (and the proposal
    // status) through `tx` and refuses BEFORE any write, naming every
    // missing item id — an omitted item must never read as a silent
    // rejection downstream (harvest/synthesis count omissions as rejects).
    {
        let live_status: String = tx.query_row(
            "SELECT status FROM curated_proposals WHERE id = ?1",
            [proposal_id],
            |r| r.get(0),
        )?;
        if live_status != "pending" {
            bail!("proposal {proposal_id} already resolved (concurrent or repeated decision)");
        }
        let live_ids: Vec<String> = {
            let mut stmt =
                tx.prepare("SELECT id FROM curated_proposal_items WHERE proposal_id = ?1")?;
            let rows = stmt
                .query_map([proposal_id], |r| r.get::<_, String>(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            rows
        };
        let missing: Vec<&str> = live_ids
            .iter()
            .filter(|id| !decisions_by_id.contains_key(id.as_str()))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            bail!(
                "resolve_proposal requires a decision for every live item; missing: {}",
                missing.join(", ")
            );
        }
    }

    // CodeRabbit c4139826 (Minor, Data Integrity — concurrent rename): the
    // completeness check re-reads only IDs, but the commit loop below writes
    // the PRE-TX cached payload. A concurrent areas rename holds the write
    // lock across its pending-payload sweep and can commit in the gap
    // between this resolver's pre-tx read and BEGIN IMMEDIATE (the desktop
    // handlers hold the app lock; the CLI review path does not) — the fact
    // would land in the retired area after the rename already reported
    // success. Reload every live item's payload + edited_payload THROUGH
    // the transaction and commit from the reloaded data. The rename's sweep
    // only rewrites the top-level `area` token (body untouched), so the
    // pre-tx embedding precompute still matches the reloaded body; an
    // `edited_payload` mentioning `area` refused the rename outright
    // (`sweep_rewrite_payload`), so a surviving edit cannot be stale in
    // this dimension. A row that vanished entirely fails closed (consistent
    // with the completeness check's divergence posture).
    reload_items_payloads(&tx, proposal_id, &mut items)?;

    // D1 (2026-09-15-deletion-side-effects-design) + issue #299 (Tier-1.5
    // rung 4, Kurt option A): an AUTO-approve must never commit facts whose
    // source document has vanished. Any `curated_proposal_deleted_sources`
    // row for this proposal means a cited document was removed while the
    // proposal was pending; `all_sources_attested` only downgrades tier and
    // nothing else in the resolve write path refuses, so without this guard
    // a delete landing between insert and auto-approve would commit
    // zero-source facts. Bail typed INSIDE the transaction: the rollback
    // leaves the proposal pending with its D3 provenance for human review,
    // and the librarian's arbiter treats the typed error as a benign skip.
    // Human-surface resolves are NOT gated — the human IS the decision D1
    // reserves for a person.
    if options.auto_approve {
        let vanished: i64 = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM curated_proposal_deleted_sources
              WHERE proposal_id = ?1)",
            [proposal_id],
            |r| r.get(0),
        )?;
        if vanished == 1 {
            return Err(anyhow::Error::new(SourceVanished {
                proposal_id: proposal_id.to_string(),
            }));
        }
    }

    // #346 W2 (INTENT rule 4, only humans overrule humans): off the app
    // surface, an accepted `fact_update` or `fact_archive` against a
    // human-tier fact refuses before any write. A tier read from the brain,
    // not a settings read.
    if !options.human_surface {
        // PR #441 (owner ruling 2026-12-04, Q3 = No): routed corrections —
        // the fixed rules' proposals against human-tier facts — are a
        // person's decision, FULL STOP, off-app decisions reject included.
        // A CLI reject would resolve the row to `rejected` and remove it
        // from the person's `signature_list` with no un-reject path,
        // silencing the human checkpoint (the approve side was already
        // refused by the W2 guard below; this closes the reject side and
        // any other item shape). The check rides this resolution
        // transaction.
        if !options.auto_approve
            && crate::db::proposals_review::is_routed_correction(&tx, proposal_id)?
        {
            bail!(crate::db::proposals_review::ROUTED_REFUSAL);
        }
        for item in &items {
            let accepted = decisions_by_id
                .get(item.id.as_str())
                .is_some_and(|d| d.decision == ItemDecisionKind::Accept);
            if !accepted || !matches!(item.item_type.as_str(), "fact_update" | "fact_archive") {
                continue;
            }
            let Some(target_id) = item.target_id.as_deref() else {
                continue;
            };
            let source_type: Option<String> = tx
                .query_row(
                    "SELECT source_type FROM llm_wiki_entries WHERE id = ?1",
                    [target_id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            if crate::prompt_drop::is_human_tier(source_type.as_deref()) {
                bail!(
                    "{} targets {target_id}, a human-tier fact: only a person can \
                     accept this change, in the Curated Thoughts desktop app",
                    item.item_type
                );
            }
        }
    }

    let (minted_entity, entity_was_created_here) =
        create_entity_if_needed(&tx, &gate_policy, &proposal, accepted_any, now_secs)?;
    // Task 7 (r13-MAJOR-1 / r15-m4): a proposal naming a merged-away loser
    // (or a model echoing back a stale candidate id) resolves to the
    // survivor BEFORE any item commits — every fact/task/edge/summary
    // mutation below keys on ctx.entity_id, so this one resolution covers
    // the whole commit. A redirect cycle errors the commit loudly.
    let mut entity_id = match minted_entity.or(proposal.entity_id.clone()) {
        Some(eid) => Some(crate::db::entities::resolve_entity_id(&tx, &eid)?),
        None => None,
    };

    let mut ctx = CommitContext {
        proposal_id: proposal_id.to_string(),
        proposal_created_at: proposal.created_at,
        entity_id: entity_id.clone().unwrap_or_default(),
        entity_name: proposal
            .proposed_name
            .clone()
            .unwrap_or_else(|| entity_id.clone().unwrap_or_else(|| "Unknown".into())),
        source_type,
        now_secs,
        now_ms,
        write_now_ms: ms_now(),
        committed: Vec::new(),
        conflicts: Vec::new(),
        dropped_edges: Vec::new(),
        accepted_count: 0,
        rejected_count: 0,
        facts_added: 0,
        facts_updated: 0,
        facts_archived: 0,
        tasks_added: 0,
        facts_duplicated: 0,
        skipped_unanchored: 0,
        skipped_unanchored_ids: Vec::new(),
        skipped_duplicate_ids: Vec::new(),
        entry_embeddings,
        deposit_default_tier: options
            .deposit_default_tier
            .clone()
            .unwrap_or_else(|| crate::config::DEFAULT_DEPOSIT_TIER.to_string()),
        edge_endpoint_strict: std::collections::HashMap::new(),
        edge_endpoint_optout: std::collections::HashMap::new(),
        owner_edge_vocabulary: None,
        reviewed_by: options.reviewed_by.clone(),
    };

    if let Some(eid) = entity_id.as_deref() {
        ctx.entity_name = if proposal.kind == ProposalKind::NewEntity {
            proposal
                .proposed_name
                .clone()
                .unwrap_or_else(|| eid.to_string())
        } else {
            entity_display_name(&tx, eid)?
        };
        ctx.entity_id = eid.to_string();
    }

    for item in &items {
        // #423 Option 1 (owner msg 1580562564931264593): the completeness
        // check above refuses any resolve whose decision set misses a live
        // item, so this arm is structurally unreachable (Opus code-r3 m1:
        // an implicit `status='rejected'` here would silently reject an
        // item deleted between the pre-tx load and BEGIN — the contract is
        // enforced by the code's shape, not by hope).
        let Some(decision) = decisions_by_id.get(item.id.as_str()) else {
            anyhow::bail!(
                "resolve_proposal: decision set missing live item {} — the completeness \
                 check and the item walk diverged; refusing instead of silently rejecting",
                item.id
            );
        };

        if decision.decision == ItemDecisionKind::Reject {
            ctx.rejected_count += 1;
            tx.execute(
                "UPDATE curated_proposal_items SET status = 'rejected' WHERE id = ?1",
                [&item.id],
            )?;
            continue;
        }

        if entity_id.is_none() {
            let _ = tx.rollback();
            bail!("proposal has no entity_id");
        }

        let payload = effective_payload(item, decision);
        let item_outcome: Result<ItemCommitOutcome> =
            match item.item_type.as_str() {
                "fact_add" => {
                    commit_fact_add(&tx, &mut ctx, item, &payload).map(|outcome| match outcome {
                        FactAddOutcome::Applied => ItemCommitOutcome::Applied,
                        FactAddOutcome::Duplicate => {
                            ctx.facts_duplicated += 1;
                            ctx.skipped_duplicate_ids.push(item.id.clone());
                            ItemCommitOutcome::Rejected
                        }
                        FactAddOutcome::SkippedUnanchored => {
                            // Counted in `commit_fact_add` itself so direct
                            // callers see the skip too.
                            ItemCommitOutcome::Rejected
                        }
                    })
                }
                "fact_update" => commit_fact_update(&tx, &mut ctx, item, &payload)
                    .map(|_| ItemCommitOutcome::Applied),
                "fact_archive" => {
                    commit_fact_archive(&tx, &mut ctx, item).map(|_| ItemCommitOutcome::Applied)
                }
                "summary_update" => {
                    commit_summary_update(&tx, &mut ctx, item, &payload, options.auto_approve).map(
                        |outcome| match outcome {
                            SummaryUpdateOutcome::Applied => ItemCommitOutcome::Applied,
                            SummaryUpdateOutcome::Conflict
                            | SummaryUpdateOutcome::SkippedSilent => ItemCommitOutcome::Rejected,
                        },
                    )
                }
                "task_add" => commit_task_add(&tx, &mut ctx, item, &payload)
                    .map(|_| ItemCommitOutcome::Applied),
                "edge_add" => commit_edge_add(&tx, &gate_ctx, &mut ctx, item, &payload).map(|_| {
                    if ctx.dropped_edges.iter().any(|id| id == &item.id) {
                        ItemCommitOutcome::Rejected
                    } else {
                        ItemCommitOutcome::Applied
                    }
                }),
                other => bail!("unsupported item_type: {other}"),
            };

        match item_outcome {
            Ok(ItemCommitOutcome::Applied) => {
                ctx.accepted_count += 1;
                let edited_json = decision
                    .edited_payload
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()?;
                tx.execute(
                    "UPDATE curated_proposal_items
                     SET status = 'accepted', edited_payload = COALESCE(?2, edited_payload)
                     WHERE id = ?1",
                    params![item.id, edited_json],
                )?;
            }
            Ok(ItemCommitOutcome::Rejected) => {
                ctx.rejected_count += 1;
                tx.execute(
                    "UPDATE curated_proposal_items SET status = 'rejected' WHERE id = ?1",
                    [&item.id],
                )?;
            }
            Err(e) => {
                let _ = tx.rollback();
                return Err(e);
            }
        }
    }

    // Empty-shell rollback (PR #201 review finding 2): `accepted_any` is
    // DECISION-based (it gates entity creation before any item commits), so
    // an approved new_entity whose every fact_add is skipped by the Phase-2
    // unanchored gate — or lands as a duplicate — resolves to 'rejected'
    // while the entity INSERT and the proposals.entity_id stamp already
    // happened. Left in place, the reviewer's approval permanently mints a
    // zero-entry curated_entities shell (visible in the entity list/graph,
    // never pruned) AND writes a resolution event for an entity whose only
    // content was refused. Undo both, in this transaction, when nothing
    // landed for an entity this resolution created: the proposal reads as a
    // plain rejection, exactly like the all-reject path that never created
    // one (locked by `review_reject_new_entity_writes_no_event_but_columns_persist`).
    if entity_was_created_here && ctx.accepted_count == 0 {
        if let Some(eid) = entity_id.as_deref() {
            tx.execute("DELETE FROM curated_entities WHERE id = ?1", [eid])?;
            // Review finding: the gate ledger row written inside this
            // resolution (`gate_skipped` / `degraded` / `unlabeled_landing`)
            // must die with the entity — otherwise `entity_type_origin`
            // keeps a row for an entity that no longer exists and reconcile /
            // census count ghosts.
            tx.execute("DELETE FROM entity_type_origin WHERE entity_id = ?1", [eid])?;
            tx.execute(
                "UPDATE curated_proposals SET entity_id = NULL WHERE id = ?1",
                [proposal_id],
            )?;
        }
        entity_id = None;
    }

    let proposal_status = finalize_proposal_status(ctx.accepted_count, ctx.rejected_count);
    let source_label = trigger_source_label(&tx, proposal_id)?;
    if entity_id.is_some() {
        write_resolution_event(&tx, &ctx, proposal_status, &source_label)?;
        // Spec §3.7-A arm 2: a manual approval that did not happen on the
        // desktop surface resolved at agent tier — record that durably, once,
        // when content actually landed (a pure rejection approved nothing, so
        // there is nothing to have approved at any tier).
        if approved_at_agent_tier && proposal_status != "rejected" {
            write_agent_tier_event(&tx, &ctx, &source_label)?;
        }
    }

    finalize_proposal_status_guarded(
        &tx,
        &mut ctx,
        proposal_status,
        now_secs,
        reject_reason,
        proposal_id,
    )?;

    // Fail-closed audit (spec §7): the log row shares this transaction, so it
    // is impossible to observe a resolved proposal with no record of who
    // resolved it — and a failed audit insert aborts the resolution instead of
    // committing it unlogged.
    if let Some(audit) = options.audit.as_ref() {
        log_agent_access_checked(
            &tx,
            &audit.client,
            &audit.tool,
            Some(proposal_id),
            &audit.operation,
        )?;
    }

    in_tx(&tx, &ctx.committed)?;

    tx.commit()?;

    Ok(CommitResult {
        committed: ctx.committed,
        conflicts: ctx.conflicts,
        dropped_edges: ctx.dropped_edges,
        proposal_status: proposal_status.to_string(),
        skipped_unanchored: ctx.skipped_unanchored,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunker::{Chunk, ChunkStrategyTag};
    use crate::db::connection::open_in_memory;
    use crate::db::proposals::{
        insert_proposal, NewProposal, NewProposalItem, NewProposalSource, ProposalKind,
        ProposalSourceRole, StoredEvidenceChunk,
    };
    use crate::db::queries::{delete_document, insert_chunk, upsert_document};

    /// Re-implementation of the engine's `normalizeSourceRef`
    /// (dist/index.js:4082) plus its five-predicate selector
    /// (dist/index.js:1454-1467). Used to prove the token is a fixed point.
    fn engine_would_rewrite(source_ref: &str) -> bool {
        let selected = source_ref.trim() != source_ref
            || source_ref.contains('/')
            || source_ref.contains('\\')
            || source_ref.contains('\0')
            || source_ref
                .chars()
                .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ')));
        if !selected {
            return false;
        }
        let normalized: String = source_ref
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' '))
            .collect::<String>()
            .trim()
            .chars()
            .take(255)
            .collect();
        normalized != source_ref
    }

    #[test]
    fn token_is_a_fixed_point_of_the_engine_normalizer() {
        for entry_id in ["fact_abc123", "fact_0000", "fact_zz~!@#"] {
            let token = librarian_source_ref_token(entry_id);
            assert!(
                token.starts_with("librarian-"),
                "token must carry the librarian- prefix: {token}"
            );
            assert_eq!(
                token.len(),
                "librarian-".len() + 32,
                "token must be 32 hex chars"
            );
            assert!(
                token[10..]
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
                "digest must be lowercase hex: {token}"
            );
            assert!(token.len() <= 255);
            assert!(
                !engine_would_rewrite(&token),
                "engine selector must not touch the token: {token}"
            );
        }
    }

    #[test]
    fn token_is_deterministic_and_per_entry_unique() {
        assert_eq!(
            librarian_source_ref_token("fact_a"),
            librarian_source_ref_token("fact_a")
        );
        assert_ne!(
            librarian_source_ref_token("fact_a"),
            librarian_source_ref_token("fact_b")
        );
    }

    #[test]
    fn evidence_roundtrips_and_deletes() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence,
                 source_type, source_ref, created_at, updated_at, access_count)
             VALUES ('fact_r','ent','t','b','[]','inferred','librarian_inferred','librarian-x',1,1,0)",
            [],
        )
        .unwrap();

        insert_librarian_evidence(
            &conn,
            "fact_r",
            "prop_r",
            r#"{"proposal_id":"prop_r","evidence":[]}"#,
            false,
            123,
        )
        .unwrap();

        assert_eq!(
            evidence_json_for_entry(&conn, "fact_r").unwrap().as_deref(),
            Some(r#"{"proposal_id":"prop_r","evidence":[]}"#)
        );
        assert_eq!(
            evidence_json_for_entry(&conn, "fact_missing").unwrap(),
            None
        );

        let removed = delete_librarian_evidence(&conn, &["fact_r".to_string()]).unwrap();
        assert_eq!(removed, 1);
        assert_eq!(evidence_json_for_entry(&conn, "fact_r").unwrap(), None);
    }

    #[test]
    fn delete_librarian_evidence_chunks_past_the_variable_limit() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        // Lower SQLite's variable limit so the test does not need 32k rows.
        // 999 is SQLITE_LIMIT_VARIABLE_NUMBER's historical default.
        unsafe {
            rusqlite::ffi::sqlite3_limit(
                conn.handle(),
                rusqlite::ffi::SQLITE_LIMIT_VARIABLE_NUMBER,
                50,
            );
        }

        let mut ids = Vec::new();
        for i in 0..200 {
            let id = format!("fact_limit_{i:04}");
            conn.execute(
                "INSERT INTO llm_wiki_entries (id, entity_id, title, body, created_at, updated_at)
                 VALUES (?1, 'ent_limit', 't', 'b', 1, 1)",
                [&id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO librarian_evidence (entry_id, proposal_id, evidence_json, created_at)
                 VALUES (?1, 'prop_limit', '{}', 1)",
                [&id],
            )
            .unwrap();
            ids.push(id);
        }

        let removed = delete_librarian_evidence(&conn, &ids).unwrap();
        assert_eq!(removed, 200, "every evidence row must be deleted");

        let left: i64 = conn
            .query_row("SELECT count(*) FROM librarian_evidence", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn evidence_has_live_chunk_detects_dangling_anchors() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status) VALUES ('d.md','h','user_doc','indexed')",
            [],
        )
        .unwrap();
        let doc_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line, strategy,
                 entity_id, content_hash)
             VALUES (?1,'c',0,1,1,'prose','ent','hash_live')",
            [doc_id],
        )
        .unwrap();
        let chunk_id: i64 = conn.last_insert_rowid();

        let live = format!(
            r#"{{"evidence":[{{"chunk_id":{chunk_id},"content_hash":"hash_live"}}],"proposal_id":"p"}}"#
        );
        assert!(evidence_has_live_chunk(&conn, &live).unwrap());

        let dangling =
            r#"{"evidence":[{"chunk_id":999999,"content_hash":"hash_gone"}],"proposal_id":"p"}"#;
        assert!(!evidence_has_live_chunk(&conn, dangling).unwrap());

        // A hash present but unmatched means the content is gone: no fallback
        // to chunk_id, even when a chunk with that rowid exists (rowid reuse
        // must not read as live anchoring).
        let hash_miss_rowid_live = format!(
            r#"{{"evidence":[{{"chunk_id":{chunk_id},"content_hash":"hash_gone"}}],"proposal_id":"p"}}"#
        );
        assert!(!evidence_has_live_chunk(&conn, &hash_miss_rowid_live).unwrap());

        // Legacy evidence with no usable hash still falls back to chunk_id.
        let no_hash_rowid_live =
            format!(r#"{{"evidence":[{{"chunk_id":{chunk_id}}}],"proposal_id":"p"}}"#);
        assert!(evidence_has_live_chunk(&conn, &no_hash_rowid_live).unwrap());

        let empty = r#"{"evidence":[],"proposal_id":"p"}"#;
        assert!(!evidence_has_live_chunk(&conn, empty).unwrap());
    }

    pub(super) fn seed_document(conn: &Connection, path: &str) -> i64 {
        upsert_document(conn, path, "hash").unwrap()
    }

    pub(super) fn seed_chunk(conn: &Connection, doc_id: i64) -> i64 {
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

    pub(super) fn seed_entity(
        conn: &Connection,
        id: &str,
        name: &str,
        summary: &str,
        updated_at: i64,
    ) {
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES (?1, ?2, 'concept', ?3, ?4, ?4)",
            params![id, name, summary, updated_at],
        )
        .unwrap();
    }

    /// Inserts a live `llm_wiki_entries` row directly. `deleted_at` is NULL.
    fn seed_fact_row(conn: &Connection, id: &str, entity_id: &str, body: &str) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embedding
             ) VALUES (?1, ?2, ?3, ?4, '[]', 'inferred', 'librarian_inferred',
                       NULL, NULL, 100, 100, NULL, 0, NULL, NULL, NULL)",
            params![id, entity_id, body, body],
        )
        .unwrap();
    }

    fn seed_edge_row(conn: &Connection, id: &str, entity_id: &str, source: &str, target: &str) {
        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES (?1, ?2, ?3, ?4, 'related_to', 1757000000000)",
            params![id, entity_id, source, target],
        )
        .unwrap();
    }

    /// A minimal `CommitContext` for exercising a single commit_* function
    /// directly, without going through a whole proposal.
    pub(super) fn test_ctx(entity_id: &str) -> CommitContext {
        CommitContext {
            deposit_default_tier: crate::config::DEFAULT_DEPOSIT_TIER.to_string(),
            edge_endpoint_strict: std::collections::HashMap::new(),
            edge_endpoint_optout: std::collections::HashMap::new(),
            owner_edge_vocabulary: None,
            proposal_id: "prop-test".into(),
            proposal_created_at: 100,
            entity_id: entity_id.to_string(),
            entity_name: "Test Entity".into(),
            source_type: "librarian_inferred",
            now_secs: 200,
            now_ms: 200_000,
            write_now_ms: ms_now(),
            committed: Vec::new(),
            conflicts: Vec::new(),
            dropped_edges: Vec::new(),
            accepted_count: 0,
            rejected_count: 0,
            facts_added: 0,
            facts_updated: 0,
            facts_archived: 0,
            tasks_added: 0,
            facts_duplicated: 0,
            skipped_unanchored: 0,
            skipped_unanchored_ids: Vec::new(),
            skipped_duplicate_ids: Vec::new(),
            entry_embeddings: std::collections::HashMap::new(),
            reviewed_by: None,
        }
    }

    fn test_item(id: &str, item_type: &str, target_id: Option<&str>) -> LoadedItem {
        LoadedItem {
            id: id.into(),
            item_type: item_type.into(),
            target_id: target_id.map(|s| s.to_string()),
            payload: serde_json::json!({}),
            evidence: Vec::new(),
            edited_payload: None,
        }
    }

    /// Build the `LoadedItem` a fact_add commit consumes. `evidence` carries the
    /// chunk anchors; an empty vec is the unanchored case.
    fn fact_add_item(evidence: Vec<StoredEvidenceChunk>) -> LoadedItem {
        fact_add_item_with_body("A fact worth storing.", evidence)
    }

    /// `fact_add_item` with a caller-chosen payload body — distinct bodies
    /// keep phase-1 dedupe out of the way in multi-commit tests.
    fn fact_add_item_with_body(body: &str, evidence: Vec<StoredEvidenceChunk>) -> LoadedItem {
        LoadedItem {
            id: "item_t".into(),
            item_type: "fact_add".into(),
            target_id: None,
            payload: serde_json::json!({
                "body": body,
                "tags": [],
                "confidence": "inferred"
            }),
            evidence,
            edited_payload: None,
        }
    }

    /// Task 6 (spec 2026-11-14-areas §6): commit-side area bind helpers. The
    /// area rides the fact_add payload; NO re-validation against the areas
    /// file happens at commit time (the validate pass owns the vocabulary
    /// check).
    pub(super) fn fact_add_item_with_payload(
        body: &str,
        area: Option<&str>,
        evidence: Vec<StoredEvidenceChunk>,
    ) -> LoadedItem {
        let mut payload = serde_json::json!({
            "body": body,
            "tags": [],
            "confidence": "inferred"
        });
        if let Some(a) = area {
            payload["area"] = serde_json::Value::String(a.to_string());
        }
        LoadedItem {
            id: "item_t".into(),
            item_type: "fact_add".into(),
            target_id: None,
            payload,
            evidence,
            edited_payload: None,
        }
    }

    fn area_of(conn: &Connection, entry_id: &str) -> Option<String> {
        conn.query_row(
            "SELECT area FROM llm_wiki_entries WHERE id = ?1",
            [entry_id],
            |r| r.get::<_, Option<String>>(0),
        )
        .unwrap()
    }

    /// LEGACY pin: a payload without `area` binds NULL (pre-areas rows keep
    /// their whole-repo posture), and an empty-string area degrades to NULL.
    #[test]
    fn commit_fact_add_legacy_payload_binds_area_null() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-arn", "Test Entity", "summary", 100);
        let doc_id = seed_document(&conn, "notes.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        let evidence = vec![StoredEvidenceChunk {
            chunk_id: Some(chunk_id),
            content_hash,
            quote: "evidence".into(),
            start_line: Some(1),
            end_line: Some(2),
            source_kind: None,
        }];

        let mut ctx = test_ctx("ent-arn");
        let item = fact_add_item_with_payload("Legacy fact, no area.", None, evidence.clone());
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(matches!(outcome, FactAddOutcome::Applied));
        let entry_id = ctx.committed.last().unwrap().record_id.clone();
        assert_eq!(area_of(&conn, &entry_id), None, "absent area binds NULL");

        let mut ctx = test_ctx("ent-arn");
        let item =
            fact_add_item_with_payload("Legacy fact, empty area.", Some(""), evidence.clone());
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(matches!(outcome, FactAddOutcome::Applied));
        let entry_id = ctx.committed.last().unwrap().record_id.clone();
        assert_eq!(area_of(&conn, &entry_id), None);
    }

    /// The payload's `area` string binds the V30 column verbatim — commit is
    /// a dumb transport for the validate pass's already-checked value.
    #[test]
    fn commit_fact_add_payload_area_binds_column() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-arp", "Test Entity", "summary", 100);
        let doc_id = seed_document(&conn, "notes.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        let evidence = vec![StoredEvidenceChunk {
            chunk_id: Some(chunk_id),
            content_hash,
            quote: "evidence".into(),
            start_line: Some(1),
            end_line: Some(2),
            source_kind: None,
        }];

        let mut ctx = test_ctx("ent-arp");
        let item = fact_add_item_with_payload("Scoped fact.", Some("deploy"), evidence);
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(matches!(outcome, FactAddOutcome::Applied));
        let entry_id = ctx.committed.last().unwrap().record_id.clone();
        assert_eq!(area_of(&conn, &entry_id), Some("deploy".to_string()));
    }

    /// Task 7 (§8.1): the payload JSON carries `area` — Some verbatim, None
    /// as JSON null. Shape assertion lives here because the builder is
    /// `pub(crate)` (tier-3 r2 m2).
    #[test]
    fn wiki_fact_outbox_payload_carries_area() {
        let tags: Vec<String> = vec![];
        let payload = wiki_fact_outbox_payload(
            "fact_a",
            "ent_a",
            "Title",
            "Body",
            &tags,
            "inferred",
            "librarian_inferred",
            None,
            "src",
            None,
            None,
            None,
            None,
            100,
            100,
            None,
            Some("stable"),
            None,
            None,
            None,
            None,
            Some("deploy"),
            &FactTemporal::default(),
            &OkfV03Cols::absent_at_writer(),
        );
        assert_eq!(payload["area"], serde_json::json!("deploy"));

        let payload = wiki_fact_outbox_payload(
            "fact_a",
            "ent_a",
            "Title",
            "Body",
            &tags,
            "inferred",
            "librarian_inferred",
            None,
            "src",
            None,
            None,
            None,
            None,
            100,
            100,
            None,
            Some("stable"),
            None,
            None,
            None,
            None,
            None,
            &FactTemporal::default(),
            &OkfV03Cols::absent_at_writer(),
        );
        assert!(
            payload.as_object().unwrap().contains_key("area") && payload["area"].is_null(),
            "whole-repo area serializes null; key presence is the §8.3 promise (r1 m3)"
        );
    }

    /// ===== OKF v0.3 carry (spec rev 5, PR #458) — Task 1 RED tests =====
    /// Engine-written `stale_after_raw` / `okf_extra` must survive Rust
    /// row-rebuilding writers and ride the outbox payloads. RED on main:
    /// the payload builders do not emit the keys yet.
    fn seed_engine_written_okf_v03(conn: &Connection, id: &str) {
        conn.execute(
            "UPDATE llm_wiki_entries SET stale_after_raw = ?1, okf_extra = ?2 WHERE id = ?3",
            ["2027-01-15", r#"{"frontmatter":"kept"}"#, id],
        )
        .unwrap();
    }

    fn outbox_payload_for(conn: &Connection, record_id: &str) -> serde_json::Value {
        let raw: String = conn
            .query_row(
                "SELECT payload FROM llm_wiki_outbox
                 WHERE table_name = 'entries' AND record_id = ?1",
                [record_id],
                |r| r.get(0),
            )
            .unwrap();
        serde_json::from_str(&raw).unwrap()
    }

    /// Body-unchanged arm: the targeted UPDATE keeps the row and the
    /// snapshot payload at :2190 must carry the engine-written values
    /// (spec §4 Task 1 / §2.3). RED on main: keys absent from payload.
    #[test]
    fn fact_update_metadata_payload_carries_engine_written_okf_v03() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-v03a", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_v03a", "ent-v03a", "The original body.");
        seed_engine_written_okf_v03(&conn, "fact_v03a");

        let mut ctx = test_ctx("ent-v03a");
        let item = test_item("item-v03a", "fact_update", Some("fact_v03a"));
        let payload = serde_json::json!({ "body": "The original body.", "tags": ["t"] });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();

        let outbox = outbox_payload_for(&conn, "fact_v03a");
        assert_eq!(
            outbox["stale_after_raw"],
            serde_json::json!("2027-01-15"),
            "snapshot payload must carry engine-written stale_after_raw: {outbox}"
        );
        assert_eq!(
            outbox["okf_extra"],
            serde_json::json!(r#"{"frontmatter":"kept"}"#),
            "snapshot payload must carry engine-written okf_extra: {outbox}"
        );
    }

    /// Supersede path (body change -> supersede_with_new_row): the OLD
    /// row's Update snapshot must carry its engine-written values
    /// (spec §4 Task 1 / §2.3, Q1 companion). RED on main.
    #[test]
    fn supersede_old_row_update_payload_carries_okf_v03() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-v03b", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_v03b", "ent-v03b", "The original body.");
        seed_engine_written_okf_v03(&conn, "fact_v03b");

        let mut ctx = test_ctx("ent-v03b");
        let item = test_item("item-v03b", "fact_update", Some("fact_v03b"));
        let payload = serde_json::json!({ "body": "A totally new body." });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();
        let new_id = ctx.committed.last().unwrap().record_id.clone();
        assert_ne!(new_id, "fact_v03b");

        let old_outbox = outbox_payload_for(&conn, "fact_v03b");
        assert_eq!(
            old_outbox["stale_after_raw"],
            serde_json::json!("2027-01-15"),
            "old row's Update snapshot carries stale_after_raw: {old_outbox}"
        );
        assert_eq!(
            old_outbox["okf_extra"],
            serde_json::json!(r#"{"frontmatter":"kept"}"#),
            "old row's Update snapshot carries okf_extra: {old_outbox}"
        );
    }

    /// Supersede path guard: the NEW row is writer-authoritative for its
    /// full content, so its Insert payload must carry BOTH keys present
    /// as explicit null (spec §2.2 / §3.1; Q1 do-not-inherit). RED on
    /// main: keys absent from payload.
    #[test]
    fn supersede_new_row_insert_payload_okf_v03_explicit_null() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-v03c", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_v03c", "ent-v03c", "The original body.");
        seed_engine_written_okf_v03(&conn, "fact_v03c");

        let mut ctx = test_ctx("ent-v03c");
        let item = test_item("item-v03c", "fact_update", Some("fact_v03c"));
        let payload = serde_json::json!({ "body": "A totally new body." });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();
        let new_id = ctx.committed.last().unwrap().record_id.clone();

        let new_outbox = outbox_payload_for(&conn, &new_id);
        assert!(
            new_outbox.as_object().unwrap().contains_key("stale_after_raw")
                && new_outbox["stale_after_raw"].is_null(),
            "new row Insert carries stale_after_raw as explicit null (Q1: no inherit): {new_outbox}"
        );
        assert!(
            new_outbox.as_object().unwrap().contains_key("okf_extra")
                && new_outbox["okf_extra"].is_null(),
            "new row Insert carries okf_extra as explicit null (Q1: no inherit): {new_outbox}"
        );
    }

    /// ===== Issue #459 access-pair carry — RED/GUARD tests =====
    /// Stored `last_accessed_at` / `access_count` must ride every fact
    /// snapshot payload; fresh-id writers keep `null` / `0`.
    fn seed_stored_usage(conn: &Connection, id: &str) {
        conn.execute(
            "UPDATE llm_wiki_entries SET last_accessed_at = 555, access_count = 7 WHERE id = ?1",
            [id],
        )
        .unwrap();
    }

    /// Issue #459 RED 5 (S4): body-unchanged re-commit — the `Update`
    /// snapshot must carry the STORED usage pair.
    #[test]
    fn fact_update_metadata_payload_carries_stored_usage_fields() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-use5", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_use5", "ent-use5", "The original body.");
        seed_stored_usage(&conn, "fact_use5");

        let mut ctx = test_ctx("ent-use5");
        let item = test_item("item-use5", "fact_update", Some("fact_use5"));
        let payload = serde_json::json!({ "body": "The original body.", "tags": ["t"] });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();

        let outbox = outbox_payload_for(&conn, "fact_use5");
        assert_eq!(
            outbox["last_accessed_at"],
            serde_json::json!(555),
            "snapshot payload must carry the stored last_accessed_at: {outbox}"
        );
        assert_eq!(
            outbox["access_count"],
            serde_json::json!(7),
            "snapshot payload must carry the stored access_count: {outbox}"
        );
    }

    /// Issue #459 RED 7 (S2 + S3): supersede — the NEW row's `Insert` is a
    /// fresh-id writer (`null` / `0`); the OLD row's `Update` snapshot
    /// carries its STORED usage pair.
    #[test]
    fn supersede_carries_old_row_usage_and_fresh_new_row_usage() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-use7", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_use7", "ent-use7", "The original body.");
        seed_stored_usage(&conn, "fact_use7");

        let mut ctx = test_ctx("ent-use7");
        let item = test_item("item-use7", "fact_update", Some("fact_use7"));
        let payload = serde_json::json!({ "body": "A totally new body." });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();
        let new_id = ctx.committed.last().unwrap().record_id.clone();
        assert_ne!(new_id, "fact_use7");

        let new_outbox = outbox_payload_for(&conn, &new_id);
        assert!(
            new_outbox
                .as_object()
                .unwrap()
                .contains_key("last_accessed_at")
                && new_outbox["last_accessed_at"].is_null(),
            "new row Insert carries last_accessed_at as explicit null: {new_outbox}"
        );
        assert_eq!(
            new_outbox["access_count"],
            serde_json::json!(0),
            "new row Insert carries access_count 0: {new_outbox}"
        );

        let old_outbox = outbox_payload_for(&conn, "fact_use7");
        assert_eq!(
            old_outbox["last_accessed_at"],
            serde_json::json!(555),
            "old row's Update snapshot carries the stored last_accessed_at: {old_outbox}"
        );
        assert_eq!(
            old_outbox["access_count"],
            serde_json::json!(7),
            "old row's Update snapshot carries the stored access_count: {old_outbox}"
        );
    }

    /// Issue #459 GUARD B (S1): `commit_fact_add` mints a fresh id — its
    /// payload carries both usage keys, `null` and `0`.
    #[test]
    fn commit_fact_add_payload_carries_fresh_usage_fields() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-useb", "Test Entity", "summary", 100);
        let doc_id = seed_document(&conn, "notes.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        let evidence = vec![StoredEvidenceChunk {
            chunk_id: Some(chunk_id),
            content_hash,
            quote: "evidence".into(),
            start_line: Some(1),
            end_line: Some(2),
            source_kind: None,
        }];

        let mut ctx = test_ctx("ent-useb");
        let item = fact_add_item_with_payload("Fresh fact, fresh usage.", None, evidence);
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(matches!(outcome, FactAddOutcome::Applied));
        let entry_id = ctx.committed.last().unwrap().record_id.clone();

        let outbox = outbox_payload_for(&conn, &entry_id);
        let obj = outbox.as_object().unwrap();
        assert!(
            obj.contains_key("last_accessed_at") && outbox["last_accessed_at"].is_null(),
            "fact_add payload carries last_accessed_at as explicit null: {outbox}"
        );
        assert!(
            obj.contains_key("access_count"),
            "fact_add payload carries the access_count key: {outbox}"
        );
        assert_eq!(
            outbox["access_count"],
            serde_json::json!(0),
            "fact_add payload carries access_count 0: {outbox}"
        );
    }

    /// Task 2 RED: `fact_row_outbox_payload` (drafts.rs) is the shared
    /// snapshot builder — 8 emitters ride it. Its payloads must carry
    /// engine-written okf v0.3 values (spec §4 Task 2). RED on main.
    #[test]
    fn fact_row_outbox_payload_okf_v03_carries_engine_written_keys() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-v03d", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_v03d", "ent-v03d", "Stable body.");
        seed_engine_written_okf_v03(&conn, "fact_v03d");

        let payload =
            crate::db::drafts::fact_row_outbox_payload(&conn, "fact_v03d", "ent-v03d").unwrap();
        assert_eq!(
            payload["stale_after_raw"],
            serde_json::json!("2027-01-15"),
            "shared snapshot builder must carry stale_after_raw: {payload}"
        );
        assert_eq!(
            payload["okf_extra"],
            serde_json::json!(r#"{"frontmatter":"kept"}"#),
            "shared snapshot builder must carry okf_extra: {payload}"
        );
    }

    /// Task 7 (§8.5): the outbox ROW staged by the pub-visible fact_add path
    /// carries the area in its payload JSON — column and payload agree.
    #[test]
    fn fact_add_outbox_row_payload_carries_area() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-obr", "Test Entity", "summary", 100);
        let doc_id = seed_document(&conn, "notes.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        let evidence = vec![StoredEvidenceChunk {
            chunk_id: Some(chunk_id),
            content_hash,
            quote: "evidence".into(),
            start_line: Some(1),
            end_line: Some(2),
            source_kind: None,
        }];

        let mut ctx = test_ctx("ent-obr");
        let item = fact_add_item_with_payload("Scoped fact.", Some("deploy"), evidence);
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(matches!(outcome, FactAddOutcome::Applied));
        let entry_id = ctx.committed.last().unwrap().record_id.clone();

        let raw: String = conn
            .query_row(
                "SELECT payload FROM llm_wiki_outbox
                 WHERE table_name = 'entries' AND record_id = ?1",
                [&entry_id],
                |r| r.get(0),
            )
            .unwrap();
        let payload: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            payload["area"],
            serde_json::json!("deploy"),
            "outbox payload must carry the area, got: {payload}"
        );
    }

    /// §A.6: the payload's `kind` binds the `okf_type` column, and the SAME
    /// value rides the outbox payload — column and payload never disagree.
    #[test]
    fn commit_fact_add_payload_kind_binds_okf_type_and_outbox_parity() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-kbp", "Test Entity", "summary", 100);
        let doc_id = seed_document(&conn, "notes.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        let evidence = vec![StoredEvidenceChunk {
            chunk_id: Some(chunk_id),
            content_hash,
            quote: "evidence".into(),
            start_line: Some(1),
            end_line: Some(2),
            source_kind: None,
        }];

        let mut payload = serde_json::json!({
            "body": "A typed fact.",
            "tags": [],
            "confidence": "inferred"
        });
        payload["kind"] = serde_json::json!("rule");
        let item = LoadedItem {
            id: "item_t".into(),
            item_type: "fact_add".into(),
            target_id: None,
            payload,
            evidence,
            edited_payload: None,
        };
        let mut ctx = test_ctx("ent-kbp");
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(matches!(outcome, FactAddOutcome::Applied));
        let entry_id = ctx.committed.last().unwrap().record_id.clone();
        let okf: Option<String> = conn
            .query_row(
                "SELECT okf_type FROM llm_wiki_entries WHERE id = ?1",
                [&entry_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .unwrap();
        assert_eq!(
            okf.as_deref(),
            Some("rule"),
            "kind binds the okf_type column"
        );

        let raw: String = conn
            .query_row(
                "SELECT payload FROM llm_wiki_outbox
                 WHERE table_name = 'entries' AND record_id = ?1",
                [&entry_id],
                |r| r.get(0),
            )
            .unwrap();
        let outbox: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            outbox["okf_type"],
            serde_json::json!("rule"),
            "outbox payload must carry the SAME kind, got: {outbox}"
        );
    }

    /// §A.6 legacy pin: a payload without `kind` (or with an empty one)
    /// binds NULL in BOTH the column and the outbox payload.
    #[test]
    fn commit_fact_add_absent_or_empty_kind_binds_null_everywhere() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-kbn", "Test Entity", "summary", 100);
        let doc_id = seed_document(&conn, "notes.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        let evidence = vec![StoredEvidenceChunk {
            chunk_id: Some(chunk_id),
            content_hash,
            quote: "evidence".into(),
            start_line: Some(1),
            end_line: Some(2),
            source_kind: None,
        }];
        let mk = |body: &str, kind: Option<&str>| {
            let mut payload = serde_json::json!({
                "body": body,
                "tags": [],
                "confidence": "inferred"
            });
            if let Some(k) = kind {
                payload["kind"] = serde_json::json!(k);
            }
            LoadedItem {
                id: "item_t".into(),
                item_type: "fact_add".into(),
                target_id: None,
                payload,
                evidence: evidence.clone(),
                edited_payload: None,
            }
        };

        let mut ctx = test_ctx("ent-kbn");
        let item = mk("Untyped fact.", None);
        commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        let entry_id = ctx.committed.last().unwrap().record_id.clone();
        let okf: Option<String> = conn
            .query_row(
                "SELECT okf_type FROM llm_wiki_entries WHERE id = ?1",
                [&entry_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .unwrap();
        assert_eq!(okf, None, "absent kind binds NULL");
        let raw: String = conn
            .query_row(
                "SELECT payload FROM llm_wiki_outbox
                 WHERE table_name = 'entries' AND record_id = ?1",
                [&entry_id],
                |r| r.get(0),
            )
            .unwrap();
        let outbox: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert!(
            outbox["okf_type"].is_null(),
            "payload kind is null too: {outbox}"
        );

        let mut ctx = test_ctx("ent-kbn");
        let item = mk("Empty kind fact.", Some(""));
        commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        let entry_id = ctx.committed.last().unwrap().record_id.clone();
        let okf: Option<String> = conn
            .query_row(
                "SELECT okf_type FROM llm_wiki_entries WHERE id = ?1",
                [&entry_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .unwrap();
        assert_eq!(okf, None, "empty-string kind degrades to NULL");
    }

    /// Q8 (settled): `fact_update` NEVER fills a NULL okf_type and never
    /// changes an existing one — updates keep the row's stored kind.
    #[test]
    fn fact_update_preserves_existing_okf_type() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-uk", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_uk", "ent-uk", "The original body.");
        conn.execute(
            "UPDATE llm_wiki_entries SET okf_type = 'rule' WHERE id = 'fact_uk'",
            [],
        )
        .unwrap();

        let mut ctx = test_ctx("ent-uk");
        let item = test_item("item-uk", "fact_update", Some("fact_uk"));
        let payload = serde_json::json!({ "body": "A totally new body." });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();

        // #346 W2: the changed body lands on a new row that carries the kind.
        let new_id = ctx.committed.last().unwrap().record_id.clone();
        assert_ne!(new_id, "fact_uk");
        let okf: Option<String> = conn
            .query_row(
                "SELECT okf_type FROM llm_wiki_entries WHERE id = ?1",
                [&new_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .unwrap();
        assert_eq!(
            okf.as_deref(),
            Some("rule"),
            "fact_update keeps the existing okf_type"
        );
    }

    /// Review round 1 m4: `commit_fact_update` must PRESERVE an existing
    /// `deploy` area — an update never un-scopes a scoped fact.
    #[test]
    fn fact_update_preserves_existing_area() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-ua", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_ua", "ent-ua", "The original body.");
        conn.execute(
            "UPDATE llm_wiki_entries SET area = 'deploy' WHERE id = 'fact_ua'",
            [],
        )
        .unwrap();

        let mut ctx = test_ctx("ent-ua");
        let item = test_item("item-ua", "fact_update", Some("fact_ua"));
        let payload = serde_json::json!({ "body": "A totally new body." });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();

        let new_id = ctx.committed.last().unwrap().record_id.clone();
        assert_eq!(area_of(&conn, &new_id).as_deref(), Some("deploy"));
        let payload = outbox_row(&conn, &new_id).1;
        assert_eq!(
            payload["area"],
            serde_json::json!("deploy"),
            "fact_update payload must preserve the existing area, got: {payload}"
        );
    }

    // -- #346 W2 (keep-and-link) and W5 (statement dates) --

    type LinkRow = (
        String,
        Option<String>,
        Option<i64>,
        Option<i64>,
        Option<i64>,
        Option<i64>,
    );

    /// (body, superseded_by, superseded_at, valid_from, valid_to, prior_valid_to)
    fn link_row(conn: &Connection, id: &str) -> LinkRow {
        conn.query_row(
            "SELECT body, superseded_by, superseded_at, valid_from, valid_to, prior_valid_to
               FROM llm_wiki_entries WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .unwrap()
    }

    fn outbox_row(conn: &Connection, record_id: &str) -> (String, serde_json::Value) {
        let (op, raw): (String, String) = conn
            .query_row(
                "SELECT operation, payload FROM llm_wiki_outbox
                  WHERE table_name = 'entries' AND record_id = ?1",
                [record_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        (op, serde_json::from_str(&raw).unwrap())
    }

    /// A seeded agent fact plus the new row a body-changing update links.
    fn run_body_update(conn: &Connection, payload: serde_json::Value) -> String {
        let mut ctx = test_ctx("ent-kl");
        let item = test_item("item-kl", "fact_update", Some("fact_old"));
        commit_fact_update(conn, &mut ctx, &item, &payload).unwrap();
        ctx.committed.last().unwrap().record_id.clone()
    }

    fn seed_keep_link(conn: &Connection) {
        seed_entity(conn, "ent-kl", "Existing", "Summary", 100);
        seed_fact_row(conn, "fact_old", "ent-kl", "The original body.");
        conn.execute(
            "UPDATE llm_wiki_entries
                SET okf_type = 'rule', area = 'deploy', tier = 'wisdom', valid_to = 999999999
              WHERE id = 'fact_old'",
            [],
        )
        .unwrap();
    }

    /// Retirement closes an interval, it never extends one.
    #[test]
    fn retiring_never_extends_an_expired_interval() {
        let conn = open_in_memory().unwrap();
        seed_keep_link(&conn);
        conn.execute(
            "UPDATE llm_wiki_entries SET valid_to = 100 WHERE id = 'fact_old'",
            [],
        )
        .unwrap();
        run_body_update(&conn, serde_json::json!({ "body": "A totally new body." }));
        let old = link_row(&conn, "fact_old");
        assert_eq!((old.2, old.4, old.5), (Some(200_000), Some(100), Some(100)));
    }

    #[test]
    fn retiring_never_lowers_a_newer_ordering_token() {
        let conn = open_in_memory().unwrap();
        seed_keep_link(&conn);
        conn.execute(
            "UPDATE llm_wiki_entries SET updated_at = 900000 WHERE id = 'fact_old'",
            [],
        )
        .unwrap();
        run_body_update(&conn, serde_json::json!({ "body": "A totally new body." }));
        let updated_at: i64 = conn
            .query_row(
                "SELECT updated_at FROM llm_wiki_entries WHERE id = 'fact_old'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(updated_at, 900_001);
    }

    /// P2 is a supersession IN EFFECT: a scheduled one blocks neither the
    /// judge nor the writer.
    #[test]
    fn a_future_dated_supersession_does_not_block_a_correction() {
        use crate::librarian::precedence::{
            judge, load_target_snapshot, Candidate, Detector, Verdict,
        };
        let conn = open_in_memory().unwrap();
        seed_keep_link(&conn);
        conn.execute(
            "UPDATE llm_wiki_entries
                SET superseded_by = 'fact_later', superseded_at = 4102444800000,
                    source_type = 'librarian_inferred'
              WHERE id = 'fact_old'",
            [],
        )
        .unwrap();
        let candidate = Candidate {
            detector: Detector::Synthesis,
            target_id: "fact_old".into(),
            incoming_title: "t".into(),
            incoming_body: "A totally new body.".into(),
            incoming_date_ms: i64::MAX,
            incoming_human: true,
            declared_whole: false,
            source_path: "/v/a.md".into(),
        };
        let target = load_target_snapshot(&conn, "fact_old").unwrap();
        assert_eq!(judge(&candidate, target.as_ref()).verdict, Verdict::Retire);
        let new_id = run_body_update(&conn, serde_json::json!({ "body": "A totally new body." }));
        assert_eq!(link_row(&conn, "fact_old").1, Some(new_id));
    }

    /// The guard reads the clock inside the write: a supersession that took
    /// effect after `ctx.now_ms` was captured still refuses.
    #[test]
    fn a_supersession_in_effect_since_the_context_clock_refuses() {
        let conn = open_in_memory().unwrap();
        seed_keep_link(&conn);
        // Later than the context's 200_000, long past on the wall clock.
        conn.execute(
            "UPDATE llm_wiki_entries
                SET superseded_by = 'fact_later', superseded_at = 300000
              WHERE id = 'fact_old'",
            [],
        )
        .unwrap();
        let error = commit_fact_update(
            &conn,
            &mut test_ctx("ent-kl"),
            &test_item("item-kl", "fact_update", Some("fact_old")),
            &serde_json::json!({ "body": "A totally new body." }),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("already replaced"), "{error}");
    }

    #[test]
    fn a_fractional_superseded_at_survives_into_the_payload() {
        let conn = open_in_memory().unwrap();
        seed_keep_link(&conn);
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_at = 1500.5 WHERE id = 'fact_old'",
            [],
        )
        .unwrap();
        let temporal = FactTemporal::load(&conn, "fact_old").unwrap();
        assert_eq!(
            serde_json::json!(temporal.superseded_at),
            serde_json::json!(1500.5)
        );
    }

    /// A temporal column holding invalid UTF-8 or a BLOB reads as absent.
    fn seed_malformed_temporals(conn: &Connection) {
        seed_keep_link(conn);
        conn.execute(
            "UPDATE llm_wiki_entries
                SET valid_from = CAST(x'80' AS TEXT), superseded_at = x'80'
              WHERE id = 'fact_old'",
            [],
        )
        .unwrap();
    }

    #[test]
    fn invalid_utf8_temporal_does_not_panic_the_fact_loader() {
        let conn = open_in_memory().unwrap();
        seed_malformed_temporals(&conn);
        let temporal = FactTemporal::load(&conn, "fact_old").unwrap();
        assert_eq!(temporal.valid_from, None);
        assert_eq!(temporal.superseded_at, None);
    }

    #[test]
    fn invalid_utf8_temporal_does_not_panic_the_judge_read() {
        let conn = open_in_memory().unwrap();
        seed_malformed_temporals(&conn);
        let target = crate::librarian::precedence::load_target_snapshot(&conn, "fact_old")
            .unwrap()
            .unwrap();
        assert_eq!(target.valid_from, None);
        assert_eq!(target.superseded_at, None);
    }

    /// A replaced fact does not suppress its own re-assertion; a live copy does.
    #[test]
    fn fact_add_duplicate_check_ignores_replaced_facts() {
        let conn = open_in_memory().unwrap();
        seed_keep_link(&conn);
        run_body_update(&conn, serde_json::json!({ "body": "A totally new body." }));
        let add = |body: &str| {
            let mut ctx = test_ctx("ent-kl");
            let item = test_item("item-add", "fact_add", None);
            commit_fact_add(&conn, &mut ctx, &item, &serde_json::json!({ "body": body })).unwrap()
        };
        assert!(matches!(
            add("A totally new body."),
            FactAddOutcome::Duplicate
        ));
        assert!(!matches!(
            add("The original body."),
            FactAddOutcome::Duplicate
        ));
    }

    /// `ctx.now_ms` predates the embedding wait: a copy that expired during
    /// it suppresses nothing, and one retired during it is judged as retired.
    #[test]
    fn duplicate_checks_read_the_clock_at_the_write() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-kl", "Existing", "Summary", 100);
        let doc_id = upsert_document(&conn, "a.md", "v1").unwrap();
        let chunk_id = seed_chunk(&conn, doc_id);
        let add = |doc_hash: &str| {
            let mut item = fact_add_item_with_body(
                "The port is 8080.",
                vec![StoredEvidenceChunk {
                    chunk_id: Some(chunk_id),
                    content_hash: String::new(),
                    quote: "evidence".into(),
                    start_line: Some(1),
                    end_line: Some(2),
                    source_kind: None,
                }],
            );
            item.payload["source_docs"] =
                serde_json::json!([{ "doc_id": doc_id, "doc_hash": doc_hash }]);
            // `test_ctx` stamps `now_ms` at 200_000, long before the write.
            let mut ctx = test_ctx("ent-kl");
            commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap()
        };
        assert!(matches!(add("v1"), FactAddOutcome::Applied));

        // Retired after `now_ms`, before the write: a retired copy from
        // ANOTHER source suppresses nothing. Under the old clock the row
        // still counted as live, so this step failed before the fix.
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by = 'fact_next', superseded_at = 300000",
            [],
        )
        .unwrap();
        assert!(!matches!(add("v2"), FactAddOutcome::Duplicate));

        // Expired after `now_ms`, before the write: a different source, so
        // only the clock arm is exercised (the D2 expiry reading is an
        // owner-ruling item).
        conn.execute(
            "UPDATE llm_wiki_entries
                SET superseded_by = NULL, superseded_at = NULL, valid_to = 300000",
            [],
        )
        .unwrap();
        assert!(!matches!(add("v3"), FactAddOutcome::Duplicate));
    }

    /// D2: a retired copy suppresses a re-statement only from the same
    /// unchanged source document.
    #[test]
    fn a_retired_copy_suppresses_only_its_own_unchanged_source() {
        const BODY: &str = "The port is 8080.";
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-kl", "Existing", "Summary", 100);
        // `read` is the document version extraction saw (None: not recorded);
        // `current` is the version on disk when the proposal commits.
        let add = |path: &str, read: Option<&str>, current: &str| {
            let doc_id = upsert_document(&conn, path, current).unwrap();
            let chunk_id: Option<i64> = conn
                .query_row("SELECT id FROM chunks WHERE doc_id = ?1", [doc_id], |r| {
                    r.get(0)
                })
                .optional()
                .unwrap();
            let chunk_id = chunk_id.unwrap_or_else(|| seed_chunk(&conn, doc_id));
            let mut item = fact_add_item_with_body(
                BODY,
                vec![StoredEvidenceChunk {
                    chunk_id: Some(chunk_id),
                    content_hash: String::new(),
                    quote: "evidence".into(),
                    start_line: Some(1),
                    end_line: Some(2),
                    source_kind: None,
                }],
            );
            if let Some(read) = read {
                item.payload["source_docs"] =
                    serde_json::json!([{ "doc_id": doc_id, "doc_hash": read }]);
            }
            let mut ctx = test_ctx("ent-kl");
            let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
            (outcome, ctx.committed.pop().map(|c| c.record_id))
        };
        // Read at v1, committed after the file moved on to v2.
        let first = add("a.md", Some("v1"), "v2").1.expect("the fact lands");
        let mut ctx = test_ctx("ent-kl");
        let update = test_item("item-up", "fact_update", Some(first.as_str()));
        let payload = serde_json::json!({ "body": "The port is 9090." });
        commit_fact_update(&conn, &mut ctx, &update, &payload).unwrap();

        assert!(matches!(
            add("a.md", Some("v1"), "v2").0,
            FactAddOutcome::Duplicate
        ));
        // A landed copy is live and suppresses; remove it before the next case.
        let remove = |id: String| {
            conn.execute("DELETE FROM llm_wiki_entries WHERE id = ?1", [id])
                .unwrap();
        };
        remove(
            add("b.md", Some("v1"), "v1")
                .1
                .expect("another source lands"),
        );
        remove(
            add("a.md", Some("v2"), "v2")
                .1
                .expect("a restatement from a newer version lands"),
        );
        assert!(
            add("a.md", None, "v2").1.is_some(),
            "no read-time version suppresses nothing"
        );
    }

    #[test]
    fn fact_update_keeps_old_row_and_links_it() {
        let conn = open_in_memory().unwrap();
        seed_keep_link(&conn);
        let new_id = run_body_update(
            &conn,
            serde_json::json!({ "body": "A totally new body.", "tags": ["t"] }),
        );
        assert_ne!(new_id, "fact_old", "a body change inserts a new row");

        let old = link_row(&conn, "fact_old");
        assert_eq!(
            old.0, "The original body.",
            "the old body is never overwritten"
        );
        assert_eq!(old.1.as_deref(), Some(new_id.as_str()));
        assert_eq!(old.2, Some(200_000), "superseded_at = ctx.now_ms");
        // Engine supersede mirror (core-llm-wiki 9.20.1 dist/index.js:9905-9914).
        assert_eq!(old.4, Some(200_000), "valid_to ends the old interval");
        assert_eq!(
            old.5,
            Some(999999999),
            "prior_valid_to keeps the scheduled end"
        );
        let deleted: Option<i64> = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'fact_old'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(deleted, None, "superseded never means deleted_at");

        let new = link_row(&conn, &new_id);
        assert_eq!(new.0, "A totally new body.");
        assert_eq!((new.1, new.2, new.4, new.5), (None, None, None, None));
        assert_eq!(
            new.3,
            Some(200_000),
            "engine fills a NULL replacement valid_from"
        );
        let carried: (String, String, String, String, String, String) = conn
            .query_row(
                "SELECT entity_id, okf_type, area, tier, source_type, source_ref
                   FROM llm_wiki_entries WHERE id = ?1",
                [&new_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(
            carried,
            (
                "ent-kl".to_string(),
                "rule".to_string(),
                "deploy".to_string(),
                "wisdom".to_string(),
                "librarian_inferred".to_string(),
                librarian_source_ref_token(&new_id),
            )
        );
        let evidence_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM librarian_evidence WHERE entry_id = ?1",
                [&new_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(evidence_rows, 1);
    }

    #[test]
    fn fact_update_metadata_only_stays_in_place() {
        let conn = open_in_memory().unwrap();
        seed_keep_link(&conn);
        let id = run_body_update(
            &conn,
            serde_json::json!({ "body": "The original body.", "tags": ["new-tag"] }),
        );
        assert_eq!(id, "fact_old");
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1);
        let old = link_row(&conn, "fact_old");
        assert_eq!((old.1, old.2), (None, None));
    }

    #[test]
    fn fact_update_refuses_an_already_replaced_target() {
        let conn = open_in_memory().unwrap();
        seed_keep_link(&conn);
        run_body_update(&conn, serde_json::json!({ "body": "Second body." }));
        let mut ctx = test_ctx("ent-kl");
        let item = test_item("item-kl2", "fact_update", Some("fact_old"));
        let err = commit_fact_update(
            &conn,
            &mut ctx,
            &item,
            &serde_json::json!({ "body": "Third body." }),
        )
        .unwrap_err();
        assert!(err.to_string().contains("already replaced"), "got: {err}");
    }

    #[test]
    fn fact_update_outbox_carries_supersession_fields() {
        let conn = open_in_memory().unwrap();
        seed_keep_link(&conn);
        let new_id = run_body_update(
            &conn,
            serde_json::json!({ "body": "A totally new body.", "valid_from": 123 }),
        );
        let (op, new) = outbox_row(&conn, &new_id);
        assert_eq!(op, "INSERT");
        assert_eq!(new["valid_from"], serde_json::json!(123));
        assert!(new["superseded_by"].is_null() && new["superseded_at"].is_null());
        let (op, old) = outbox_row(&conn, "fact_old");
        assert_eq!(op, "UPDATE");
        assert_eq!(old["body"], serde_json::json!("The original body."));
        assert_eq!(old["superseded_by"], serde_json::json!(new_id));
        assert_eq!(old["superseded_at"], serde_json::json!(200_000));
        assert!(old.as_object().unwrap().contains_key("valid_from"));
    }

    /// A pending one-item `fact_update` proposal against `fact_old`.
    fn pending_update_proposal(conn: &Connection, target_source_type: &str) {
        seed_keep_link(conn);
        conn.execute(
            "UPDATE llm_wiki_entries SET source_type = ?1 WHERE id = 'fact_old'",
            [target_source_type],
        )
        .unwrap();
        let doc_id = seed_document(conn, "notes.md");
        seed_chunk(conn, doc_id);
        insert_proposal(
            conn,
            &NewProposal {
                id: "prop-kl".into(),
                kind: ProposalKind::UpdateEntity,
                entity_id: Some("ent-kl".into()),
                proposed_name: None,
                proposed_type: None,
                reasoning: None,
                model: "m".into(),
            },
            &[NewProposalItem {
                id: "item-kl".into(),
                item_type: "fact_update".into(),
                target_id: Some("fact_old".into()),
                payload: serde_json::json!({ "body": "A totally new body." }),
                evidence: Vec::new(),
            }],
            &[NewProposalSource {
                doc_id,
                role: ProposalSourceRole::Trigger,
            }],
        )
        .unwrap();
    }

    fn accept_pending_update(
        conn: &mut Connection,
        options: ResolveOptions,
    ) -> Result<CommitResult> {
        resolve_proposal(
            conn,
            "prop-kl",
            &[ItemDecision {
                item_id: "item-kl".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            options,
        )
    }

    #[test]
    fn fact_update_human_target_refused_off_app_surface() {
        for source_type in ["user_stated", "user_confirmed"] {
            for auto_approve in [false, true] {
                let mut conn = open_in_memory().unwrap();
                pending_update_proposal(&conn, source_type);
                let err = accept_pending_update(
                    &mut conn,
                    ResolveOptions {
                        auto_approve,
                        ..Default::default()
                    },
                )
                .unwrap_err();
                assert!(err.to_string().contains("app"), "names the app: {err}");
                let status: String = conn
                    .query_row(
                        "SELECT status FROM curated_proposals WHERE id = 'prop-kl'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(status, "pending");
                assert_eq!(link_row(&conn, "fact_old").1, None);
                let rows: i64 = conn
                    .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
                    .unwrap();
                assert_eq!(rows, 1, "refused before any write");
            }
        }
    }

    /// The archive twin of the refusal above: a routed `fact_archive` against
    /// a human-tier fact is a person's decision too.
    #[test]
    fn fact_archive_human_target_refused_off_app_surface() {
        for source_type in ["user_stated", "user_confirmed"] {
            for auto_approve in [false, true] {
                let mut conn = open_in_memory().unwrap();
                pending_archive_proposal(&conn, source_type);
                let err = accept_pending_update(
                    &mut conn,
                    ResolveOptions {
                        auto_approve,
                        ..Default::default()
                    },
                )
                .unwrap_err();
                assert!(err.to_string().contains("app"), "names the app: {err}");
                let status: String = conn
                    .query_row(
                        "SELECT status FROM curated_proposals WHERE id = 'prop-kl'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(status, "pending");
                assert_eq!(archived_at(&conn), None, "refused before any write");
            }

            let mut conn = open_in_memory().unwrap();
            pending_archive_proposal(&conn, source_type);
            accept_pending_update(
                &mut conn,
                ResolveOptions {
                    human_surface: true,
                    ..Default::default()
                },
            )
            .unwrap();
            assert!(
                archived_at(&conn).is_some(),
                "the app surface still archives"
            );
        }
    }

    /// [`pending_update_proposal`] with its one item turned into an archive.
    fn pending_archive_proposal(conn: &Connection, target_source_type: &str) {
        pending_update_proposal(conn, target_source_type);
        conn.execute(
            "UPDATE curated_proposal_items SET item_type = 'fact_archive' WHERE id = 'item-kl'",
            [],
        )
        .unwrap();
    }

    fn archived_at(conn: &Connection) -> Option<i64> {
        conn.query_row(
            "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'fact_old'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn fact_update_human_target_accepted_on_app_surface() {
        let mut conn = open_in_memory().unwrap();
        pending_update_proposal(&conn, "user_confirmed");
        let result = accept_pending_update(
            &mut conn,
            ResolveOptions {
                human_surface: true,
                ..Default::default()
            },
        )
        .unwrap();
        let new_id = &result.committed[0].record_id;
        assert_eq!(
            link_row(&conn, "fact_old").1.as_deref(),
            Some(new_id.as_str())
        );
        let source_type: String = conn
            .query_row(
                "SELECT source_type FROM llm_wiki_entries WHERE id = ?1",
                [new_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(source_type, "user_confirmed");
    }

    fn valid_from_after_add(payload_valid_from: Option<i64>) -> Option<i64> {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-vf", "Test Entity", "summary", 100);
        let doc_id = seed_document(&conn, "notes.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        let mut item = fact_add_item(vec![StoredEvidenceChunk {
            chunk_id: Some(chunk_id),
            content_hash: String::new(),
            quote: "evidence".into(),
            start_line: Some(1),
            end_line: Some(2),
            source_kind: None,
        }]);
        if let Some(v) = payload_valid_from {
            item.payload["valid_from"] = serde_json::json!(v);
        }
        let mut ctx = test_ctx("ent-vf");
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(matches!(outcome, FactAddOutcome::Applied));
        let id = ctx.committed.last().unwrap().record_id.clone();
        let column = link_row(&conn, &id).3;
        assert_eq!(
            outbox_row(&conn, &id).1.get("valid_from"),
            Some(&serde_json::json!(column)),
            "column and payload agree"
        );
        column
    }

    #[test]
    fn fact_add_binds_valid_from_from_payload() {
        assert_eq!(
            valid_from_after_add(Some(1_767_571_200_000)),
            Some(1_767_571_200_000)
        );
    }

    #[test]
    fn fact_add_absent_valid_from_binds_null() {
        assert_eq!(valid_from_after_add(None), None);
    }

    /// Test (c), spec §4 (write path): the fact_add INSERT stamps
    /// `embed_scheme = WRITE_SCHEME` whether or not the row carries a blob,
    /// and a precomputed vector passes parity only when it was embedded from
    /// the WRITE-scheme text — the raw-text vector is discarded (NULL → the
    /// sweep re-embeds). Each commit uses a DISTINCT payload body so the
    /// phase-1 dedupe never masks the scheme assertions.
    #[test]
    fn fact_add_stamps_embed_scheme_and_parity_uses_the_write_scheme_text() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-sc", "Test Entity", "summary", 100);
        let doc_id = seed_document(&conn, "notes.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();

        let body = "A scheme-stamped fact.";
        let title = fact_title_from_body(body);
        let mut ctx = test_ctx("ent-sc");
        // A vector embedded from the RAW (pre-#265) text function: parity
        // under the WRITE scheme must reject it.
        ctx.entry_embeddings.insert(
            "item_t".to_string(),
            PrecomputedEmbedding {
                embed_text: format!("{title}\n\n{body}"),
                vector: vec![0.5_f32; 8],
            },
        );
        let item = fact_add_item_with_body(
            "A scheme-stamped fact.",
            vec![StoredEvidenceChunk {
                chunk_id: Some(chunk_id),
                content_hash,
                quote: "evidence".into(),
                start_line: Some(1),
                end_line: Some(2),
                source_kind: None,
            }],
        );
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(matches!(outcome, FactAddOutcome::Applied));
        let entry_id = ctx.committed.last().unwrap().record_id.clone();

        // Raw-text vector discarded: NULL blob for the sweep to re-embed.
        let (blob, scheme): (Option<Vec<u8>>, String) = conn
            .query_row(
                "SELECT embedding_blob, embed_scheme FROM llm_wiki_entries WHERE id = ?1",
                [&entry_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            blob, None,
            "a raw-text vector must fail WRITE-scheme parity"
        );
        assert_eq!(scheme, crate::embed_scheme::WRITE_SCHEME);

        // Now a vector embedded from the WRITE-scheme text: parity accepts it.
        let mut ctx2 = test_ctx("ent-sc");
        let chunk2 = seed_chunk(&conn, doc_id);
        let hash2: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk2],
                |r| r.get(0),
            )
            .unwrap();
        // The WRITE-scheme text of the SECOND fact's own body/title.
        let body2 = "A second, distinct scheme-stamped fact.";
        let title2 = fact_title_from_body(body2);
        ctx2.entry_embeddings.insert(
            "item_t".to_string(),
            PrecomputedEmbedding {
                embed_text: crate::embed_sweep::embed_text_for_entry(&title2, body2),
                vector: vec![0.25_f32; 8],
            },
        );
        let item2 = fact_add_item_with_body(
            "A second, distinct scheme-stamped fact.",
            vec![StoredEvidenceChunk {
                chunk_id: Some(chunk2),
                content_hash: hash2,
                quote: "evidence".into(),
                start_line: Some(1),
                end_line: Some(2),
                source_kind: None,
            }],
        );
        let outcome2 = commit_fact_add(&conn, &mut ctx2, &item2, &item2.payload).unwrap();
        assert!(matches!(outcome2, FactAddOutcome::Applied));
        let entry_id2 = ctx2.committed.last().unwrap().record_id.clone();

        let (blob2, scheme2): (Option<Vec<u8>>, String) = conn
            .query_row(
                "SELECT embedding_blob, embed_scheme FROM llm_wiki_entries WHERE id = ?1",
                [&entry_id2],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            blob2,
            Some(crate::wiki_graph::f32_vec_to_blob(&[0.25_f32; 8])),
            "the WRITE-scheme vector must pass parity and land"
        );
        assert_eq!(scheme2, crate::embed_scheme::WRITE_SCHEME);
    }

    /// Test (c), spec §4: the fact_update paths re-stamp `embed_scheme` in the
    /// same statement that writes the blob — a fresh vector re-stamps to the
    /// WRITE scheme, and a row whose body changed lands consistent even when
    /// the blob goes NULL for the sweep.
    #[test]
    fn fact_update_re_stamps_embed_scheme_with_the_blob() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-su", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_su", "ent-su", "The original body.");
        // Stage a pre-#265 blob under the raw scheme.
        conn.execute(
            "UPDATE llm_wiki_entries SET embedding_blob = ?1 WHERE id = 'fact_su'",
            params![vec![1u8; 32]],
        )
        .unwrap();

        // Body changed, no fresh vector: blob NULLed AND scheme re-stamped —
        // never a stale raw blob/stamp pair stranded for the sweep to trip on.
        let mut ctx = test_ctx("ent-su");
        let item = test_item("item-1", "fact_update", Some("fact_su"));
        let payload = serde_json::json!({ "body": "A completely different body." });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();
        // #346 W2: the changed body is a new row; the old blob stays with the
        // old text on the retired row.
        let new_id = ctx.committed.last().unwrap().record_id.clone();
        let (blob, scheme): (Option<Vec<u8>>, String) = conn
            .query_row(
                "SELECT embedding_blob, embed_scheme FROM llm_wiki_entries WHERE id = ?1",
                [&new_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(blob, None);
        assert_eq!(scheme, crate::embed_scheme::WRITE_SCHEME);

        // Fresh WRITE-scheme vector on an unchanged body: the COALESCE branch
        // writes both blob and stamp.
        let body = "The original body.";
        let mut ctx2 = test_ctx("ent-su");
        ctx2.entry_embeddings.insert(
            "item-2".to_string(),
            PrecomputedEmbedding {
                embed_text: crate::embed_sweep::embed_text_for_entry(
                    &fact_title_from_body(body),
                    body,
                ),
                vector: vec![0.5_f32; 8],
            },
        );
        let item2 = test_item("item-2", "fact_update", Some("fact_su"));
        let payload2 = serde_json::json!({ "body": body });
        commit_fact_update(&conn, &mut ctx2, &item2, &payload2).unwrap();
        let (blob2, scheme2): (Option<Vec<u8>>, String) = conn
            .query_row(
                "SELECT embedding_blob, embed_scheme FROM llm_wiki_entries WHERE id = 'fact_su'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            blob2,
            Some(crate::wiki_graph::f32_vec_to_blob(&[0.5_f32; 8]))
        );
        assert_eq!(scheme2, crate::embed_scheme::WRITE_SCHEME);
    }

    #[test]
    fn commit_fact_add_writes_token_and_evidence_row() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-t", "Test Entity", "summary", 100);
        let doc_id = seed_document(&conn, "notes.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();

        let mut ctx = test_ctx("ent-t");
        let item = fact_add_item(vec![StoredEvidenceChunk {
            chunk_id: Some(chunk_id),
            content_hash,
            quote: "evidence".into(),
            start_line: Some(1),
            end_line: Some(2),
            source_kind: None,
        }]);
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(matches!(outcome, FactAddOutcome::Applied));

        let entry_id = ctx.committed.last().unwrap().record_id.clone();

        let source_ref: String = conn
            .query_row(
                "SELECT source_ref FROM llm_wiki_entries WHERE id = ?1",
                [&entry_id],
                |r| r.get(0),
            )
            .unwrap();

        assert_eq!(source_ref, librarian_source_ref_token(&entry_id));
        assert!(!engine_would_rewrite(&source_ref));
        assert!(
            !source_ref.contains('{'),
            "no JSON may remain in source_ref: {source_ref}"
        );

        let stored = evidence_json_for_entry(&conn, &entry_id)
            .unwrap()
            .expect("evidence row must exist");
        let parsed: serde_json::Value = serde_json::from_str(&stored).unwrap();
        assert!(parsed.get("evidence").and_then(|v| v.as_array()).is_some());
        assert!(parsed.get("proposal_id").is_some());
    }

    /// Phase-2 strict gate (spec §2.4): a fact whose evidence anchors no
    /// surviving chunk is NOT written. Direct-`commit_fact_add` check that the
    /// skip is total: no entry, no evidence row, no outbox row.
    #[test]
    fn phase2_commit_fact_add_skips_unanchored() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-u", "Test Entity", "summary", 100);
        // No document, no chunk: the evidence references a chunk that is not there.
        let mut ctx = test_ctx("ent-u");
        let item = fact_add_item(vec![StoredEvidenceChunk {
            chunk_id: Some(999_999),
            content_hash: "nosuchhash".into(),
            quote: "dangling".into(),
            start_line: Some(1),
            end_line: Some(2),
            source_kind: None,
        }]);
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(matches!(outcome, FactAddOutcome::SkippedUnanchored));
        assert_eq!(ctx.skipped_unanchored, 1);

        // Nothing written — no entry, no evidence row, no outbox row.
        for table in ["llm_wiki_entries", "librarian_evidence", "llm_wiki_outbox"] {
            let n: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 0, "{table} must be untouched on phase2 skip");
        }
    }

    /// The anchored twin of `phase2_commit_fact_add_skips_unanchored`: a live
    /// chunk anchor still writes normally, flagged unanchored=0, and the skip
    /// counter stays at zero. (Covers the old
    /// `commit_fact_add_flags_unanchored_evidence` intent that anchored facts
    /// are unaffected by the gate.)
    #[test]
    fn phase2_anchored_facts_still_written_and_counter_zero() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-a", "Test Entity", "summary", 100);
        let doc_id = seed_document(&conn, "notes.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();

        let mut ctx = test_ctx("ent-a");
        let item = fact_add_item(vec![StoredEvidenceChunk {
            chunk_id: Some(chunk_id),
            content_hash,
            quote: "evidence".into(),
            start_line: Some(1),
            end_line: Some(2),
            source_kind: None,
        }]);
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(matches!(outcome, FactAddOutcome::Applied));
        assert_eq!(ctx.skipped_unanchored, 0);

        let entry_id = ctx.committed.last().unwrap().record_id.clone();
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE id = ?1",
                [&entry_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(exists, 1, "anchored fact must still be written");

        let unanchored: i64 = conn
            .query_row(
                "SELECT unanchored FROM librarian_evidence WHERE entry_id = ?1",
                [&entry_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(unanchored, 0, "anchored fact must be flagged unanchored=0");
    }

    /// Resolve-level Phase-2 contract (spec §2.4): the skipped item flows
    /// through `ItemCommitOutcome::Rejected`, so it lands as status='rejected'
    /// on `curated_proposal_items`, increments `CommitResult.skipped_unanchored`,
    /// and the resolution-event summary carries the skipped clause (same shape
    /// as the duplicates clause).
    #[test]
    fn phase2_resolve_rejects_unanchored_item_and_counts_skip() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);

        // Evidence chunk_id dangles: no chunk row with that id exists, so
        // evidence_has_live_chunk is false through both the hash and id paths.
        insert_test_proposal(
            &conn,
            "prop-u1",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![NewProposalItem {
                id: "item-1".into(),
                item_type: "fact_add".into(),
                target_id: None,
                payload: serde_json::json!({
                    "body": "A fact worth storing.",
                    "tags": [],
                    "confidence": "inferred"
                }),
                evidence: vec![StoredEvidenceChunk {
                    chunk_id: Some(999_999),
                    content_hash: "nosuchhash".into(),
                    quote: "dangling".into(),
                    start_line: Some(1),
                    end_line: Some(2),
                    source_kind: None,
                }],
            }],
            doc_id,
        );

        let result = resolve_proposal(
            &mut conn,
            "prop-u1",
            &[ItemDecision {
                item_id: "item-1".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(result.skipped_unanchored, 1);
        assert_eq!(result.committed.len(), 0);

        let status: String = conn
            .query_row(
                "SELECT status FROM curated_proposal_items WHERE id = 'item-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(status, "rejected");

        // Resolution-event summary carries the skipped clause (duplicates shape).
        let summary: String = conn
            .query_row(
                "SELECT summary FROM llm_wiki_events ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            summary.contains("unanchored"),
            "resolution summary must surface the phase2 skip, got: {summary}"
        );
    }

    /// Empty-shell rollback (PR #201 review finding 2): `accepted_any` is
    /// DECISION-based, so an approved new_entity whose only fact_add is
    /// skipped by the Phase-2 gate has already minted the entity and stamped
    /// `proposals.entity_id` by the time the item commits. The rollback must
    /// undo both — the proposal resolves to 'rejected' with NO
    /// `curated_entities` row and NO resolution event, exactly like the
    /// all-reject path that never created an entity.
    #[test]
    fn phase2_unanchored_new_entity_rolls_back_the_minted_shell() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/shell.pdf");

        // Evidence chunk_id dangles: the Phase-2 gate skips the only item.
        insert_test_proposal(
            &conn,
            "prop-shell",
            ProposalKind::NewEntity,
            None,
            vec![NewProposalItem {
                id: "item-1".into(),
                item_type: "fact_add".into(),
                target_id: None,
                payload: serde_json::json!({
                    "body": "A fact worth storing.",
                    "tags": [],
                    "confidence": "inferred"
                }),
                evidence: vec![StoredEvidenceChunk {
                    chunk_id: Some(999_999),
                    content_hash: "nosuchhash".into(),
                    quote: "dangling".into(),
                    start_line: Some(1),
                    end_line: Some(2),
                    source_kind: None,
                }],
            }],
            doc_id,
        );

        let result = resolve_proposal(
            &mut conn,
            "prop-shell",
            &[ItemDecision {
                item_id: "item-1".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(result.skipped_unanchored, 1);
        assert_eq!(result.proposal_status, "rejected");

        let (entities, stamped_id): (i64, Option<String>) = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM curated_entities),
                        (SELECT entity_id FROM curated_proposals WHERE id = 'prop-shell')",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(entities, 0, "the minted shell entity must be rolled back");
        assert_eq!(stamped_id, None, "proposals.entity_id must be unstamped");

        let events: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            events, 0,
            "no resolution event for an entity whose only content was refused"
        );
    }

    #[test]
    fn archiving_a_fact_purges_its_edges() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_a", "ent-1", "Body A");
        seed_fact_row(&conn, "fact_b", "ent-1", "Body B");
        seed_fact_row(&conn, "fact_c", "ent-1", "Body C");
        seed_edge_row(&conn, "edge_out", "ent-1", "fact_a", "fact_b");
        seed_edge_row(&conn, "edge_in", "ent-1", "fact_c", "fact_a");
        seed_edge_row(&conn, "edge_other", "ent-1", "fact_b", "fact_c");

        // R1 (remediation): the new heterogeneous contract only purges edges
        // whose partner is also dead in every endpoint table. Soft-delete
        // fact_b and fact_c so the cascade treats their edges as purgeable.
        // Without this, edge_out and edge_in would survive because fact_b /
        // fact_c remain alive in `llm_wiki_entries`.
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at = 100 WHERE id IN ('fact_b', 'fact_c')",
            [],
        )
        .unwrap();

        let mut ctx = test_ctx("ent-1");
        let item = test_item("item-1", "fact_archive", Some("fact_a"));
        commit_fact_archive(&conn, &mut ctx, &item).unwrap();

        // The entry is soft-deleted...
        let deleted_at: Option<i64> = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'fact_a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(deleted_at, Some(200_000), "deleted_at is milliseconds");

        // ...and no edge references it any more.
        let dangling: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_edges
                  WHERE source_id = 'fact_a' OR target_id = 'fact_a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(dangling, 0, "archived entry must leave no ghost edges");

        // edge_other (fact_b → fact_c) is not touched by the cascade from
        // fact_a because fact_a is on neither endpoint. Under the R1
        // contract it survives even though both its partners are soft-
        // deleted; the broader `purge_orphan_edges` would clean it up.
        let survivors: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(survivors, 1);
    }

    #[test]
    fn updating_a_body_replaces_the_stale_embedding() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_a", "ent-1", "The original body.");
        // Give it a blob describing the ORIGINAL text.
        conn.execute(
            "UPDATE llm_wiki_entries SET embedding_blob = ?1 WHERE id = 'fact_a'",
            params![vec![1u8; 32]],
        )
        .unwrap();

        let mut ctx = test_ctx("ent-1");
        // No pre-computed embedding for this item -> the stale blob must be
        // cleared, not left describing text the entry no longer has.
        let item = test_item("item-1", "fact_update", Some("fact_a"));
        let payload = serde_json::json!({ "body": "A completely different body." });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();

        // #346 W2: the changed body is a new row.
        let new_id = ctx.committed.last().unwrap().record_id.clone();
        let blob: Option<Vec<u8>> = conn
            .query_row(
                "SELECT embedding_blob FROM llm_wiki_entries WHERE id = ?1",
                [&new_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            blob, None,
            "a changed body must never keep the vector of the old text"
        );
    }

    /// Review finding (r13-m3 transitive closure): the target fact may still
    /// be keyed to a redirected loser from before a merge. The update must
    /// match the CLUSTER and rekey the row to the survivor — a bare
    /// `entity_id = ?` bail rolls back the whole resolution and wedges the
    /// auto-approve retry loop on every later run.
    #[test]
    fn fact_update_targets_loser_keyed_row_and_rekeys_to_survivor() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-1", "Survivor", "Summary", 100);
        // fact_a is still keyed to the merged-away loser.
        seed_fact_row(&conn, "fact_a", "ent-loser", "The original body.");
        conn.execute(
            "INSERT INTO entity_redirects (entity_id, merged_into, created_at)
             VALUES ('ent-loser', 'ent-1', 1)",
            [],
        )
        .unwrap();

        let mut ctx = test_ctx("ent-1");
        let item = test_item("item-1", "fact_update", Some("fact_a"));
        let payload = serde_json::json!({ "body": "The rekeyed body." });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();

        let (entity_id, body): (String, String) = conn
            .query_row(
                "SELECT entity_id, body FROM llm_wiki_entries WHERE id = 'fact_a'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            entity_id, "ent-1",
            "a loser-keyed target is matched across the cluster and rekeyed"
        );
        // #346 W2: the old row keeps its body and is retired; the new row
        // carries the survivor.
        assert_eq!(body, "The original body.");
        let new_id = ctx.committed.last().unwrap().record_id.clone();
        assert_eq!(
            link_row(&conn, "fact_a").1.as_deref(),
            Some(new_id.as_str())
        );
        let (new_entity, new_body): (String, String) = conn
            .query_row(
                "SELECT entity_id, body FROM llm_wiki_entries WHERE id = ?1",
                [&new_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            (new_entity.as_str(), new_body.as_str()),
            ("ent-1", "The rekeyed body.")
        );
    }

    /// Same rule for archive (review finding): a loser-keyed fact_archive
    /// target must archive instead of bailing the resolution, and rekey to
    /// the survivor so the row agrees with its Delete outbox payload (#132).
    #[test]
    fn fact_archive_targets_loser_keyed_row() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-1", "Survivor", "Summary", 100);
        seed_fact_row(&conn, "fact_b", "ent-loser", "The original body.");
        conn.execute(
            "INSERT INTO entity_redirects (entity_id, merged_into, created_at)
             VALUES ('ent-loser', 'ent-1', 1)",
            [],
        )
        .unwrap();

        let mut ctx = test_ctx("ent-1");
        let item = test_item("item-2", "fact_archive", Some("fact_b"));
        commit_fact_archive(&conn, &mut ctx, &item).unwrap();

        let (entity_id, deleted_at): (String, Option<i64>) = conn
            .query_row(
                "SELECT entity_id, deleted_at FROM llm_wiki_entries WHERE id = 'fact_b'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(deleted_at.is_some(), "the loser-keyed row is archived");
        assert_eq!(
            entity_id, "ent-1",
            "the archived row is rekeyed to the survivor"
        );
        let outbox_payload: String = conn
            .query_row(
                "SELECT payload FROM llm_wiki_outbox WHERE record_id = 'fact_b'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let payload: serde_json::Value = serde_json::from_str(&outbox_payload).unwrap();
        assert_eq!(
            payload["entity_id"], "ent-1",
            "outbox owner matches the row"
        );
    }

    #[test]
    fn updating_a_body_stores_a_fresh_embedding_when_one_was_precomputed() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_a", "ent-1", "The original body.");
        conn.execute(
            "UPDATE llm_wiki_entries SET embedding_blob = ?1 WHERE id = 'fact_a'",
            params![vec![1u8; 32]],
        )
        .unwrap();

        let mut ctx = test_ctx("ent-1");
        let new_body = "A completely different body.";
        ctx.entry_embeddings.insert(
            "item-1".to_string(),
            PrecomputedEmbedding {
                embed_text: crate::embed_sweep::embed_text_for_entry(
                    &fact_title_from_body(new_body),
                    new_body,
                ),
                vector: vec![0.5_f32; 8],
            },
        );
        let item = test_item("item-1", "fact_update", Some("fact_a"));
        let payload = serde_json::json!({ "body": new_body });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();

        let new_id = ctx.committed.last().unwrap().record_id.clone();
        let blob: Option<Vec<u8>> = conn
            .query_row(
                "SELECT embedding_blob FROM llm_wiki_entries WHERE id = ?1",
                [&new_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            blob,
            Some(crate::wiki_graph::f32_vec_to_blob(&[0.5_f32; 8])),
            "the fresh vector lands with the new body"
        );
    }

    #[test]
    fn a_precomputed_vector_for_a_different_body_is_discarded() {
        // `resolve_proposal_cmd` embeds phase-1's payload, drops the DbState
        // mutex, then re-loads items in phase 3. If the payload changed in
        // between, the map still holds a vector for the OLD text keyed by the
        // same item id. Persisting it would make the entry match queries for
        // text it no longer contains — worse than NULL, which the sweep fixes.
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_a", "ent-1", "The original body.");

        let mut ctx = test_ctx("ent-1");
        let stale_body = "The body that was embedded in phase one.";
        ctx.entry_embeddings.insert(
            "item-1".to_string(),
            PrecomputedEmbedding {
                embed_text: crate::embed_sweep::embed_text_for_entry(
                    &fact_title_from_body(stale_body),
                    stale_body,
                ),
                vector: vec![0.5_f32; 8],
            },
        );
        let item = test_item("item-1", "fact_update", Some("fact_a"));
        // Phase 3 commits a DIFFERENT body than the one that was embedded.
        let payload = serde_json::json!({ "body": "The body phase three actually commits." });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();

        let blob: Option<Vec<u8>> = conn
            .query_row(
                "SELECT embedding_blob FROM llm_wiki_entries WHERE id = ?1",
                [&ctx.committed.last().unwrap().record_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            blob, None,
            "a vector computed from different text must never be persisted"
        );
    }

    #[test]
    fn an_unchanged_body_fills_a_null_blob_instead_of_discarding_the_vector() {
        // The row is NULL because an earlier write-time embed failed. A later
        // edit that does not change the body still carries a fresh, matching
        // vector — filling it here is free and keeps the entry searchable
        // without waiting for a sweep trigger this path never fires.
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        let body = "The body that does not change.";
        seed_fact_row(&conn, "fact_a", "ent-1", body);

        let mut ctx = test_ctx("ent-1");
        ctx.entry_embeddings.insert(
            "item-1".to_string(),
            PrecomputedEmbedding {
                embed_text: crate::embed_sweep::embed_text_for_entry(
                    &fact_title_from_body(body),
                    body,
                ),
                vector: vec![0.25_f32; 8],
            },
        );
        let item = test_item("item-1", "fact_update", Some("fact_a"));
        let payload = serde_json::json!({ "body": body });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();

        let blob: Option<Vec<u8>> = conn
            .query_row(
                "SELECT embedding_blob FROM llm_wiki_entries WHERE id = 'fact_a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            blob,
            Some(crate::wiki_graph::f32_vec_to_blob(&[0.25_f32; 8])),
            "an unchanged body should take the fresh vector rather than stay NULL"
        );
    }

    #[test]
    fn an_unchanged_body_keeps_its_existing_blob_when_no_vector_was_precomputed() {
        // COALESCE must not clobber a good vector with NULL when the provider
        // was down and the precompute produced nothing.
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        let body = "The body that does not change.";
        seed_fact_row(&conn, "fact_a", "ent-1", body);
        conn.execute(
            "UPDATE llm_wiki_entries SET embedding_blob = ?1 WHERE id = 'fact_a'",
            params![vec![7u8; 32]],
        )
        .unwrap();

        let mut ctx = test_ctx("ent-1");
        let item = test_item("item-1", "fact_update", Some("fact_a"));
        let payload = serde_json::json!({ "body": body });
        commit_fact_update(&conn, &mut ctx, &item, &payload).unwrap();

        let blob: Option<Vec<u8>> = conn
            .query_row(
                "SELECT embedding_blob FROM llm_wiki_entries WHERE id = 'fact_a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            blob,
            Some(vec![7u8; 32]),
            "the existing vector still describes this body and must survive"
        );
    }

    #[test]
    fn archiving_pushes_no_edge_outbox_rows() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        seed_fact_row(&conn, "fact_a", "ent-1", "Body A");
        seed_fact_row(&conn, "fact_b", "ent-1", "Body B");
        seed_edge_row(&conn, "edge_ab", "ent-1", "fact_a", "fact_b");

        let mut ctx = test_ctx("ent-1");
        let item = test_item("item-1", "fact_archive", Some("fact_a"));
        commit_fact_archive(&conn, &mut ctx, &item).unwrap();

        // Edges are not replicated (spec §2). Only the entries delete is in the outbox.
        let edge_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_outbox WHERE table_name = 'edges'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(edge_rows, 0, "edge purges must not emit outbox rows");
    }

    fn insert_test_proposal(
        conn: &Connection,
        id: &str,
        kind: ProposalKind,
        entity_id: Option<&str>,
        mut items: Vec<NewProposalItem>,
        doc_id: i64,
    ) {
        // As a producer does: record the source version that was read.
        let hash: String = conn
            .query_row("SELECT hash FROM documents WHERE id = ?1", [doc_id], |r| {
                r.get(0)
            })
            .unwrap();
        for item in &mut items {
            item.payload["read_sources"] =
                serde_json::json!([{ "doc_id": doc_id, "doc_hash": hash }]);
        }
        insert_proposal(
            conn,
            &NewProposal {
                id: id.into(),
                kind,
                entity_id: entity_id.map(str::to_string),
                proposed_name: Some("Project X".into()),
                proposed_type: Some("project".into()),
                reasoning: Some("Because.".into()),
                model: "test".into(),
            },
            &items,
            &[NewProposalSource {
                doc_id,
                role: ProposalSourceRole::Trigger,
            }],
        )
        .unwrap();
    }

    fn fact_item(id: &str, chunk_id: i64, body: &str) -> NewProposalItem {
        NewProposalItem {
            id: id.into(),
            item_type: "fact_add".into(),
            target_id: None,
            payload: serde_json::json!({ "body": body, "tags": [], "confidence": "inferred" }),
            evidence: vec![StoredEvidenceChunk {
                chunk_id: Some(chunk_id),
                content_hash: String::new(),
                quote: "evidence".into(),
                start_line: Some(1),
                end_line: Some(2),
                source_kind: None,
            }],
        }
    }

    // ── HVG Task 2: reviewed_by stamp + in-tx pending guard ────────────────

    /// Seed a pending NewEntity proposal with one anchored fact_add item,
    /// reusing the suite's existing fixtures verbatim (same shape as the
    /// `:2904` status tests).
    fn seed_pending_proposal(conn: &Connection, id: &str) {
        let doc_id = seed_document(conn, "/vault/documents/hvg.pdf");
        let chunk_id = seed_chunk(conn, doc_id);
        insert_test_proposal(
            conn,
            id,
            ProposalKind::NewEntity,
            None,
            vec![fact_item(
                &format!("item-{id}"),
                chunk_id,
                "A verified fact.",
            )],
            doc_id,
        );
    }

    fn all_accept_decisions(conn: &Connection, proposal_id: &str) -> Vec<ItemDecision> {
        let item_ids: Vec<String> = {
            let items = load_items(conn, proposal_id).unwrap();
            items.into_iter().map(|item| item.id).collect()
        };
        item_ids
            .iter()
            .map(|item_id| ItemDecision {
                item_id: item_id.clone(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            })
            .collect()
    }

    /// Spec §2: the reviewer identity carried on ResolveOptions must be
    /// stamped into `curated_proposals.reviewed_by` on resolution, and the
    /// resolution stays at AGENT tier (spec §3.7-A): an internal-API resolve
    /// by an agent (`reviewed_by="tessera"`, no `human_surface` flag) stamps
    /// `librarian_inferred`, never `user_confirmed`.
    #[test]
    fn resolve_proposal_stamps_reviewed_by_on_resolution() {
        let mut conn = open_in_memory().unwrap();
        seed_pending_proposal(&conn, "prop-hvg-1");

        let decisions = all_accept_decisions(&conn, "prop-hvg-1");
        let result = resolve_proposal(
            &mut conn,
            "prop-hvg-1",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: false,
                reviewed_by: Some("tessera".into()),
                ..Default::default()
            },
        )
        .unwrap();

        let (rb, st): (Option<String>, String) = conn
            .query_row(
                "SELECT reviewed_by, status FROM curated_proposals WHERE id = 'prop-hvg-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(rb.as_deref(), Some("tessera"));
        assert_eq!(st, "approved");
        assert_eq!(result.proposal_status, "approved");

        let lt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE source_type = 'librarian_inferred'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            lt >= 1,
            "agent-tier resolution must stamp librarian_inferred"
        );
        let ut: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE source_type = 'user_confirmed'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ut, 0, "no human tier without the desktop surface flag");
    }

    /// Characterization of the auto path: no reviewer on ResolveOptions →
    /// `reviewed_by` stays NULL.
    #[test]
    fn resolve_proposal_leaves_reviewed_by_null_when_absent() {
        let mut conn = open_in_memory().unwrap();
        seed_pending_proposal(&conn, "prop-hvg-2");

        let decisions = all_accept_decisions(&conn, "prop-hvg-2");
        resolve_proposal(
            &mut conn,
            "prop-hvg-2",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: true,
                ..Default::default()
            },
        )
        .unwrap();

        let rb: Option<String> = conn
            .query_row(
                "SELECT reviewed_by FROM curated_proposals WHERE id = 'prop-hvg-2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(rb.is_none(), "reviewed_by must stay NULL when absent");
    }

    /// The existing `resolve_proposal` pre-check (:2023) must reject a second
    /// sequential resolve of the same proposal.
    #[test]
    fn resolve_proposal_sequential_double_resolve_fails_at_precheck() {
        let mut conn = open_in_memory().unwrap();
        seed_pending_proposal(&conn, "prop-hvg-3");
        let decisions = all_accept_decisions(&conn, "prop-hvg-3");

        resolve_proposal(
            &mut conn,
            "prop-hvg-3",
            &decisions,
            None,
            ResolveOptions::default(),
        )
        .unwrap();

        let err = resolve_proposal(
            &mut conn,
            "prop-hvg-3",
            &decisions,
            None,
            ResolveOptions::default(),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("pending"),
            "second resolve must fail at the pre-check with 'pending', got: {err}"
        );
    }

    /// Spec T-1 simulated concurrency: extract the guarded final UPDATE into
    /// `finalize_proposal_status_guarded` and drive it directly against a row
    /// already flipped to 'approved' by a second connection. The guarded
    /// UPDATE matches 0 rows → the caller bails "already resolved" and the
    /// transaction (event rows, edge writes) rolls back.
    #[test]
    fn resolve_proposal_concurrent_double_resolve_fails_at_guard() {
        let conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/hvg-c.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-hvg", "HVG Entity", "Summary", 100);
        insert_test_proposal(
            &conn,
            "prop-hvg-4",
            ProposalKind::UpdateEntity,
            Some("ent-hvg"),
            vec![fact_item("item-hvg-4", chunk_id, "A contested fact.")],
            doc_id,
        );

        let tx = conn.unchecked_transaction().unwrap();
        // "conn B" wins the race: the proposal is no longer pending.
        tx.execute(
            "UPDATE curated_proposals SET status = 'approved', resolved_at = 1 WHERE id = 'prop-hvg-4'",
            [],
        )
        .unwrap();

        let _ = load_items(&conn, "prop-hvg-4").unwrap();
        let mut ctx = test_ctx("ent-hvg");
        ctx.proposal_id = "prop-hvg-4".into();

        let err =
            finalize_proposal_status_guarded(&tx, &mut ctx, "approved", 999, None, "prop-hvg-4")
                .unwrap_err();
        assert!(
            err.to_string().contains("already resolved"),
            "guard must bail with 'already resolved', got: {err}"
        );

        // No second resolution event may have been written by the loser.
        let events: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_events WHERE entity_id = 'ent-hvg'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            events, 0,
            "no resolution event may be written on guard bail"
        );

        // The loser's transaction must leave no edge/item residue behind.
        let edges: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_edges WHERE entity_id = 'ent-hvg'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(edges, 0, "edge count must be unchanged on guard bail");

        let accepted_items: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM curated_proposal_items WHERE proposal_id = 'prop-hvg-4' AND status = 'accepted'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            accepted_items, 0,
            "no item may be marked accepted by the loser"
        );
    }

    #[test]
    fn resolve_new_entity_creates_entity_and_fact_with_outbox() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/notes.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        insert_test_proposal(
            &conn,
            "prop-1",
            ProposalKind::NewEntity,
            None,
            vec![fact_item("item-1", chunk_id, "A new fact.")],
            doc_id,
        );

        let result = resolve_proposal(
            &mut conn,
            "prop-1",
            &[ItemDecision {
                item_id: "item-1".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                // Desktop-surface shaped (spec §3.7-A arm 1): this test pins
                // entity/fact/outbox mechanics for the human-tier provenance
                // path; the agent-tier provenance path is covered by
                // `resolve_proposal_stamps_reviewed_by_on_resolution`.
                human_surface: true,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(result.proposal_status, "approved");
        assert_eq!(result.committed.len(), 1);
        assert_eq!(result.committed[0].table, "entries");

        let entity_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM curated_entities", [], |r| r.get(0))
            .unwrap();
        assert_eq!(entity_count, 1);

        let fact_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE source_type = 'user_confirmed'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(fact_count, 1);

        let outbox_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_outbox WHERE table_name = 'entries' AND operation = 'INSERT'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(outbox_count, 1);

        // The proposal-insert outbox payload must carry the persisted
        // lifecycle_status (defaults to "stable" for newly committed facts).
        let payload_lifecycle: String = conn
            .query_row(
                "SELECT json_extract(payload, '$.lifecycle_status')
                 FROM llm_wiki_outbox
                 WHERE table_name = 'entries' AND operation = 'INSERT'
                 ORDER BY id ASC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(payload_lifecycle, "stable");

        let event_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(event_count, 1);
    }

    // ── Task 8: Path B attested-source provenance arm (spec §2/§7.5) ───────

    fn stamped_source_type(conn: &Connection, result: &CommitResult) -> String {
        assert_eq!(result.committed.len(), 1, "exactly one committed record");
        conn.query_row(
            "SELECT source_type FROM llm_wiki_entries WHERE id = ?1",
            params![result.committed[0].record_id],
            |r| r.get(0),
        )
        .unwrap()
    }

    /// Task 8: a proposal whose source documents are ALL attested (a
    /// `stated_attestations` row per document, `content_hash` matching the
    /// ingested `documents.hash`, at least one source) stamps `user_stated`
    /// without any queue step — the desktop app wrote the attestations, so
    /// the fact is human-tier when the librarian finishes.
    #[test]
    fn attested_sources_stamp_user_stated() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/stated/kurt/2026/note.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        insert_test_proposal(
            &conn,
            "prop-att",
            ProposalKind::NewEntity,
            None,
            vec![fact_item("item-att", chunk_id, "A stated fact.")],
            doc_id,
        );
        // The app's attestation of record: `seed_document` pins the
        // documents.hash literal "hash", so the row matches both keys.
        conn.execute(
            "INSERT INTO stated_attestations
               (document_path, content_hash, attested_by, attested_at)
             VALUES ('/vault/stated/kurt/2026/note.md', 'hash', 'kurt',
                     '2026-10-21T00:00:00Z')",
            [],
        )
        .unwrap();

        let decisions = all_accept_decisions(&conn, "prop-att");
        let result = resolve_proposal(
            &mut conn,
            "prop-att",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: false,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(
            stamped_source_type(&conn, &result),
            "user_stated",
            "all-attested sources ⇒ Path B user_stated"
        );
    }

    // ── CR-1: edited decisions must NOT ride the Path B instant-confirm arm ──

    /// Run `body` with brain-path resolution redirected into a temp dir.
    /// The production `review_approve` entry reads `wiki.deposit_default_tier`
    /// from the resolved config, so an unredirected test would resolve the
    /// LIVE `~/.brain` (issue #178 guard). Same shape as the review-shim /
    /// proposals_review test helpers.
    fn with_scratch_brain<T>(body: impl FnOnce() -> T) -> T {
        let tmp = tempfile::TempDir::new().unwrap();
        let brain = tmp.path().to_string_lossy().into_owned();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                // An inherited value would override the redirected dir.
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            body,
        )
    }

    /// Seed the stored `edited_payload` the production review paths pick up
    /// from `curated_proposal_items` (their decision sets carry
    /// `edited_payload: None`; the commit applies the stored edit via
    /// `effective_payload`).
    fn seed_stored_edit(conn: &Connection, item_id: &str, body: &str) {
        conn.execute(
            "UPDATE curated_proposal_items SET edited_payload = ?2 WHERE id = ?1",
            params![item_id, serde_json::json!({ "body": body }).to_string()],
        )
        .unwrap();
    }

    /// Seed a pending attested-source proposal with one fact_add item and an
    /// optional stored edit — the Path B fixture plus the CR-1 hook.
    fn seed_attested_proposal(
        conn: &Connection,
        id: &str,
        item_id: &str,
        edited_body: Option<&str>,
    ) {
        let doc_path = format!("/vault/stated/kurt/2026/{id}.md");
        let doc_id = seed_document(conn, &doc_path);
        let chunk_id = seed_chunk(conn, doc_id);
        insert_test_proposal(
            conn,
            id,
            ProposalKind::NewEntity,
            None,
            vec![fact_item(item_id, chunk_id, "A stated fact.")],
            doc_id,
        );
        if let Some(body) = edited_body {
            seed_stored_edit(conn, item_id, body);
        }
        // Path B precondition: the source document is app-attested (the
        // person's own statement — the basis for the human-tier stamp).
        let doc_hash: String = conn
            .query_row(
                "SELECT hash FROM documents WHERE id = ?1",
                params![doc_id],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO stated_attestations (document_path, content_hash, attested_by, attested_at)
             VALUES (?1, ?2, 'human:kurt', '2026-10-21T00:00:00Z')",
            params![doc_path, doc_hash],
        )
        .unwrap();
    }

    /// CR-1 (spec §3.7-A): a proposal whose every source is attested but
    /// which carries an EDIT — stored on the item row, riding the production
    /// `review_approve` entry path (`decisions: None`, human_surface: false) —
    /// must NOT stamp `user_stated`. The edited text was never seen by the
    /// person whose attestations Path B leans on, so the resolve falls
    /// through to the agent-tier arm: `librarian_inferred` plus the
    /// `approved_at_agent_tier` event.
    #[test]
    fn cr1_edited_decision_blocks_attested_instant_confirm_agent_tier() {
        with_scratch_brain(|| {
            let mut conn = open_in_memory().unwrap();
            seed_attested_proposal(
                &conn,
                "prop-cr1-a",
                "item-cr1-a",
                Some("Agent-edited body."),
            );

            let outcome = crate::db::proposals_review::review_approve(
                &mut conn,
                "prop-cr1-a",
                "agent:reviewer",
            )
            .unwrap();
            assert_eq!(outcome.status, "approved");

            let st: String = conn
                .query_row(
                    "SELECT source_type FROM llm_wiki_entries LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                st, "librarian_inferred",
                "edited content must resolve at agent tier, not the human Path B stamp"
            );
            let events: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_events WHERE event_type = 'approved_at_agent_tier'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(events >= 1, "agent-tier resolve must write the tier event");
        });
    }

    /// CR-1: the same edited proposal resolved through the DESKTOP surface
    /// (human_surface: true) stamps `user_confirmed` — the ordinary Task-3
    /// arm-2 behavior is unchanged; the guard only blocks the Path B arm.
    #[test]
    fn cr1_edited_decision_with_human_surface_stamps_user_confirmed() {
        let mut conn = open_in_memory().unwrap();
        seed_attested_proposal(
            &conn,
            "prop-cr1-b",
            "item-cr1-b",
            Some("Agent-edited body."),
        );
        let decisions = all_accept_decisions(&conn, "prop-cr1-b");

        let result = resolve_proposal(
            &mut conn,
            "prop-cr1-b",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: false,
                human_surface: true,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(
            stamped_source_type(&conn, &result),
            "user_confirmed",
            "human-surface resolve of an edited proposal keeps the ordinary arm-2 stamp"
        );
    }

    /// CR-1 control: the same production entry path over the same attested
    /// fixture WITHOUT any edit (stored or decision-carried) still stamps
    /// `user_stated` with no tier event — the instant-confirm arm is intact
    /// for genuinely stated content.
    #[test]
    fn cr1_unedited_attested_still_stamps_user_stated_via_review_approve() {
        with_scratch_brain(|| {
            let mut conn = open_in_memory().unwrap();
            seed_attested_proposal(&conn, "prop-cr1-c", "item-cr1-c", None);

            let outcome = crate::db::proposals_review::review_approve(
                &mut conn,
                "prop-cr1-c",
                "agent:reviewer",
            )
            .unwrap();
            assert_eq!(outcome.status, "approved");

            let st: String = conn
                .query_row(
                    "SELECT source_type FROM llm_wiki_entries LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(st, "user_stated", "unedited stated content keeps Path B");
            let events: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_events WHERE event_type = 'approved_at_agent_tier'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(events, 0, "human-tier Path B stamp writes no tier event");
        });
    }

    /// The deleted-source cascade must hold at the human-tier arm:
    /// `curated_proposal_sources.doc_id` is `ON DELETE CASCADE`, so
    /// `delete_document` removes a deleted source from the attestation set
    /// atomically (issue #211 D3 records the deletion for provenance) and
    /// the remaining attested live source resolves `user_stated`. If anyone
    /// ever drops the FK cascade or changes `delete_document`, this test
    /// fails instead of silently opening the CodeRabbit-imagined fail-open
    /// (a dead row dropped by the INNER JOIN while still counted).
    #[test]
    fn deleted_source_document_cascades_out_of_attested_set() {
        let mut conn = open_in_memory().unwrap();
        let live_id = seed_document(&conn, "/vault/stated/kurt/2026/live.md");
        let chunk_id = seed_chunk(&conn, live_id);
        insert_test_proposal(
            &conn,
            "prop-del",
            ProposalKind::NewEntity,
            None,
            vec![fact_item("item-del", chunk_id, "A stated fact.")],
            live_id,
        );
        // Second source: never attested, then deleted through the production
        // path (records curated_proposal_deleted_sources, deletes documents;
        // the FK cascade removes the curated_proposal_sources row with it).
        let dead_id = seed_document(&conn, "/vault/stated/kurt/2026/dead.md");
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES ('prop-del', ?1, 'trigger')",
            [dead_id],
        )
        .unwrap();
        let tx = conn.transaction().unwrap();
        assert_eq!(
            delete_document(&tx, "/vault/stated/kurt/2026/dead.md").unwrap(),
            1,
            "precondition: the dead source's documents row is deleted"
        );
        tx.commit().unwrap();

        let remaining: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM curated_proposal_sources WHERE proposal_id = 'prop-del'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            remaining, 1,
            "FK cascade: the deleted source must leave the attestation set"
        );

        // The live source IS attested (seed_document pins hash "hash") and is
        // now the ONLY source — the arm must stamp human-tier user_stated.
        conn.execute(
            "INSERT INTO stated_attestations
               (document_path, content_hash, attested_by, attested_at)
             VALUES ('/vault/stated/kurt/2026/live.md', 'hash', 'kurt',
                     '2026-10-21T00:00:00Z')",
            [],
        )
        .unwrap();

        let decisions = all_accept_decisions(&conn, "prop-del");
        let result = resolve_proposal(
            &mut conn,
            "prop-del",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            stamped_source_type(&conn, &result),
            "user_stated",
            "post-cascade, the all-attested live source set resolves user_stated"
        );
    }

    /// Task-8 E5 closeout — choice (a) suppress-event-on-attested: a MANUAL
    /// (non-auto, non-desktop) resolve over an ALL-attested proposal stamps
    /// `user_stated` (human tier via Path B) and does NOT write the
    /// `approved_at_agent_tier` event — the event would sit semantically
    /// mixed beside a human-tier stamp. Contrast: an equivalent resolve over
    /// an UNATTESTED proposal stamps agent tier and DOES write the event.
    #[test]
    fn path_b_stamp_suppresses_agent_tier_event() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/stated/kurt/2026/note.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        insert_test_proposal(
            &conn,
            "prop-att-manual",
            ProposalKind::NewEntity,
            None,
            vec![fact_item("item-att-manual", chunk_id, "A stated fact.")],
            doc_id,
        );
        conn.execute(
            "INSERT INTO stated_attestations
               (document_path, content_hash, attested_by, attested_at)
             VALUES ('/vault/stated/kurt/2026/note.md', 'hash', 'kurt',
                     '2026-10-21T00:00:00Z')",
            [],
        )
        .unwrap();
        let decisions = all_accept_decisions(&conn, "prop-att-manual");
        let result = resolve_proposal(
            &mut conn,
            "prop-att-manual",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            stamped_source_type(&conn, &result),
            "user_stated",
            "all-attested sources ⇒ Path B user_stated (manual resolve included)"
        );
        let event_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_events
                 WHERE event_type = 'approved_at_agent_tier'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            event_count, 0,
            "human-tier Path B stamp ⇒ NO approved_at_agent_tier event"
        );

        // Contrast arm: same manual resolve, unattested source ⇒ agent tier
        // + the event, exactly as §3.7-A arm 2 pins.
        let mut conn2 = open_in_memory().unwrap();
        let doc2 = seed_document(&conn2, "/vault/documents/plain.md");
        let chunk2 = seed_chunk(&conn2, doc2);
        insert_test_proposal(
            &conn2,
            "prop-agent-manual",
            ProposalKind::NewEntity,
            None,
            vec![fact_item("item-agent-manual", chunk2, "A plain fact.")],
            doc2,
        );
        let decisions2 = all_accept_decisions(&conn2, "prop-agent-manual");
        resolve_proposal(
            &mut conn2,
            "prop-agent-manual",
            &decisions2,
            None,
            ResolveOptions {
                auto_approve: false,
                ..Default::default()
            },
        )
        .unwrap();
        let event_count2: i64 = conn2
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_events
                 WHERE event_type = 'approved_at_agent_tier'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            event_count2, 1,
            "agent-tier manual resolve writes the event"
        );
    }

    /// Task 8 anti-arms: MIXED sources (one attested, one not) and ZERO
    /// sources both stay agent tier — every source must be attested and at
    /// least one source must exist before `user_stated` may stamp.
    #[test]
    fn mixed_or_zero_sources_stay_agent_tier() {
        // (a) Mixed: one attested source + one unattested source.
        let mut conn = open_in_memory().unwrap();
        let doc_a = seed_document(&conn, "/vault/stated/kurt/2026/attested.md");
        let doc_b = seed_document(&conn, "/vault/documents/plain.md");
        let chunk_id = seed_chunk(&conn, doc_a);
        insert_test_proposal(
            &conn,
            "prop-mixed",
            ProposalKind::NewEntity,
            None,
            vec![fact_item("item-mixed", chunk_id, "A mixed-source fact.")],
            doc_a,
        );
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES ('prop-mixed', ?1, 'evidence')",
            params![doc_b],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO stated_attestations
               (document_path, content_hash, attested_by, attested_at)
             VALUES ('/vault/stated/kurt/2026/attested.md', 'hash', 'kurt',
                     '2026-10-21T00:00:00Z')",
            [],
        )
        .unwrap();
        let decisions = all_accept_decisions(&conn, "prop-mixed");
        let result = resolve_proposal(
            &mut conn,
            "prop-mixed",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            stamped_source_type(&conn, &result),
            "librarian_inferred",
            "mixed attested/unattested ⇒ agent tier"
        );

        // (b) Zero sources: no curated_proposal_sources row at all.
        // `insert_proposal` refuses source-less proposals at insert time, so
        // the zero-source brain is reached by deleting the row after the
        // insert (the resolver must judge the TABLE, not the insert path).
        let doc_c = seed_document(&conn, "/vault/documents/solo.md");
        let chunk_c = seed_chunk(&conn, doc_c);
        insert_test_proposal(
            &conn,
            "prop-zero",
            ProposalKind::NewEntity,
            None,
            vec![fact_item("item-zero", chunk_c, "A sourceless fact.")],
            doc_c,
        );
        conn.execute(
            "DELETE FROM curated_proposal_sources WHERE proposal_id = 'prop-zero'",
            [],
        )
        .unwrap();
        let sources: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM curated_proposal_sources WHERE proposal_id = 'prop-zero'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            sources, 0,
            "fixture: the zero-source proposal has no sources"
        );
        let decisions = all_accept_decisions(&conn, "prop-zero");
        let result = resolve_proposal(
            &mut conn,
            "prop-zero",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            stamped_source_type(&conn, &result),
            "librarian_inferred",
            "zero sources can never be human tier"
        );
    }

    /// Task 8 anti-forge pin (spec §3.3): an agent deposit file carrying
    /// attestation-SHAPED frontmatter but NO `stated_attestations` row
    /// stamps `librarian_inferred` — the table is the only attestation
    /// authority, so file content proves nothing and the resolver never
    /// reads it back.
    #[test]
    fn attestation_frontmatter_in_agent_deposit_forges_nothing() {
        let mut conn = open_in_memory().unwrap();
        let dir = std::env::temp_dir().join(format!("ct-task8-forge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("agent_deposit.md");
        std::fs::write(
            &file,
            "---\n\
             attested_by: kurt\n\
             attested_at: '2026-10-21T00:00:00Z'\n\
             ---\n\n\
             An agent deposit wearing attestation-shaped frontmatter.\n",
        )
        .unwrap();
        let content_hash = crate::hasher::hash_bytes(&std::fs::read(&file).unwrap());
        let doc_id = upsert_document(&conn, &file.to_string_lossy(), &content_hash).unwrap();
        let chunk_id = seed_chunk(&conn, doc_id);
        insert_test_proposal(
            &conn,
            "prop-forge",
            ProposalKind::NewEntity,
            None,
            vec![fact_item("item-forge", chunk_id, "A forged-tier fact.")],
            doc_id,
        );

        let decisions = all_accept_decisions(&conn, "prop-forge");
        let result = resolve_proposal(
            &mut conn,
            "prop-forge",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: false,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(
            stamped_source_type(&conn, &result),
            "librarian_inferred",
            "attestation-shaped frontmatter with no table row forges nothing"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn partial_approval_marks_proposal_partial() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        insert_test_proposal(
            &conn,
            "prop-partial",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![
                fact_item("item-a", chunk_id, "Keep me."),
                fact_item("item-b", chunk_id, "Drop me."),
            ],
            doc_id,
        );

        let result = resolve_proposal(
            &mut conn,
            "prop-partial",
            &[
                ItemDecision {
                    item_id: "item-a".into(),
                    decision: ItemDecisionKind::Accept,
                    edited_payload: None,
                },
                ItemDecision {
                    item_id: "item-b".into(),
                    decision: ItemDecisionKind::Reject,
                    edited_payload: None,
                },
            ],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(result.proposal_status, "partial");
        assert_eq!(result.committed.len(), 1);

        let accepted: String = conn
            .query_row(
                "SELECT status FROM curated_proposal_items WHERE id = 'item-a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(accepted, "accepted");
    }

    /// #423 (spec §3.1): a decision set that omits a live item must refuse —
    /// inside the IMMEDIATE transaction, re-reading the live item ids through
    /// it — naming the missing id, with both items still pending and the
    /// proposal untouched. Omitted items must never read as silent rejections
    /// downstream.
    #[test]
    fn resolve_proposal_stores_no_silent_rejections() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/contract.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        insert_test_proposal(
            &conn,
            "prop-subset",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![
                fact_item("item-a", chunk_id, "Decided fact."),
                fact_item("item-b", chunk_id, "Undecided fact."),
            ],
            doc_id,
        );

        let err = resolve_proposal(
            &mut conn,
            "prop-subset",
            &[ItemDecision {
                item_id: "item-a".into(),
                decision: ItemDecisionKind::Reject,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .expect_err("a subset decision set must be refused");

        assert!(
            err.to_string().contains("item-b"),
            "error must name the missing item id, got: {err}"
        );

        // DB unchanged: proposal still pending, BOTH items still pending.
        let (status, pending_items): (String, i64) = conn
            .query_row(
                "SELECT p.status,
                        (SELECT COUNT(*) FROM curated_proposal_items
                          WHERE proposal_id = p.id AND status = 'pending')
                 FROM curated_proposals p WHERE p.id = 'prop-subset'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "pending");
        assert_eq!(pending_items, 2);
    }

    /// #424 (spec §3.2): the resolution event must carry skipped-item
    /// IDENTITY — `skipped_item_ids` as `[{"id","reason"}]` objects — so
    /// harvest and human inspection can pair a flagged item to its recorded
    /// skip without re-deriving the class. Counts alone are not provenance.
    #[test]
    fn resolve_proposal_records_skipped_item_identity_on_the_event() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/identity.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        insert_test_proposal(
            &conn,
            "prop-skipid",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![
                // Anchored: real chunk id + its stored hash.
                NewProposalItem {
                    id: "item-a".into(),
                    item_type: "fact_add".into(),
                    target_id: None,
                    payload: serde_json::json!({
                        "body": "An anchored fact.",
                        "tags": [],
                        "confidence": "inferred"
                    }),
                    evidence: vec![StoredEvidenceChunk {
                        chunk_id: Some(chunk_id),
                        content_hash: content_hash.clone(),
                        quote: "evidence".into(),
                        start_line: Some(1),
                        end_line: Some(2),
                        source_kind: None,
                    }],
                },
                // Unanchored: dangling chunk id + unknown hash (same fixture
                // shape as phase2_resolve_rejects_unanchored_item_and_counts_skip).
                NewProposalItem {
                    id: "item-b".into(),
                    item_type: "fact_add".into(),
                    target_id: None,
                    payload: serde_json::json!({
                        "body": "A fact whose evidence anchors nothing.",
                        "tags": [],
                        "confidence": "inferred"
                    }),
                    evidence: vec![StoredEvidenceChunk {
                        chunk_id: Some(999_999),
                        content_hash: "nosuchhash".into(),
                        quote: "dangling".into(),
                        start_line: Some(1),
                        end_line: Some(2),
                        source_kind: None,
                    }],
                },
            ],
            doc_id,
        );

        let result = resolve_proposal(
            &mut conn,
            "prop-skipid",
            &[
                ItemDecision {
                    item_id: "item-a".into(),
                    decision: ItemDecisionKind::Accept,
                    edited_payload: None,
                },
                ItemDecision {
                    item_id: "item-b".into(),
                    decision: ItemDecisionKind::Accept,
                    edited_payload: None,
                },
            ],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();
        // One accepted item + one unanchored-skipped item = the partial
        // status (the skip counts as an item-level rejection, spec §3.2);
        // the resolution event still writes, carrying the skip identity.
        assert_eq!(result.proposal_status, "partial");
        assert_eq!(result.skipped_unanchored, 1);

        let skipped_raw: Option<String> = conn
            .query_row(
                "SELECT skipped_item_ids FROM llm_wiki_events
                  WHERE event_type = 'approved'
                  ORDER BY created_at DESC, rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let skipped_raw = skipped_raw.expect("the resolution event must carry skipped_item_ids");
        let skipped: serde_json::Value = serde_json::from_str(&skipped_raw).unwrap();
        assert_eq!(
            skipped,
            serde_json::json!([{ "id": "item-b", "reason": "unanchored" }]),
            "the event must name the skipped item with its reason class"
        );
    }

    /// Spec §3.2 writer contract: an entry whose evidence is deposit-origin is
    /// stamped with the configured deposit tier at write time. Before this,
    /// `wiki.deposit_default_tier` had no writer at all — every INSERT left
    /// `tier` NULL and the setting was inert until the offline backfill ran.
    #[test]
    fn deposit_origin_fact_add_is_stamped_with_the_configured_tier() {
        for configured in ["wisdom", "fact"] {
            let mut conn = open_in_memory().unwrap();
            // Absolute path — the shape the ingest walker actually writes.
            let doc_id = seed_document(
                &conn,
                "/Users/x/Vault/immutable-source-files/agents/deposit.md",
            );
            let chunk_id = seed_chunk(&conn, doc_id);
            seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
            insert_test_proposal(
                &conn,
                "prop-deposit",
                ProposalKind::UpdateEntity,
                Some("ent-1"),
                vec![fact_item("item-a", chunk_id, "A deposited note.")],
                doc_id,
            );

            resolve_proposal(
                &mut conn,
                "prop-deposit",
                &[ItemDecision {
                    item_id: "item-a".into(),
                    decision: ItemDecisionKind::Accept,
                    edited_payload: None,
                }],
                None,
                ResolveOptions {
                    auto_approve: false,
                    embed_profile: None,
                    deposit_default_tier: Some(configured.to_string()),
                    ..Default::default()
                },
            )
            .unwrap();

            let tier: Option<String> = conn
                .query_row("SELECT tier FROM llm_wiki_entries LIMIT 1", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(
                tier.as_deref(),
                Some(configured),
                "a deposit-origin entry must carry the configured tier"
            );
        }
    }

    /// The other half of the contract: provenance that is not certainly a
    /// deposit stays NULL rather than being guessed at.
    #[test]
    fn non_deposit_fact_add_stays_unclassified() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/Users/x/Vault/immutable-source-files/spec.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        insert_test_proposal(
            &conn,
            "prop-spec",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item("item-a", chunk_id, "A spec fact.")],
            doc_id,
        );

        resolve_proposal(
            &mut conn,
            "prop-spec",
            &[ItemDecision {
                item_id: "item-a".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                deposit_default_tier: Some("fact".to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        let tier: Option<String> = conn
            .query_row("SELECT tier FROM llm_wiki_entries LIMIT 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(tier, None, "non-deposit provenance must stay NULL");
    }

    /// A sibling directory sharing the deposit prefix must not be treated as a
    /// deposit — the separator is what makes the test a segment test.
    #[test]
    fn prefix_sibling_directory_is_not_deposit_origin() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(
            &conn,
            "/Users/x/Vault/immutable-source-files/agents-but-not-really/note.md",
        );
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        insert_test_proposal(
            &conn,
            "prop-sib",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item("item-a", chunk_id, "Not a deposit.")],
            doc_id,
        );

        resolve_proposal(
            &mut conn,
            "prop-sib",
            &[ItemDecision {
                item_id: "item-a".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                deposit_default_tier: Some("wisdom".to_string()),
                ..Default::default()
            },
        )
        .unwrap();

        let tier: Option<String> = conn
            .query_row("SELECT tier FROM llm_wiki_entries LIMIT 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(
            tier, None,
            "a prefix sibling must not classify as a deposit"
        );
    }

    #[test]
    fn edited_payload_wins_over_stored_payload() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        insert_test_proposal(
            &conn,
            "prop-edit",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item("item-a", chunk_id, "Original body.")],
            doc_id,
        );

        resolve_proposal(
            &mut conn,
            "prop-edit",
            &[ItemDecision {
                item_id: "item-a".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: Some(serde_json::json!({
                    "body": "Edited body.",
                    "tags": ["edited"],
                    "confidence": "certain"
                })),
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();

        let body: String = conn
            .query_row("SELECT body FROM llm_wiki_entries LIMIT 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(body, "Edited body.");
    }

    #[test]
    fn fact_update_succeeds_when_source_ref_is_null() {
        // Regression: imported facts can carry a NULL source_ref. The
        // row-mapping closure in commit_fact_update used to fail to
        // deserialize NULL into String before the update ran, so the
        // proposal resolution would error and the import + manual edit
        // couldn't be reconciled.
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);

        // Seed an entry whose source_ref is NULL (the path bundle_apply
        // can produce when a fact is imported without a `resource`).
        conn.execute(
            "INSERT INTO llm_wiki_entries
                (id, entity_id, title, body, tags, confidence, source_type,
                 source_ref, created_at, updated_at)
             VALUES ('fact-imported', 'ent-1', 'Original', 'Original body.',
                     '[]', 'inferred', 'librarian_inferred',
                     NULL, 100, 100)",
            [],
        )
        .unwrap();

        insert_test_proposal(
            &conn,
            "prop-null-ref",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![NewProposalItem {
                id: "item-update-null-ref".into(),
                item_type: "fact_update".into(),
                target_id: Some("fact-imported".into()),
                payload: serde_json::json!({
                    "body": "Edited body.",
                    "tags": [],
                    "confidence": "inferred",
                }),
                evidence: vec![StoredEvidenceChunk {
                    chunk_id: Some(chunk_id),
                    content_hash: String::new(),
                    quote: "x".into(),
                    start_line: Some(1),
                    end_line: Some(1),
                    source_kind: None,
                }],
            }],
            doc_id,
        );

        let result = resolve_proposal(
            &mut conn,
            "prop-null-ref",
            &[ItemDecision {
                item_id: "item-update-null-ref".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .expect("fact_update must succeed when source_ref is NULL");

        assert_eq!(result.proposal_status, "approved");
        // #346 W2: the edit is a new row (with its own token); the imported
        // row is retired with its body intact.
        let new_id = &result.committed[0].record_id;
        let (body, token): (String, String) = conn
            .query_row(
                "SELECT body, source_ref FROM llm_wiki_entries WHERE id = ?1",
                [new_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(body, "Edited body.");
        assert_eq!(token, librarian_source_ref_token(new_id));
        assert_eq!(link_row(&conn, "fact-imported").0, "Original body.");
        // The outbox UPDATE payload should carry the coalesced empty string
        // (not error) so downstream consumers can decode the row.
        let payload_source_ref: String = conn
            .query_row(
                "SELECT json_extract(payload, '$.source_ref')
                 FROM llm_wiki_outbox
                 WHERE record_id = 'fact-imported' AND operation = 'UPDATE'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(payload_source_ref, "");
    }

    #[test]
    fn summary_update_conflict_surfaces_for_manual_path() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let _chunk_id = seed_chunk(&conn, doc_id);

        conn.execute(
            "INSERT INTO curated_proposals (id, kind, entity_id, model, status, created_at)
             VALUES ('prop-conflict', 'update_entity', 'ent-1', 'test', 'pending', 100)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_items (id, proposal_id, item_type, payload, evidence)
             VALUES ('item-sum', 'prop-conflict', 'summary_update', '{\"summary\":\"New summary\"}', '[]')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role) VALUES ('prop-conflict', ?1, 'trigger')",
            [doc_id],
        )
        .unwrap();
        seed_entity(&conn, "ent-1", "Existing", "Old summary", 200);

        let result = resolve_proposal(
            &mut conn,
            "prop-conflict",
            &[ItemDecision {
                item_id: "item-sum".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();

        assert!(result.conflicts.contains(&"item-sum".to_string()));
        assert_eq!(result.proposal_status, "rejected");

        let summary: String = conn
            .query_row(
                "SELECT summary FROM curated_entities WHERE id = 'ent-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(summary, "Old summary");
    }

    /// Install an ontology manifest for `entity_id`. `edge_types` are given as
    /// `(type, source_type, target_type)` triples — the shape core-llm-wiki
    /// persists.
    fn seed_manifest(
        conn: &Connection,
        entity_id: &str,
        mode: &str,
        node_types: &[&str],
        edge_types: &[(&str, &str, &str)],
    ) {
        let nodes: Vec<serde_json::Value> = node_types
            .iter()
            .map(|t| serde_json::json!({ "type": t, "description": "" }))
            .collect();
        let edges: Vec<serde_json::Value> = edge_types
            .iter()
            .map(|(t, s, d)| {
                serde_json::json!({
                    "type": t, "source_type": s, "target_type": d, "description": ""
                })
            })
            .collect();
        let manifest = serde_json::json!({ "node_types": nodes, "edge_types": edges }).to_string();
        conn.execute(
            "INSERT INTO llm_wiki_entity_manifests (entity_id, mode, manifest_json, updated_at)
             VALUES (?1, ?2, ?3, 0)",
            params![entity_id, mode, manifest],
        )
        .unwrap();
    }

    /// Build a one-edge proposal between two existing facts.
    fn insert_edge_proposal(
        conn: &Connection,
        proposal_id: &str,
        entity_id: &str,
        edge_type: &str,
        target_fact_id: &str,
        doc_id: i64,
        chunk_id: i64,
    ) {
        insert_test_proposal(
            conn,
            proposal_id,
            ProposalKind::UpdateEntity,
            Some(entity_id),
            vec![NewProposalItem {
                id: "edge-1".into(),
                item_type: "edge_add".into(),
                target_id: None,
                payload: serde_json::json!({
                    "source": "self",
                    "target": { "existing_id": target_fact_id },
                    "edge_type": edge_type
                }),
                evidence: vec![StoredEvidenceChunk {
                    chunk_id: Some(chunk_id),
                    content_hash: String::new(),
                    quote: "x".into(),
                    start_line: Some(1),
                    end_line: Some(1),
                    source_kind: None,
                }],
            }],
            doc_id,
        );
    }

    fn accept_edge(conn: &mut Connection, proposal_id: &str) -> CommitResult {
        resolve_proposal(
            conn,
            proposal_id,
            &[ItemDecision {
                item_id: "edge-1".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap()
    }

    /// Scaffolding for the §2.3 gate tests: an entity with two facts that an
    /// edge can legitimately connect.
    fn seed_linkable_entity(conn: &Connection) -> (i64, i64) {
        let doc_id = seed_document(conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(conn, doc_id);
        seed_entity(conn, "ent-1", "Existing", "Summary", 100);
        for (id, title) in [("fact-src", "Existing"), ("fact-dst", "Target Fact")] {
            conn.execute(
                "INSERT INTO llm_wiki_entries
                    (id, entity_id, title, body, tags, confidence, source_type,
                     created_at, updated_at)
                 VALUES (?1, 'ent-1', ?2, 'body', '[]', 'inferred',
                         'librarian_inferred', 100, 100)",
                params![id, title],
            )
            .unwrap();
        }
        (doc_id, chunk_id)
    }

    /// Spec §2.3: in strict mode a manifest-defined `edge_type` writes.
    #[test]
    fn strict_mode_admits_a_manifest_defined_edge_type() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("supports", "thing", "thing")],
        );
        insert_edge_proposal(
            &conn, "prop-ok", "ent-1", "supports", "fact-dst", doc_id, chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-ok");

        assert!(
            result.dropped_edges.is_empty(),
            "a declared edge type must not be dropped"
        );
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_edges WHERE edge_type = 'supports'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    /// Spec §2.3: an off-manifest type is refused. It is dropped rather than
    /// raised — one hallucinated edge type must not discard a batch of good
    /// facts — and reported in `dropped_edges` so the drop is not silent.
    #[test]
    fn strict_mode_drops_an_edge_type_absent_from_the_manifest() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("supports", "thing", "thing")],
        );
        insert_edge_proposal(
            &conn,
            "prop-bad",
            "ent-1",
            "invented_by_the_llm",
            "fact-dst",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-bad");

        assert_eq!(result.dropped_edges, vec!["edge-1".to_string()]);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "an undeclared edge type must not be written");
    }

    /// Membership is case-insensitive, matching the engine's own
    /// `resolveEdgeDefinitions`. A guard stricter than the producer would
    /// reject types the librarian was told were legal.
    #[test]
    fn strict_mode_matches_edge_types_case_insensitively() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("supports", "thing", "thing")],
        );
        insert_edge_proposal(
            &conn,
            "prop-case",
            "ent-1",
            "SUPPORTS",
            "fact-dst",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-case");
        assert!(
            result.dropped_edges.is_empty(),
            "casing must not decide legality"
        );
    }

    /// Issue #189: the gate is case-insensitive by design, but the ROW must
    /// carry the manifest's canonical spelling. Before this, `dependson`
    /// passed the gate and was written verbatim, producing a case-variant
    /// duplicate under `UNIQUE(entity_id, source_id, target_id, edge_type)`.
    #[test]
    fn strict_mode_writes_the_manifest_canonical_spelling() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("dependsOn", "thing", "thing")],
        );
        insert_edge_proposal(
            &conn,
            "prop-case",
            "ent-1",
            "dependson",
            "fact-dst",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-case");

        assert!(
            result.dropped_edges.is_empty(),
            "casing must not decide legality"
        );
        let stored: String = conn
            .query_row("SELECT edge_type FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            stored, "dependsOn",
            "the stored type must be the manifest's canonical spelling, not the candidate's"
        );
    }

    /// The exact-case candidate is already canonical and must pass through
    /// byte-identical — canonicalization must not normalize casing on its own
    /// authority, only to the manifest's declared spelling.
    #[test]
    fn strict_mode_leaves_an_already_canonical_type_unchanged() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("dependsOn", "thing", "thing")],
        );
        insert_edge_proposal(
            &conn,
            "prop-exact",
            "ent-1",
            "dependsOn",
            "fact-dst",
            doc_id,
            chunk_id,
        );

        accept_edge(&mut conn, "prop-exact");

        let stored: String = conn
            .query_row("SELECT edge_type FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(stored, "dependsOn");
    }

    /// An ungated brain has no vocabulary to canonicalize against, so the
    /// candidate is written exactly as proposed. Spec §2.2: inventing a
    /// casing rule for brains that opted out of the ontology would silently
    /// rewrite user data. This is a deliberate limit, not an oversight.
    #[test]
    fn ungated_mode_writes_the_candidate_spelling_verbatim() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        // Both lookups the resolver makes see a non-strict mode, so the gate
        // is genuinely off rather than accidentally empty.
        seed_manifest(&conn, "ent-1", "off", &[], &[]);
        seed_manifest(&conn, "tier_fact", "off", &[], &[]);
        insert_edge_proposal(
            &conn,
            "prop-free",
            "ent-1",
            "dependson",
            "fact-dst",
            doc_id,
            chunk_id,
        );

        accept_edge(&mut conn, "prop-free");

        let stored: String = conn
            .query_row("SELECT edge_type FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(stored, "dependson", "ungated writes are verbatim");
    }

    /// Issue #189: the Sep 6 librarian run wrote three `supersedes` edges
    /// between DISTINCT `ent_*` rows that share the name "Curated Thoughts"
    /// — dedupe artifacts with no semantic value. The writer must not encode
    /// entity duplication as graph edges; resolving the duplication is the
    /// entity-merge pass's job.
    #[test]
    fn same_name_curated_endpoints_are_dropped() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        // A second curated entity sharing `ent-1`'s name ("Existing").
        seed_entity(&conn, "ent-dupe", "Existing", "Duplicate summary", 100);
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("supersedes", "thing", "thing")],
        );
        insert_edge_proposal(
            &conn,
            "prop-dupe",
            "ent-1",
            "supersedes",
            "ent-dupe",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-dupe");

        assert_eq!(
            result.dropped_edges,
            vec!["edge-1".to_string()],
            "a same-name pair must be dropped AND reported, not silently skipped"
        );
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    /// A tombstoned same-name endpoint is dropped and reported, not written.
    ///
    /// Two independent gates now reach this verdict, and the assertions below
    /// cannot tell them apart: `resolve_edge_ref`'s endpoint-liveness check
    /// refuses the tombstoned endpoint first, and if it ever stopped doing so
    /// the #189 same-name guard would catch the pair — which is why
    /// `curated_entity_names` keeps reading tombstones. The behaviour under
    /// test is the outcome, and the outcome must hold either way.
    #[test]
    fn same_name_guard_sees_tombstoned_endpoints() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_entity(&conn, "ent-dupe", "Existing", "Duplicate summary", 100);
        conn.execute(
            "UPDATE curated_entities SET deleted_at = 1234 WHERE id = 'ent-dupe'",
            [],
        )
        .unwrap();
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("supersedes", "thing", "thing")],
        );
        insert_edge_proposal(
            &conn,
            "prop-tomb",
            "ent-1",
            "supersedes",
            "ent-dupe",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-tomb");

        assert_eq!(
            result.dropped_edges,
            vec!["edge-1".to_string()],
            "a same-name pair must be dropped even when one half is tombstoned"
        );
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    /// A dead `existing_id` endpoint must never be written.
    ///
    /// `edge_purge` retains a **half-live** edge on purpose (module docs), so
    /// an edge minted against a dead endpoint whose partner is alive is never
    /// collected by any later cascade — it dangles for the life of the graph.
    /// The okf-backend-migration design states the contract directly: "an
    /// unresolved ref auto-rejects that item with a recorded reason — a
    /// dangling id is never written."
    ///
    /// The endpoint here is named differently from `ent-1` so the #189
    /// same-name guard cannot be what drops it: only the endpoint-liveness
    /// check can.
    #[test]
    fn edge_add_drops_tombstoned_curated_endpoint() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_entity(&conn, "ent-gone", "Retired Concept", "Summary", 100);
        conn.execute(
            "UPDATE curated_entities SET deleted_at = 1234 WHERE id = 'ent-gone'",
            [],
        )
        .unwrap();
        insert_edge_proposal(
            &conn,
            "prop-dead",
            "ent-1",
            "supersedes",
            "ent-gone",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-dead");

        assert_eq!(
            result.dropped_edges,
            vec!["edge-1".to_string()],
            "a tombstoned endpoint must be dropped AND reported"
        );
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    /// A soft-deleted `llm_wiki_entries` endpoint is dead for the same reason
    /// a tombstoned curated entity is — and this one has no `curated_entities`
    /// row at all, so the same-name guard provably cannot see it.
    #[test]
    fn edge_add_drops_soft_deleted_entry_endpoint() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at = 1234 WHERE id = 'fact-dst'",
            [],
        )
        .unwrap();
        insert_edge_proposal(
            &conn,
            "prop-soft",
            "ent-1",
            "supersedes",
            "fact-dst",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-soft");

        assert_eq!(result.dropped_edges, vec!["edge-1".to_string()]);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    /// An `existing_id` that names no row in any of the three endpoint tables
    /// is a hallucinated id. The `new_name` branch of `resolve_edge_ref`
    /// already refuses one; `existing_id` must too.
    #[test]
    fn edge_add_drops_unknown_existing_id_endpoint() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        insert_edge_proposal(
            &conn,
            "prop-ghost",
            "ent-1",
            "supersedes",
            "ent-nowhere",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-ghost");

        assert_eq!(result.dropped_edges, vec!["edge-1".to_string()]);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    /// `"self"` is not automatically live. A proposal raised while its entity
    /// was healthy, then resolved after the entity was soft-deleted, resolves
    /// `"self"` to a tombstone — and paired with the live `fact-dst` target
    /// that is a half-live edge `purge_dead_edges` would never collect.
    #[test]
    fn edge_add_drops_self_endpoint_of_soft_deleted_entity() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        insert_edge_proposal(
            &conn,
            "prop-dead-self",
            "ent-1",
            "supersedes",
            "fact-dst",
            doc_id,
            chunk_id,
        );
        // The entity dies between the proposal being raised and resolved. The
        // target stays live, so nothing else would refuse this edge.
        conn.execute(
            "UPDATE curated_entities SET deleted_at = 1234 WHERE id = 'ent-1'",
            [],
        )
        .unwrap();

        let result = accept_edge(&mut conn, "prop-dead-self");

        assert_eq!(
            result.dropped_edges,
            vec!["edge-1".to_string()],
            "a dead `self` endpoint must be dropped and reported"
        );
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "no half-live edge may be written");
    }

    /// The third endpoint home needs the tombstone case too, not just the
    /// live one. `edge_add_admits_live_task_endpoint` below keeps passing if
    /// the `llm_wiki_tasks` branch of `endpoint_is_live` is dropped entirely
    /// (a live task is still live via no branch at all only if the OR chain
    /// still names it) — but nothing would catch a refactor that narrows the
    /// chain to two tables and lets a *tombstoned* task mint the very edge
    /// #189/#191 set out to refuse.
    #[test]
    fn edge_add_drops_tombstoned_task_endpoint() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        conn.execute(
            "INSERT INTO llm_wiki_tasks (
                id, entity_id, description, status, priority,
                created_at, updated_at, resolved_at, deleted_at
             ) VALUES ('task-dead', 'ent-1', 'Ship it', 'pending', 0, 100, 100, NULL, 1234)",
            [],
        )
        .unwrap();
        insert_edge_proposal(
            &conn,
            "prop-task-dead",
            "ent-1",
            "blocks",
            "task-dead",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-task-dead");

        assert_eq!(result.dropped_edges, vec!["edge-1".to_string()]);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    /// The liveness check spans all three endpoint homes, so a live
    /// `llm_wiki_tasks` endpoint must still write. Guards the fix against
    /// over-restricting to `llm_wiki_entries` + `curated_entities`.
    #[test]
    fn edge_add_admits_live_task_endpoint() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        conn.execute(
            "INSERT INTO llm_wiki_tasks (
                id, entity_id, description, status, priority,
                created_at, updated_at, resolved_at, deleted_at
             ) VALUES ('task-live', 'ent-1', 'Ship it', 'pending', 0, 100, 100, NULL, NULL)",
            [],
        )
        .unwrap();
        insert_edge_proposal(
            &conn,
            "prop-task",
            "ent-1",
            "blocks",
            "task-live",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-task");

        assert!(
            result.dropped_edges.is_empty(),
            "a live task endpoint must not be dropped"
        );
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_edges WHERE target_id = 'task-live'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    /// A true self-edge is the degenerate case of the same-name pair and is
    /// caught by the same comparison.
    #[test]
    fn self_referential_curated_edge_is_dropped() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("supersedes", "thing", "thing")],
        );
        insert_edge_proposal(
            &conn,
            "prop-self",
            "ent-1",
            "supersedes",
            "ent-1",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-self");

        assert_eq!(result.dropped_edges, vec!["edge-1".to_string()]);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    /// Control: distinct curated entities with distinct names still write.
    #[test]
    fn distinct_name_curated_endpoints_still_write() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_entity(&conn, "ent-other", "Something Else", "Other summary", 100);
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("supersedes", "thing", "thing")],
        );
        insert_edge_proposal(
            &conn,
            "prop-ok",
            "ent-1",
            "supersedes",
            "ent-other",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-ok");

        assert!(result.dropped_edges.is_empty());
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    /// The guard reads `curated_entities` only. An entry endpoint has no row
    /// there, so no comparison is made and the edge writes — the existing
    /// entity→fact edges every other test in this module relies on must not
    /// regress.
    #[test]
    fn entry_endpoints_are_not_name_guarded() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("supports", "thing", "thing")],
        );
        // `fact-src` is an `llm_wiki_entries` row whose title is "Existing" —
        // the same name as curated entity `ent-1`, which is the edge source.
        insert_edge_proposal(
            &conn,
            "prop-entry",
            "ent-1",
            "supports",
            "fact-src",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-entry");

        assert!(
            result.dropped_edges.is_empty(),
            "a name collision across spaces must not trip the guard"
        );
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    /// Issue #191: `llm_wiki_edges.created_at` is milliseconds. The commit
    /// path wrote `now_secs`, so time-windowed tooling assuming ms silently
    /// missed every recent edge — the Sep 6 run's 11 edges read as "0 new".
    #[test]
    fn committed_edge_created_at_is_milliseconds() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("supports", "thing", "thing")],
        );
        insert_edge_proposal(
            &conn, "prop-ms", "ent-1", "supports", "fact-dst", doc_id, chunk_id,
        );

        accept_edge(&mut conn, "prop-ms");

        let created_at: i64 = conn
            .query_row("SELECT created_at FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert!(
            created_at >= crate::db::schema::SEC_VS_MS_THRESHOLD,
            "edge created_at must be epoch ms, got {created_at}"
        );
    }

    /// Non-strict modes admit any edge type: `emergent` grows its vocabulary
    /// from the corpus, and `off` has none to enforce. The fixture seeds
    /// both `ent-1` AND `tier_fact` with the same non-strict mode so the
    /// gate is actually exercised through every code path the resolver
    /// would reach — without a `tier_fact` row the gate passes only because
    /// the partition fallback is empty, not because the modes are honored.
    #[test]
    fn non_strict_modes_do_not_gate_edge_types() {
        for mode in ["emergent", "off"] {
            let mut conn = open_in_memory().unwrap();
            let (doc_id, chunk_id) = seed_linkable_entity(&conn);
            // Both lookups in `resolve_strict_edge_vocabulary` see the same
            // non-strict mode, so the test really pins mode behavior.
            seed_manifest(
                &conn,
                "ent-1",
                mode,
                &["thing"],
                &[("supports", "thing", "thing")],
            );
            seed_manifest(
                &conn,
                "tier_fact",
                mode,
                &["thing"],
                &[("supports", "thing", "thing")],
            );
            insert_edge_proposal(
                &conn,
                "prop-loose",
                "ent-1",
                "anything_goes",
                "fact-dst",
                doc_id,
                chunk_id,
            );

            let result = accept_edge(&mut conn, "prop-loose");
            assert!(
                result.dropped_edges.is_empty(),
                "mode {mode} must not gate edge types"
            );
        }
    }

    /// A brain with no manifest at all is ungated — the overwhelmingly common
    /// case, and the one PR #78's graceful-degradation contract covers.
    #[test]
    fn a_brain_with_no_manifest_is_not_gated() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        insert_edge_proposal(
            &conn,
            "prop-none",
            "ent-1",
            "whatever",
            "fact-dst",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-none");
        assert!(result.dropped_edges.is_empty());
    }

    /// Strict mode with an empty edge vocabulary does not gate. A gate needs a
    /// vocabulary to be a gate, and this state is far more likely a
    /// half-finished seed than a deliberate "no edges permitted" policy —
    /// dropping every edge of every proposal would be severe and hard to
    /// diagnose. Deliberately the most permissive reading of an ambiguous
    /// state; pinned so flipping it is a conscious decision.
    #[test]
    fn strict_mode_with_no_declared_edge_types_does_not_gate() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_manifest(&conn, "ent-1", "strict", &["thing"], &[]);
        insert_edge_proposal(
            &conn,
            "prop-empty",
            "ent-1",
            "anything",
            "fact-dst",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-empty");
        assert!(result.dropped_edges.is_empty());
    }

    /// Writes stay non-retroactive (the gate never rewrites history): a row
    /// written before the manifest existed stays in `llm_wiki_edges`. Reads,
    /// on the other hand, now intersect against the manifest vocabulary
    /// (Gap B fix, spec §1.1 / PR 1 of #158): traversal must not surface the
    /// off-manifest row as a first-class neighbour, even though the row
    /// itself is grandfathered at the storage layer.
    #[test]
    fn strict_mode_grandfathers_edges_written_before_the_manifest() {
        let conn = open_in_memory().unwrap();
        seed_linkable_entity(&conn);
        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge_old', 'ent-1', 'fact-src', 'fact-dst', 'legacy_type', 1757000000000)",
            [],
        )
        .unwrap();
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("supports", "thing", "thing")],
        );

        // Storage is grandfathered: the row is still in the table.
        let stored: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_edges WHERE id = 'edge_old'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            stored, 1,
            "a row written before the manifest stays in the table"
        );

        // Reads are filtered: the off-manifest edge is not surfaced as a
        // first-class neighbour.
        let walked = crate::wiki_graph::wiki_traverse_graph(
            &conn,
            Some("ent-1"),
            "fact-src",
            2,
            crate::wiki_graph::TraverseDirection::Both,
            &[],
        )
        .unwrap();
        assert!(
            walked.edges.is_empty(),
            "an off-manifest edge must not surface in traversal, got: {walked:?}"
        );
    }

    /// Regression: the curated-id lookup misses on production data because
    /// manifests are seeded against partitions (`tier_fact`, …), not curated
    /// entity ids. The resolver must therefore fall back to the partition and
    /// still apply the strict gate. With the bug present the first `Ok(_)`
    /// returned `None` and the gate never ran — every off-manifest edge on a
    /// real proposal slipped through.
    ///
    /// Two assertions, in two fresh connections: the gate must (a) drop an
    /// off-manifest edge type and (b) admit a manifest-defined one, both when
    /// the manifest is seeded at `tier_fact` (not at the curated id).
    #[test]
    fn strict_mode_falls_back_to_tier_fact_and_drops_off_manifest_edge() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        // Seed the strict manifest at the partition, NOT at the curated id.
        seed_manifest(
            &conn,
            "tier_fact",
            "strict",
            &["thing"],
            &[("supports", "thing", "thing")],
        );
        // entity_id is "ent-1" (curated, no manifest seeded here) — the
        // first lookup misses and exercises the partition fallback.
        insert_edge_proposal(
            &conn,
            "prop-curated-bad",
            "ent-1",
            "invented_by_the_llm",
            "fact-dst",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-curated-bad");

        assert_eq!(
            result.dropped_edges,
            vec!["edge-1".to_string()],
            "a curated-id proposal whose partition manifest is strict must still drop \
             an off-manifest edge type; the partition fallback must fire when the \
             curated-id lookup misses"
        );
    }

    #[test]
    fn strict_mode_falls_back_to_tier_fact_and_admits_manifest_defined_edge() {
        let mut conn = open_in_memory().unwrap();
        let (doc_id, chunk_id) = seed_linkable_entity(&conn);
        seed_manifest(
            &conn,
            "tier_fact",
            "strict",
            &["thing"],
            &[("supports", "thing", "thing")],
        );
        insert_edge_proposal(
            &conn,
            "prop-curated-ok",
            "ent-1",
            "supports",
            "fact-dst",
            doc_id,
            chunk_id,
        );

        let result = accept_edge(&mut conn, "prop-curated-ok");

        assert!(
            result.dropped_edges.is_empty(),
            "a declared edge type must not be dropped via the partition fallback"
        );
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_edges WHERE edge_type = 'supports' \
                 AND entity_id = 'ent-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count, 1,
            "a partition-gated edge must land in llm_wiki_edges"
        );
    }

    /// `curated_relationships` is the AST symbol-linker graph, written
    /// mechanically from code with structural rel_types. It is explicitly out
    /// of scope for the manifest gate (§2.3) — gating it would break code
    /// indexing on every strict brain.
    #[test]
    fn curated_relationships_writes_are_unaffected_by_strict_mode() {
        let conn = open_in_memory().unwrap();
        let (doc_id, _) = seed_linkable_entity(&conn);
        seed_manifest(
            &conn,
            "ent-1",
            "strict",
            &["thing"],
            &[("supports", "thing", "thing")],
        );
        let a = seed_chunk(&conn, doc_id);
        let b = seed_chunk(&conn, doc_id);

        conn.execute(
            "INSERT INTO curated_relationships (from_id, to_id, rel_type, symbol, entity_id)
             VALUES (?1, ?2, 'CALLS', 'my_fn', 'ent-1')",
            params![a, b],
        )
        .expect("the AST linker graph is not gated by the ontology manifest");

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM curated_relationships WHERE rel_type = 'CALLS'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn edge_new_name_unresolved_is_dropped() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);

        insert_test_proposal(
            &conn,
            "prop-edge",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![NewProposalItem {
                id: "edge-1".into(),
                item_type: "edge_add".into(),
                target_id: None,
                payload: serde_json::json!({
                    "source": "self",
                    "target": { "new_name": "Missing Entity" },
                    "edge_type": "related_to"
                }),
                evidence: vec![StoredEvidenceChunk {
                    chunk_id: Some(chunk_id),
                    content_hash: String::new(),
                    quote: "x".into(),
                    start_line: Some(1),
                    end_line: Some(1),
                    source_kind: None,
                }],
            }],
            doc_id,
        );

        let result = resolve_proposal(
            &mut conn,
            "prop-edge",
            &[ItemDecision {
                item_id: "edge-1".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(result.dropped_edges, vec!["edge-1".to_string()]);
        let edge_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(edge_count, 0);
    }

    #[test]
    fn edge_insert_or_ignore_dedupes() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        seed_entity(&conn, "ent-2", "Other", "Summary", 100);

        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge-existing', 'ent-1', 'ent-1', 'ent-2', 'related_to', 1757000000000)",
            [],
        )
        .unwrap();

        insert_test_proposal(
            &conn,
            "prop-dedupe",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![NewProposalItem {
                id: "edge-dup".into(),
                item_type: "edge_add".into(),
                target_id: None,
                payload: serde_json::json!({
                    "source": { "existing_id": "ent-1" },
                    "target": { "existing_id": "ent-2" },
                    "edge_type": "related_to"
                }),
                evidence: vec![StoredEvidenceChunk {
                    chunk_id: Some(chunk_id),
                    content_hash: String::new(),
                    quote: "x".into(),
                    start_line: Some(1),
                    end_line: Some(1),
                    source_kind: None,
                }],
            }],
            doc_id,
        );

        let result = resolve_proposal(
            &mut conn,
            "prop-dedupe",
            &[ItemDecision {
                item_id: "edge-dup".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();

        assert!(result.committed.is_empty());
        let edge_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(edge_count, 1);
    }

    #[test]
    fn failed_commit_leaves_no_outbox_rows() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);

        insert_test_proposal(
            &conn,
            "prop-fail",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![NewProposalItem {
                id: "bad-update".into(),
                item_type: "fact_update".into(),
                target_id: Some("missing-fact".into()),
                payload: serde_json::json!({ "body": "nope", "tags": [], "confidence": "inferred" }),
                evidence: vec![StoredEvidenceChunk {
                    chunk_id: Some(chunk_id),
                    content_hash: String::new(),
                    quote: "x".into(),
                    start_line: Some(1),
                    end_line: Some(1),
                    source_kind: None,
                }],
            }],
            doc_id,
        );

        let err = resolve_proposal(
            &mut conn,
            "prop-fail",
            &[ItemDecision {
                item_id: "bad-update".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("not found"));

        let outbox_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_outbox", [], |r| r.get(0))
            .unwrap();
        assert_eq!(outbox_count, 0);

        let status: String = conn
            .query_row(
                "SELECT status FROM curated_proposals WHERE id = 'prop-fail'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(status, "pending");
    }

    #[test]
    fn resolution_events_use_approved_rejected_types() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/notes.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);

        // Approve a proposal (NewEntity)
        insert_test_proposal(
            &conn,
            "prop-approve",
            ProposalKind::NewEntity,
            None,
            vec![fact_item("item-approve", chunk_id, "Approved fact.")],
            doc_id,
        );
        resolve_proposal(
            &mut conn,
            "prop-approve",
            &[ItemDecision {
                item_id: "item-approve".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();

        // Reject a proposal (UpdateEntity with existing entity so the resolve path reaches write_resolution_event)
        seed_entity(&conn, "ent-1", "Project X", "Summary", 100);
        insert_test_proposal(
            &conn,
            "prop-reject",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item("item-reject", chunk_id, "Rejected fact.")],
            doc_id,
        );
        resolve_proposal(
            &mut conn,
            "prop-reject",
            &[ItemDecision {
                item_id: "item-reject".into(),
                decision: ItemDecisionKind::Reject,
                edited_payload: None,
            }],
            Some("not relevant"),
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();

        let approved_type: String = conn
            .query_row(
                "SELECT event_type FROM llm_wiki_events WHERE summary LIKE 'Approved%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(approved_type, "approved");

        let rejected_type: String = conn
            .query_row(
                "SELECT event_type FROM llm_wiki_events WHERE event_type = 'rejected'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rejected_type, "rejected");
    }

    #[test]
    fn resolve_proposal_writes_content_hash_in_evidence_row() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/note.pdf");
        // Pre-seed a chunk with a real content_hash; the commit must
        // look this up and write it into the source_ref JSON.
        let chunk_id = seed_chunk(&conn, doc_id);
        let hash =
            crate::db::chunk_hash::compute_chunk_hash("quoted", "/vault/documents/note.pdf", 0);
        conn.execute(
            "UPDATE chunks SET content_hash = ?1 WHERE id = ?2",
            params![hash, chunk_id],
        )
        .unwrap();

        insert_test_proposal(
            &conn,
            "prop-hash",
            ProposalKind::NewEntity,
            None,
            vec![NewProposalItem {
                id: "item-h".into(),
                item_type: "fact_add".into(),
                target_id: None,
                payload: serde_json::json!({ "body": "Hashed fact.", "tags": [], "confidence": "inferred" }),
                evidence: vec![StoredEvidenceChunk {
                    chunk_id: Some(chunk_id),
                    content_hash: String::new(), // commit must look up the real hash
                    quote: "quoted".into(),
                    start_line: Some(1),
                    end_line: Some(2),
                    source_kind: None,
                }],
            }],
            doc_id,
        );

        resolve_proposal(
            &mut conn,
            "prop-hash",
            &[ItemDecision {
                item_id: "item-h".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();

        // Since #186, `source_ref` carries only the librarian token; the
        // evidence JSON (with the resolved content_hash) lives in
        // `librarian_evidence`, written in the same transaction.
        let entry_id: String = conn
            .query_row(
                "SELECT id FROM llm_wiki_entries ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let source_ref: String = conn
            .query_row(
                "SELECT source_ref FROM llm_wiki_entries WHERE id = ?1",
                [&entry_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(source_ref, librarian_source_ref_token(&entry_id));

        let stored = evidence_json_for_entry(&conn, &entry_id)
            .unwrap()
            .expect("evidence row must exist");
        let parsed: serde_json::Value = serde_json::from_str(&stored).unwrap();
        let evidence = parsed.get("evidence").unwrap().as_array().unwrap();
        let entry = evidence[0].as_object().unwrap();
        assert_eq!(
            entry.get("content_hash").and_then(|v| v.as_str()).unwrap(),
            hash,
            "commit must populate content_hash from the chunk row"
        );
    }

    fn resolve_fact(conn: &mut Connection, prop_id: &str, item_id: &str) -> CommitResult {
        resolve_proposal(
            conn,
            prop_id,
            &[ItemDecision {
                item_id: item_id.into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            }],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn fact_add_identical_body_dedupes() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);

        insert_test_proposal(
            &conn,
            "prop-f1",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item("fact-1", chunk_id, "Rust is a systems language.")],
            doc_id,
        );

        // Separate trigger doc so the second proposal is not auto-superseded.
        let doc2 = seed_document(&conn, "/vault/documents/b.pdf");
        let chunk2 = seed_chunk(&conn, doc2);
        insert_test_proposal(
            &conn,
            "prop-f2",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item("fact-dup", chunk2, "Rust is a systems language.")],
            doc2,
        );

        resolve_fact(&mut conn, "prop-f1", "fact-1");
        let result = resolve_fact(&mut conn, "prop-f2", "fact-dup");

        assert!(result.committed.is_empty(), "duplicate must not commit");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "exactly one stored fact");
        let status: String = conn
            .query_row(
                "SELECT status FROM curated_proposal_items WHERE id = 'fact-dup'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(status, "rejected", "duplicate item recorded as skipped");
    }

    #[test]
    fn fact_add_whitespace_varied_duplicate_dedupes() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);

        insert_test_proposal(
            &conn,
            "prop-f1",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item(
                "fact-1",
                chunk_id,
                "Rust is  a  systems\tlanguage.",
            )],
            doc_id,
        );

        // Separate trigger doc so the second proposal is not auto-superseded.
        let doc2 = seed_document(&conn, "/vault/documents/b.pdf");
        let chunk2 = seed_chunk(&conn, doc2);
        insert_test_proposal(
            &conn,
            "prop-f2",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item(
                "fact-ws",
                chunk2,
                "  Rust   is a systems\nlanguage.  ",
            )],
            doc2,
        );

        resolve_fact(&mut conn, "prop-f1", "fact-1");
        let result = resolve_fact(&mut conn, "prop-f2", "fact-ws");

        assert!(result.committed.is_empty());
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    /// R2.7.5: a merge moves no facts, so a pre-merge fact stays keyed to
    /// the loser. Re-adding the same body on the SURVIVOR must dedupe
    /// against the whole redirect cluster, not mint a duplicate.
    #[test]
    fn fact_add_dedupes_against_merged_loser_facts() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-surv", "Rust", "Summary", 100);
        seed_entity(&conn, "ent-lose", "Rust", "Summary", 100);
        insert_test_proposal(
            &conn,
            "prop-f1",
            ProposalKind::UpdateEntity,
            Some("ent-lose"),
            vec![fact_item("fact-1", chunk_id, "Rust is a systems language.")],
            doc_id,
        );
        resolve_fact(&mut conn, "prop-f1", "fact-1");
        conn.execute(
            "INSERT INTO entity_redirects (entity_id, merged_into, created_at)
             VALUES ('ent-lose', 'ent-surv', 1)",
            [],
        )
        .unwrap();

        let doc2 = seed_document(&conn, "/vault/documents/b.pdf");
        let chunk2 = seed_chunk(&conn, doc2);
        insert_test_proposal(
            &conn,
            "prop-f2",
            ProposalKind::UpdateEntity,
            Some("ent-surv"),
            vec![fact_item("fact-2", chunk2, "Rust is a  systems language.")],
            doc2,
        );
        let result = resolve_fact(&mut conn, "prop-f2", "fact-2");
        assert!(result.committed.is_empty(), "{:?}", result.committed);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn fact_add_different_body_still_commits() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);

        insert_test_proposal(
            &conn,
            "prop-f1",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item("fact-1", chunk_id, "Rust is a systems language.")],
            doc_id,
        );

        // Separate trigger doc so the second proposal is not auto-superseded.
        let doc2 = seed_document(&conn, "/vault/documents/b.pdf");
        let chunk2 = seed_chunk(&conn, doc2);
        insert_test_proposal(
            &conn,
            "prop-f2",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item(
                "fact-new",
                chunk2,
                "Rust has no garbage collector.",
            )],
            doc2,
        );

        resolve_fact(&mut conn, "prop-f1", "fact-1");
        let result = resolve_fact(&mut conn, "prop-f2", "fact-new");

        assert_eq!(result.committed.len(), 1);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 2);
    }

    #[test]
    fn fact_add_dedupe_scoped_per_entity() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
        seed_entity(&conn, "ent-2", "Other", "Summary", 100);

        insert_test_proposal(
            &conn,
            "prop-f1",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item("fact-1", chunk_id, "Rust is a systems language.")],
            doc_id,
        );
        // Same normalized body, different entity — must NOT be treated as duplicate.
        insert_test_proposal(
            &conn,
            "prop-f2",
            ProposalKind::UpdateEntity,
            Some("ent-2"),
            vec![fact_item("fact-x", chunk_id, "Rust is a systems language.")],
            doc_id,
        );

        resolve_fact(&mut conn, "prop-f1", "fact-1");
        let result = resolve_fact(&mut conn, "prop-f2", "fact-x");

        assert_eq!(result.committed.len(), 1);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 2);
    }

    #[test]
    fn fact_add_all_duplicates_includes_count_in_rejected_event() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);

        // Seed an existing fact so the second proposal's items dedupe.
        insert_test_proposal(
            &conn,
            "prop-original",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item(
                "fact-original",
                chunk_id,
                "Rust is a systems language.",
            )],
            doc_id,
        );
        resolve_fact(&mut conn, "prop-original", "fact-original");

        // New proposal with ONLY duplicate fact_add items (different trigger doc
        // so it isn't auto-superseded).
        let doc2 = seed_document(&conn, "/vault/documents/b.pdf");
        let chunk2 = seed_chunk(&conn, doc2);
        insert_test_proposal(
            &conn,
            "prop-dup",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![
                fact_item("fact-d1", chunk2, "Rust is a systems language."),
                fact_item("fact-d2", chunk2, "Rust is a systems language."),
            ],
            doc2,
        );

        let result = resolve_proposal(
            &mut conn,
            "prop-dup",
            &[
                ItemDecision {
                    item_id: "fact-d1".into(),
                    decision: ItemDecisionKind::Accept,
                    edited_payload: None,
                },
                ItemDecision {
                    item_id: "fact-d2".into(),
                    decision: ItemDecisionKind::Accept,
                    edited_payload: None,
                },
            ],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();

        assert_eq!(result.proposal_status, "rejected");
        assert_eq!(result.committed.len(), 0);

        // The resolution event for prop-dup must surface the duplicate count
        // so reviewers can see *why* every item was rejected. Filter by
        // event_type rather than relying on `ORDER BY created_at DESC LIMIT 1`,
        // because back-to-back resolve_proposal calls can produce identical
        // millisecond timestamps and SQLite's order is then unspecified —
        // returning whichever row the storage layer chose first.
        let (event_type, event_summary): (String, String) = conn
            .query_row(
                "SELECT event_type, summary FROM llm_wiki_events
                 WHERE event_type = 'rejected'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(event_type, "rejected");
        assert!(
            event_summary.contains("2 duplicate fact(s) skipped"),
            "rejected event summary must include duplicate count, got: {event_summary}"
        );
    }

    /// T1.5-r1 MINOR: the duplicate skip-identity path — `skipped_item_ids`
    /// must carry `{"id","reason":"duplicate"}` objects, mirroring the
    /// unanchored-path identity test. Counts alone are not provenance
    /// (spec §3.2); both skip classes record identity.
    #[test]
    fn resolve_proposal_records_duplicate_skip_identity_on_the_event() {
        let mut conn = open_in_memory().unwrap();
        let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = seed_chunk(&conn, doc_id);
        seed_entity(&conn, "ent-1", "Existing", "Summary", 100);

        // Seed an existing fact so the second proposal's items dedupe
        // (same fixture shape as fact_add_all_duplicates_includes_count_in_rejected_event).
        insert_test_proposal(
            &conn,
            "prop-dup-id",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![fact_item(
                "fact-original",
                chunk_id,
                "Rust is a systems language.",
            )],
            doc_id,
        );
        resolve_fact(&mut conn, "prop-dup-id", "fact-original");

        let doc2 = seed_document(&conn, "/vault/documents/b.pdf");
        let chunk2 = seed_chunk(&conn, doc2);
        insert_test_proposal(
            &conn,
            "prop-dup-id-2",
            ProposalKind::UpdateEntity,
            Some("ent-1"),
            vec![
                fact_item("fact-d1", chunk2, "Rust is a systems language."),
                fact_item("fact-d2", chunk2, "Rust is a systems language."),
            ],
            doc2,
        );

        let result = resolve_proposal(
            &mut conn,
            "prop-dup-id-2",
            &[
                ItemDecision {
                    item_id: "fact-d1".into(),
                    decision: ItemDecisionKind::Accept,
                    edited_payload: None,
                },
                ItemDecision {
                    item_id: "fact-d2".into(),
                    decision: ItemDecisionKind::Accept,
                    edited_payload: None,
                },
            ],
            None,
            ResolveOptions {
                auto_approve: false,
                embed_profile: None,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(result.proposal_status, "rejected");
        assert_eq!(result.committed.len(), 0);

        let skipped_raw: Option<String> = conn
            .query_row(
                "SELECT skipped_item_ids FROM llm_wiki_events
                  WHERE event_type = 'rejected'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let skipped_raw = skipped_raw.expect("the rejected event must carry skipped_item_ids");
        let skipped: serde_json::Value = serde_json::from_str(&skipped_raw).unwrap();
        assert_eq!(
            skipped,
            serde_json::json!([
                { "id": "fact-d1", "reason": "duplicate" },
                { "id": "fact-d2", "reason": "duplicate" }
            ]),
            "the event must name every duplicate-skipped item with its reason class"
        );
    }

    #[test]
    fn fact_add_stores_an_embedding_when_a_profile_is_configured() {
        temp_env::with_vars([("CURATED_EMBED_STUB", Some("constant8"))], || {
            let mut conn = open_in_memory().unwrap();
            let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
            let chunk_id = seed_chunk(&conn, doc_id);
            seed_entity(&conn, "ent-1", "Existing", "Summary", 100);

            insert_test_proposal(
                &conn,
                "prop-embed",
                ProposalKind::UpdateEntity,
                Some("ent-1"),
                vec![NewProposalItem {
                    id: "fact-1".into(),
                    item_type: "fact_add".into(),
                    target_id: None,
                    payload: serde_json::json!({ "body": "A fact worth embedding." }),
                    evidence: vec![StoredEvidenceChunk {
                        chunk_id: Some(chunk_id),
                        content_hash: String::new(),
                        quote: "x".into(),
                        start_line: Some(1),
                        end_line: Some(1),
                        source_kind: None,
                    }],
                }],
                doc_id,
            );

            resolve_proposal(
                &mut conn,
                "prop-embed",
                &[ItemDecision {
                    item_id: "fact-1".into(),
                    decision: ItemDecisionKind::Accept,
                    edited_payload: None,
                }],
                None,
                ResolveOptions {
                    auto_approve: false,
                    embed_profile: Some(EmbedProfile::default()),
                    ..Default::default()
                },
            )
            .unwrap();

            let blob_len: Option<i64> = conn
                .query_row(
                    "SELECT length(embedding_blob) FROM llm_wiki_entries WHERE entity_id = 'ent-1'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(blob_len, Some(32), "constant8 gives 8 dims -> 32 bytes");
        });
    }

    #[test]
    fn strict_gated_fact_add_commits_null_blob_and_the_sweep_fills_it_later() {
        // #393 AC4.8
        let brain = tempfile::TempDir::new().unwrap();
        let config = brain.path().join("config.json");
        std::fs::write(&config, r#"{"privacy":{"mode":"strict","chosen":true}}"#).unwrap();
        let dir = brain.path().to_string_lossy().into_owned();
        let profile = EmbedProfile::External {
            profile: crate::embedder::ExternalEmbedProfile {
                base_url: "http://127.0.0.1:1".into(),
                model: "m".into(),
                api_key: Some("k".into()),
            },
        };
        let env = [
            ("CURATED_BRAIN_DIR", Some(dir.as_str())),
            ("CURATED_BRAIN_CONFIG", None),
            ("CURATED_BRAIN_DB", None),
        ];
        let mut conn = open_in_memory().unwrap();
        let blob_state = |conn: &Connection| -> (i64, Option<Vec<u8>>) {
            conn.query_row(
                "SELECT COUNT(*), MAX(embedding_blob) FROM llm_wiki_entries
                  WHERE entity_id = 'ent-1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
        };

        temp_env::with_vars(env, || {
            temp_env::with_vars([("CURATED_EMBED_STUB", None::<&str>)], || {
                let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
                let chunk_id = seed_chunk(&conn, doc_id);
                seed_entity(&conn, "ent-1", "Existing", "Summary", 100);
                insert_test_proposal(
                    &conn,
                    "prop-embed-gated",
                    ProposalKind::UpdateEntity,
                    Some("ent-1"),
                    vec![NewProposalItem {
                        id: "fact-1".into(),
                        item_type: "fact_add".into(),
                        target_id: None,
                        payload: serde_json::json!({ "body": "Committed while gated." }),
                        evidence: vec![StoredEvidenceChunk {
                            chunk_id: Some(chunk_id),
                            content_hash: String::new(),
                            quote: "x".into(),
                            start_line: Some(1),
                            end_line: Some(1),
                            source_kind: None,
                        }],
                    }],
                    doc_id,
                );
                resolve_proposal(
                    &mut conn,
                    "prop-embed-gated",
                    &[ItemDecision {
                        item_id: "fact-1".into(),
                        decision: ItemDecisionKind::Accept,
                        edited_payload: None,
                    }],
                    None,
                    ResolveOptions {
                        auto_approve: false,
                        embed_profile: Some(profile.clone()),
                        ..Default::default()
                    },
                )
                .expect("a gated embed never destroys the curation");
                assert_eq!(blob_state(&conn), (1, None));
            });

            std::fs::write(&config, r#"{"privacy":{"mode":"connected","chosen":true}}"#).unwrap();
            temp_env::with_vars([("CURATED_EMBED_STUB", Some("constant8"))], || {
                let report =
                    crate::embed_sweep::sweep_null_embeddings(&conn, &profile, 10).unwrap();
                assert!(!report.privacy_gated);
                assert!(blob_state(&conn).1.is_some(), "the sweep filled the blob");
            });
        });
    }

    #[test]
    fn fact_add_commits_with_null_embedding_when_the_provider_fails() {
        temp_env::with_vars([("CURATED_EMBED_STUB", None::<&str>)], || {
            let mut conn = open_in_memory().unwrap();
            let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
            let chunk_id = seed_chunk(&conn, doc_id);
            seed_entity(&conn, "ent-1", "Existing", "Summary", 100);

            insert_test_proposal(
                &conn,
                "prop-embed-fail",
                ProposalKind::UpdateEntity,
                Some("ent-1"),
                vec![NewProposalItem {
                    id: "fact-1".into(),
                    item_type: "fact_add".into(),
                    target_id: None,
                    payload: serde_json::json!({ "body": "Curation that must survive." }),
                    evidence: vec![StoredEvidenceChunk {
                        chunk_id: Some(chunk_id),
                        content_hash: String::new(),
                        quote: "x".into(),
                        start_line: Some(1),
                        end_line: Some(1),
                        source_kind: None,
                    }],
                }],
                doc_id,
            );

            // Cloud profiles always Err -> the embed pre-pass fails.
            let result = resolve_proposal(
                &mut conn,
                "prop-embed-fail",
                &[ItemDecision {
                    item_id: "fact-1".into(),
                    decision: ItemDecisionKind::Accept,
                    edited_payload: None,
                }],
                None,
                ResolveOptions {
                    auto_approve: false,
                    embed_profile: Some(EmbedProfile::Cloud {
                        provider: crate::embedder::CloudProvider::OpenAi,
                        model: "unreachable".into(),
                        api_key: String::new(),
                    }),
                    ..Default::default()
                },
            );

            assert!(
                result.is_ok(),
                "an embed failure must never destroy the librarian's curation"
            );
            let (count, blob): (i64, Option<Vec<u8>>) = conn
                .query_row(
                    "SELECT COUNT(*), MAX(embedding_blob) FROM llm_wiki_entries
                      WHERE entity_id = 'ent-1'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(count, 1, "the fact is committed");
            assert_eq!(blob, None, "with a NULL blob for the sweep to fill later");
        });
    }

    #[test]
    fn fact_add_commits_with_null_embedding_when_provider_returns_wrong_size() {
        // R6 length-mismatch guard: `constant8_short` returns N-1 vectors for
        // an N-text batch. The pre-pass must skip that chunk instead of
        // zipping the surviving vector onto the first id — the fact still
        // commits, but with a NULL blob that the sweep will fill later.
        temp_env::with_vars([("CURATED_EMBED_STUB", Some("constant8_short"))], || {
            let mut conn = open_in_memory().unwrap();
            let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
            let chunk_id = seed_chunk(&conn, doc_id);
            seed_entity(&conn, "ent-1", "Existing", "Summary", 100);

            insert_test_proposal(
                &conn,
                "prop-embed-short",
                ProposalKind::UpdateEntity,
                Some("ent-1"),
                vec![NewProposalItem {
                    id: "fact-1".into(),
                    item_type: "fact_add".into(),
                    target_id: None,
                    payload: serde_json::json!({ "body": "Body that must commit cleanly." }),
                    evidence: vec![StoredEvidenceChunk {
                        chunk_id: Some(chunk_id),
                        content_hash: String::new(),
                        quote: "x".into(),
                        start_line: Some(1),
                        end_line: Some(1),
                        source_kind: None,
                    }],
                }],
                doc_id,
            );

            let result = resolve_proposal(
                &mut conn,
                "prop-embed-short",
                &[ItemDecision {
                    item_id: "fact-1".into(),
                    decision: ItemDecisionKind::Accept,
                    edited_payload: None,
                }],
                None,
                ResolveOptions {
                    auto_approve: false,
                    embed_profile: Some(EmbedProfile::default()),
                    entry_embeddings: None,
                    ..Default::default()
                },
            );

            assert!(
                result.is_ok(),
                "a wrong-sized provider response must never destroy the librarian's curation"
            );
            let (count, blob): (i64, Option<Vec<u8>>) = conn
                .query_row(
                    "SELECT COUNT(*), MAX(embedding_blob) FROM llm_wiki_entries
                          WHERE entity_id = 'ent-1'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(count, 1, "the fact is committed");
            assert_eq!(
                blob, None,
                "the wrong-sized batch must not pair a vector to this row"
            );
        });
    }

    // ── Issue #211: stranded proposals ─────────────────────────────────────

    /// Spec test 9.
    #[test]
    fn trigger_source_label_names_a_deleted_trigger() {
        let mut conn = open_in_memory().unwrap();
        seed_pending_proposal(&conn, "prop-label");
        crate::db::proposals::test_support::delete_path(&mut conn, "/vault/documents/hvg.pdf");

        assert_eq!(
            trigger_source_label(&conn, "prop-label").unwrap(),
            "hvg.pdf"
        );
    }

    /// Spec test 8: reject on a stranded proposal.
    #[test]
    fn stranded_proposal_reject_resolves_rejected() {
        let mut conn = open_in_memory().unwrap();
        seed_pending_proposal(&conn, "prop-strand-reject");
        crate::db::proposals::test_support::delete_path(&mut conn, "/vault/documents/hvg.pdf");

        let decisions: Vec<ItemDecision> = all_accept_decisions(&conn, "prop-strand-reject")
            .into_iter()
            .map(|d| ItemDecision {
                decision: ItemDecisionKind::Reject,
                ..d
            })
            .collect();
        let result = resolve_proposal(
            &mut conn,
            "prop-strand-reject",
            &decisions,
            Some("stale"),
            ResolveOptions::default(),
        )
        .unwrap();
        assert_eq!(result.proposal_status, "rejected");
    }

    /// Spec test 8: approve on a stranded proposal skips the unanchored fact
    /// and resolves `rejected` (Phase-2 gate + finalize_proposal_status).
    #[test]
    fn stranded_proposal_approve_skips_facts_and_resolves_rejected() {
        let mut conn = open_in_memory().unwrap();
        seed_pending_proposal(&conn, "prop-strand-approve");
        crate::db::proposals::test_support::delete_path(&mut conn, "/vault/documents/hvg.pdf");

        let decisions = all_accept_decisions(&conn, "prop-strand-approve");
        let result = resolve_proposal(
            &mut conn,
            "prop-strand-approve",
            &decisions,
            None,
            ResolveOptions::default(),
        )
        .unwrap();

        assert_eq!(result.skipped_unanchored, 1);
        assert_eq!(result.proposal_status, "rejected");
        let entries: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(entries, 0, "nothing evidenced can be committed");
    }

    /// Seed a pending proposal whose single fact carries the real
    /// `content_hash` of a chunk at `path`, then delete `path`.
    fn seed_hashed_stranded_proposal(conn: &mut Connection, id: &str, path: &str, text: &str) {
        let doc_id = seed_document(conn, path);
        let hash = crate::db::chunk_hash::compute_chunk_hash(text, path, 0);
        let chunk = Chunk {
            text: text.into(),
            start_line: 1,
            end_line: 1,
            symbol_name: None,
            defined_symbol: None,
            strategy: ChunkStrategyTag::Prose,
        };
        let chunk_id = insert_chunk(conn, doc_id, &chunk, 0, "tier_fact", &hash).unwrap();
        let mut item = fact_item(&format!("item-{id}"), chunk_id, "A re-anchorable fact.");
        item.evidence[0].content_hash = hash;
        insert_test_proposal(conn, id, ProposalKind::NewEntity, None, vec![item], doc_id);
        crate::db::proposals::test_support::delete_path(conn, path);
    }

    /// Insert a chunk for `text` at `path` with its real content hash.
    fn ingest_text_at(conn: &Connection, path: &str, text: &str) {
        let doc_id = seed_document(conn, path);
        let chunk = Chunk {
            text: text.into(),
            start_line: 1,
            end_line: 1,
            symbol_name: None,
            defined_symbol: None,
            strategy: ChunkStrategyTag::Prose,
        };
        let hash = crate::db::chunk_hash::compute_chunk_hash(text, path, 0);
        insert_chunk(conn, doc_id, &chunk, 0, "tier_fact", &hash).unwrap();
    }

    /// Spec test 8: bytes restored at the ORIGINAL path re-anchor the evidence.
    #[test]
    fn stranded_evidence_reanchors_when_restored_at_the_original_path() {
        let mut conn = open_in_memory().unwrap();
        let path = "/vault/documents/anchor.md";
        seed_hashed_stranded_proposal(&mut conn, "prop-restore", path, "anchored text");

        ingest_text_at(&conn, path, "anchored text");

        let decisions = all_accept_decisions(&conn, "prop-restore");
        let result = resolve_proposal(
            &mut conn,
            "prop-restore",
            &decisions,
            None,
            ResolveOptions::default(),
        )
        .unwrap();
        assert_eq!(result.skipped_unanchored, 0);
        assert_eq!(result.proposal_status, "approved");
    }

    /// Spec test 8: the same text at a DIFFERENT path hashes differently
    /// (`content_hash` includes the doc path), so a move never re-anchors.
    #[test]
    fn stranded_evidence_does_not_reanchor_after_a_move() {
        let mut conn = open_in_memory().unwrap();
        seed_hashed_stranded_proposal(
            &mut conn,
            "prop-moved",
            "/vault/documents/anchor.md",
            "anchored text",
        );

        ingest_text_at(&conn, "/vault/documents/moved/anchor.md", "anchored text");

        let decisions = all_accept_decisions(&conn, "prop-moved");
        let result = resolve_proposal(
            &mut conn,
            "prop-moved",
            &decisions,
            None,
            ResolveOptions::default(),
        )
        .unwrap();
        assert_eq!(result.skipped_unanchored, 1);
        assert_eq!(result.proposal_status, "rejected");
    }

    /// A `GateResolutionContext` over a locally owned `IngestConfig` — the
    /// same injection shape the reconcile-ontology tests use, so the per-endpoint
    /// edge ladder can be exercised without touching the filesystem policy
    /// cache.
    fn edge_gate_ctx<'a>(
        ingest: &'a crate::config::IngestConfig,
        degraded: &'a crate::config::OntologyDegradedState,
    ) -> crate::db::entity_gate::GateResolutionContext<'a> {
        crate::db::entity_gate::GateResolutionContext {
            ingest,
            degraded,
            schema: None,
            schema_unparseable: false,
            vault_root: None,
        }
    }

    fn edge_test_ctx(entity_id: &str) -> CommitContext {
        let mut ctx = test_ctx(entity_id);
        ctx.proposal_id = "prop_edge".into();
        ctx
    }

    /// Review finding (fact/task endpoints): edge endpoints are frequently
    /// `llm_wiki_entries` ids, not entity ids — the endpoint ladder must
    /// resolve them to their OWNING entity before rung 1b / rungs 2-3.
    /// Pre-fix, both rungs saw the raw fact id (no manifest row, no source
    /// paths), fell to rung 4, and an off-manifest edge was written
    /// verbatim even though the owning entity was strict.
    #[test]
    fn edge_fact_endpoints_inherit_owning_entitys_strict_gate() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent_a", "A", "summary", 100);
        // The OWNER carries the strict manifest; `tier_fact` stays unmarked
        // so rung 4 alone would NOT gate — exactly the pre-fix hole.
        seed_manifest(
            &conn,
            "ent_a",
            "strict",
            &["thing"],
            &[("depends_on", "thing", "thing")],
        );
        seed_fact_row(&conn, "fact-src", "ent_a", "source fact");
        seed_fact_row(&conn, "fact-dst", "ent_a", "target fact");

        let ingest = crate::config::IngestConfig::default();
        let degraded = crate::config::OntologyDegradedState::default();
        let gate = edge_gate_ctx(&ingest, &degraded);
        let mut ctx = edge_test_ctx("ent_a");

        let outcome = resolve_edge_endpoint_vocabulary(
            &conn, "ent_a", "fact-src", "fact-dst", &mut ctx, &gate,
        )
        .unwrap();
        let vocab = outcome.expect("fact endpoints inherit the owner's strict ladder");
        assert!(
            vocab.canonicalize("depends_on").is_some(),
            "the gate runs under the owner entity's own manifest vocabulary"
        );
        assert!(
            vocab.canonicalize("invented_type").is_none(),
            "an off-manifest type must fail the owner's gate"
        );
    }

    /// Rung 1a for fact/task endpoints: a deliberate opt-out on the OWNING
    /// entity disarms the edge gate, exactly as it would for the entity id
    /// itself (the opt-out lives on the entity, never on a fact row).
    #[test]
    fn edge_fact_endpoints_honor_owning_entitys_optout() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent_a", "A", "summary", 100);
        seed_manifest(
            &conn,
            "ent_a",
            "strict",
            &["thing"],
            &[("depends_on", "thing", "thing")],
        );
        seed_fact_row(&conn, "fact-src", "ent_a", "source fact");
        seed_fact_row(&conn, "fact-dst", "ent_a", "target fact");
        conn.execute(
            "INSERT INTO ct_entity_optouts (entity_id, reason, created_at) VALUES ('ent_a', 'user', 1)",
            [],
        )
        .unwrap();

        let ingest = crate::config::IngestConfig::default();
        let degraded = crate::config::OntologyDegradedState::default();
        let gate = edge_gate_ctx(&ingest, &degraded);
        let mut ctx = edge_test_ctx("ent_a");
        let outcome = resolve_edge_endpoint_vocabulary(
            &conn, "ent_a", "fact-src", "fact-dst", &mut ctx, &gate,
        )
        .unwrap();
        assert!(
            outcome.is_none(),
            "the owner's opt-out must disarm the edge gate"
        );
    }

    /// The edge row is anchored to the PROPOSAL entity, and the read filter
    /// and the off-manifest purge judge it by that entity's strict
    /// vocabulary. A type admitted only by an ENDPOINT's vocabulary must be
    /// dropped at write time, or it is hidden on read and destroyed by the
    /// next sweep; a type both vocabularies declare is written.
    #[test]
    fn edge_admitted_by_endpoint_vocab_must_also_fit_the_anchor() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent_a", "A", "summary", 100);
        seed_entity(&conn, "ent_b", "B", "summary", 100);
        seed_manifest(
            &conn,
            "ent_a",
            "strict",
            &["thing"],
            &[("related", "thing", "thing")],
        );
        seed_manifest(
            &conn,
            "ent_b",
            "strict",
            &["thing"],
            &[
                ("related", "thing", "thing"),
                ("mentions", "thing", "thing"),
            ],
        );
        seed_fact_row(&conn, "fact-b", "ent_b", "b fact");
        seed_fact_row(&conn, "fact-a", "ent_a", "a fact");

        let ingest = crate::config::IngestConfig::default();
        let degraded = crate::config::OntologyDegradedState::default();
        let gate = edge_gate_ctx(&ingest, &degraded);
        let mut ctx = edge_test_ctx("ent_a");
        let item = |id: &str| LoadedItem {
            id: id.into(),
            item_type: "edge_add".into(),
            target_id: None,
            payload: serde_json::Value::Null,
            evidence: Vec::new(),
            edited_payload: None,
        };
        let payload = |edge_type: &str| {
            serde_json::json!({
                "edge_type": edge_type,
                "source": {"existing_id": "fact-b"},
                "target": {"existing_id": "fact-a"},
            })
        };

        commit_edge_add(&conn, &gate, &mut ctx, &item("e1"), &payload("mentions")).unwrap();
        assert_eq!(ctx.dropped_edges, vec!["e1".to_string()]);

        commit_edge_add(&conn, &gate, &mut ctx, &item("e2"), &payload("related")).unwrap();
        let written: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_edges WHERE entity_id = 'ent_a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(written, 1, "a type both vocabularies declare is written");
        assert_eq!(
            crate::db::edge_purge::purge_off_manifest_edges_all(&conn).unwrap(),
            0,
            "nothing the write gate admitted is purged"
        );
    }

    /// Review finding: a `new_name` endpoint resolves deterministically —
    /// exact case first, then case-insensitive, ties on the byte-wise lowest
    /// id (the survivor the merge pass would pick, R2.7.3).
    #[test]
    fn new_name_edge_ref_is_deterministic_and_case_insensitive() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent_b", "Adrian", "s", 100);
        seed_entity(&conn, "ent_a", "Adrian", "s", 100);
        seed_entity(&conn, "ent_0", "ADRIAN", "s", 100);
        let by = |name: &str| {
            resolve_edge_ref(&conn, &serde_json::json!({ "new_name": name }), "ent_x").unwrap()
        };
        assert_eq!(
            by("Adrian").as_deref(),
            Some("ent_a"),
            "exact case wins, lowest id"
        );
        assert_eq!(by("ADRIAN").as_deref(), Some("ent_0"), "exact case wins");
        assert_eq!(
            by("adrian").as_deref(),
            Some("ent_0"),
            "no exact match → case-insensitive, lowest id"
        );
        assert_eq!(by("Nobody"), None);
    }

    /// §6 item 1b: R2.3.0 strict-wins — edge endpoint opt-out cascade
    /// short-circuits the edge gate. A `ct_entity_optouts` row on
    /// EITHER endpoint disarms the gate, so a strict manifest row on the
    /// OTHER endpoint (or the proposal entity) is bypassed and the edge is
    /// written verbatim.
    ///
    /// Matrix cases (per endpoint pair):
    ///   * no opt-out + strict endpoint manifest → vocabulary check fires
    ///   * opt-out on either endpoint → write verbatim (cascade
    ///     short-circuit per §2.1, r12-m1)
    #[test]
    fn edge_endpoint_opt_out_short_circuits_gate() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent_a", "A", "summary", 100);
        seed_entity(&conn, "ent_b", "B", "summary", 100);
        // The TARGET endpoint carries its own strict manifest — under
        // R2.3.0 that alone gates the edge (source not strict).
        seed_manifest(
            &conn,
            "ent_b",
            "strict",
            &["thing"],
            &[("depends_on", "thing", "thing")],
        );

        let ingest = crate::config::IngestConfig::default();
        let degraded = crate::config::OntologyDegradedState::default();
        let gate = edge_gate_ctx(&ingest, &degraded);
        let mut ctx = edge_test_ctx("ent_a");

        // Case 1: no opt-out on either endpoint → the target's strict
        // manifest vocabulary fires.
        let outcome =
            resolve_edge_endpoint_vocabulary(&conn, "ent_a", "ent_a", "ent_b", &mut ctx, &gate)
                .unwrap();
        assert!(
            outcome.is_some(),
            "no opt-out + strict target endpoint → vocabulary fires"
        );

        // Case 2: opt-out on source endpoint → no vocabulary, write verbatim.
        // Each case is a NEW proposal (fresh context): the opt-out memo is
        // per-proposal, and opt-outs cannot change inside one proposal's
        // IMMEDIATE commit transaction.
        conn.execute(
            "INSERT INTO ct_entity_optouts (entity_id, reason, created_at) VALUES ('ent_a', 'user', 1)",
            [],
        )
        .unwrap();
        let mut ctx = edge_test_ctx("ent_a");
        let outcome =
            resolve_edge_endpoint_vocabulary(&conn, "ent_a", "ent_a", "ent_b", &mut ctx, &gate)
                .unwrap();
        assert!(
            outcome.is_none(),
            "opt-out on source endpoint must disarm the edge gate"
        );

        // Case 3: opt-out on target endpoint → no vocabulary, write verbatim,
        // even though the target is the strict side.
        conn.execute(
            "DELETE FROM ct_entity_optouts WHERE entity_id = 'ent_a'",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO ct_entity_optouts (entity_id, reason, created_at) VALUES ('ent_b', 'user', 1)",
            [],
        )
        .unwrap();
        let mut ctx = edge_test_ctx("ent_a");
        let outcome =
            resolve_edge_endpoint_vocabulary(&conn, "ent_a", "ent_a", "ent_b", &mut ctx, &gate)
                .unwrap();
        assert!(
            outcome.is_none(),
            "opt-out on target endpoint must disarm the edge gate"
        )
    }

    /// §6 item 1b (R2.3.0, final wave): endpoints resolving to DIFFERENT
    /// modes gate PER DIRECTION — a strict endpoint gates the edge even
    /// when the PROPOSING entity is not strict, in either direction. The
    /// both-strict and neither-strict rows ride along.
    #[test]
    fn edge_endpoints_in_different_modes_gate_per_direction() {
        let ingest = crate::config::IngestConfig::default();
        let degraded = crate::config::OntologyDegradedState::default();
        let gate = edge_gate_ctx(&ingest, &degraded);

        // ── Row 1/2: different modes, both directions. `ent_strict`
        // carries its own strict manifest row (rung 1b); `ent_off` is
        // explicitly off; the PROPOSER `ent_plain` has no row at all.
        {
            let conn = open_in_memory().unwrap();
            seed_entity(&conn, "ent_plain", "Plain", "summary", 100);
            seed_entity(&conn, "ent_strict", "Strict", "summary", 100);
            seed_entity(&conn, "ent_off", "Off", "summary", 100);
            seed_manifest(
                &conn,
                "ent_strict",
                "strict",
                &["thing"],
                &[("depends_on", "thing", "thing")],
            );
            seed_manifest(&conn, "ent_off", "off", &[], &[]);
            let mut ctx = edge_test_ctx("ent_plain");

            // strict → off: the strict SOURCE endpoint gates.
            let outcome = resolve_edge_endpoint_vocabulary(
                &conn,
                "ent_plain",
                "ent_strict",
                "ent_off",
                &mut ctx,
                &gate,
            )
            .unwrap();
            assert!(
                outcome.is_some(),
                "strict source + off target must gate (strict-wins across endpoints)"
            );
            // off → strict: the strict TARGET endpoint still gates — an
            // off directory never downgrades an edge the strict side makes
            // checkable (R2.3.0, same asymmetry as §2.3.3).
            let outcome = resolve_edge_endpoint_vocabulary(
                &conn,
                "ent_plain",
                "ent_off",
                "ent_strict",
                &mut ctx,
                &gate,
            )
            .unwrap();
            assert!(
                outcome.is_some(),
                "off source + strict target must gate per direction (strict-wins)"
            );
            // The gated vocabulary is the STRICT side's own manifest.
            let vocab = outcome.expect("checked is_some above");
            assert!(
                vocab.canonicalize("depends_on").is_some(),
                "the gate runs under the strict endpoint's own manifest vocabulary"
            );
            assert!(
                vocab.canonicalize("not_in_manifest").is_none(),
                "an off-manifest type must fail the strict endpoint's gate"
            );
        }

        // ── Row 3: both endpoints strict → gated (source's vocabulary
        // fires first).
        {
            let conn = open_in_memory().unwrap();
            seed_entity(&conn, "ent_s1", "S1", "summary", 100);
            seed_entity(&conn, "ent_s2", "S2", "summary", 100);
            seed_manifest(
                &conn,
                "ent_s1",
                "strict",
                &["thing"],
                &[("from_source", "thing", "thing")],
            );
            seed_manifest(
                &conn,
                "ent_s2",
                "strict",
                &["thing"],
                &[("from_target", "thing", "thing")],
            );
            let mut ctx = edge_test_ctx("ent_s1");
            let outcome = resolve_edge_endpoint_vocabulary(
                &conn, "ent_s1", "ent_s1", "ent_s2", &mut ctx, &gate,
            )
            .unwrap();
            let vocab = outcome.expect("both-strict must gate");
            assert_eq!(
                vocab.canonicalize("from_source"),
                Some("from_source"),
                "both strict → the SOURCE side's vocabulary fires first"
            );
        }

        // ── Row 4: neither endpoint strict (both off rows, no tier_fact
        // row) → no gate, write verbatim.
        {
            let conn = open_in_memory().unwrap();
            seed_entity(&conn, "ent_o1", "O1", "summary", 100);
            seed_entity(&conn, "ent_o2", "O2", "summary", 100);
            seed_manifest(&conn, "ent_o1", "off", &[], &[]);
            seed_manifest(&conn, "ent_o2", "off", &[], &[]);
            let mut ctx = edge_test_ctx("ent_o1");
            let outcome = resolve_edge_endpoint_vocabulary(
                &conn, "ent_o1", "ent_o1", "ent_o2", &mut ctx, &gate,
            )
            .unwrap();
            assert!(
                outcome.is_none(),
                "neither endpoint strict → the edge gate must disarm"
            );
        }
    }

    /// R2.3.0 "both endpoints resolve off → SKIP" (§2.3 rung 2: off =
    /// SKIP, first hit decides): endpoints whose every source sits under an
    /// `off` folder disarm the edge gate even when tier_fact is strict —
    /// pre-fix, an off path "kept climbing" to the strict rung 4.
    #[test]
    fn all_off_source_endpoints_skip_despite_strict_tier_fact() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent_a", "A", "summary", 100);
        seed_entity(&conn, "ent_b", "B", "summary", 100);
        let doc_id = seed_document(&conn, "ops/runbook.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        // `seed_chunk` writes an empty content_hash, which never resolves —
        // give the chunk a real one so rung 2 actually sees the path.
        conn.execute(
            "UPDATE chunks SET content_hash = 'h_off_runbook' WHERE id = ?1",
            [chunk_id],
        )
        .unwrap();
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        let source_ref = serde_json::json!({
            "evidence": [{ "content_hash": content_hash }]
        })
        .to_string();
        for (fact, ent) in [("fact_a", "ent_a"), ("fact_b", "ent_b")] {
            conn.execute(
                "INSERT INTO llm_wiki_entries (
                    id, entity_id, title, body, tags, confidence, source_type,
                    source_ref, created_at, updated_at
                 ) VALUES (?1, ?2, 't', 'body', '[]',
                           'inferred', 'librarian_inferred', ?3, 100, 100)",
                params![fact, ent, source_ref],
            )
            .unwrap();
        }
        seed_manifest(
            &conn,
            "tier_fact",
            "strict",
            &["thing"],
            &[("depends_on", "thing", "thing")],
        );

        let mut ingest = crate::config::IngestConfig::default();
        ingest
            .folder_ontology
            .insert("ops".to_string(), crate::config::OntologyMode::Off);
        let degraded = crate::config::OntologyDegradedState::default();
        let gate = edge_gate_ctx(&ingest, &degraded);
        let mut ctx = edge_test_ctx("ent_a");

        let outcome =
            resolve_edge_endpoint_vocabulary(&conn, "ent_a", "ent_a", "ent_b", &mut ctx, &gate)
                .unwrap();
        assert!(
            outcome.is_none(),
            "both endpoints off → the edge gate must SKIP, not climb to tier_fact"
        );
    }

    /// R2.3.4 (review finding): an endpoint with NO resolvable sources
    /// climbs from rung 3 — a host-wide `ontology_default: "off"` disarms
    /// the edge gate even under a strict tier_fact, matching the node
    /// gate's pathless arm. Pre-fix, empty paths jumped straight to rung 4.
    #[test]
    fn sourceless_endpoints_honor_host_default_off() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent_a", "A", "summary", 100);
        seed_entity(&conn, "ent_b", "B", "summary", 100);
        seed_manifest(
            &conn,
            "tier_fact",
            "strict",
            &["thing"],
            &[("depends_on", "thing", "thing")],
        );
        let degraded = crate::config::OntologyDegradedState::default();

        let ingest = crate::config::IngestConfig {
            ontology_default: Some(crate::config::OntologyMode::Off),
            ..Default::default()
        };
        let gate = edge_gate_ctx(&ingest, &degraded);
        let mut ctx = edge_test_ctx("ent_a");
        let outcome =
            resolve_edge_endpoint_vocabulary(&conn, "ent_a", "ent_a", "ent_b", &mut ctx, &gate)
                .unwrap();
        assert!(
            outcome.is_none(),
            "host default off must shield fact-less endpoints, not fall to tier_fact"
        );

        // Control: no host default → rung 3 climbs → strict tier_fact gates.
        let ingest = crate::config::IngestConfig::default();
        let gate = edge_gate_ctx(&ingest, &degraded);
        let mut ctx = edge_test_ctx("ent_a");
        let outcome =
            resolve_edge_endpoint_vocabulary(&conn, "ent_a", "ent_a", "ent_b", &mut ctx, &gate)
                .unwrap();
        assert!(
            outcome.is_some(),
            "no host default → rung 4 strict tier_fact gates"
        );
    }

    /// §6 item 1b (R2.3.0 rungs 2–3): an endpoint whose SOURCE DIRECTORY
    /// resolves a strict `folder_ontology` prefix gates the edge under the
    /// `tier_fact` vocabulary (mode-vs-vocabulary rule) — even when the
    /// proposing entity and both endpoints carry no manifest row of their
    /// own. This is the scoped-strict-brain leak the final review's
    /// Critical 1 named: pre-fix, the gate read only the proposal entity's
    /// vocabulary and such edges were written ungated.
    ///
    /// Discriminator (Fable T4 r1 M1 — the previous "tightened" form was
    /// vacuous: `None` + two memo entries also happens when the walk finds
    /// nothing, because `endpoint_edge_vocabulary_for` memoizes
    /// unconditionally): a strict `tier_fact` row supplies the vocabulary,
    /// and the host-wide `ontology_default: off` turns rung 4 OFF for
    /// endpoints whose sources resolve off (`off_found && !reaches_rung_4`),
    /// so the ONLY strict signal for the `ops/`-grounded endpoint is the
    /// rung-2 walk itself. The control endpoint's sources live outside
    /// `ops/` and resolve off via that same host default.
    #[test]
    fn strict_source_folder_prefix_walk_is_discriminated_without_tier_fact() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent_plain", "Plain", "summary", 100);
        seed_entity(&conn, "ent_scoped", "Scoped", "summary", 100);

        // Strict `tier_fact` supplies the rung-2/3 edge vocabulary (the
        // mode-vs-vocabulary rule) AND would gate everything itself via
        // rung 4 — which the host default below switches off.
        seed_manifest(
            &conn,
            "tier_fact",
            "strict",
            &["thing"],
            &[("depends_on", "thing", "thing")],
        );

        // The scoped endpoint has ONE fact, grounded in a document under
        // the strict `ops/` folder (the rung-2 walk resolves its source).
        let doc_id = seed_document(&conn, "/vault/ops/runbook.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        // `seed_chunk` writes an empty content_hash, which never resolves —
        // give the chunk a real one so rung 2 actually sees the path.
        conn.execute(
            "UPDATE chunks SET content_hash = 'h_strict_runbook' WHERE id = ?1",
            [chunk_id],
        )
        .unwrap();
        let content_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_ref, created_at, updated_at
             ) VALUES ('fact_scoped', 'ent_scoped', 'Scoped', 'body', '[]',
                       'inferred', 'librarian_inferred', ?1, 100, 100)",
            [serde_json::json!({
                "evidence": [{ "content_hash": content_hash }]
            })
            .to_string()],
        )
        .unwrap();

        // The CONTROL endpoint's fact lives OUTSIDE `ops/` — its path
        // resolves via the host default (off), so ent_plain contributes no
        // gate and only the walked `ops/` source can strict-gate the edge.
        let plain_doc = seed_document(&conn, "/vault/docs/notes.md");
        let plain_chunk = seed_chunk(&conn, plain_doc);
        conn.execute(
            "UPDATE chunks SET content_hash = 'h_plain_notes' WHERE id = ?1",
            [plain_chunk],
        )
        .unwrap();
        let plain_hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [plain_chunk],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_ref, created_at, updated_at
             ) VALUES ('fact_plain', 'ent_plain', 'Plain', 'body', '[]',
                       'inferred', 'librarian_inferred', ?1, 100, 100)",
            [serde_json::json!({
                "evidence": [{ "content_hash": plain_hash }]
            })
            .to_string()],
        )
        .unwrap();

        let mut ingest = crate::config::IngestConfig::default();
        ingest
            .folder_ontology
            .insert("ops".to_string(), crate::config::OntologyMode::Strict);
        // Host-wide default OFF: an endpoint whose sources all miss the
        // folder map resolves off at rung 3 and rung 4 never fires
        // (`off_found && !reaches_rung_4`) — the strict `tier_fact` row
        // alone CANNOT gate; only the walked `ops/` source can.
        ingest.ontology_default = Some(crate::config::OntologyMode::Off);
        let degraded = crate::config::OntologyDegradedState::default();
        // vault_root is REQUIRED for the walk to see the seeded absolute
        // paths: `resolve_prefix_detailed` relativizes absolute paths
        // against it, and an absolute path with no root is `Unplaceable`
        // (never a match) — the Fable T4 r1 M1 defect class again (the
        // original fixture's Some came from rung 4 with the walk inert).
        let gate = crate::db::entity_gate::GateResolutionContext {
            ingest: &ingest,
            degraded: &degraded,
            schema: None,
            schema_unparseable: false,
            vault_root: Some(std::path::Path::new("/vault")),
        };
        let mut ctx = edge_test_ctx("ent_plain");

        let outcome = resolve_edge_endpoint_vocabulary(
            &conn,
            "ent_plain",
            "ent_plain",
            "ent_scoped",
            &mut ctx,
            &gate,
        )
        .unwrap();
        // Positive pin: the rung-2 walk finding the strict `ops/` folder
        // gates the edge under the `tier_fact` vocabulary (the source side
        // resolves off via the host default; a STRICT target still gates —
        // §2.3.3 asymmetry). Red if the walk is deleted (ent_scoped goes
        // pathless → host-default off → None), red if `ops` leaves the
        // folder map, green only when the walk decides.
        let vocab =
            outcome.expect("the rung-2 walk finding the strict ops/ folder must gate the edge");
        assert_eq!(
            vocab.canonicalize("depends_on"),
            Some("depends_on"),
            "the gate runs under the tier_fact vocabulary (mode-vs-vocabulary rule)"
        );
        assert!(
            vocab.canonicalize("made_up_type").is_none(),
            "an off-manifest edge type must fail the rung-2 strict gate"
        );

        // CONTROL: a fresh context, BOTH endpoints outside `ops/`. Their
        // sources resolve off via the host default, the walk finds no
        // strict folder, and the edge stays ungated — red if the gate
        // regresses to a rung-4 `tier_fact` fallback (which IS strict
        // here), green only when the host default keeps rung 4 off.
        let mut ctrl_ctx = edge_test_ctx("ent_plain");
        let control = resolve_edge_endpoint_vocabulary(
            &conn,
            "ent_plain",
            "ent_plain",
            "ent_plain",
            &mut ctrl_ctx,
            &gate,
        )
        .unwrap();
        assert!(
            control.is_none(),
            "endpoints whose sources all resolve off stay ungated even with a strict tier_fact row (rung 4 off)"
        );

        // The walk RAN — both endpoints' verdicts are memoized (pre-
        // r2.3.0 code never walked a fact endpoint's source folders at
        // all, so its memo stays empty: red there, green here).
        assert_eq!(
            ctx.edge_endpoint_strict.len(),
            2,
            "the folder walk resolved (and memoized) both endpoints"
        );

        // Memoization pin (R2.3.0 "once per proposal"): the second lookup
        // hits the per-proposal memo — no second walk, the entry count
        // stays at TWO (one per endpoint, nothing appended — asserted
        // below), and the memoized verdict (the gate vocabulary) is
        // returned as-is.
        let again = resolve_edge_endpoint_vocabulary(
            &conn,
            "ent_plain",
            "ent_plain",
            "ent_scoped",
            &mut ctx,
            &gate,
        )
        .unwrap();
        assert!(
            again.is_some(),
            "the memoized gate verdict is returned as-is"
        );
        assert_eq!(
            ctx.edge_endpoint_strict.len(),
            2,
            "the second lookup hit the memo; nothing new was appended"
        );
    }

    /// CodeRabbit c4139826: `reload_items_payloads` re-reads the payload
    /// through the open transaction, so a concurrent rename's swept payload
    /// (top-level area token rewritten, body untouched) wins over the
    /// resolver's pre-tx cached read — the fact commits into the renamed
    /// area, and the embedding premise holds (the body is byte-identical).
    #[test]
    fn reload_items_payloads_picks_up_swept_area_and_keeps_body() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, entity_id, model, status, created_at)
             VALUES ('prop-reload', 'update_entity', 'ent-reload', 'test', 'pending', 100)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_items (id, proposal_id, item_type, payload, evidence, status)
             VALUES ('it-reload', 'prop-reload', 'fact_add', ?1, '[]', 'pending')",
            [serde_json::json!({
                "area": "old",
                "title": "Reload",
                "body": "body unchanged by the sweep"
            })
            .to_string()],
        )
        .unwrap();

        let mut items = load_items(&conn, "prop-reload").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].payload["area"], "old");
        let body_before = items[0].payload["body"].clone();

        // The concurrent rename's sweep, condensed to its write: the
        // pending payload is rewritten in place under the rename's write
        // lock (the sweep's surgical `"area":"old"` → `"area":"new"`
        // replacement).
        conn.execute(
            "UPDATE curated_proposal_items SET payload = ?1 WHERE id = 'it-reload'",
            [serde_json::json!({
                "area": "new",
                "title": "Reload",
                "body": "body unchanged by the sweep"
            })
            .to_string()],
        )
        .unwrap();

        // The resolver's own write transaction opens AFTER the rename
        // committed; the reload must pick up the swept payload.
        let tx = conn.unchecked_transaction().unwrap();
        reload_items_payloads(&tx, "prop-reload", &mut items).unwrap();
        assert_eq!(
            items[0].payload["area"], "new",
            "the swept area wins over the pre-tx cached read"
        );
        assert_eq!(
            items[0].payload["body"], body_before,
            "the body is untouched by the sweep — the embedding precompute premise"
        );
    }

    /// Review finding (rung-2 coverage): after a merge, facts can stay
    /// keyed to the LOSER id — the survivor's rung-2 source paths must
    /// still see them. `endpoint_fact_source_paths` expands the endpoint
    /// id to its redirect cluster, the same coverage `commit_fact_update`,
    /// `commit_fact_archive`, `get_entity` and `batched_cluster_counts`
    /// use. Pre-fix the query matched the survivor id only and a
    /// loser-keyed strict-folder fact was invisible to rungs 2–3.
    #[test]
    fn endpoint_fact_source_paths_cover_loser_keyed_facts() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-surv", "Survivor", "Summary", 100);
        seed_entity(&conn, "ent-loser", "Loser", "Summary", 100);
        conn.execute(
            "INSERT INTO entity_redirects (entity_id, merged_into, created_at)
             VALUES ('ent-loser', 'ent-surv', 1)",
            [],
        )
        .unwrap();

        // The loser's one fact, grounded in a resolvable document. The
        // shared resolver core matches evidence by `chunks.content_hash`,
        // so the chunk carries a real (non-empty) hash.
        let doc_id = seed_document(&conn, "/vault/ops/runbook.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        let content_hash = "a".repeat(64);
        conn.execute(
            "UPDATE chunks SET content_hash = ?1 WHERE id = ?2",
            params![content_hash, chunk_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_ref, created_at, updated_at
             ) VALUES ('fact-loser', 'ent-loser', 'Loser fact', 'body', '[]',
                       'inferred', 'librarian_inferred', ?1, 100, 100)",
            [serde_json::json!({
                "evidence": [{ "content_hash": content_hash }]
            })
            .to_string()],
        )
        .unwrap();

        let paths = endpoint_fact_source_paths(&conn, "ent-surv").unwrap();
        assert!(
            paths.iter().any(|p| p.contains("runbook")),
            "the loser-keyed fact's source path must surface in the \
             survivor's rung-2 inputs; got {paths:?}"
        );
    }

    /// §6 items 1/8 + Important-3 (final review): a corrupt `tier_fact`
    /// manifest (strict row, malformed `manifest_json`) + one LLM
    /// new-entity mint → the resolution FAILS with a LOUD §2.4.5
    /// diagnostic naming the ontology gate, the proposal STAYS pending,
    /// and its facts are kept (the items survive untouched — they re-enter
    /// when the manifest is repaired). Pre-fix, the Held arm returned
    /// `Ok((None, false))` and the only guard was the generic
    /// "proposal has no entity_id" bail — safety by accident.
    #[test]
    fn held_llm_mint_fails_loud_proposal_stays_pending_facts_kept() {
        let mut conn = open_in_memory().unwrap();
        seed_pending_proposal(&conn, "prop-held");
        // The corrupt config: tier_fact is strict but its manifest_json is
        // unparseable — rung 4 of the mint ladder reads it and Holds.
        conn.execute(
            "INSERT INTO llm_wiki_entity_manifests (entity_id, mode, manifest_json, updated_at)
             VALUES ('tier_fact', 'strict', '{not json', 0)",
            [],
        )
        .unwrap();

        let decisions = all_accept_decisions(&conn, "prop-held");
        let err = resolve_proposal(
            &mut conn,
            "prop-held",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: true,
                ..Default::default()
            },
        )
        .unwrap_err();
        let message = format!("{err:#}");
        assert!(
            message.contains("ontology gate held"),
            "the diagnostic must name the ontology gate cause, got: {message}"
        );
        assert!(
            message.contains("§2.4.5") || message.contains("2.4.5"),
            "the diagnostic must name the spec cause, got: {message}"
        );
        assert!(
            message.contains("prop-held"),
            "the diagnostic must name the held proposal, got: {message}"
        );
        // The diagnostic names the ACTUAL cause: a corrupt row, not a
        // missing fallback (the pre-`HoldReason` text blamed a missing
        // `fallback_node_type` for every hold, sending the operator to a
        // fix that changes nothing).
        assert!(
            message.contains("`tier_fact` manifest row could not be read"),
            "the diagnostic must name the unreadable row, got: {message}"
        );
        assert!(
            !message.contains("fallback"),
            "an unreadable row must not be diagnosed as a missing fallback, got: {message}"
        );

        // Facts kept + proposal held: still pending, item untouched, and
        // no entity was minted by the aborted resolution.
        let status: String = conn
            .query_row(
                "SELECT status FROM curated_proposals WHERE id = 'prop-held'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(status, "pending", "a held proposal stays pending");
        let item_status: String = conn
            .query_row(
                "SELECT status FROM curated_proposal_items WHERE id = 'item-prop-held'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            item_status, "pending",
            "the held proposal's facts are kept, not dropped"
        );
        let entities: i64 = conn
            .query_row("SELECT COUNT(*) FROM curated_entities", [], |r| r.get(0))
            .unwrap();
        assert_eq!(entities, 0, "the held mint must not insert an entity");

        // Retry after the repair succeeds (§2.4.5: facts re-enter) — the
        // diagnostic is actionable, not a dead end.
        conn.execute(
            "UPDATE llm_wiki_entity_manifests SET manifest_json = ?1
             WHERE entity_id = 'tier_fact'",
            [serde_json::json!({
                "node_types": [{"type": "project"}],
                "edge_types": [],
                "fallback_node_type": "project"
            })
            .to_string()],
        )
        .unwrap();
        let decisions = all_accept_decisions(&conn, "prop-held");
        let result = resolve_proposal(
            &mut conn,
            "prop-held",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(result.proposal_status, "approved");
    }
    // ── Task 7 (spec R2.7.5 / r13-MAJOR-1): commit-path redirect write
    // resolution — a fact naming a merged-away loser lands on the SURVIVOR.

    /// r15-m4 required test: commit a fact naming a merged-away loser,
    /// assert it lands on the survivor (resolution happens once, where
    /// ctx.entity_id is fixed, so every item type in the commit inherits
    /// it).
    #[test]
    fn commit_fact_naming_loser_lands_on_survivor() {
        let mut conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent_surv", "Adrian", "same summary", 100);
        seed_entity(&conn, "ent_lose", "Adrian", "same summary", 100);
        conn.execute(
            "INSERT INTO entity_redirects (entity_id, merged_into, created_at)
             VALUES ('ent_lose','ent_surv',1)",
            [],
        )
        .unwrap();

        let doc_id = seed_document(&conn, "/vault/documents/notes.md");
        let chunk_id = seed_chunk(&conn, doc_id);
        insert_test_proposal(
            &conn,
            "prop-redir",
            ProposalKind::UpdateEntity,
            Some("ent_lose"),
            vec![fact_item(
                "item-redir",
                chunk_id,
                "Fact via a stale loser id.",
            )],
            doc_id,
        );

        let decisions = all_accept_decisions(&conn, "prop-redir");
        let result = resolve_proposal(
            &mut conn,
            "prop-redir",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(result.proposal_status, "approved");

        let owner: String = conn
            .query_row(
                "SELECT entity_id FROM llm_wiki_entries
                 WHERE entity_id IN ('ent_surv','ent_lose') AND deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(owner, "ent_surv", "the fact must land on the survivor");
        let loser_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE entity_id = 'ent_lose'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(loser_rows, 0, "nothing attaches to the loser");
    }
}

/// D-tests for the `source_ref_is_still_grounded` consumer contract. Lives
/// in commit.rs so it shares `super::*` with the helper under test and the
/// in-memory connection. The five tests pin every branch of the helper:
/// legacy-path lookup, JSON parse, evidence-empty short-circuit, chunk-id
/// presence, and the parse-error "still-grounded" defensive policy that
/// Bug A's spec review called out.
#[cfg(test)]
mod source_ref_grounded_tests {
    use super::tests::{fact_add_item_with_payload, seed_entity, test_ctx};
    use super::*;
    use crate::db::connection::open_in_memory;

    fn insert_doc_indexed(conn: &Connection, path: &str) -> i64 {
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES (?1, 'h', 'user_doc', 'indexed')",
            [path],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn insert_chunk_for_doc(conn: &Connection, doc_id: i64, hash: &str) -> i64 {
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line,
                                 symbol_name, strategy, content_hash)
             VALUES (?1, 'ct', 0, 1, 3, NULL, 'prose', ?2)",
            rusqlite::params![doc_id, hash],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    /// D1 — Legacy path lookup: a `documents.path` match with
    /// `status='indexed'` is "still grounded". A non-indexed status or a
    /// missing path returns false.
    #[test]
    fn legacy_path_indexed_returns_true_missing_returns_false() {
        let conn = open_in_memory().unwrap();
        insert_doc_indexed(&conn, "documents/gone.md");
        // Flip the status to 'pending' so the legacy existence check fails.
        conn.execute(
            "UPDATE documents SET status = 'pending' WHERE path = ?1",
            ["documents/gone.md"],
        )
        .unwrap();
        assert!(
            !source_ref_is_still_grounded(&conn, "documents/gone.md"),
            "non-indexed status must report not-grounded"
        );

        // Set it back to indexed and re-check.
        conn.execute(
            "UPDATE documents SET status = 'indexed' WHERE path = ?1",
            ["documents/gone.md"],
        )
        .unwrap();
        assert!(
            source_ref_is_still_grounded(&conn, "documents/gone.md"),
            "indexed legacy path must report still-grounded"
        );

        // And a path that doesn't exist at all.
        assert!(
            !source_ref_is_still_grounded(&conn, "documents/missing.md"),
            "unknown legacy path must report not-grounded"
        );
    }

    /// D2 — JSON-shape happy path: at least one referenced chunk exists →
    /// still-grounded.
    #[test]
    fn json_with_live_chunk_returns_true() {
        let conn = open_in_memory().unwrap();
        let doc_id = insert_doc_indexed(&conn, "documents/notes.md");
        let chunk_id = insert_chunk_for_doc(&conn, doc_id, "h_alive");
        let src = format!(
            r#"{{"proposal_id":"p1","evidence":[{{"chunk_id":{chunk_id},"content_hash":"h_alive","quote":"q","start_line":1,"end_line":3}}]}}"#
        );
        assert!(source_ref_is_still_grounded(&conn, &src));
    }

    /// D3 — JSON-shape with all dead chunks → not-grounded. Pins the
    /// "partial evidence keeps the entry" rule's negative: every chunk_id
    /// gone means we soft-delete.
    #[test]
    fn json_with_all_dead_chunks_returns_false() {
        let conn = open_in_memory().unwrap();
        let doc_id = insert_doc_indexed(&conn, "documents/x.md");
        let chunk_id = insert_chunk_for_doc(&conn, doc_id, "h_dead");
        conn.execute("DELETE FROM chunks WHERE id = ?1", [chunk_id])
            .unwrap();
        let src = format!(
            r#"{{"proposal_id":"p1","evidence":[{{"chunk_id":{chunk_id},"content_hash":"h_dead","quote":"q","start_line":1,"end_line":3}}]}}"#
        );
        assert!(
            !source_ref_is_still_grounded(&conn, &src),
            "JSON with all-dead chunks must report not-grounded"
        );
    }

    /// D4 — Empty evidence array → still-grounded. The MANUAL_SOURCE_REF
    /// sentinel has `evidence:[]`; those rows are user_stated and the reconcile
    /// must never delete them based on the source_ref shape.
    #[test]
    fn json_with_empty_evidence_returns_true() {
        let conn = open_in_memory().unwrap();
        assert!(source_ref_is_still_grounded(
            &conn,
            r#"{"proposal_id":null,"evidence":[]}"#
        ));
    }

    /// D6 — Adjudication hold keep-rule (PR #336 T3 M1): a flagged, fully
    /// ungrounded row under `adjudication_hold = 1` is KEPT from the reconcile's
    /// soft-delete even on a settled (V20-stamped) brain — the hold is the
    /// durable "no destructive path until adjudicated" marker, unlike the
    /// V20 pending gate which expires once regrade settles.
    #[test]
    fn adjudication_hold_keeps_ungrounded_row_from_reconcile() {
        let conn = open_in_memory().unwrap();
        // Settle the brain so `v20_regrade_pending` is false — the hold must
        // carry the keep-rule ON ITS OWN.
        conn.execute(
            "INSERT OR IGNORE INTO schema_version (version) VALUES (20)",
            [],
        )
        .unwrap();
        let token = librarian_source_ref_token("fact_hold");
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence,
                 source_type, source_ref, created_at, updated_at, access_count)
             VALUES ('fact_hold','ent','t','b','[]','inferred','librarian_inferred',?1,1,1,0)",
            [&token],
        )
        .unwrap();
        // Dangling chunk ref: demonstrably ungrounded, flagged.
        insert_librarian_evidence(
            &conn,
            "fact_hold",
            "prop_hold",
            r#"{"evidence":[{"chunk_id":999,"content_hash":"h_gone","quote":"q","start_line":1,"end_line":3}],"proposal_id":"prop_hold"}"#,
            true,
            1,
        )
        .unwrap();
        conn.execute(
            "UPDATE librarian_evidence SET adjudication_hold = 1 WHERE entry_id = 'fact_hold'",
            [],
        )
        .unwrap();

        // Held + flagged + fully ungrounded → the reconcile must NOT soft-delete.
        assert!(
            source_ref_is_still_grounded(&conn, &token),
            "held row must be kept from the reconcile's soft-delete on a settled brain"
        );

        // Control: the same row WITHOUT the hold falls (reconcile owns it).
        conn.execute(
            "UPDATE librarian_evidence SET adjudication_hold = 0 WHERE entry_id = 'fact_hold'",
            [],
        )
        .unwrap();
        assert!(
            !source_ref_is_still_grounded(&conn, &token),
            "the same row without the hold must fall to the reconcile (grounding decides)"
        );
    }

    /// D7 — CodeRabbit #336 thread 4539690136: hold blocks the reconcile
    /// INDEPENDENTLY of the flag. Regrade's re-grounding clear is hold-blind
    /// (`SET unanchored = 0`), and the scan/re-anchor swap race can leave a
    /// row at `hold = 1, unanchored = 0`. Grounding may then lapse (chunk
    /// resplit) before the next re-anchor pass clears the stale hold — the
    /// reconcile must still not soft-delete it. The V20 exception stays
    /// conditional on the flag (an UNheld unflagged row grounds strictly).
    #[test]
    fn hold_keeps_unflagged_row_from_reconcile_independently_of_flag() {
        let conn = open_in_memory().unwrap();
        // Settle the brain so `v20_regrade_pending` is false — the hold must
        // carry the keep-rule ON ITS OWN, flag or no flag.
        conn.execute(
            "INSERT OR IGNORE INTO schema_version (version) VALUES (20)",
            [],
        )
        .unwrap();
        let token = librarian_source_ref_token("fact_hold_unflagged");
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence,
                 source_type, source_ref, created_at, updated_at, access_count)
             VALUES ('fact_hold_unflagged','ent','t','b','[]','inferred','librarian_inferred',?1,1,1,0)",
            [&token],
        )
        .unwrap();
        // Held but UNFLAGGED (hold = 1, unanchored = 0 — the regrade race
        // shape), fully ungrounded: demonstrably dead by evidence alone.
        insert_librarian_evidence(
            &conn,
            "fact_hold_unflagged",
            "prop_hu",
            r#"{"evidence":[{"chunk_id":999,"content_hash":"h_gone","quote":"q","start_line":1,"end_line":3}],"proposal_id":"prop_hu"}"#,
            false,
            1,
        )
        .unwrap();
        conn.execute(
            "UPDATE librarian_evidence SET adjudication_hold = 1
              WHERE entry_id = 'fact_hold_unflagged'",
            [],
        )
        .unwrap();

        // Held + unflagged + fully ungrounded → the reconcile must NOT soft-delete.
        assert!(
            source_ref_is_still_grounded(&conn, &token),
            "held-but-unflagged row must be kept from the reconcile's soft-delete"
        );

        // Control: same row WITHOUT the hold falls (grounding decides).
        conn.execute(
            "UPDATE librarian_evidence SET adjudication_hold = 0
              WHERE entry_id = 'fact_hold_unflagged'",
            [],
        )
        .unwrap();
        assert!(
            !source_ref_is_still_grounded(&conn, &token),
            "the same unheld unflagged row must fall to the reconcile (grounding decides)"
        );
    }

    /// D5 — Parse-error defensive branch. JSON-looking-but-malformed input
    /// returns `true` (no soft-delete) rather than false. This is the
    /// Bug A spec-review contract: a row that can't be parsed isn't
    /// *demonstrably* stale — it's a legacy path or a future producer we
    /// don't know about yet. Logging is the right response, not deletion.
    #[test]
    fn malformed_json_returns_true_defensive() {
        let conn = open_in_memory().unwrap();
        assert!(
            source_ref_is_still_grounded(&conn, "{not valid json"),
            "malformed JSON must defensively return true (no soft-delete)"
        );
        // A JSON-shaped value without an `evidence` key also returns true
        // (not a JSON parse failure, but no librarian evidence either).
        assert!(source_ref_is_still_grounded(
            &conn,
            r#"{"proposal_id":"p1"}"#
        ));
        // Empty string and whitespace-only strings also return true.
        assert!(source_ref_is_still_grounded(&conn, ""));
        assert!(source_ref_is_still_grounded(&conn, "   \t  "));
    }

    /// D6 — Defensive DB-error branch. A failing lookup (broken
    /// connection, corrupted schema, lock contention) must NOT be
    /// interpreted as "demonstrably stale" — same policy as the
    /// parse-error branch above. The previous `unwrap_or(None)`
    /// collapsed `Err(...)` into `None` and could over-delete on DB
    /// faults, which is the opposite of what the spec wants. We pin
    /// both call sites here: legacy-path lookup against `documents`
    /// and chunk lookup against `chunks`.
    ///
    /// We provoke the DB error by dropping the underlying table so
    /// the SELECT raises `SqliteFailure` (vs. `NoRows` — that's the
    /// distinction the new match arm is making).
    #[test]
    fn dropped_table_db_error_returns_true_defensive() {
        // Legacy-path branch: documents lookup against a vanished table.
        let conn = open_in_memory().unwrap();
        conn.execute("DROP TABLE documents", [])
            .expect("drop documents");
        assert!(
            source_ref_is_still_grounded(&conn, "documents/anything.md"),
            "legacy-path DB error must defensively return true (no soft-delete)"
        );

        // JSON branch: chunks lookup against a vanished table. Use a
        // shape with a real chunk_id so the code reaches the chunks
        // SELECT before failing on the missing table.
        let conn = open_in_memory().unwrap();
        conn.execute("DROP TABLE chunks", []).expect("drop chunks");
        let src = r#"{"proposal_id":"p1","evidence":[{"chunk_id":1,"content_hash":"h","quote":"q","start_line":1,"end_line":3}]}"#;
        assert!(
            source_ref_is_still_grounded(&conn, src),
            "JSON-path DB error must defensively return true (no soft-delete)"
        );
    }

    /// D7 — the seventh D-test. §2.1 deliberately does not rely on FK CASCADE,
    /// so a token row whose evidence row is missing is a *when*, not an *if*.
    /// The existing defensive posture (parse errors and DB errors are grounded)
    /// extends here: treat as grounded and warn loudly. Never auto-purge.
    #[test]
    fn d7_token_row_without_evidence_is_treated_as_grounded() {
        let conn = open_in_memory().unwrap();
        let token = librarian_source_ref_token("fact_orphan");
        assert!(
            source_ref_is_still_grounded(&conn, &token),
            "a token with no librarian_evidence row must not be soft-deleted"
        );
    }

    /// A token row whose evidence row exists and anchors no live chunk is
    /// demonstrably stale — the reconcile soft-deletes it.
    #[test]
    fn token_row_with_dangling_evidence_is_not_grounded() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence,
                 source_type, source_ref, created_at, updated_at, access_count)
             VALUES ('fact_d','ent','t','b','[]','inferred','librarian_inferred',?1,1,1,0)",
            [librarian_source_ref_token("fact_d")],
        )
        .unwrap();
        insert_librarian_evidence(
            &conn,
            "fact_d",
            "prop_d",
            r#"{"evidence":[{"chunk_id":999,"content_hash":"gone"}],"proposal_id":"prop_d"}"#,
            false,
            1,
        )
        .unwrap();
        assert!(!source_ref_is_still_grounded(
            &conn,
            &librarian_source_ref_token("fact_d")
        ));
    }

    /// Phase-2 revert (spec §2.3): grounding for token rows is strictly
    /// evidence-based. A flagged row whose evidence anchors no live chunk is
    /// NOT grounded — reconcile soft-deletes it, prune finishes it.
    #[test]
    fn phase2_unanchored_rows_with_no_live_chunk_are_not_grounded() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence,
                 source_type, source_ref, created_at, updated_at, access_count)
             VALUES ('fact_u','ent','t','b','[]','inferred','librarian_inferred',?1,1,1,0)",
            [librarian_source_ref_token("fact_u")],
        )
        .unwrap();
        insert_librarian_evidence(
            &conn,
            "fact_u",
            "prop_u",
            r#"{"evidence":[],"proposal_id":"prop_u"}"#,
            true,
            1,
        )
        .unwrap();
        assert!(!source_ref_is_still_grounded(
            &conn,
            &librarian_source_ref_token("fact_u")
        ));
    }

    /// Flagged-but-actually-anchored rows ARE grounded (the re-grade clears
    /// them, but reconcile must also be correct on the flagged value itself).
    #[test]
    fn phase2_flagged_but_anchored_rows_are_grounded() {
        let conn = open_in_memory().unwrap();
        // Seed a live chunk, an entry with a token ref, and a FLAGGED
        // (unanchored=1) evidence row whose JSON carries that live chunk's
        // content_hash — grounding must follow the evidence, not the flag.
        let doc_id = super::tests::seed_document(&conn, "/vault/documents/a.pdf");
        let chunk_id = super::tests::seed_chunk(&conn, doc_id);
        let hash: String = conn
            .query_row(
                "SELECT content_hash FROM chunks WHERE id = ?1",
                [chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence,
                 source_type, source_ref, created_at, updated_at, access_count)
             VALUES ('fact_a','ent','t','b','[]','inferred','librarian_inferred',?1,1,1,0)",
            [librarian_source_ref_token("fact_a")],
        )
        .unwrap();
        insert_librarian_evidence(
            &conn,
            "fact_a",
            "prop_a",
            &format!(r#"{{"evidence":[{{"chunk_id":{chunk_id},"content_hash":"{hash}"}}],"proposal_id":"prop_a"}}"#),
            true,
            1,
        )
        .unwrap();
        assert!(source_ref_is_still_grounded(
            &conn,
            &librarian_source_ref_token("fact_a")
        ));
    }

    // ── #410 doc scope + quote resolution (spec 2026-12-11 §3, §6) ──────────

    /// #410 fixture: one document row; returns its id.
    fn doc_410(conn: &Connection, path: &str) -> i64 {
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES (?1, 'h', 'user_doc', 'indexed')",
            [path],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    /// #410 fixture: one chunk carrying the REAL position-bound hash
    /// (text || path || position); returns (chunk_id, hash).
    fn chunk_410(
        conn: &Connection,
        doc_id: i64,
        path: &str,
        text: &str,
        position: usize,
    ) -> (i64, String) {
        let hash = crate::db::chunk_hash::compute_chunk_hash(text, path, position);
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line,
                                 entity_id, content_hash)
             VALUES (?1, ?2, ?3, 1, 9, 'ent', ?4)",
            rusqlite::params![doc_id, text, position as i64, hash],
        )
        .unwrap();
        (conn.last_insert_rowid(), hash)
    }

    /// #410 fixture: a proposal whose source documents are `doc_ids`
    /// (first = trigger, rest = evidence).
    fn link_proposal_410(conn: &Connection, proposal_id: &str, doc_ids: &[i64]) {
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, model, created_at)
             VALUES (?1, 'new_entity', 'test-model', 1)",
            [proposal_id],
        )
        .unwrap();
        for (i, doc_id) in doc_ids.iter().enumerate() {
            let role = if i == 0 { "trigger" } else { "evidence" };
            conn.execute(
                "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
                 VALUES (?1, ?2, ?3)",
                rusqlite::params![proposal_id, doc_id, role],
            )
            .unwrap();
        }
    }

    /// #410 fixture: a live librarian_inferred entry plus its evidence row on
    /// a settled (V20-stamped) brain; returns the entry's source_ref token.
    fn fact_410(
        conn: &Connection,
        entry_id: &str,
        proposal_id: &str,
        evidence_json: &str,
    ) -> String {
        conn.execute(
            "INSERT OR IGNORE INTO schema_version (version) VALUES (20)",
            [],
        )
        .unwrap();
        let token = librarian_source_ref_token(entry_id);
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence,
                 source_type, source_ref, created_at, updated_at, access_count)
             VALUES (?1,'ent','t','b','[]','inferred','librarian_inferred',?2,1,1,0)",
            rusqlite::params![entry_id, token],
        )
        .unwrap();
        insert_librarian_evidence(conn, entry_id, proposal_id, evidence_json, false, 1).unwrap();
        token
    }

    /// #410 spec §6 test 2 — the "Hash-probe scope pin" (pin, green before
    /// and after; owner ruling 2026-12-12): the hash probe is GLOBAL — an
    /// entry whose evidence hash is live in ANY document stays grounded even
    /// when its own document set misses that document; the doc set can never
    /// narrow the hash probe. A cross-document hash match is unreachable in
    /// live data (the hash binds the path, `chunk_hash.rs:16-26`;
    /// `documents.path` UNIQUE, `schema.rs:33`), so this pin uses a synthetic
    /// shared hash string.
    #[test]
    fn hash_probe_is_global_when_own_doc_set_misses_the_document() {
        let conn = open_in_memory().unwrap();
        let doc_a = doc_410(&conn, "/v/a.md");
        let doc_b = doc_410(&conn, "/v/b.md");
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line,
                                 entity_id, content_hash)
             VALUES (?1, 'unrelated text in another document', 0, 1, 1, 'ent', 'h_shared')",
            [doc_b],
        )
        .unwrap();
        link_proposal_410(&conn, "prop_cross", &[doc_a]);
        let token = fact_410(
            &conn,
            "fact_cross",
            "prop_cross",
            r#"{"evidence":[{"chunk_id":999,"content_hash":"h_shared","quote":"","start_line":1,"end_line":1}],"proposal_id":"prop_cross"}"#,
        );
        assert!(
            source_ref_is_still_grounded(&conn, &token),
            "the hash probe is global: a hash live in any document grounds the entry even when its own document set misses that document (spec §3.1/§6 test 2, owner ruling 2026-12-12)"
        );
    }

    /// #410 pin (green before and after): a hash live in the proposal's own
    /// document still grounds the entry.
    #[test]
    fn same_doc_hash_still_grounds_linked_entry() {
        let conn = open_in_memory().unwrap();
        let doc_a = doc_410(&conn, "/v/a.md");
        let (chunk_id, hash) = chunk_410(&conn, doc_a, "/v/a.md", "kept text", 0);
        link_proposal_410(&conn, "prop_same", &[doc_a]);
        let evidence = serde_json::json!({
            "proposal_id": "prop_same",
            "evidence": [{"chunk_id": chunk_id, "content_hash": hash, "quote": "kept text",
                          "start_line": 1, "end_line": 9}],
        })
        .to_string();
        let token = fact_410(&conn, "fact_same", "prop_same", &evidence);
        assert!(source_ref_is_still_grounded(&conn, &token));
    }

    /// #410 pin (green before and after; spec §3.2 as amended): a blob whose
    /// proposal has no source rows runs no quote fallback and keeps the
    /// global probe.
    #[test]
    fn unlinked_proposal_keeps_global_hash_probe() {
        let conn = open_in_memory().unwrap();
        let doc_b = doc_410(&conn, "/v/b.md");
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line,
                                 entity_id, content_hash)
             VALUES (?1, 'text', 0, 1, 1, 'ent', 'h_global')",
            [doc_b],
        )
        .unwrap();
        let token = fact_410(
            &conn,
            "fact_unlinked",
            "prop_unlinked",
            r#"{"evidence":[{"chunk_id":999,"content_hash":"h_global","quote":"","start_line":1,"end_line":1}],"proposal_id":"prop_unlinked"}"#,
        );
        assert!(source_ref_is_still_grounded(&conn, &token));
    }

    /// The #410 resplit fixture: a long quote (the librarian quotes the WHOLE
    /// old chunk) and a current chunk that holds only its first twelve
    /// sentences, re-cased and re-wrapped. The full quote fits no chunk, so
    /// only tier 2 (the normalized 60-char prefix) can resolve it.
    fn resplit_410() -> (String, String) {
        let mut quote = String::new();
        for i in 0..40 {
            quote.push_str(&format!(
                "Word number {i} in the long, decisive quote text. "
            ));
        }
        let mut chunk_text = String::new();
        for i in 0..12 {
            chunk_text.push_str(&format!(
                "WORD  NUMBER {i} IN THE long decisive\nquote text,\n"
            ));
        }
        (quote, chunk_text)
    }

    fn dead_hash_evidence_410(proposal_id: &str, quote: &str) -> String {
        serde_json::json!({
            "proposal_id": proposal_id,
            "evidence": [{"chunk_id": 999, "content_hash": "dead_hash_410", "quote": quote,
                          "start_line": 10, "end_line": 20}],
        })
        .to_string()
    }

    /// #410 spec §6 test 1, verdict half (RED before Task 3): a re-chunked
    /// entry whose hash died but whose quote tier-2-resolves in its own
    /// document stays grounded.
    #[test]
    fn rechunked_same_doc_quote_keeps_entry_grounded() {
        let conn = open_in_memory().unwrap();
        let path = "/v/rechunked.md";
        let doc = doc_410(&conn, path);
        let (quote, chunk_text) = resplit_410();
        chunk_410(&conn, doc, path, &chunk_text, 3);
        link_proposal_410(&conn, "prop_rechunk", &[doc]);
        let token = fact_410(
            &conn,
            "fact_rechunk",
            "prop_rechunk",
            &dead_hash_evidence_410("prop_rechunk", &quote),
        );
        assert!(
            source_ref_is_still_grounded(&conn, &token),
            "a hash-dead entry whose quote resolves in its own document must stay grounded (spec §3.2)"
        );
    }

    /// #410 end to end (RED before Task 3): the reconcile sweep keeps the
    /// quote-resolvable entry. `allow_bulk` is set because a one-row
    /// selection whose only row is doomed trips the breaker
    /// (doomed == selection), which would hide the pre-fix soft-delete.
    #[test]
    fn reconcile_sweep_keeps_quote_resolvable_entry() {
        let mut conn = open_in_memory().unwrap();
        let path = "/v/sweep.md";
        let doc = doc_410(&conn, path);
        let (quote, chunk_text) = resplit_410();
        chunk_410(&conn, doc, path, &chunk_text, 3);
        link_proposal_410(&conn, "prop_sweep", &[doc]);
        fact_410(
            &conn,
            "fact_sweep",
            "prop_sweep",
            &dead_hash_evidence_410("prop_sweep", &quote),
        );
        let summary = crate::db::reconcile::reconcile_invalid_sources_conn_opts(
            &mut conn,
            std::path::PathBuf::new(),
            crate::db::reconcile::ReconcileOpts { allow_bulk: true },
        )
        .unwrap();
        assert_eq!(summary.evaluated, 1);
        assert_eq!(
            summary.soft_deleted, 0,
            "the sweep must keep an entry whose quote resolves in its own document (#410)"
        );
        let deleted_at: Option<i64> = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'fact_sweep'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(deleted_at.is_none());
    }

    /// #410 spec §6 test 5 (pin, green before and after): a quote that
    /// resolves nowhere in the entry's documents still falls.
    #[test]
    fn quote_resolving_nowhere_still_falls() {
        let conn = open_in_memory().unwrap();
        let path = "/v/edited.md";
        let doc = doc_410(&conn, path);
        chunk_410(
            &conn,
            doc,
            path,
            "completely rewritten words with nothing in common",
            0,
        );
        link_proposal_410(&conn, "prop_edited", &[doc]);
        let token = fact_410(
            &conn,
            "fact_edited",
            "prop_edited",
            &dead_hash_evidence_410("prop_edited", "the decisive quote here"),
        );
        assert!(!source_ref_is_still_grounded(&conn, &token));
    }

    /// #410 spec §3.2 step 5 (pin, green before and after): an ambiguous
    /// same-doc match never silently rescues.
    #[test]
    fn ambiguous_same_doc_quote_does_not_rescue() {
        let conn = open_in_memory().unwrap();
        let path = "/v/twice.md";
        let doc = doc_410(&conn, path);
        chunk_410(&conn, doc, path, "intro the decisive quote here", 0);
        chunk_410(&conn, doc, path, "the decisive quote here again", 1);
        link_proposal_410(&conn, "prop_twice", &[doc]);
        let token = fact_410(
            &conn,
            "fact_twice",
            "prop_twice",
            &dead_hash_evidence_410("prop_twice", "the decisive quote here"),
        );
        assert!(!source_ref_is_still_grounded(&conn, &token));
    }

    /// #491 CodeRabbit major (RED before the tier-carry fix): a deposit
    /// fact whose evidence hash died in a re-chunk passes the commit gate
    /// through the quote fallback — and the admitted entry must still carry
    /// `wiki.deposit_default_tier`, not land unclassified (NULL tier). The
    /// fallback resolves the quote to a live chunk in the deposit document;
    /// the tier lookup previously saw only the dead original anchor.
    #[test]
    fn commit_fact_add_quote_fallback_carries_deposit_tier() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-qtd", "Quote Tier Entity", "summary", 100);
        let path = "immutable-source-files/agents/deposit-note.md";
        let doc_id = doc_410(&conn, path);
        let (quote, chunk_text) = resplit_410();
        chunk_410(&conn, doc_id, path, &chunk_text, 3);
        link_proposal_410(&conn, "prop-test", &[doc_id]);
        let evidence = vec![StoredEvidenceChunk {
            chunk_id: None,
            content_hash: "dead_hash_qtd".into(),
            quote,
            start_line: Some(10),
            end_line: Some(20),
            source_kind: None,
        }];
        let mut ctx = test_ctx("ent-qtd");
        let item = fact_add_item_with_payload("Deposit fact via quote fallback.", None, evidence);
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(
            matches!(outcome, FactAddOutcome::Applied),
            "the quote fallback grounds the evidence, so the fact must be applied, not skipped"
        );
        let entry_id = ctx.committed.last().unwrap().record_id.clone();
        let tier: Option<String> = conn
            .query_row(
                "SELECT tier FROM llm_wiki_entries WHERE id = ?1",
                [&entry_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            tier.as_deref(),
            Some(crate::config::DEFAULT_DEPOSIT_TIER),
            "a fact admitted via the quote fallback on a deposit document carries the deposit default tier (#491)"
        );
    }

    /// #491 CodeRabbit round 2 (RED before the all-quotes fix): with every
    /// original anchor dead, classification must see ALL uniquely grounded
    /// quote matches — an ordinary-document quote resolving first must not
    /// mask a deposit-document quote that also grounds the fact. Parity
    /// with `deposit_origin_tier`, which classifies from any deposit
    /// evidence item.
    #[test]
    fn commit_fact_add_quote_fallback_deposit_tier_checks_all_quotes() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-qtd2", "Quote Tier Entity 2", "summary", 100);
        let ordinary_path = "/v/ordinary-qtd.md";
        let deposit_path = "immutable-source-files/agents/deposit-note.md";
        let ordinary_doc = doc_410(&conn, ordinary_path);
        let deposit_doc = doc_410(&conn, deposit_path);
        let ordinary_text = "Ordinary document body sentence one. Ordinary document body sentence two. \
                             Ordinary document body sentence three. Ordinary document body sentence four.";
        chunk_410(&conn, ordinary_doc, ordinary_path, ordinary_text, 0);
        let (deposit_quote, deposit_chunk_text) = resplit_410();
        chunk_410(&conn, deposit_doc, deposit_path, &deposit_chunk_text, 0);
        link_proposal_410(&conn, "prop-test", &[ordinary_doc, deposit_doc]);
        let evidence = vec![
            StoredEvidenceChunk {
                chunk_id: None,
                content_hash: "dead_hash_ord".into(),
                quote: ordinary_text.to_string(),
                start_line: Some(1),
                end_line: Some(4),
                source_kind: None,
            },
            StoredEvidenceChunk {
                chunk_id: None,
                content_hash: "dead_hash_dep".into(),
                quote: deposit_quote,
                start_line: Some(10),
                end_line: Some(20),
                source_kind: None,
            },
        ];
        let mut ctx = test_ctx("ent-qtd2");
        let item = fact_add_item_with_payload("Mixed-origin deposit fact.", None, evidence);
        let outcome = commit_fact_add(&conn, &mut ctx, &item, &item.payload).unwrap();
        assert!(
            matches!(outcome, FactAddOutcome::Applied),
            "the deposit-document quote grounds the evidence"
        );
        let entry_id = ctx.committed.last().unwrap().record_id.clone();
        let tier: Option<String> = conn
            .query_row(
                "SELECT tier FROM llm_wiki_entries WHERE id = ?1",
                [&entry_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            tier.as_deref(),
            Some(crate::config::DEFAULT_DEPOSIT_TIER),
            "an ordinary quote resolving first must not mask the deposit quote (#491 round 2)"
        );
    }

    /// T4 cycle-1 item 6a (pin): an UNLINKED proposal (no
    /// `curated_proposal_sources` rows → `DocScope::Global`) gets NO quote
    /// fallback even when the quote is nonempty and matches a live chunk
    /// brain-wide — global quote resolution is rejected (spec §7). The
    /// pre-existing unlinked pin used an empty quote, so only this guard
    /// carried the nonempty case; this test pins the guard itself.
    #[test]
    fn unlinked_proposal_with_quote_gets_no_fallback() {
        let conn = open_in_memory().unwrap();
        let doc = doc_410(&conn, "/v/unlinked-qtd.md");
        let text = "Unlinked proposal body sentence one. Unlinked proposal body sentence two. \
                    Unlinked proposal body sentence three. Unlinked proposal body sentence four.";
        chunk_410(&conn, doc, "/v/unlinked-qtd.md", text, 0);
        let token = fact_410(
            &conn,
            "fact_unlinked_qtd",
            "prop_never_linked",
            &dead_hash_evidence_410("prop_never_linked", text),
        );
        assert!(!source_ref_is_still_grounded(&conn, &token));
    }

    /// T4 cycle-1 item 6b (pin): the fallback searches ONLY the proposal's
    /// source documents — a quote that survives in a document OUTSIDE the
    /// proposal's doc set does not ground (spec §3.2/§7).
    #[test]
    fn quote_outside_doc_set_does_not_ground() {
        let conn = open_in_memory().unwrap();
        let doc_a = doc_410(&conn, "/v/in-scope.md");
        let doc_b = doc_410(&conn, "/v/out-of-scope.md");
        let text = "Out-of-scope body sentence one. Out-of-scope body sentence two. \
                    Out-of-scope body sentence three. Out-of-scope body sentence four.";
        chunk_410(&conn, doc_b, "/v/out-of-scope.md", text, 0);
        link_proposal_410(&conn, "prop_scope", &[doc_a]);
        let token = fact_410(
            &conn,
            "fact_scope",
            "prop_scope",
            &dead_hash_evidence_410("prop_scope", text),
        );
        assert!(!source_ref_is_still_grounded(&conn, &token));
    }

    /// T4 cycle-1 item 6c (pin): a unique quote match whose stored chunk
    /// hash no longer reproduces from the chunk's CURRENT inputs is drift
    /// (`QuoteMatch::HashMismatch`) and never rescues — drifted content is
    /// never admitted by the fallback (spec §3.2, never a silent rescue).
    /// Only the ambiguous case was pinned before; this pins the drift
    /// verdict on the grounding path.
    #[test]
    fn drifted_quote_match_does_not_rescue() {
        let conn = open_in_memory().unwrap();
        let path = "/v/drifted.md";
        let doc = doc_410(&conn, path);
        let text = "Drifted body sentence one. Drifted body sentence two. \
                    Drifted body sentence three. Drifted body sentence four.";
        chunk_410(&conn, doc, path, text, 0);
        // Move the chunk's position: the stored hash no longer reproduces
        // from the current (text, path, position) inputs, while the quote
        // still uniquely matches the chunk's normalized text.
        conn.execute("UPDATE chunks SET position = position + 7", [])
            .unwrap();
        link_proposal_410(&conn, "prop_drift", &[doc]);
        let token = fact_410(
            &conn,
            "fact_drift",
            "prop_drift",
            &dead_hash_evidence_410("prop_drift", text),
        );
        assert!(!source_ref_is_still_grounded(&conn, &token));
    }
}
