//! `ct wisdom areas rename` — the owner-run area rename (spec §12, rev 12).
//!
//! Owner rulings 2026-11-16 (Discord msg `1571895753129988189`, binding):
//! the hub is named DIRECTLY by its configured `wisdom.areas_paths` key —
//! NO `--path` resolution on a write; the audit is ONE `curated_agent_log`
//! row INSIDE the rename transaction (NO vault file).
//!
//! One transaction (§12.2): UPDATE `llm_wiki_entries SET area = :new,
//! updated_at = :now WHERE area = :old AND entity_id IN (:cluster_ids)` —
//! the merge-group expansion (gate-5 MAJOR-1: a single-entity_id binding
//! strands pre-merge loser-keyed facts) — then a re-SELECT of the same set
//! builds a full-row `wiki_fact_outbox_payload` per affected entry and
//! `push_entries_outbox` emits one outbox Update per row. The audit row
//! (`ct-cli` / `wisdom_areas_rename` / `write`, entity_id = the hub id,
//! summary = JSON `{by, old, new, rows}`) is written in the SAME
//! transaction: fail-closed — a rollback leaves NO audit row (§12.5 rev 12).
//!
//! Refusals, never degrade (§12.1): unknown hub key (error lists ALL
//! configured keys), unresolvable/dead hub, same-survivor collision,
//! `new` not defined by the hub's areas file, `old` matching zero rows
//! (documented choice: refuse — a zero-row "success" would write an audit
//! row describing nothing and could mask a wrong hub selection).

use anyhow::{anyhow, bail, Context, Result};
use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::config::hub_resolver::{
    configured_survivors, detect_collision, live_survivor, load_areas_file,
};
use crate::config::WisdomConfig;
use crate::db::commit::{
    log_agent_access_checked_with_summary, push_entries_outbox, wiki_fact_outbox_payload,
};
use crate::db::entities::{cluster_ids, in_placeholders};
use crate::db::outbox_format::OutboxOperation;
use crate::db::proposals_review::os_account;

/// What one rename invocation did (or would do, on a dry run).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreasRenameReport {
    /// The hub id exactly as configured (and passed via `--hub`).
    pub hub: String,
    pub old: String,
    pub new: String,
    /// Rows matching `old` across the hub's merge group.
    pub rows: usize,
    /// Pending proposal payloads whose area key the sweep rewrote (or, on a
    /// dry run, WOULD rewrite — Opus code-r2 m4: a pending-only rename with
    /// `rows: 0` still records its sweep count). The dry run runs the same
    /// fail-closed compactness probe as the real run
    /// (`probe_pending_area_sweep` — Opus code-r3 m4), so a dry run refuses
    /// exactly what the real run would refuse; the old dry-run/real
    /// divergence is closed.
    pub swept: usize,
    /// `false` on a dry run (nothing written); `true` when committed.
    pub executed: bool,
}

const AUDIT_CLIENT: &str = "ct-cli";
const AUDIT_TOOL: &str = "wisdom_areas_rename";

/// The rename's transaction discipline (coderabbit round-1 finding on the
/// capture/update race): `execute=true` opens a BEGIN IMMEDIATE transaction —
/// the write lock is taken at BEGIN, before ANY read, so the whole command
/// (group resolution, capture, UPDATE, outbox, audit) runs under one
/// transaction and concurrent writers serialize. `unchecked_transaction()`
/// would NOT do this: it takes the connection's default behavior (DEFERRED),
/// which holds the write lock only from the first write, leaving the read
/// window unprotected. `execute=false` (dry run) opens nothing.
fn open_write_tx(conn: &Connection, execute: bool) -> Result<Option<Transaction<'_>>> {
    Ok(if execute {
        Some(Transaction::new_unchecked(
            conn,
            TransactionBehavior::Immediate,
        )?)
    } else {
        None
    })
}

/// Rename `old` → `new` across `hub_id`'s merge group. With `execute =
/// false` this is a DRY RUN (§12.1 default): the preview is returned and
/// NOTHING is written. Refuses (never degrades) on every misconfiguration.
pub fn areas_rename(
    conn: &Connection,
    cfg: &WisdomConfig,
    hub_id: &str,
    old: &str,
    new: &str,
    execute: bool,
) -> Result<AreasRenameReport> {
    areas_rename_with_chunk(
        conn,
        cfg,
        hub_id,
        old,
        new,
        execute,
        crate::db::edge_purge::BATCH_PURGE_CHUNK,
    )
}

