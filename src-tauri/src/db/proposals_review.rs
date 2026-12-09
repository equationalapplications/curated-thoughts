//! Shared proposals review core — Human Verification Gate (hvg) Task 3.
//!
//! `review_approve` / `review_reject` are thin compositions over
//! [`crate::db::commit::resolve_proposal`] with `auto_approve: false`
//! semantics: approvals resolve at AGENT tier — `source_type` is
//! `librarian_inferred` (or `user_stated` via the app-attested arm), NEVER
//! `user_confirmed` (spec §3.7-A: only the desktop surface confers the
//! human stamp) — and summary-update conflicts SURFACE in
//! [`ReviewOutcome::conflicts`] instead of being silently skipped. This
//! core serves the CLI `proposals review` loop and internal callers; the
//! old write-side MCP tool and `ct approve` are REMOVED (PR #201, commit
//! `47423003`; INTENT rule 1: they must not return).
//!
//! Embedding posture: an approved `fact_add` that lands NULL-embedded is
//! invisible to semantic retrieval until something re-embeds it, and the
//! runtime `embed_sweep` that would do so runs ONLY inside the Tauri app
//! (`lib::run_embedding_sweep` takes a `DbState`). A headless `--mcp` process
//! has no sweep at all, so "the sweep will fill it" is not an available
//! fallback there. Both review surfaces therefore supply embeddings:
//! [`review_approve_with`] embeds inline (embed profile handed via
//! `ReviewOptions::embed_profile`; the CLI holds no lock), and [`load_review_embed_inputs`] + [`embed_review_inputs`] let the
//! MCP tool compute them OUTSIDE its write lock and hand them to
//! [`ReviewOptions::entry_embeddings`].
//! Both are best-effort: a failed embed still commits, leaving NULL.

use crate::db::commit::{
    load_items, precompute_entry_embeddings, resolve_proposal, EntryEmbeddings, ResolveAudit,
    ResolveOptions,
};
use crate::db::proposals::{get_proposal_detail, ItemDecision, ItemDecisionKind};
use crate::embedder::EmbedProfile;
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;

/// Reason recorded when a reviewer rejects without giving one. Canonical here
/// so the CLI loop and the MCP decide tool cannot drift to different wording
/// for the same decision.
pub const DEFAULT_REJECT_REASON: &str = "Rejected during review";

/// What a review decision did, at the granularity the review surfaces need.
#[derive(Debug, Clone, Serialize)]
pub struct ReviewOutcome {
    pub proposal_id: String,
    pub status: String,
    /// Number of proposal items that landed as accepted in the resolver.
    pub committed: usize,
    /// Item ids that hit the summary-update conflict path (entity mutated
    /// after the proposal was raised). Never silently skipped: the reviewer
    /// must see them (spec §2).
    pub conflicts: Vec<String>,
    pub reviewed_by: String,
}

/// One row of the review queue.
#[derive(Debug, Clone, Serialize)]
pub struct PendingReviewItem {
    pub proposal_id: String,
    pub proposed_name: Option<String>,
    pub kind: String,
    pub item_count: usize,
    pub evidence_chunks: usize,
    pub source_docs: Vec<String>,
    pub deleted_source_docs: Vec<String>,
    pub created_at: i64,
    /// PR #441 T4 review item 3: the row is a ROUTED correction — a
    /// person's decision, undecidable off-app (y/n will refuse).
    pub routed: bool,
}

/// The operator's OS account — `USER`, or `USERNAME` on Windows, which has no
/// standard `USER`. A set-but-blank value is treated as unset: persisting an
/// empty string would erase reviewer attribution just as silently as `NULL`.
///
/// Shared by every review surface so "who reviewed this" means the same thing
/// in the CLI and over MCP.
pub fn os_account() -> Option<String> {
    // PR #441 CodeRabbit review (MAJOR): `desktop-ui` is the RESERVED app
    // label (`DESKTOP_REVIEWER`). An OS account literally named
    // `desktop-ui` must never masquerade as the app — a CLI review approval
    // stamped with it would clear the person's `signature_list` (the
    // signing filter excludes the desktop term) and misattribute area
    // renames. Filter it at the source, INSIDE the scan (PR #441 T4
    // review item 7): a `USER=desktop-ui` with a valid `USERNAME` must
    // yield the next candidate, not give up to the fallback — and the
    // reserved label itself never becomes the account.
    ["USER", "USERNAME"].iter().find_map(|key| {
        std::env::var(key).ok().filter(|value| {
            !value.trim().is_empty() && value != crate::proposals_api::DESKTOP_REVIEWER
        })
    })
}

/// How a review surface wants its decision resolved.
///
/// Every field is optional and `Default` is the plain shape; the surfaces
/// differ only in how they supply embeddings and whether the decision is an
/// audited tool call.
#[derive(Debug, Clone, Default)]
pub struct ReviewOptions {
    /// Embed inline, inside the resolver. For callers holding no lock (the CLI).
    pub embed_profile: Option<EmbedProfile>,
    /// Embeddings computed by the caller OUTSIDE its write lock, via
    /// [`precompute_review_embeddings`]. Takes precedence over `embed_profile`
    /// in the resolver.
    pub entry_embeddings: Option<EntryEmbeddings>,
    /// Audit row to write in the resolution transaction (curated tool calls).
    pub audit: Option<ResolveAudit>,
    /// All-accept decisions preloaded by the caller OUTSIDE its write lock
    /// (via [`load_review_embed_inputs`]) — the same three-phase shape as
    /// `entry_embeddings` (PR #201 review finding 6): `get_proposal_detail`
    /// hydrates every evidence chunk, and the MCP decide tool holds the RW
    /// connection mutex for the whole resolve, so loading them under the lock
    /// queues every other curated write tool behind per-chunk SELECTs for
    /// nothing. The resolver re-checks pending-ness in its own transaction,
    /// so a stale preload fails cleanly instead of double-resolving.
    pub decisions: Option<Vec<ItemDecision>>,
    /// `wiki.deposit_default_tier` resolved by the caller OUTSIDE its write
    /// lock (path resolution + config.json read/parse — filesystem I/O the
    /// MCP decide tool must not do under the RW mutex). `None` means "not
    /// preloaded": the resolver then reads the on-disk config itself, which
    /// is fine for lock-free callers (the CLI).
    pub deposit_default_tier: Option<String>,
}

/// A human/agent-under-rules review decision: resolve the proposal through
/// the shared resolver with `auto_approve: false` and stamp the reviewer.
///
/// Every pending item is accepted (an all-accept decision set is built from
/// the live proposal rows); the resolver still rejects items whose own commit
/// path refuses them (e.g. summary-update conflicts), and those surface in
/// `conflicts`.
pub fn review_approve(
    conn: &mut Connection,
    proposal_id: &str,
    reviewed_by: &str,
) -> Result<ReviewOutcome> {
    review_approve_with(conn, proposal_id, reviewed_by, ReviewOptions::default())
}

/// The routed-correction refusal (PR #441 owner ruling 2026-12-04, Q3 =
/// No): byte-shared by every off-app guard site so the message cannot
/// drift (T3 review item 5).
pub(crate) const ROUTED_REFUSAL: &str = "this routed correction is a person's decision: review and sign it in the Curated Thoughts desktop app — off-app review surfaces (CLI review included) cannot decide it, reject included";

/// Pure routed-verdict predicate (T3 item 5 / T4 item 3): the row is a
/// routed correction iff `model = PRECEDENCE_MODEL` and `reasoning`
/// starts with `route/`. Single definition — `is_routed_correction`
/// applies it to a queried row, `pending_review_queue` applies it to the
/// fields it already selected.
pub(crate) fn is_routed_verdict(model: Option<&str>, reasoning: Option<&str>) -> bool {
    model == Some(crate::librarian::supersession::PRECEDENCE_MODEL)
        && reasoning.is_some_and(|r| r.starts_with("route/"))
}