/// [`areas_rename`] with an explicit `IN`-list chunk size (test seam).
fn areas_rename_with_chunk(
    conn: &Connection,
    cfg: &WisdomConfig,
    hub_id: &str,
    old: &str,
    new: &str,
    execute: bool,
    chunk: usize,
) -> Result<AreasRenameReport> {
    // Selector is the CONFIGURED KEY, named directly (owner ruling): no
    // path resolution, no fuzzy lookup — the exact `wisdom.areas_paths` id.
    let Some((_, areas_path)) = cfg.areas_paths.iter().find(|(id, _)| id == hub_id) else {
        let keys = if cfg.areas_paths.is_empty() {
            "(none configured)".to_string()
        } else {
            cfg.areas_paths
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        bail!(
            "rename refused: hub `{hub_id}` is not a configured wisdom.areas_paths key; \
             configured keys: {keys}"
        );
    };

    // Coderabbit round-1 finding (areas_rename thread): on execute=true the
    // WRITE transaction is opened BEFORE the merge-group resolution reads and
    // stays open for the whole command — group reads + capture SELECT +
    // UPDATE(by captured ids) + count check + outbox + audit all share ONE
    // transaction, so a concurrent rename serializes at BEGIN IMMEDIATE and
    // no rows can slip in between capture and rename. The transaction is
    // BEGIN IMMEDIATE via `Transaction::new_unchecked` (NOT
    // `unchecked_transaction`, which takes the connection's DEFAULT behavior
    // — DEFERRED — and would hold the write lock only from the first write,
    // leaving the read window unprotected). A dry run keeps the read-only
    // autocommit path (no lock, nothing written).
    let tx = open_write_tx(conn, execute)?;
    let db: &Connection = tx.as_deref().unwrap_or(conn);

    // §3.3: a same-survivor collision fails the whole block closed (m2: the
    // ONE configured_survivors walk — no inline duplicate).
    let survivors = configured_survivors(db, cfg);
    if let Some(reason) = detect_collision(&survivors) {
        bail!("rename refused: configured hubs collide: {reason}");
    }

    // Dead/unresolvable hub refuses (chain walk + liveness).
    let hub_survivor = live_survivor(db, hub_id)
        .map_err(|reason| anyhow!("rename refused: hub {hub_id} unresolvable: {reason}"))?;

    // The merge-group expansion (§12.2, gate-5 MAJOR-1).
    let repo_group = cluster_ids(db, &hub_survivor)?;

    // `new` must be defined by THIS hub's areas file (§12.1).
    let file = load_areas_file(areas_path)
        .with_context(|| format!("rename refused: areas file for hub {hub_id} unusable"))?;
    if old == new {
        bail!(
            "rename refused: `--hub {hub_id} --from {old} --to {new}` renames an area \
             onto itself; nothing would change"
        );
    }
    if !file.areas.iter().any(|(name, _)| name == new) {
        let defined = if file.areas.is_empty() {
            "(none)".to_string()
        } else {
            file.areas
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        bail!(
            "rename refused: area `{new}` is not defined by hub {hub_id}'s areas file \
             (defined areas: {defined})"
        );
    }

    rename_group(conn, tx, hub_id, old, new, repo_group, chunk)
}

/// #367 item 3: order-preserving dedupe, run ONCE before any chunk loop.
/// A repeated id across two chunks would capture a fact twice, and the
/// UPDATE count check would then refuse a valid rename.
fn dedupe_in_order(ids: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    ids.into_iter()
        .filter(|id| seen.insert(id.clone()))
        .collect()
}

/// The capture → UPDATE → outbox → audit body of the rename, over an
/// already-resolved merge group. `tx` is `Some` exactly when the rename
/// executes (`open_write_tx`); every `IN` list is chunked by `chunk`.
fn rename_group(
    conn: &Connection,
    tx: Option<Transaction<'_>>,
    hub_id: &str,
    old: &str,
    new: &str,
    repo_group: Vec<String>,
    chunk: usize,
) -> Result<AreasRenameReport> {
    assert!(chunk > 0, "rename chunk size must be positive");
    let repo_group = dedupe_in_order(repo_group);
    let execute = tx.is_some();
    let db: &Connection = tx.as_deref().unwrap_or(conn);

    // The affected set, captured INSIDE the write transaction (execute) or on
    // the read-only autocommit path (dry run) so the payload re-SELECT
    // iterates exactly the same rows.
    let mut ids: Vec<String> = Vec::new();
    for group in repo_group.chunks(chunk) {
        let placeholders = in_placeholders(group);
        let sql = format!(
            "SELECT id FROM llm_wiki_entries
              WHERE area = ?1 AND entity_id IN ({placeholders})"
        );
        let mut stmt = db.prepare(&sql)?;
        let params: Vec<&str> = std::iter::once(old)
            .chain(group.iter().map(String::as_str))
            .collect();
        let part: Vec<String> = stmt
            .query_map(rusqlite::params_from_iter(params), |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        ids.extend(part);
    }

    // Documented choice: zero matching rows is a REFUSAL, not a success.
    // (On execute=true the just-opened transaction drops here and rolls
    // back — nothing was written inside it.) T1.5-r2 MINOR: the refusal
    // fires only when NEITHER committed entries NOR sweepable pending
    // payloads match — an area used only by pending proposals must still
    // rename (otherwise the #365 symptom returns at approval time, after
    // the areas file already renamed).
    if ids.is_empty() && probe_pending_area_sweep(db, &repo_group, old, new, chunk)? == 0 {
        bail!(
            "rename refused: area `{old}` matches zero rows across hub {hub_id}'s \
             merge group ({} id(s)); nothing to rename",
            repo_group.len()
        );
    }

    let mut report = AreasRenameReport {
        hub: hub_id.to_string(),
        old: old.to_string(),
        new: new.to_string(),
        rows: ids.len(),
        swept: 0,
        executed: execute,
    };
    let Some(tx) = tx else {
        report.swept = probe_pending_area_sweep(db, &repo_group, old, new, chunk)?;
        return Ok(report);
    };

    // Gauntlet fix 5: skew-safe ordering token (§12.6). `updated_at` is the
    // change token the REMOTE orders on — a skewed-back local clock must
    // never LOWER it, so the bump is max(local clock, one millisecond past
    // the affected rows' max stored updated_at). `wall_now` (captured
    // below) feeds BOTH the bump's max and the outbox push — the bump
    // itself never reaches the outbox (issue #452).
    let wall_now = now_ms();

    // T1.5-r2 MINOR: with zero committed entries the entry leg below is a
    // no-op — an `IN ()` UPDATE would be invalid SQL, so skip it and let
    // the pending-payload sweep carry the rename.
    if !ids.is_empty() {
        let bump_ms = {
            let mut max_stored: i64 = 0;
            for group in ids.chunks(chunk) {
                let chunk_max: i64 = tx.query_row(
                    &format!(
                        "SELECT COALESCE(MAX(updated_at), 0) FROM llm_wiki_entries
                          WHERE id IN ({})",
                        in_placeholders(group)
                    ),
                    rusqlite::params_from_iter(group.iter()),
                    |r| r.get(0),
                )?;
                max_stored = max_stored.max(chunk_max);
            }
            std::cmp::max(wall_now, max_stored.saturating_add(1))
        };

        // REVIEW M1: the UPDATE is bound to the CAPTURED ids (single source of
        // truth — UPDATE/outbox divergence is impossible by construction) and the
        // changed-row count MUST equal `ids.len()`; a mismatch BAILS (refusal),
        // never a silent partial rename.
        // §12.6: `updated_at` bumps — it is the change token the remote orders on.
        let mut changed: usize = 0;
        for group in ids.chunks(chunk) {
            let id_placeholders = in_placeholders(group);
            let sql = format!(
                "UPDATE llm_wiki_entries
                    SET area = ?1, updated_at = ?2
                  WHERE id IN ({id_placeholders})"
            );
            let mut stmt = tx.prepare(&sql)?;
            let mut params: Vec<Box<dyn rusqlite::ToSql>> =
                vec![Box::new(new.to_string()), Box::new(bump_ms)];
            params.extend(group.iter().cloned().map(|id| Box::new(id) as _));
            changed += stmt.execute(rusqlite::params_from_iter(
                params.iter().map(|b| b.as_ref()),
            ))?;
        }
        if changed != ids.len() {
            bail!(
                "rename refused: UPDATE matched {changed} of {} captured row(s) — \
                 refusing a partial rename; transaction rolled back",
                ids.len()
            );
        }
    }

    // #365 (spec §3.3): sweep the pending-proposal payloads whose top-level
    // `area` matches the old name, inside the SAME IMMEDIATE transaction.
    // Proposal rows are LOCAL-ONLY — no outbox replication exists for
    // curated_proposals rows, so this pushes none.
    let swept = sweep_pending_proposal_areas(&tx, &repo_group, old, new, chunk)?;
    report.swept = swept;

    // Full-row payloads (Task 7 shape) for exactly the renamed set. Skipped
    // when no committed entries were renamed (T1.5-r2 MINOR: the sweep-only
    // path has nothing to push).
    if !ids.is_empty() {
        let temporals = crate::db::commit::FactTemporal::load_many(&tx, &ids)?;
        for group in ids.chunks(chunk) {
            let placeholders2 = in_placeholders(group);
            let sql = format!(
                "SELECT id, entity_id, title, body, tags, confidence, source_type, source_hash,
                    source_ref, okf_type, okf_sources, okf_verified, okf_usage_window,
                    created_at, updated_at, deleted_at, lifecycle_status, stale_after,
                    generated_by, last_verified_at, last_verified_by, area,
                    stale_after_raw, okf_extra, last_accessed_at, access_count
               FROM llm_wiki_entries
              WHERE area = ?1 AND id IN ({placeholders2})"
            );
            let mut stmt = tx.prepare(&sql)?;
            let params: Vec<&str> = std::iter::once(new)
                .chain(group.iter().map(String::as_str))
                .collect();
            let mut rows = stmt.query(rusqlite::params_from_iter(params))?;
            // Re-SELECT iterating the SAME renamed set (§12.2): the payload is
            // the FULL row (`reassert_entries`, restore_sync.rs, is the shape
            // precedent), carrying area = new.
            while let Some(r) = rows.next()? {
                let id: String = r.get(0)?;
                let entity_id: String = r.get(1)?;
                let tags_raw: String = r.get(4)?;
                let okf_v03 = crate::db::commit::OkfV03Cols::from_row(r, 22)?;
                let payload = wiki_fact_outbox_payload(
                    &id,
                    &entity_id,
                    &r.get::<_, String>(2)?,
                    &r.get::<_, String>(3)?,
                    &serde_json::from_str::<Vec<String>>(&tags_raw).unwrap_or_default(),
                    &r.get::<_, String>(5)?,
                    &r.get::<_, String>(6)?,
                    r.get::<_, Option<String>>(7)?.as_deref(),
                    &r.get::<_, Option<String>>(8)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(9)?.as_deref(),
                    r.get::<_, Option<String>>(10)?.as_deref(),
                    r.get::<_, Option<String>>(11)?.as_deref(),
                    r.get::<_, Option<String>>(12)?.as_deref(),
                    r.get::<_, i64>(13)?,
                    r.get::<_, i64>(14)?,
                    r.get::<_, Option<i64>>(15)?,
                    r.get::<_, Option<String>>(16)?.as_deref(),
                    r.get::<_, Option<i64>>(17)?,
                    r.get::<_, Option<String>>(18)?.as_deref(),
                    r.get::<_, Option<i64>>(19)?,
                    r.get::<_, Option<String>>(20)?.as_deref(),
                    Some(new),
                    temporals
                        .get(&id)
                        .ok_or(rusqlite::Error::QueryReturnedNoRows)?,
                    &okf_v03,
                );
                push_entries_outbox(
                    &tx,
                    &entity_id,
                    &id,
                    OutboxOperation::Update,
                    payload,
                    // Issue #452: the enqueue timestamp stays on WALL-CLOCK —
                    // `bump_ms` is the ROW-version token only. Reusing the bump
                    // here let a far-future stored `updated_at` push this Update
                    // PAST a later wall-clock forget-Delete in the drain order
                    // (`ORDER BY created_at ASC, rowid ASC` in the outbox drain
                    // query), inverting the deletion-order requirement
                    // (`restore_sync::sync` step 1). Same fix shape as
                    // `kind_retag` (PR #450).
                    wall_now,
                )?;
            }
        }
    }

    // ONE audit row, SAME transaction (§12.5 rev 12). Fail-closed: a failed
    // insert propagates and the transaction rolls back with it.
    let summary = serde_json::json!({
        "by": os_account(),
        "old": old,
        "new": new,
        "rows": ids.len(),
        "swept": swept,
    })
    .to_string();
    log_agent_access_checked_with_summary(
        &tx,
        AUDIT_CLIENT,
        AUDIT_TOOL,
        Some(hub_id),
        "write",
        Some(&summary),
    )?;

    tx.commit()?;
    Ok(report)
}

/// Milliseconds since the epoch — wall-clock source for BOTH the `updated_at`
/// bump's lower bound (§12.6) and the outbox enqueue timestamp (issue #452).
fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Shared per-payload sweep transform (Opus code-r3 m4/m5: ONE pattern for
/// the transactional sweep, the dry-run probe, and the refusal count).
/// Returns `Ok(None)` when the payload does not carry `old` at TOP level
/// (corrupt rows that never mention `area` cannot affect the rename —
/// T1.5-r4 MINOR); `Ok(Some(updated))` for a matched COMPACT payload whose
/// rewrite provably lands on the top-level key; fail-closed `Err` on an
/// unparseable row that mentions `area`, on a matched non-compact payload
/// (the T1.5-r1 refusal), on a rewrite that missed the top-level key, or
/// on a pending item whose `edited_payload` carries the OLD area at top
/// level (Fable T4 r1 m1, narrowed per Opus delta m1: only a top-level
/// `area == old` edit can commit a stale name; unparseable edits stay
/// fail-closed).
/// Every error carries the rowid; dry runs and the real run refuse the
/// SAME rows (Fable T4 r1 m2).
fn sweep_rewrite_payload(
    rowid: i64,
    payload: &str,
    edited: Option<&str>,
    old: &str,
    new: &str,
    old_token: &str,
    new_token: &str,
) -> Result<Option<String>> {
    // Fable T4 r1 m1 (fail-closed): the commit's `effective_payload`
    // prefers a stored `edited_payload` over `payload`, so a pending item
    // with an edit mentioning `area` would commit the stale name after a
    // rename — the exact #365 symptom. The sweep rewrites only the stored
    // payload; refuse instead of silently missing the edit. Latent today
    // (the only production writer sets `edited_payload` together with
    // status='accepted'), enforced anyway.
    if let Some(edited) = edited {
        // Fable T4 r1 m1 (fail-closed): the commit's `effective_payload`
        // prefers a stored `edited_payload` over `payload`, so a pending
        // item whose edit carries the OLD area at top level would commit
        // the stale name after a rename — the exact #365 symptom. Refuse
        // only when the edit's TOP-LEVEL area matches `old` (Opus delta
        // m1: an edit with a different area, or `area` nested inside a
        // string value, cannot commit a stale name and must not block the
        // rename). An UNPARSEABLE edit stays fail-closed.
        match serde_json::from_str::<serde_json::Value>(edited) {
            Ok(v) if v.get("area").and_then(|a| a.as_str()) == Some(old) => {
                bail!(
                    "area sweep refused: pending proposal item rowid {rowid} carries an \
                     edited_payload with top-level area {old:?}; the sweep rewrites only \
                     the stored payload and the commit prefers the edit — resolve or clear \
                     the edit before renaming"
                );
            }
            Ok(_) => {}
            Err(_) => bail!(
                "area sweep refused: pending proposal item rowid {rowid} carries an \
                 UNPARSEABLE edited_payload; resolve or clear the edit before renaming"
            ),
        }
    }
    if !payload.contains("\"area\"") {
        return Ok(None);
    }
    let parsed: serde_json::Value = serde_json::from_str(payload).with_context(|| {
        format!("pending proposal item rowid {rowid}: payload is not valid JSON")
    })?;
    if parsed.get("area").and_then(|v| v.as_str()) != Some(old) {
        return Ok(None);
    }
    let updated = payload.replacen(old_token, new_token, 1);
    if updated == payload {
        // T1.5-r1 MINOR (fail-closed): the row carries a top-level `area` of
        // the old name (checked above) but its bytes are not the compact
        // form the sweep rewrites — hand-edited JSON or a future non-compact
        // writer. A silent skip would leave the stale area in place, the
        // exact #365 defect.
        bail!(
            "area sweep refused: pending proposal item rowid {rowid} carries top-level \
             area {old:?} but its payload is not the compact serialized form the sweep \
             rewrites (no {old_token} token found); the rename is refused"
        );
    }
    // Post-rewrite verification (Fable T4 r1 m2: moved INTO the shared
    // transform so the dry-run probe refuses exactly what the real run
    // refuses — a payload whose FIRST `\"area\":\"old\"` token is nested
    // would otherwise count in the probe and fail the real run).
    let reparsed: serde_json::Value = serde_json::from_str(&updated).with_context(|| {
        format!("pending proposal item rowid {rowid}: swept payload is not valid JSON")
    })?;
    if reparsed.get("area").and_then(|v| v.as_str()) != Some(new) {
        bail!(
            "area sweep refused: the payload rewrite for item rowid {rowid} did not land on \
             the top-level area key; the rename is refused"
        );
    }
    Ok(Some(updated))
}

/// Read-only sweep probe (Opus code-r3 m4): the dry-run swept count AND the
/// zero-rows refusal check. Mirrors [`sweep_pending_proposal_areas`]'s
/// per-payload transform — same merge-group filter, same top-level anchor,
/// SAME fail-closed compactness bail — WITHOUT writing, so a dry run
/// reports exactly what the real run would do (the previously documented
/// dry-run/real divergence is closed) and a corrupt or non-compact match
/// refuses the rename with the sweep's own message.
fn probe_pending_area_sweep(
    conn: &Connection,
    repo_group: &[String],
    old: &str,
    new: &str,
    chunk: usize,
) -> Result<usize> {
    let old_token = format!("\"area\":{}", serde_json::to_string(old)?);
    let new_token = format!("\"area\":{}", serde_json::to_string(new)?);
    let mut rows: Vec<(i64, String, Option<String>)> = Vec::new();
    for group in repo_group.chunks(chunk) {
        let placeholders = in_placeholders(group);
        let sql = format!(
            "SELECT i.rowid, i.payload, i.edited_payload FROM curated_proposal_items i
              JOIN curated_proposals p ON p.id = i.proposal_id
             WHERE p.status = 'pending' AND i.status = 'pending'
               AND p.entity_id IN ({placeholders})"
        );
        let mut stmt = conn.prepare(&sql)?;
        let part = stmt
            .query_map(
                rusqlite::params_from_iter(group.iter().map(String::as_str)),
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.extend(part);
    }
    let mut count = 0usize;
    for (rowid, payload, edited) in rows {
        if sweep_rewrite_payload(
            rowid,
            &payload,
            edited.as_deref(),
            old,
            new,
            &old_token,
            &new_token,
        )?
        .is_some()
        {
            count += 1;
        }
    }
    Ok(count)
}

/// #365 (spec §3.3): rewrite the `area` value in every pending
/// `curated_proposal_items` payload whose TOP-LEVEL `area` matches `old`.
/// Runs inside the rename's IMMEDIATE transaction; resolved proposals and
/// non-pending items are excluded by the dual status filter (proposal
/// pending AND item pending). Scoped to the renamed hub's merge group
/// (`p.entity_id IN (repo_group)` — T1.5-r2 BLOCKER: other hubs' pending
/// payloads that share the area name stay byte-identical). No outbox:
/// proposal rows are local-only
/// (spec §3.3 note).
///
/// The implementation is a surgical byte-level replacement anchored on the
/// top-level `area` key (Opus r1 M2): serde_json's Map ordering is
/// feature-graph-dependent (`evidence_repair.rs` documents
/// `preserve_order` as inactive for this crate), so a parse→mutate→serialize
/// round trip is not byte-safe. The exact escaped token is replaced once
/// and the result re-parsed with fail-closed post-conditions: valid JSON
/// and the top-level area reading `new` — a nested-key token hit bails the
/// whole rename.
fn sweep_pending_proposal_areas(
    tx: &Transaction,
    repo_group: &[String],
    old: &str,
    new: &str,
    chunk: usize,
) -> Result<usize> {
    let old_token = format!("\"area\":{}", serde_json::to_string(old)?);
    let new_token = format!("\"area\":{}", serde_json::to_string(new)?);
    let mut swept_count = 0usize;
    let mut rows: Vec<(i64, String, Option<String>)> = Vec::new();
    for group in repo_group.chunks(chunk) {
        let placeholders = in_placeholders(group);
        let mut stmt = tx.prepare(&format!(
            "SELECT i.rowid, i.payload, i.edited_payload FROM curated_proposal_items i
              JOIN curated_proposals p ON p.id = i.proposal_id
             WHERE p.status = 'pending' AND i.status = 'pending'
               AND p.entity_id IN ({placeholders})"
        ))?;
        let part = stmt
            .query_map(
                rusqlite::params_from_iter(group.iter().map(String::as_str)),
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                    ))
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.extend(part);
    }
    for (rowid, payload, edited) in rows {
        let Some(updated) = sweep_rewrite_payload(
            rowid,
            &payload,
            edited.as_deref(),
            old,
            new,
            &old_token,
            &new_token,
        )?
        else {
            continue;
        };
        tx.execute(
            "UPDATE curated_proposal_items SET payload = ?1 WHERE rowid = ?2",
            rusqlite::params![updated, rowid],
        )?;
        swept_count += 1;
    }
    Ok(swept_count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connection::open_in_memory;

    fn seed_entity(conn: &Connection, id: &str) {
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES (?1, ?1, 'concept', 'summary', 100, 100)",
            [id],
        )
        .unwrap();
    }

    fn seed_fact(
        conn: &Connection,
        id: &str,
        entity_id: &str,
        area: Option<&str>,
        updated_at: i64,
    ) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embedding, area
             ) VALUES (?1, ?2, ?1, ?1, '[]', 'inferred', 'librarian_inferred',
                       NULL, NULL, 100, ?3, NULL, 0, NULL, NULL, NULL, ?4)",
            rusqlite::params![id, entity_id, updated_at, area],
        )
        .unwrap();
    }

    fn merge(conn: &Connection, loser: &str, survivor: &str) {
        conn.execute(
            "INSERT INTO entity_redirects (entity_id, merged_into, created_at)
             VALUES (?1, ?2, 1)",
            rusqlite::params![loser, survivor],
        )
        .unwrap();
    }

    /// WisdomConfig pointing `hub` at a real areas file under `dir`.
    fn cfg_with_hub(dir: &std::path::Path, areas_yaml: &str) -> (WisdomConfig, std::path::PathBuf) {
        let checkout = dir.join("checkout");
        std::fs::create_dir_all(&checkout).unwrap();
        let path = checkout.join(".ct-areas.yaml");
        std::fs::write(&path, areas_yaml).unwrap();
        let cfg = WisdomConfig {
            areas_paths: vec![("ent-hub".to_string(), path.clone())],
            org_entity_id: None,
        };
        (cfg, path)
    }

    const AREAS_YAML: &str = "areas:\n  old:\n    - \"**\"\n  new:\n    - \"src/**\"\n";

    fn audit_rows(conn: &Connection) -> Vec<(String, String)> {
        let mut stmt = conn
            .prepare("SELECT tool, summary FROM curated_agent_log")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
    }

    fn outbox_updates(conn: &Connection) -> Vec<(String, String)> {
        let mut stmt = conn
            .prepare(
                "SELECT record_id, payload FROM llm_wiki_outbox
                  WHERE table_name = 'entries' AND operation = 'UPDATE'",
            )
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
    }

    /// Task 6 RED (spec §4 Task 6): the areas-rename snapshot emitter must
    /// carry the rows' engine-written okf v0.3 values. RED on main.
    #[test]
    fn areas_rename_okf_v03_snapshot_carries_engine_written() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "fact-area", "ent-hub", Some("old"), 100);
        conn.execute(
            "UPDATE llm_wiki_entries SET stale_after_raw = ?1, okf_extra = ?2 WHERE id = 'fact-area'",
            rusqlite::params!["2027-05-01", r#"{"a":3}"#],
        )
        .unwrap();

        let report = areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap();
        assert_eq!(report.rows, 1);
        let updates = outbox_updates(&conn);
        let payload: serde_json::Value = updates
            .iter()
            .find(|(id, _)| id == "fact-area")
            .map(|(_, p)| serde_json::from_str(p).unwrap())
            .expect("the renamed row emits an Update");
        assert_eq!(
            payload["stale_after_raw"],
            serde_json::json!("2027-05-01"),
            "rename snapshot must carry engine-written stale_after_raw: {payload}"
        );
        assert_eq!(
            payload["okf_extra"],
            serde_json::json!(r#"{"a":3}"#),
            "rename snapshot must carry engine-written okf_extra: {payload}"
        );
    }

    /// Contract item 1 (gate-5 MAJOR-1): the rename spans the WHOLE merge
    /// group — survivor-keyed AND loser-keyed rows both rename, and BOTH
    /// outbox Updates emit. Stale names on other groups are untouched (item 6).
    #[test]
    fn rename_expands_across_the_merge_group() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        for id in ["ent-hub", "ent-loser", "ent-other"] {
            seed_entity(&conn, id);
        }
        merge(&conn, "ent-loser", "ent-hub");
        seed_fact(&conn, "fact-surv", "ent-hub", Some("old"), 100);
        seed_fact(&conn, "fact-lose", "ent-loser", Some("old"), 100);
        seed_fact(&conn, "fact-other", "ent-other", Some("old"), 100);
        seed_fact(&conn, "fact-newname", "ent-hub", Some("new"), 100);

        let report = areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap();
        assert_eq!(report.rows, 2);
        assert!(report.executed);

        let area_of = |id: &str| -> Option<String> {
            conn.query_row(
                "SELECT area FROM llm_wiki_entries WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(area_of("fact-surv"), Some("new".into()));
        assert_eq!(area_of("fact-lose"), Some("new".into()));
        assert_eq!(
            area_of("fact-other"),
            Some("old".into()),
            "stale name on another group untouched"
        );
        let updated_at: i64 = conn
            .query_row(
                "SELECT updated_at FROM llm_wiki_entries WHERE id = 'fact-lose'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            updated_at > 100,
            "updated_at bumped on every renamed row (§12.6)"
        );

        let updates = outbox_updates(&conn);
        assert_eq!(updates.len(), 2, "one outbox Update per renamed row");
        let renamed_ids: Vec<&String> = updates.iter().map(|(id, _)| id).collect();
        assert!(renamed_ids.contains(&&"fact-surv".to_string()));
        assert!(renamed_ids.contains(&&"fact-lose".to_string()));
        for (_, payload) in &updates {
            let v: serde_json::Value = serde_json::from_str(payload).unwrap();
            assert_eq!(v["area"], serde_json::json!("new"));
            assert!(
                v["id"].is_string() && v["body"].is_string(),
                "full-row payload"
            );
        }
    }

    /// Issue #459 carry contract: the shared `wiki_fact_outbox_payload`
    /// builder reads the usage pair from the carry struct, which a snapshot
    /// emitter fills from the stored row. An areas rename's payload must
    /// therefore carry the STORED `last_accessed_at` / `access_count` —
    /// never a fabricated null/0 clear on the wire.
    #[test]
    fn rename_payload_carries_stored_usage_fields() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "fact-used", "ent-hub", Some("old"), 100);
        conn.execute(
            "UPDATE llm_wiki_entries SET last_accessed_at = 555, access_count = 7
              WHERE id = 'fact-used'",
            [],
        )
        .unwrap();

        let report = areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap();
        assert_eq!(report.rows, 1);
        let updates = outbox_updates(&conn);
        assert_eq!(updates.len(), 1, "one outbox Update for the renamed row");
        let v: serde_json::Value = serde_json::from_str(&updates[0].1).unwrap();
        assert_eq!(
            v["last_accessed_at"],
            serde_json::json!(555),
            "rename snapshot must carry the stored last_accessed_at: {v}"
        );
        assert_eq!(
            v["access_count"],
            serde_json::json!(7),
            "rename snapshot must carry the stored access_count: {v}"
        );
    }

    /// Contract item 5: ONE audit row, actor + names in the summary.
    #[test]
    fn audit_row_in_the_same_transaction() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "fact-a", "ent-hub", Some("old"), 100);

        areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap();
        let rows = audit_rows(&conn);
        assert_eq!(rows.len(), 1, "exactly one audit row");
        assert_eq!(rows[0].0, "wisdom_areas_rename");
        let v: serde_json::Value = serde_json::from_str(&rows[0].1).unwrap();
        assert_eq!(v["old"], serde_json::json!("old"));
        assert_eq!(v["new"], serde_json::json!("new"));
        assert_eq!(v["rows"], serde_json::json!(1));
        // m3: hermetic CI clears USER/USERNAME — `by` may legitimately be null.
        assert!(
            v["by"].is_string() || v["by"].is_null(),
            "summary carries the os_account() actor"
        );
    }

    /// Contract item 5: a ROLLED-BACK transaction writes NO audit row.
    #[test]
    fn rolled_back_transaction_writes_no_audit_row() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "fact-a", "ent-hub", Some("old"), 100);
        // Sabotage the outbox so the in-transaction push fails after the
        // UPDATE ran — the whole transaction (audit row included) must roll back.
        conn.execute_batch("DROP TABLE llm_wiki_outbox;").unwrap();

        assert!(areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).is_err());
        assert_eq!(
            audit_rows(&conn).len(),
            0,
            "rollback leaves NO audit row (§12.5 rev 12)"
        );
        let area: Option<String> = conn
            .query_row(
                "SELECT area FROM llm_wiki_entries WHERE id = 'fact-a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(area, Some("old".into()), "the rename itself rolled back");
    }

    /// Contract item 4 (dry-run DEFAULT): nothing written, nothing staged.
    #[test]
    fn dry_run_writes_nothing() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "fact-a", "ent-hub", Some("old"), 100);

        let report = areas_rename(&conn, &cfg, "ent-hub", "old", "new", false).unwrap();
        assert_eq!(report.rows, 1);
        assert!(!report.executed);
        assert_eq!(outbox_updates(&conn).len(), 0);
        assert_eq!(audit_rows(&conn).len(), 0);
        let area: Option<String> = conn
            .query_row(
                "SELECT area FROM llm_wiki_entries WHERE id = 'fact-a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(area, Some("old".into()));
    }

    /// Contract item 3: unknown hub → error LISTING ALL configured keys.
    #[test]
    fn unknown_hub_lists_all_configured_keys() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (mut cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        cfg.areas_paths.push((
            "ent-second".to_string(),
            std::path::PathBuf::from("/nonexistent/.ct-areas.yaml"),
        ));
        let err = format!(
            "{}",
            areas_rename(&conn, &cfg, "ent-nope", "old", "new", true).unwrap_err()
        );
        assert!(
            err.contains("ent-hub") && err.contains("ent-second"),
            "{err}"
        );
    }

    /// Contract item 3: `new` not defined by the hub's areas file refuses.
    #[test]
    fn undefined_new_area_refuses() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "fact-a", "ent-hub", Some("old"), 100);
        let err = format!(
            "{}",
            areas_rename(&conn, &cfg, "ent-hub", "old", "bogus", true).unwrap_err()
        );
        assert!(err.contains("refused") && err.contains("old"), "{err}");
        assert_eq!(outbox_updates(&conn).len(), 0);
        assert_eq!(audit_rows(&conn).len(), 0);
    }

    /// Contract item 3: dead/unresolvable hub refuses.
    #[test]
    fn dead_hub_refuses() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        // NO curated_entities row → the configured key is not live.
        let err = format!(
            "{}",
            areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap_err()
        );
        assert!(err.contains("unresolvable"), "{err}");
    }

    /// Contract item 3: a same-survivor collision refuses the whole block.
    #[test]
    fn collided_hubs_refuse() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (mut cfg, path2) = cfg_with_hub(dir.path(), AREAS_YAML);
        let second_checkout = path2.parent().unwrap().join("checkout2");
        std::fs::create_dir_all(&second_checkout).unwrap();
        let path_a = second_checkout.join(".ct-areas.yaml");
        std::fs::write(&path_a, AREAS_YAML).unwrap();
        cfg.areas_paths.insert(0, ("ent-hub2".to_string(), path_a));
        seed_entity(&conn, "ent-hub");
        // Both keys chain-resolve to the same live survivor `ent-hub`.
        conn.execute(
            "INSERT INTO entity_redirects (entity_id, merged_into, created_at)
             VALUES ('ent-hub2', 'ent-hub', 1)",
            [],
        )
        .unwrap();
        let err = format!(
            "{}",
            areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap_err()
        );
        assert!(err.contains("collide"), "{err}");
    }

    // ---- #365: pending-proposal payload sweep (spec §3.3) ----

    /// Raw test-seed (raw SQL exception, same posture as seed_fact): a
    /// proposal + one fact_add item whose compact payload carries a
    /// top-level `area`.
    fn seed_proposal_with_area_payload(
        conn: &Connection,
        entity_id: &str,
        proposal_id: &str,
        item_id: &str,
        item_status: &str,
        proposal_status: &str,
        area: &str,
    ) -> String {
        conn.execute(
            "INSERT OR IGNORE INTO curated_proposals (id, kind, entity_id, model, status, created_at)
             VALUES (?1, 'update_entity', ?2, 'test', ?3, 100)",
            rusqlite::params![proposal_id, entity_id, proposal_status],
        )
        .unwrap();
        let payload = serde_json::to_string(&serde_json::json!({
            "body": format!("pending fact for {item_id}"),
            "tags": [],
            "confidence": "inferred",
            "area": area,
        }))
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_items (id, proposal_id, item_type, payload, status)
             VALUES (?1, ?2, 'fact_add', ?3, ?4)",
            rusqlite::params![item_id, proposal_id, payload, item_status],
        )
        .unwrap();
        payload
    }

    fn item_payload(conn: &Connection, item_id: &str) -> String {
        conn.query_row(
            "SELECT payload FROM curated_proposal_items WHERE id = ?1",
            [item_id],
            |r| r.get(0),
        )
        .unwrap()
    }

    /// Owner pin (spec §3.3): the rename sweeps the `area` value in every
    /// pending-proposal pending-item payload whose area matches the old
    /// name, INSIDE the rename transaction; resolved proposals and
    /// non-pending items are untouched, and outbox replication is
    /// intentionally absent (proposal rows are local-only).
    #[test]
    fn rename_sweeps_pending_proposal_payloads_only() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "fact-surv", "ent-hub", Some("old"), 100);

        let pending_before = seed_proposal_with_area_payload(
            &conn,
            "ent-hub",
            "prop-pend",
            "it-pend",
            "pending",
            "pending",
            "old",
        );
        let accepted_before = seed_proposal_with_area_payload(
            &conn,
            "ent-hub",
            "prop-pend",
            "it-acc",
            "accepted",
            "pending",
            "old",
        );
        let resolved_before = seed_proposal_with_area_payload(
            &conn, "ent-hub", "prop-res", "it-res", "pending", "approved", "old",
        );

        let report = areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap();
        assert!(report.executed);

        // The pending item's payload carries the new name...
        let swept = item_payload(&conn, "it-pend");
        assert_ne!(swept, pending_before, "pending item payload must be swept");
        let v: serde_json::Value = serde_json::from_str(&swept).unwrap();
        assert_eq!(v["area"], serde_json::json!("new"));
        // ...with every byte outside the matched area value unchanged.
        let expected = pending_before.replacen("\"area\":\"old\"", "\"area\":\"new\"", 1);
        assert_eq!(swept, expected, "byte-identity outside the area key");

        // The accepted item inside a PENDING proposal: untouched.
        assert_eq!(item_payload(&conn, "it-acc"), accepted_before);
        // The item of a RESOLVED proposal: byte-identical.
        assert_eq!(item_payload(&conn, "it-res"), resolved_before);

        // Outbox replication is intentionally absent for proposal rows.
        let updates = outbox_updates(&conn);
        assert_eq!(updates.len(), 1, "only the renamed entry pushes outbox");
        assert_eq!(updates[0].0, "fact-surv");
    }

    /// Owner pin (spec §3.3): a dry run (`execute=false`) opens no
    /// transaction and must leave every proposal payload untouched.
    #[test]
    fn dry_run_leaves_proposal_payloads_untouched() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "fact-surv", "ent-hub", Some("old"), 100);
        let before = seed_proposal_with_area_payload(
            &conn, "ent-hub", "prop-dry", "it-dry", "pending", "pending", "old",
        );

        let report = areas_rename(&conn, &cfg, "ent-hub", "old", "new", false).unwrap();
        assert!(!report.executed);
        assert_eq!(
            item_payload(&conn, "it-dry"),
            before,
            "dry run sweeps nothing"
        );
    }

    /// Contract item 3 (documented choice): zero matching rows REFUSES.
    #[test]
    fn zero_matching_rows_refuses() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        let err = format!(
            "{}",
            areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap_err()
        );
        assert!(err.contains("zero rows"), "{err}");
    }

    /// T1.5-r1 MINOR (fail-closed): a pending payload whose top-level area
    /// is the old name but whose bytes are NOT the compact form the sweep
    /// rewrites (hand-edited JSON or a future non-compact writer) must
    /// REFUSE the rename — a silent no-op would leave the stale area in
    /// place, the exact #365 defect.
    #[test]
    fn rename_refuses_non_compact_pending_payload() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "fact-surv", "ent-hub", Some("old"), 100);
        let before = seed_proposal_with_area_payload(
            &conn, "ent-hub", "prop-sp", "it-sp", "pending", "pending", "old",
        );
        // Hand-edited spaced form: the top-level area is still `old`, but
        // the compact `"area":"old"` token the sweep rewrites is absent.
        let spaced = before.replacen("\"area\":\"old\"", "\"area\": \"old\"", 1);
        assert_ne!(
            spaced, before,
            "fixture must actually de-compact the payload"
        );
        conn.execute(
            "UPDATE curated_proposal_items SET payload = ?1 WHERE id = 'it-sp'",
            [&spaced],
        )
        .unwrap();

        let err = format!(
            "{}",
            areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap_err()
        );
        assert!(err.contains("compact"), "{err}");
        assert_eq!(
            item_payload(&conn, "it-sp"),
            spaced,
            "the refusal rolls the transaction back: payload untouched"
        );
    }

    /// T1.5-r2 BLOCKER: the pending-payload sweep is scoped to the renamed
    /// hub's merge group. A pending item of an OUT-OF-GROUP entity that
    /// happens to use the same area name must stay byte-identical — the
    /// sweep rewrites only this hub's proposals.
    #[test]
    fn rename_sweep_leaves_out_of_group_pending_payloads_untouched() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        seed_entity(&conn, "ent-other");
        seed_fact(&conn, "fact-surv", "ent-hub", Some("old"), 100);

        seed_proposal_with_area_payload(
            &conn,
            "ent-hub",
            "prop-pend",
            "it-pend",
            "pending",
            "pending",
            "old",
        );
        let other_before = seed_proposal_with_area_payload(
            &conn,
            "ent-other",
            "prop-other",
            "it-other",
            "pending",
            "pending",
            "old",
        );

        let report = areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap();
        assert!(report.executed);

        let v: serde_json::Value = serde_json::from_str(&item_payload(&conn, "it-pend")).unwrap();
        assert_eq!(v["area"], serde_json::json!("new"), "hub payload is swept");

        assert_eq!(
            item_payload(&conn, "it-other"),
            other_before,
            "out-of-group pending payload must stay byte-identical"
        );
    }

    /// T1.5-r2 MINOR: an area used ONLY by pending proposal payloads (zero
    /// committed entries) must still rename — the zero-rows refusal fires
    /// only when NEITHER committed entries NOR sweepable pending payloads
    /// match. Otherwise the #365 symptom returns at approval time (the
    /// areas file already renamed, approvals writing the stale old name).
    #[test]
    fn rename_sweeps_pending_only_area_without_committed_entries() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");

        seed_proposal_with_area_payload(
            &conn,
            "ent-hub",
            "prop-only",
            "it-only",
            "pending",
            "pending",
            "old",
        );

        let report = areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap();
        assert!(report.executed);
        assert_eq!(report.rows, 0, "no committed entries to rename");

        let v: serde_json::Value = serde_json::from_str(&item_payload(&conn, "it-only")).unwrap();
        assert_eq!(v["area"], serde_json::json!("new"), "pending payload swept");
    }

    /// Gauntlet fix 5: a skewed-back local clock must never LOWER the
    /// remote-ordering token — the bump is max(local, stored_max + 1ms).
    /// The seed's `updated_at` (4_102_444_800_000 ≈ year 2100) is far in the
    /// future of any test-run clock, so a plain `now_ms()` would go backwards.
    #[test]
    fn updated_at_never_regresses_past_stored_max() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        let far_future = 4_102_444_800_000i64;
        seed_fact(&conn, "fact-a", "ent-hub", Some("old"), far_future);
        seed_fact(&conn, "fact-b", "ent-hub", Some("old"), far_future - 5);

        areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap();
        let (ua_a, ua_b): (i64, i64) = conn
            .query_row(
                "SELECT MAX(updated_at), MIN(updated_at) FROM llm_wiki_entries
                  WHERE id IN ('fact-a','fact-b')",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(
            ua_a > far_future && ua_b > far_future,
            "every renamed row's updated_at must exceed the stored max \
             (skew-safe ordering token): a={ua_a} b={ua_b} stored_max={far_future}"
        );
        assert_eq!(ua_a, ua_b, "both renamed rows share one bump value");
        // Issue #452: the bump is the ROW-version token ONLY — the outbox
        // enqueue timestamp stays on WALL-CLOCK (below the far-future seed),
        // so a later wall-clock forget-Delete (commit::hard_delete_entries'
        // Delete push) sorts AFTER these Updates in the drain order. (This
        // assertion previously pinned the buggy behavior — outbox rows
        // carrying the bump.)
        let outbox_ms: Vec<i64> = conn
            .prepare(
                "SELECT created_at FROM llm_wiki_outbox
                  WHERE table_name = 'entries' AND operation = 'UPDATE'",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        // One Update per renamed row (2 here) — an empty result must fail,
        // not silently pass the bounds below.
        assert_eq!(outbox_ms.len(), 2, "one outbox Update per renamed row");
        let wall_now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        assert!(
            outbox_ms
                .iter()
                .all(|&ms| ms < far_future && (1700000000000..=wall_now + 60_000).contains(&ms)),
            "outbox rows must stay on wall-clock (NOT the bump): {outbox_ms:?}"
        );
    }

    /// REVIEW M1 pin: the UPDATE is bound to the CAPTURED ids and the
    /// changed-row count MUST equal `ids.len()` — a mismatch bails (refusal),
    /// never a silent partial rename. Manufactured mismatch: a `RAISE(IGNORE)`
    /// trigger silently skips one targeted row, so the UPDATE changes fewer
    /// rows than were captured. The rollback must leave NO row renamed, NO
    /// outbox Update, NO audit row.
    #[test]
    fn changed_count_mismatch_bails_and_renames_nothing() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        merge(&conn, "ent-loser", "ent-hub");
        seed_fact(&conn, "fact-a", "ent-hub", Some("old"), 100);
        seed_fact(&conn, "fact-b", "ent-loser", Some("old"), 100);
        conn.execute_batch(
            "CREATE TRIGGER sabotage BEFORE UPDATE OF area ON llm_wiki_entries
              WHEN OLD.id = 'fact-b'
             BEGIN
               SELECT RAISE(IGNORE);
             END;",
        )
        .unwrap();

        let err = format!(
            "{}",
            areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap_err()
        );
        assert!(
            err.contains("partial"),
            "must refuse a partial rename: {err}"
        );

        let area_of = |id: &str| -> Option<String> {
            conn.query_row(
                "SELECT area FROM llm_wiki_entries WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(
            area_of("fact-a"),
            Some("old".into()),
            "rollback: fact-a untouched"
        );
        assert_eq!(
            area_of("fact-b"),
            Some("old".into()),
            "rollback: fact-b untouched"
        );
        assert_eq!(
            outbox_updates(&conn).len(),
            0,
            "rollback stages no outbox rows"
        );
        assert_eq!(audit_rows(&conn).len(), 0, "rollback writes no audit row");
    }

    /// Coderabbit round-1 finding mechanism pin: the execute path's
    /// transaction is BEGIN IMMEDIATE — the write lock is held from BEGIN,
    /// BEFORE any read — while the dry-run path takes no lock at all. While
    /// the execute transaction is open, a second connection's write must
    /// BUSY-timeout; with `execute=false` (or after commit) it must proceed.
    #[test]
    fn execute_holds_write_lock_from_begin_dry_run_takes_none() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("brain.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        conn.execute_batch("CREATE TABLE t (x INTEGER);").unwrap();
        let second = || {
            let c = Connection::open(&db_path).unwrap();
            c.busy_timeout(std::time::Duration::from_millis(50))
                .unwrap();
            c
        };

        // Execute discipline: write lock held at BEGIN.
        let tx = open_write_tx(&conn, true)
            .unwrap()
            .expect("execute opens a tx");
        let err = second()
            .execute("INSERT INTO t VALUES (1)", [])
            .expect_err("second writer must BUSY while the IMMEDIATE tx is open");
        assert!(
            matches!(
                &err,
                rusqlite::Error::SqliteFailure(e, _)
                    if e.code == rusqlite::ErrorCode::DatabaseBusy
            ),
            "expected DatabaseBusy, got: {err}"
        );
        tx.commit().unwrap();
        second().execute("INSERT INTO t VALUES (2)", []).unwrap();

        // Dry-run discipline: NO transaction, NO lock.
        assert!(
            open_write_tx(&conn, false).unwrap().is_none(),
            "dry run must not open a transaction"
        );
        second().execute("INSERT INTO t VALUES (3)", []).unwrap();
    }

    /// Rung-2 nit (tier-1.5): `old == new` is a refusal, not a no-op rename —
    /// a no-op would still bump `updated_at`, emit outbox Updates for every
    /// row, and write an audit row while changing nothing.
    #[test]
    fn old_equals_new_is_refused() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "fact-a", "ent-hub", Some("old"), 100);

        let err = format!(
            "{}",
            areas_rename(&conn, &cfg, "ent-hub", "old", "old", true).unwrap_err()
        );
        assert!(
            err.contains("onto itself"),
            "must refuse a self-rename: {err}"
        );
        assert_eq!(outbox_updates(&conn).len(), 0, "no outbox rows staged");
        assert_eq!(audit_rows(&conn).len(), 0, "no audit row written");
        let area: String = conn
            .query_row(
                "SELECT area FROM llm_wiki_entries WHERE id = 'fact-a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(area, "old", "row untouched");
    }

    /// #367 item 3: chunk size 2 must give the same result as the default.
    #[test]
    fn chunked_rename_matches_unchunked() {
        /// Everything one fixture run produces that must not depend on the
        /// chunk size.
        #[derive(Debug, PartialEq)]
        struct ChunkRun {
            report: AreasRenameReport,
            /// `(id, area)` for every fact, ordered by id.
            rows: Vec<(String, Option<String>)>,
            outbox_updates: usize,
            item_payload: String,
        }

        fn run(chunk: usize) -> ChunkRun {
            let conn = open_in_memory().unwrap();
            let dir = tempfile::tempdir().unwrap();
            let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
            for id in ["ent-hub", "ent-l1", "ent-l2"] {
                seed_entity(&conn, id);
            }
            merge(&conn, "ent-l1", "ent-hub");
            merge(&conn, "ent-l2", "ent-hub");
            for (fact, ent) in [
                ("f1", "ent-hub"),
                ("f2", "ent-hub"),
                ("f3", "ent-l1"),
                ("f4", "ent-l1"),
                ("f5", "ent-l2"),
            ] {
                seed_fact(&conn, fact, ent, Some("old"), 100);
            }
            seed_proposal_with_area_payload(
                &conn, "ent-l2", "p1", "i1", "pending", "pending", "old",
            );
            let report =
                areas_rename_with_chunk(&conn, &cfg, "ent-hub", "old", "new", true, chunk).unwrap();
            let mut stmt = conn
                .prepare("SELECT id, area FROM llm_wiki_entries ORDER BY id")
                .unwrap();
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            ChunkRun {
                report,
                rows,
                outbox_updates: outbox_updates(&conn).len(),
                item_payload: item_payload(&conn, "i1"),
            }
        }
        let small = run(2);
        let default = run(crate::db::edge_purge::BATCH_PURGE_CHUNK);
        assert_eq!(small, default);
        assert_eq!(small.report.rows, 5);
        assert_eq!(small.report.swept, 1);
        assert_eq!(small.outbox_updates, 5);
    }

    /// #367 item 3: a repeated group id across a chunk boundary must not
    /// capture a fact twice (chunk size 1).
    #[test]
    fn duplicate_repo_group_ids_do_not_double_capture() {
        let conn = open_in_memory().unwrap();
        seed_entity(&conn, "ent-hub");
        for fact in ["d1", "d2", "d3"] {
            seed_fact(&conn, fact, "ent-hub", Some("old"), 100);
        }
        let tx = open_write_tx(&conn, true).unwrap();
        let group = vec!["ent-hub".to_string(), "ent-hub".to_string()];
        let report = rename_group(&conn, tx, "ent-hub", "old", "new", group, 1).unwrap();
        assert_eq!(report.rows, 3, "rows must equal the distinct fact count");
        // Full no-double-capture contract (T5 review NIT 1): each fact
        // carries the new area exactly once, with one outbox Update each.
        let renamed: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE area = 'new'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            renamed, 3,
            "every fact must carry the new area exactly once"
        );
        assert_eq!(outbox_updates(&conn).len(), 3, "one outbox Update per fact");
    }

    /// #367 item 3: a rename above SQLITE_MAX_VARIABLE_NUMBER (32766 on the
    /// bundled build) must succeed. Pre-fix: "too many SQL variables".
    #[test]
    fn rename_over_the_variable_limit() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
        seed_entity(&conn, "ent-hub");
        conn.execute_batch("BEGIN").unwrap();
        for i in 0..33_000 {
            seed_fact(&conn, &format!("fact-{i:05}"), "ent-hub", Some("old"), 100);
        }
        conn.execute_batch("COMMIT").unwrap();

        let report = areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap();
        assert_eq!(report.rows, 33_000);
        let renamed: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE area = 'new'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(renamed, 33_000);
    }
}