/// True when the proposal is a ROUTED correction (the fixed rules'
/// proposal against a human-tier fact), read from the row. Single
/// definition for every Rust guard site (resolver + item-less early
/// path) so the predicate cannot drift (T3 review item 5). The
/// `signature_list` SQL site keeps its `LIKE 'route/%'` for the JOIN:
/// LIKE is ASCII case-insensitive while `starts_with` is exact, but
/// routed verdict strings are lowercase (`librarian/precedence.rs:67`
/// `Self::Route => "route"` routing), so the two cannot diverge.
pub(crate) fn is_routed_correction(conn: &Connection, proposal_id: &str) -> rusqlite::Result<bool> {
    let (model, reasoning): (Option<String>, Option<String>) = conn.query_row(
        "SELECT model, reasoning FROM curated_proposals WHERE id = ?1",
        [proposal_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(is_routed_verdict(model.as_deref(), reasoning.as_deref()))
}

/// [`review_approve`] with write-time entry embedding.
///
/// `embed_profile` is forwarded to the resolver exactly as the desktop
/// approve does: best-effort, so a failed embed still commits the proposal
/// and leaves the NULL blob for a later re-embed. No production caller
/// remains — the CLI review loop resolves through `run_review_decision` →
/// `review_approve_with`, handing the embed profile via
/// `ReviewOptions::embed_profile` (T3 review item 3). Kept `pub` for the
/// internal-API shape it documents; docs re-pointed, not silently stale.
pub fn review_approve_with_profile(
    conn: &mut Connection,
    proposal_id: &str,
    reviewed_by: &str,
    embed_profile: Option<EmbedProfile>,
) -> Result<ReviewOutcome> {
    review_approve_with(
        conn,
        proposal_id,
        reviewed_by,
        ReviewOptions {
            embed_profile,
            ..Default::default()
        },
    )
}

/// [`review_approve`] with the full option set.
pub fn review_approve_with(
    conn: &mut Connection,
    proposal_id: &str,
    reviewed_by: &str,
    opts: ReviewOptions,
) -> Result<ReviewOutcome> {
    let decisions = match opts.decisions {
        Some(d) => d,
        None => load_accept_all_decisions(conn, proposal_id)?,
    };
    let result = resolve_proposal(
        conn,
        proposal_id,
        &decisions,
        None,
        ResolveOptions {
            auto_approve: false,
            // Agent surface (CLI `proposals review` / MCP / internal API):
            // never confers the human tier (spec §3.7-A) — resolves at agent
            // tier and writes `approved_at_agent_tier`.
            human_surface: false,
            reviewed_by: Some(reviewed_by.to_string()),
            embed_profile: opts.embed_profile,
            entry_embeddings: opts.entry_embeddings,
            audit: opts.audit,
            // Honour the on-disk `wiki.deposit_default_tier`, like every other
            // resolve path (desk, CLI approve, legacy shim, librarian). Without
            // it the resolver falls back to the shipped DEFAULT_DEPOSIT_TIER and
            // an operator who set `fact` would silently get deposit entries in
            // `wisdom` — but only when they approved through a review surface.
            // Lock-holding callers preload it (`ReviewOptions::deposit_default_tier`)
            // so no filesystem I/O happens under their mutex.
            deposit_default_tier: Some(
                opts.deposit_default_tier
                    .unwrap_or_else(crate::config::BrainConfig::deposit_default_tier_on_disk),
            ),
        },
    )?;
    Ok(ReviewOutcome {
        proposal_id: proposal_id.to_string(),
        status: result.proposal_status,
        committed: result.committed.len(),
        conflicts: result.conflicts,
        reviewed_by: reviewed_by.to_string(),
    })
}

/// Reject every pending item in the proposal and record `reason` in
/// `curated_proposals.reject_reason`. Writes no `llm_wiki_entries`.
///
/// `reject_reason` is forwarded to the resolver's final UPDATE, which the
/// in-tx pending guard (Task 2) makes atomic against concurrent decisions.
pub fn review_reject(
    conn: &mut Connection,
    proposal_id: &str,
    reviewed_by: &str,
    reason: &str,
) -> Result<ReviewOutcome> {
    review_reject_with(
        conn,
        proposal_id,
        reviewed_by,
        reason,
        ReviewOptions::default(),
    )
}

/// [`review_reject`] with the full option set.
///
/// No `deposit_default_tier` and no embeddings: an all-reject resolution
/// writes no entries, so neither would ever be read.
pub fn review_reject_with(
    conn: &mut Connection,
    proposal_id: &str,
    reviewed_by: &str,
    reason: &str,
    opts: ReviewOptions,
) -> Result<ReviewOutcome> {
    // Item-less pending proposals (PR #201 review finding 3): rows written by
    // older binaries predate the insert-time guard and are listed by every
    // review surface, yet `load_accept_all_decisions` bails on their empty
    // item set — permanently un-approvable AND un-rejectable through any
    // surface; only raw SQL could clear them. Rejecting is the cleanup: no
    // items exist to accept, so nothing is lost, and the guarded UPDATE keeps
    // the same in-transaction pending semantics as
    // `finalize_proposal_status_guarded`.
    if let Some((status, item_count)) = proposal_status_and_item_count(conn, proposal_id)? {
        if status != "pending" {
            bail!("proposal {proposal_id} is not pending: {status}");
        }
        if item_count == 0 {
            // PR #441 routed guard on the early path: review_reject_with is
            // an OFF-APP surface (human_surface: false by construction), so
            // an item-less routed row (legacy shape; normal routed
            // proposals carry exactly one item, W4) still cannot be
            // rejected here. Same refusal text as the resolver-side guard.
            if is_routed_correction(conn, proposal_id)? {
                bail!(ROUTED_REFUSAL);
            }
            return reject_itemless_proposal(
                conn,
                proposal_id,
                reviewed_by,
                reason,
                opts.audit.as_ref(),
            );
        }
    }
    let decisions = match opts.decisions {
        Some(d) => d,
        None => load_accept_all_decisions(conn, proposal_id)?,
    };
    let rejected: Vec<ItemDecision> = decisions
        .into_iter()
        .map(|mut d| {
            d.decision = ItemDecisionKind::Reject;
            d
        })
        .collect();
    let result = resolve_proposal(
        conn,
        proposal_id,
        &rejected,
        Some(reason),
        ResolveOptions {
            auto_approve: false,
            reviewed_by: Some(reviewed_by.to_string()),
            // Agent surface — explicit arm-2 posture (spec §3.7-A).
            human_surface: false,
            audit: opts.audit,
            ..Default::default()
        },
    )?;
    Ok(ReviewOutcome {
        proposal_id: proposal_id.to_string(),
        status: result.proposal_status,
        committed: result.committed.len(),
        conflicts: result.conflicts,
        reviewed_by: reviewed_by.to_string(),
    })
}

/// `(status, item_count)` for a proposal, or `None` when the id matches no
/// row. One query so the item-less pre-check in [`review_reject_with`] does
/// not pay a second `get_proposal_detail` (per-evidence hydration) just to
/// count items.
fn proposal_status_and_item_count(
    conn: &Connection,
    proposal_id: &str,
) -> Result<Option<(String, i64)>> {
    conn.query_row(
        "SELECT p.status,
                (SELECT COUNT(*) FROM curated_proposal_items i WHERE i.proposal_id = p.id)
         FROM curated_proposals p WHERE p.id = ?1",
        [proposal_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(Into::into)
}

/// Reject a pending item-less proposal directly (see the pre-check in
/// [`review_reject_with`]). One transaction: the guarded UPDATE (pending
/// re-checked in the WHERE, exactly like the resolver's finalizer) plus the
/// fail-closed audit insert, if any.
fn reject_itemless_proposal(
    conn: &mut Connection,
    proposal_id: &str,
    reviewed_by: &str,
    reason: &str,
    audit: Option<&ResolveAudit>,
) -> Result<ReviewOutcome> {
    let now_secs = crate::db::commit::now_timestamps().0;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let changed = tx.execute(
        "UPDATE curated_proposals
         SET status = 'rejected', resolved_at = ?1, reject_reason = ?2, reviewed_by = ?3
         WHERE id = ?4 AND status = 'pending'",
        params![now_secs, reason, reviewed_by, proposal_id],
    )?;
    if changed != 1 {
        bail!("proposal {proposal_id} already resolved (concurrent or repeated decision)");
    }
    if let Some(audit) = audit {
        crate::db::commit::log_agent_access_checked(
            &tx,
            &audit.client,
            &audit.tool,
            Some(proposal_id),
            &audit.operation,
        )?;
    }
    tx.commit()?;
    Ok(ReviewOutcome {
        proposal_id: proposal_id.to_string(),
        status: "rejected".to_string(),
        committed: 0,
        conflicts: Vec::new(),
        reviewed_by: reviewed_by.to_string(),
    })
}

/// Items + all-accept decisions for a review, loaded under whatever read lock
/// the caller holds and carried ACROSS the lock drop.
///
/// Exists so a caller that resolves under a write lock (the MCP decide tool,
/// whose `with_rw` closure holds the RW connection mutex) can pay the blocking
/// embedder round-trip while holding NO lock at all: load with
/// [`load_review_embed_inputs`], drop the guard, embed with
/// [`embed_review_inputs`], then hand the map to
/// [`ReviewOptions::entry_embeddings`]. Same three-phase shape the desk's
/// `resolve_proposal_cmd` uses to stay off the app-level mutex — split in two
/// so the read guard is never held across the network call.
pub struct ReviewEmbedInputs {
    items: Vec<crate::db::commit::LoadedItem>,
    decisions: Vec<ItemDecision>,
}

impl ReviewEmbedInputs {
    /// The preloaded all-accept decisions. Hand these to
    /// [`ReviewOptions::decisions`] when resolving under a write lock, so the
    /// resolver skips its own `get_proposal_detail` pass (per-evidence
    /// hydration) inside the lock (PR #201 review finding 6).
    pub fn into_decisions(self) -> Vec<ItemDecision> {
        self.decisions
    }
}

/// Phase 1: load the proposal's items and all-accept decisions. Cheap (two
/// SELECTs) and safe to run under a read lock. Errors if the proposal is not
/// pending, so a doomed decision fails before any write lock is taken.
pub fn load_review_embed_inputs(conn: &Connection, proposal_id: &str) -> Result<ReviewEmbedInputs> {
    let decisions = load_accept_all_decisions(conn, proposal_id)?;
    let items = load_items(conn, proposal_id)?;
    Ok(ReviewEmbedInputs { items, decisions })
}

/// Phase 2: the blocking embedder round-trip. Takes no connection — call it
/// with every database lock released.
///
/// Best-effort in the same way the resolver's internal precompute is: items
/// the embedder could not handle are simply absent from the map and land NULL.
pub fn embed_review_inputs(
    inputs: &ReviewEmbedInputs,
    profile: Option<&EmbedProfile>,
) -> EntryEmbeddings {
    precompute_entry_embeddings(&inputs.items, &inputs.decisions, profile)
}

/// The review queue: proposals in the requested status, oldest first.
///
/// Counts are derived from the live `curated_proposal_items` rows
/// (`item_count`, `evidence_chunks` — the latter summed across each item's
/// stored evidence array via JSON1), and `source_docs` from the joined
/// documents table, trigger role first (same ordering as the review shim).
pub fn pending_review_queue(
    conn: &Connection,
    status: &str,
    limit: usize,
) -> Result<Vec<PendingReviewItem>> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.proposed_name, p.kind, p.created_at, p.model, p.reasoning,
                (SELECT COUNT(*) FROM curated_proposal_items i WHERE i.proposal_id = p.id),
                COALESCE((SELECT SUM(json_array_length(i.evidence))
                          FROM curated_proposal_items i WHERE i.proposal_id = p.id), 0)
         FROM curated_proposals p
         WHERE p.status = ?1
         ORDER BY p.created_at ASC, p.id ASC
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![status, limit as i64], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, Option<String>>(4)?,
            r.get::<_, Option<String>>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, i64>(7)?,
        ))
    })?;

    let mut out = Vec::new();
    for row in rows {
        let (
            proposal_id,
            proposed_name,
            kind,
            created_at,
            model,
            reasoning,
            item_count,
            evidence_chunks,
        ) = row?;
        // PR #441 T4 review item 3: surface routed corrections on the CLI
        // queue so the operator knows up front that y/n will refuse — the
        // row is a person's decision, app-only. Same predicate as the
        // resolver guard (`is_routed_verdict`, shared with
        // `is_routed_correction`).
        let routed = is_routed_verdict(model.as_deref(), reasoning.as_deref());
        let docs = crate::db::proposals::source_paths_for_proposal(conn, &proposal_id)?;
        let deleted_docs =
            crate::db::proposals::deleted_source_paths_for_proposal(conn, &proposal_id)?;
        out.push(PendingReviewItem {
            routed,
            proposal_id,
            proposed_name,
            kind,
            item_count: item_count.max(0) as usize,
            evidence_chunks: evidence_chunks.max(0) as usize,
            source_docs: docs,
            deleted_source_docs: deleted_docs,
            created_at,
        });
    }
    Ok(out)
}

/// All-accept decisions over the proposal's live items. `get_proposal_detail`
/// is the read model the review surfaces use, so the decision set is built
/// from the same view (and inherits its JSON/deleted-source validation).
fn load_accept_all_decisions(conn: &Connection, proposal_id: &str) -> Result<Vec<ItemDecision>> {
    let detail = get_proposal_detail(conn, proposal_id)?
        .with_context(|| format!("proposal {proposal_id} not found"))?;
    if detail.status != "pending" {
        bail!("proposal {proposal_id} is not pending: {}", detail.status);
    }
    if detail.items.is_empty() {
        bail!("proposal {proposal_id} has no items");
    }
    Ok(detail
        .items
        .iter()
        .map(|item| ItemDecision {
            item_id: item.id.clone(),
            decision: ItemDecisionKind::Accept,
            edited_payload: None,
        })
        .collect())
}

/// Reject-decision set for a caller hoisting work OUT of its write lock (the
/// MCP decide tool). Unlike [`load_accept_all_decisions`] this never touches
/// `get_proposal_detail`: an all-reject resolution reads no evidence, so the
/// per-chunk hydration would be pure lock-queueing cost. And an item-less
/// pending row yields `Ok(vec![])` instead of erroring — [`review_reject_with`]'s
/// item-less pre-check runs before the decision set is consulted, so the empty
/// set routes the row to [`reject_itemless_proposal`] rather than wedging the
/// MCP reject the way it did before finding 3's fix (the CLI path never
/// hoisted, so it was already clear).
pub fn load_reject_decisions(conn: &Connection, proposal_id: &str) -> Result<Vec<ItemDecision>> {
    let status: Option<String> = conn
        .query_row(
            "SELECT status FROM curated_proposals WHERE id = ?1",
            [proposal_id],
            |r| r.get(0),
        )
        .optional()?;
    match status.as_deref() {
        None => bail!("proposal {proposal_id} not found"),
        Some(s) if s != "pending" => bail!("proposal {proposal_id} is not pending: {s}"),
        _ => {}
    }
    let mut stmt = conn.prepare("SELECT id FROM curated_proposal_items WHERE proposal_id = ?1")?;
    let ids = stmt.query_map([proposal_id], |r| r.get::<_, String>(0))?;
    Ok(ids
        .collect::<std::result::Result<Vec<_>, _>>()?
        .into_iter()
        .map(|item_id| ItemDecision {
            item_id,
            decision: ItemDecisionKind::Reject,
            edited_payload: None,
        })
        .collect())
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
    use crate::db::queries::{insert_chunk, upsert_document};
    use rusqlite::params;

    /// Run `body` with brain-path resolution redirected into a temp dir.
    ///
    /// Approving reads `wiki.deposit_default_tier` from the resolved config
    /// (like every other resolve path), so an unredirected test would resolve
    /// the LIVE `~/.brain` (issue #178). Same guard the review-shim tests use.
    fn with_brain<T>(body: impl FnOnce() -> T) -> T {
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

    fn seed_document(conn: &Connection, path: &str) -> i64 {
        upsert_document(conn, path, "hash").unwrap()
    }

    fn seed_chunk(conn: &Connection, doc_id: i64) -> i64 {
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

    fn seed_entity(conn: &Connection, id: &str, name: &str, summary: &str, updated_at: i64) {
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES (?1, ?2, 'concept', ?3, ?4, ?4)",
            params![id, name, summary, updated_at],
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

    fn summary_item(id: &str, summary: &str) -> NewProposalItem {
        NewProposalItem {
            id: id.into(),
            item_type: "summary_update".into(),
            target_id: None,
            payload: serde_json::json!({ "summary": summary }),
            evidence: vec![],
        }
    }

    /// Same shape as commit.rs `insert_test_proposal` (trigger source,
    /// model "test"), with a caller-chosen proposed_name.
    fn insert_test_proposal_named(
        conn: &Connection,
        id: &str,
        kind: ProposalKind,
        entity_id: Option<&str>,
        items: Vec<NewProposalItem>,
        doc_id: i64,
        proposed_name: &str,
    ) {
        insert_proposal(
            conn,
            &NewProposal {
                id: id.into(),
                kind,
                entity_id: entity_id.map(str::to_string),
                proposed_name: Some(proposed_name.into()),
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

    /// Seed a pending new_entity proposal with one anchored fact_add item.
    /// The doc path and proposed_name are derived from the id so that
    /// `supersede_stale_pending` (same proposed_name + same trigger doc)
    /// never supersedes a sibling seed in the same DB.
    fn seed_pending(conn: &Connection, id: &str) {
        let doc_id = seed_document(conn, &format!("/vault/documents/{id}.pdf"));
        let chunk_id = seed_chunk(conn, doc_id);
        insert_test_proposal_named(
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
            &format!("Project {id}"),
        );
    }

    /// PR #441 CodeRabbit MAJOR: `desktop-ui` is the reserved app label —
    /// an OS account named exactly that must NOT masquerade as the app
    /// (a CLI approval stamped `desktop-ui` would clear `signature_list`).
    #[test]
    fn os_account_never_returns_the_reserved_app_label() {
        temp_env::with_vars(
            [
                ("USER", Some(crate::proposals_api::DESKTOP_REVIEWER)),
                ("USERNAME", None::<&str>),
            ],
            || {
                assert_eq!(
                    os_account(),
                    None,
                    "the reserved app label must not pass as an OS account"
                );
            },
        );
        temp_env::with_vars(
            [
                ("USER", Some("ordinary-operator")),
                ("USERNAME", None::<&str>),
            ],
            || {
                assert_eq!(os_account().as_deref(), Some("ordinary-operator"));
            },
        );
    }

    /// UPDATED legacy case (spec §3.7-A): an internal-API approval by an
    /// agent (`reviewed_by="tessera"`, no `human_surface` flag) resolves at
    /// AGENT tier — the reviewer stamp persists, the human stamp does not.
    #[test]
    fn review_approve_stamps_reviewer_and_resolves_at_agent_tier() {
        with_brain(|| {
            let mut conn = open_in_memory().unwrap();
            let pid = "prop-approve-1";
            seed_pending(&conn, pid);
            let out = review_approve(&mut conn, pid, "tessera").unwrap();
            assert_eq!(out.status, "approved");
            assert_eq!(out.reviewed_by, "tessera");
            assert!(out.committed >= 1);
            let rb: Option<String> = conn
                .query_row(
                    "SELECT reviewed_by FROM curated_proposals WHERE id = ?1",
                    [pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(rb.as_deref(), Some("tessera"));
            let st: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_entries WHERE source_type = 'librarian_inferred'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(st >= 1, "agent-tier approval must stamp librarian_inferred");
            let ut: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_entries WHERE source_type = 'user_confirmed'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(ut, 0, "no human tier without the desktop surface");
        });
    }

    /// Spec §3.7-A arm 1: ONLY the desktop surface (human_surface: true) with
    /// a manual decision stamps `user_confirmed`.
    #[test]
    fn desktop_surface_stamps_user_confirmed() {
        with_brain(|| {
            let mut conn = open_in_memory().unwrap();
            let pid = "prop-desktop-1";
            seed_pending(&conn, pid);
            let decisions = load_accept_all_decisions(&conn, pid).unwrap();
            let result = resolve_proposal(
                &mut conn,
                pid,
                &decisions,
                None,
                ResolveOptions {
                    auto_approve: false,
                    human_surface: true,
                    reviewed_by: Some(crate::proposals_api::DESKTOP_REVIEWER.to_string()),
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(result.proposal_status, "approved");
            let rb: Option<String> = conn
                .query_row(
                    "SELECT reviewed_by FROM curated_proposals WHERE id = ?1",
                    [pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(rb.as_deref(), Some(crate::proposals_api::DESKTOP_REVIEWER));
            let ut: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_entries WHERE source_type = 'user_confirmed'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(ut >= 1, "desktop-surface approval stamps user_confirmed");
        });
    }

    /// Spec §3.7-A arm 2: a manual decision WITHOUT the desktop surface — CLI
    /// or internal API, here the updated `reviewed_by="tessera"` legacy case —
    /// resolves at agent tier and writes an `approved_at_agent_tier` event.
    #[test]
    fn cli_and_internal_approvals_resolve_at_agent_tier() {
        with_brain(|| {
            let mut conn = open_in_memory().unwrap();
            let pid = "prop-agent-tier-1";
            seed_pending(&conn, pid);
            let out = review_approve(&mut conn, pid, "tessera").unwrap();
            assert_eq!(out.status, "approved");
            assert_eq!(out.reviewed_by, "tessera");
            let st: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_entries WHERE source_type = 'librarian_inferred'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(st >= 1, "agent-tier approval stamps librarian_inferred");
            let ut: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_entries WHERE source_type = 'user_confirmed'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(ut, 0, "no human tier without the desktop surface");
            let ev: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_events WHERE event_type = 'approved_at_agent_tier'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(ev, 1, "agent-tier approval writes its event");
        });
    }

    /// Spec §5 gate N1 (rev 4.1) — the SPOOF form: a CLI-shaped call that
    /// spoofs every STRING identity the desktop app carries — `USER=desktop-ui`
    /// in the environment AND `reviewed_by="desktop-ui"` (the
    /// `DESKTOP_REVIEWER` label) — but carries NO `human_surface` flag
    /// resolves at AGENT tier. The predicate is the boolean flag set by app
    /// code, never a label or an environment variable (§3.7-A/§7-A:
    /// `USER=desktop-ui` plus a PTY would defeat any string compare; a flag
    /// cannot be spoofed by environment).
    #[test]
    fn n1_spoof_user_env_and_desktop_reviewer_label_stay_agent_tier() {
        with_brain(|| {
            temp_env::with_vars([("USER", Some("desktop-ui"))], || {
                // (a) CLI shape: review_approve carrying the spoofed label.
                let mut conn = open_in_memory().unwrap();
                let pid = "prop-n1-cli";
                seed_pending(&conn, pid);
                let out =
                    review_approve(&mut conn, pid, crate::proposals_api::DESKTOP_REVIEWER).unwrap();
                assert_eq!(out.status, "approved");
                assert_eq!(
                    out.reviewed_by, "desktop-ui",
                    "the spoofed label IS carried verbatim (N1 rev 4.1: the tier \
                     predicate is the flag, never a label) — it confers NO tier; \
                     post-decoupling it does hide the row from the person's \
                     signature_list (§7.6 item 7 residual)"
                );
                let st: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM llm_wiki_entries
                         WHERE source_type = 'librarian_inferred'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert!(st >= 1, "spoofed CLI approval stamps librarian_inferred");
                let ut: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM llm_wiki_entries
                         WHERE source_type = 'user_confirmed'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(ut, 0, "no human tier via USER/reviewed_by spoofing");
                let ev: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM llm_wiki_events
                         WHERE event_type = 'approved_at_agent_tier'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(ev, 1, "the spoofed call is recorded as agent-tier");

                // (b) Raw-API shape: explicit reviewed_by, still no flag.
                let mut conn2 = open_in_memory().unwrap();
                let pid2 = "prop-n1-raw";
                seed_pending(&conn2, pid2);
                let decisions = load_accept_all_decisions(&conn2, pid2).unwrap();
                let result = resolve_proposal(
                    &mut conn2,
                    pid2,
                    &decisions,
                    None,
                    ResolveOptions {
                        auto_approve: false,
                        reviewed_by: Some(crate::proposals_api::DESKTOP_REVIEWER.to_string()),
                        ..Default::default()
                    },
                )
                .unwrap();
                assert_eq!(result.proposal_status, "approved");
                let st2: i64 = conn2
                    .query_row(
                        "SELECT COUNT(*) FROM llm_wiki_entries
                         WHERE source_type = 'user_confirmed'",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert_eq!(st2, 0, "the flag, not the label, is the predicate");
            });
        });
    }

    /// Spec §3.7-A arm 3: `auto_approve: true` is unchanged — librarian tier,
    /// no `approved_at_agent_tier` event.
    #[test]
    fn auto_approve_unchanged() {
        with_brain(|| {
            let mut conn = open_in_memory().unwrap();
            let pid = "prop-auto-1";
            seed_pending(&conn, pid);
            let decisions = load_accept_all_decisions(&conn, pid).unwrap();
            let result = resolve_proposal(
                &mut conn,
                pid,
                &decisions,
                None,
                ResolveOptions {
                    auto_approve: true,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(result.proposal_status, "approved");
            let st: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_entries WHERE source_type = 'librarian_inferred'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(st >= 1);
            let ut: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_entries WHERE source_type = 'user_confirmed'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(ut, 0);
            let ev: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_events WHERE event_type = 'approved_at_agent_tier'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(ev, 0, "auto-approve writes no agent-tier event");
        });
    }

    #[test]
    fn review_approve_surfaces_summary_conflicts() {
        with_brain(|| {
            // Mirror the commit.rs `summary_update_conflict_surfaces_for_manual_path`
            // fixture: entity mutated after the proposal was raised → the
            // summary_update item conflicts. auto_approve:false must NOT skip it
            // silently; the outcome must carry the item id.
            let mut conn = open_in_memory().unwrap();
            let doc_id = seed_document(&conn, "/vault/documents/a.pdf");
            let _chunk_id = seed_chunk(&conn, doc_id);

            insert_test_proposal_named(
                &conn,
                "prop-conflict",
                ProposalKind::UpdateEntity,
                Some("ent-1"),
                vec![summary_item("item-sum", "New summary")],
                doc_id,
                "Existing",
            );
            // Entity touched AFTER the proposal was created → conflict path.
            // insert_proposal stamps created_at with wall-clock seconds, so the
            // "entity mutated since proposal" threshold needs an updated_at in
            // the future relative to now.
            let now: i64 = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            seed_entity(&conn, "ent-1", "Existing", "Newer summary", now + 60);

            let out = review_approve(&mut conn, "prop-conflict", "tessera").unwrap();
            assert!(out.conflicts.contains(&"item-sum".to_string()));

            // The conflicting item did not write: entity summary unchanged.
            let summary: String = conn
                .query_row(
                    "SELECT summary FROM curated_entities WHERE id = 'ent-1'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(summary, "Newer summary");
        });
    }

    /// Item-less pending rows (PR #201 review finding 3): proposals written
    /// by older binaries predate `insert_proposal`'s item guard, yet every
    /// review surface lists them — and `load_accept_all_decisions` bails on
    /// their empty item set, leaving them permanently un-approvable AND
    /// un-rejectable. Rejecting is the cleanup: it stamps reviewer + reason
    /// on the guarded UPDATE, while approve still fails loudly. The row is
    /// seeded with raw SQL because the current `insert_proposal` refuses
    /// item-less proposals (that guard is exactly what the old binary lacked).
    #[test]
    fn itemless_pending_proposal_is_rejectable_but_not_approvable() {
        with_brain(|| {
            let mut conn = open_in_memory().unwrap();
            conn.execute(
                "INSERT INTO curated_proposals
                     (id, kind, proposed_name, proposed_type, reasoning, model,
                      status, created_at)
                 VALUES ('prop-itemless', 'new_entity', 'Project Itemless',
                         'project', 'Because.', 'test', 'pending', 100)",
                [],
            )
            .unwrap();

            let err = review_approve(&mut conn, "prop-itemless", "tessera").unwrap_err();
            assert!(
                err.to_string().contains("has no items"),
                "approve must bail on the empty item set, got: {err}"
            );

            let out =
                review_reject(&mut conn, "prop-itemless", "tessera", "stale empty row").unwrap();
            assert_eq!(out.status, "rejected");

            let (st, rb, reason): (String, Option<String>, Option<String>) = conn
                .query_row(
                    "SELECT status, reviewed_by, reject_reason FROM curated_proposals
                     WHERE id = 'prop-itemless'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(st, "rejected");
            assert_eq!(rb.as_deref(), Some("tessera"));
            assert_eq!(reason.as_deref(), Some("stale empty row"));
        });
    }

    #[test]
    fn review_reject_rejects_all_with_reason() {
        let mut conn = open_in_memory().unwrap();
        let pid = "prop-reject-1";
        seed_pending(&conn, pid);
        let out = review_reject(&mut conn, pid, "tessera", "stale corpus").unwrap();
        assert_eq!(out.status, "rejected");
        let rr: String = conn
            .query_row(
                "SELECT reject_reason FROM curated_proposals WHERE id = ?1",
                [pid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rr, "stale corpus");
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "reject writes no entries");
    }

    #[test]
    fn review_reject_new_entity_writes_no_event_but_columns_persist() {
        let mut conn = open_in_memory().unwrap();
        let pid = "prop-reject-2";
        seed_pending(&conn, pid);
        let out = review_reject(&mut conn, pid, "tessera", "not ready").unwrap();
        assert_eq!(out.status, "rejected");

        // No resolution event for a new_entity rejection: create_entity_if_needed
        // never ran (nothing accepted) so entity_id stays NULL, and
        // write_resolution_event is gated on entity_id presence.
        let entity_id: Option<String> = conn
            .query_row(
                "SELECT entity_id FROM curated_proposals WHERE id = ?1",
                [pid],
                |r| r.get(0),
            )
            .unwrap();
        assert!(entity_id.is_none());
        let events: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(events, 0, "rejected new_entity writes no events");

        // reviewed_by + reject_reason persist.
        let (rb, rr): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT reviewed_by, reject_reason FROM curated_proposals WHERE id = ?1",
                [pid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(rb.as_deref(), Some("tessera"));
        assert_eq!(rr.as_deref(), Some("not ready"));

        // No entries, and nothing in curated_entities was created.
        let entries: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(entries, 0);
        let entities: i64 = conn
            .query_row("SELECT COUNT(*) FROM curated_entities", [], |r| r.get(0))
            .unwrap();
        assert_eq!(entities, 0, "rejected new_entity creates no entity");
    }

    #[test]
    fn pending_queue_lists_only_requested_status_with_counts() {
        with_brain(|| {
            let mut conn = open_in_memory().unwrap();
            seed_pending(&conn, "prop-q-1");
            seed_pending(&conn, "prop-q-2");
            // An approved one, which must NOT appear under "pending".
            seed_pending(&conn, "prop-q-3");
            let out = review_approve(&mut conn, "prop-q-3", "tessera").unwrap();
            assert_eq!(out.status, "approved");

            let pending = pending_review_queue(&conn, "pending", 50).unwrap();
            assert_eq!(pending.len(), 2, "only pending proposals listed");
            assert!(pending.iter().all(|p| p.proposal_id != "prop-q-3"));
            for p in &pending {
                assert!(p.item_count > 0, "item_count must be populated");
                assert!(p.evidence_chunks > 0, "evidence_chunks must be populated");
                assert_eq!(p.kind, "new_entity");
                assert!(p.proposed_name.is_some());
                assert!(
                    !p.source_docs.is_empty(),
                    "source_docs must be hydrated: {:?}",
                    p.source_docs
                );
            }

            let approved = pending_review_queue(&conn, "approved", 50).unwrap();
            assert_eq!(approved.len(), 1);
            assert_eq!(approved[0].proposal_id, "prop-q-3");
        });
    }

    #[test]
    fn review_reject_does_not_stamp_user_confirmed_entries() {
        // Spec §2: user_confirmed is an APPROVE-path stamp. A rejection writes
        // no entries at all, so source_type stays untouched everywhere.
        let mut conn = open_in_memory().unwrap();
        let pid = "prop-reject-3";
        seed_pending(&conn, pid);
        review_reject(&mut conn, pid, "tessera", "dup").unwrap();
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE source_type = 'user_confirmed'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn review_approve_second_decision_fails_already_resolved() {
        with_brain(|| {
            let mut conn = open_in_memory().unwrap();
            let pid = "prop-double-1";
            seed_pending(&conn, pid);
            let first = review_approve(&mut conn, pid, "tessera").unwrap();
            assert_eq!(first.status, "approved");
            let second = review_approve(&mut conn, pid, "tessera");
            let msg = format!("{}", second.unwrap_err());
            assert!(
                msg.contains("pending") || msg.contains("already resolved"),
                "second decision must fail with the pending/already-resolved guard, got: {msg}"
            );
        });
    }

    #[test]
    fn review_functions_reject_missing_proposal() {
        let mut conn = open_in_memory().unwrap();
        assert!(review_approve(&mut conn, "nope", "tessera").is_err());
        assert!(review_reject(&mut conn, "nope", "tessera", "r").is_err());
    }
    /// Regression: the review surfaces must honour `wiki.deposit_default_tier`
    /// like every other resolve path (desk, `ct approve`, legacy shim,
    /// librarian). Building ResolveOptions with `..Default::default()` left it
    /// `None`, so the resolver fell back to the shipped DEFAULT_DEPOSIT_TIER
    /// and an operator who configured `fact` silently got `wisdom` — but only
    /// for proposals approved through a review surface.
    #[test]
    fn review_approve_honours_the_configured_deposit_tier() {
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(
            tmp.path().join("config.json"),
            r#"{"wiki":{"deposit_default_tier":"fact"}}"#,
        )
        .unwrap();
        let brain = tmp.path().to_string_lossy().into_owned();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                assert_eq!(
                    crate::config::BrainConfig::deposit_default_tier_on_disk(),
                    "fact",
                    "fixture precondition: the config on disk configures `fact`"
                );
                let mut conn = open_in_memory().unwrap();
                // Deposit-origin path shape (spec §3.2) — the classifier keys
                // on `immutable-source-files`.
                let doc_id = seed_document(
                    &conn,
                    "/Users/x/Vault/immutable-source-files/agents/deposit.md",
                );
                let chunk_id = seed_chunk(&conn, doc_id);
                insert_test_proposal_named(
                    &conn,
                    "prop-deposit",
                    ProposalKind::NewEntity,
                    None,
                    vec![fact_item("item-deposit", chunk_id, "A deposited note.")],
                    doc_id,
                    "Deposit Entity",
                );
                review_approve(&mut conn, "prop-deposit", "reviewer").unwrap();

                let tier: Option<String> = conn
                    .query_row("SELECT tier FROM llm_wiki_entries LIMIT 1", [], |r| {
                        r.get(0)
                    })
                    .unwrap();
                assert_eq!(
                    tier.as_deref(),
                    Some("fact"),
                    "the review path must stamp the CONFIGURED tier, not DEFAULT_DEPOSIT_TIER"
                );
            },
        );
    }

    /// Spec test 17: the MCP review queue and the detail view report the same
    /// deleted sources (shared helper, PR #201 finding 10).
    #[test]
    fn review_queue_and_detail_agree_on_deleted_sources() {
        use crate::db::proposals::test_support::{delete_path, seed_pending_proposal};
        use crate::db::proposals::ProposalSourceRole::{Evidence, Trigger};

        let mut conn = open_in_memory().unwrap();
        let trigger = upsert_document(&conn, "/vault/q-trigger.md", "h-qt").unwrap();
        let evidence = upsert_document(&conn, "/vault/q-evidence.md", "h-qe").unwrap();
        seed_pending_proposal(
            &conn,
            "prop-parity",
            &[(trigger, Trigger), (evidence, Evidence)],
        );
        delete_path(&mut conn, "/vault/q-evidence.md");

        let queue = pending_review_queue(&conn, "pending", 10).unwrap();
        let detail = crate::db::proposals::get_proposal_detail(&conn, "prop-parity")
            .unwrap()
            .unwrap();
        assert_eq!(queue[0].deleted_source_docs, vec!["/vault/q-evidence.md"]);
        assert_eq!(queue[0].deleted_source_docs, detail.deleted_source_paths);
    }
}
