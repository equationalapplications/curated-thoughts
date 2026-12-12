//! Phase-2 (issue #186 §2.4): one-shot re-grade of the unanchored librarian
//! evidence stock, plus export-before-purge of the doomed rows.
//!
//! Phase 1 backfilled `librarian_evidence` rows and flagged any blob without a
//! live chunk anchor `unanchored = 1`. Two things changed since: the insert-
//! time skip gate (phase-2 commit gate) means new unanchored stock is no
//! longer written, and chunking/re-anchoring may have since brought chunks
//! back that a flagged blob anchors — so the flag is now potentially stale in
//! BOTH directions. The re-grade re-evaluates every LIVE flagged row:
//!
//! - anchor is live again  → clear the flag (harmless UPDATE, always runs);
//! - still anchorless      → the row is DOOMED: it is a provenance-less fact
//!   that no retraction can ever match and no proposal can ever be
//!   re-attributed through. It is exported (full row + evidence) before the
//!   destructive phase, and purged only when the export is provably complete.
//!
//! Soft-deleted stock (`deleted_at IS NOT NULL`) is NEVER touched here —
//! the 90-day prune owns it.
//!
//! The destructive phase is gated TWICE: once on `brain_is_complete` (a
//! partial brain must not be mistaken for a brain full of orphans) and once
//! on a DISK-derived recount of the exported JSON files (spec I1) — a table-
//! level check alone cannot prove the backup actually landed. Every skip is
//! a loud WARN naming the idempotent manual recovery: `ct evidence regrade`.

use anyhow::Result;
use rusqlite::Connection;
use std::path::Path;

/// Where the doomed-row backup lands, under the brain directory. Kept
/// distinct from V18's `repair-export-186/` so an operator can tell the two
/// repairs' exports apart at a glance.
pub const REGRADE_EXPORT_DIR: &str = "repair-export-phase2";

/// Outcome of one `regrade_unanchored` pass.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RegradeReport {
    /// Live flagged rows whose blob anchors a live chunk again — flag cleared.
    pub regraded_anchored: usize,
    /// Doomed rows exported to `<db_dir>/repair-export-phase2/<id>.json`.
    pub exported: usize,
    /// Doomed rows hard-deleted (entry + evidence + outbox Delete push).
    pub purged: usize,
    /// True when the destructive phase did not run (pathless DB, brain-
    /// incomplete, or export recount miss). Re-grades still stand.
    pub skipped_destructive: bool,
}

/// One doomed row: everything needed to export it fully and purge it safely.
#[derive(Debug, Clone)]
pub struct DoomedRow {
    pub entry_id: String,
    pub entity_id: String,
    pub title: String,
    pub body: String,
    pub source_ref: Option<String>,
    pub created_at: i64,
    pub evidence_json: String,
    pub proposal_id: String,
}

/// Export every doomed row to `<dir>/<entry_id>.json` — the FULL row plus its
/// evidence blob and proposal id. The token `source_ref` is content-free, so
/// anything less than the full row destroys the only surviving provenance
/// copy (spec C1).
///
/// Mirrors `evidence_repair::export_damaged_rows` in shape but carries the
/// extra evidence fields, so it is a dedicated exporter rather than a
/// force-fit of the V18 one.
pub fn export_doomed_rows(_conn: &Connection, doomed: &[DoomedRow], dir: &Path) -> Result<usize> {
    std::fs::create_dir_all(dir)?;
    for row in doomed {
        let payload = serde_json::json!({
            "id": row.entry_id,
            "entity_id": row.entity_id,
            "title": row.title,
            "body": row.body,
            "source_ref": row.source_ref,
            "created_at": row.created_at,
            "evidence_json": row.evidence_json,
            "proposal_id": row.proposal_id,
        });
        std::fs::write(
            dir.join(format!("{}.json", row.entry_id)),
            serde_json::to_string_pretty(&payload)?,
        )?;
    }
    Ok(doomed.len())
}

/// Hard-delete every doomed row, gated on a DISK-derived completeness check
/// (spec I1): before touching anything, re-verify that the backup file for
/// EVERY doomed id actually exists under `export_dir`. A table-level
/// exported==expected count cannot distinguish a correct backup from one
/// where a write silently failed; per-id existence can. Any miss → loud WARN
/// naming the idempotent manual recovery command, delete NOTHING, and report
/// `skipped_destructive = true`.
///
/// The purge itself is ONE transaction (spec I2) through the shared
/// [`crate::db::commit::hard_delete_entries`] ceremony: per row an
/// `OutboxOperation::Delete` push, the paired `librarian_evidence` delete and
/// the entry hard-DELETE; then a single batched `purge_edges_for_hard_deleted`
/// sweep (the reviewed choice — edges anchored on a hard-deleted id can never
/// come back, and the sweep must follow the delete or the edge rows dangle,
/// #158 contract).
///
/// Returns `(purged, skipped_destructive)`.
///
/// Task 10 (spec §10): breaker-governed. The pre-delete breaker check runs
/// INSIDE the (now IMMEDIATE) purge transaction; a refusal deletes NOTHING
/// (all-or-nothing), cleans the just-written export FILES for the current
/// doomed set (the shared dir itself, and prior runs' backups, stay —
/// pr283-review finding 7), commits the breaker bookkeeping (the trip
/// marker must reach every writer — pr283-review finding 6), leaves the
/// shared counter untouched, and reports `skipped_destructive`. A permitted
/// purge spends the SHARED counter inside the same transaction.
pub fn purge_doomed_rows(
    conn: &Connection,
    doomed: &[DoomedRow],
    export_dir: &Path,
    now_ms: i64,
) -> Result<(usize, bool)> {
    let doomed_ids: std::collections::HashSet<String> =
        doomed.iter().map(|r| r.entry_id.clone()).collect();
    purge_doomed_rows_opts(
        conn,
        doomed,
        &doomed_ids,
        export_dir,
        now_ms,
        RegradeOpts::default(),
    )
}

/// [`purge_doomed_rows`] with explicit [`RegradeOpts`] (the `--allow-bulk`
/// path). `doomed_ids` is the PRE-transaction doomed ID SET (rev 8, Opus r6
/// m3 — the id set always exists): the in-transaction recount re-runs the
/// classification under the lock and ABORTS on any mismatch with it rather
/// than deleting a different set.
pub fn purge_doomed_rows_opts(
    conn: &Connection,
    doomed: &[DoomedRow],
    doomed_ids: &std::collections::HashSet<String>,
    export_dir: &Path,
    now_ms: i64,
    opts: RegradeOpts,
) -> Result<(usize, bool)> {
    let missing: Vec<&str> = doomed
        .iter()
        .map(|r| r.entry_id.as_str())
        .filter(|id| !export_dir.join(format!("{id}.json")).exists())
        .collect();
    if !missing.is_empty() {
        eprintln!(
            "[ct::repair WARN] #186 V20 re-grade SKIPPED: backup export is \
             incomplete — {} of {} doomed row(s) missing from {}: {:?}. \
             Deletion must not proceed without a complete per-row backup \
             (spec §2.5.2); investigate and invoke the idempotent \
             `ct evidence regrade` manually.",
            missing.len(),
            doomed.len(),
            export_dir.display(),
            missing
        );
        return Ok((0, true));
    }

    // IMMEDIATE (rev 4, Opus r2 m2): the pre-delete count and budget read
    // serialize against concurrent reconcile writers inside the same lock.
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;

    // Task 10 (spec §10): the breaker is a single pre-delete check on
    // `|doomed|` against regrade's OWN threshold, evaluated INSIDE the
    // transaction so no concurrent writer can spend between the check and
    // the deletes. `--allow-bulk` skips it for this one run.
    if !opts.allow_bulk {
        let l = crate::db::breaker::regrade_denominator(&tx)?;
        let threshold = crate::db::breaker::regrade_threshold(&tx)?;
        match crate::db::breaker::breaker_check(
            &tx,
            doomed.len(),
            l,
            threshold,
            crate::db::breaker::BREAKER_L_REGRADE,
        )? {
            crate::db::breaker::BreakerVerdict::Allow => {}
            crate::db::breaker::BreakerVerdict::Refuse { reason } => {
                // ALL-OR-NOTHING: delete nothing, drop the just-written
                // export (a partial backup behind a refusal would let a
                // later pass mistake the refusal for a completed backup),
                // leave the shared counter untouched.
                //
                // pr283-review finding 6: COMMIT the check transaction on
                // the refusal path too. `breaker_check` persists
                // `breaker_tripped` (and the epoch bookkeeping) through the
                // caller's transaction; rolling it back here erased the
                // trip marker for every OTHER writer — reconcile.rs commits its
                // check txn, regrade must not differ. Committing is safe:
                // nothing was deleted in this transaction.
                tx.commit()?;
                remove_run_export_files(export_dir, doomed_ids);
                eprintln!("[ct::repair WARN] #186 V20 re-grade SKIPPED: {reason}");
                return Ok((0, true));
            }
        }
    }

    // The shared hard-delete ceremony (outbox Delete + entry DELETE + paired
    // evidence delete + batched edge sweep, one transaction — see
    // `commit::hard_delete_entries`): this path must never drift from the
    // other three hard-delete sites again (issue #132 class).
    //
    // Task 10 (spec §10, rev 7 Opus r5 MINOR-1 / rev 8 Opus r6 m3): the
    // in-transaction recount RE-RUNS the classification (it needs the per-row
    // `evidence_has_live_chunk` verdicts, not a SQL COUNT) under the lock and
    // compares against the PRE-transaction doomed ID SET — ABORT on any
    // mismatch rather than delete a different set (swap-race rule). The
    // recount may perform further re-anchors (do NOT make it read-only — it
    // must agree with what the purge would delete); re-anchor writes commit
    // regardless of the breaker verdict (rev 9).
    let mut recount_doomed: std::collections::HashSet<String> = std::collections::HashSet::new();
    {
        let mut stmt = tx.prepare(
            "SELECT le.entry_id, le.evidence_json
               FROM librarian_evidence le
               JOIN llm_wiki_entries e ON e.id = le.entry_id
              WHERE le.unanchored = 1 AND e.deleted_at IS NULL
                AND COALESCE(le.adjudication_hold, 0) = 0",
        )?;
        let flagged: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (entry_id, evidence_json) in flagged {
            if !crate::db::commit::evidence_has_live_chunk(&tx, &evidence_json)? {
                recount_doomed.insert(entry_id);
            } else {
                tx.execute(
                    "UPDATE librarian_evidence SET unanchored = 0 WHERE entry_id = ?1",
                    [&entry_id],
                )?;
            }
        }
    }
    if &recount_doomed != doomed_ids {
        tx.commit()?; // re-anchors are recovery actions — keep them (rev 9)
        remove_run_export_files(export_dir, doomed_ids);
        eprintln!(
            "[ct::repair WARN] #186 V20 re-grade SKIPPED: the in-transaction \
             recount disagrees with the pre-transaction doomed set ({} then vs \
             {} now) — a concurrent writer changed the classification; \
             nothing was deleted, re-run `ct evidence regrade`",
            doomed_ids.len(),
            recount_doomed.len()
        );
        return Ok((0, true));
    }

    let doomed_pairs: Vec<(String, String)> = doomed
        .iter()
        .map(|r| (r.entry_id.clone(), r.entity_id.clone()))
        .collect();
    crate::db::commit::hard_delete_entries(&tx, &doomed_pairs, now_ms)?;
    // Task 10 (spec §10): regrade's hard-deletes spend the SAME shared
    // budget (rev 6, Opus r4 m3) — inside this IMMEDIATE transaction.
    crate::db::breaker::breaker_spend(&tx, doomed.len() as i64)?;
    tx.commit()?;
    Ok((doomed.len(), false))
}

/// Prune ONLY this run's export files — one `<id>.json` per doomed id —
/// and keep the directory. The export dir is a FIXED, shared location
/// (`repair-export-phase2/`): `remove_dir_all` on a refusal/mismatch also
/// destroyed PRIOR runs' surviving backups (pr283-review finding 7). A
/// refused run's own files must still go — a partial backup behind a
/// refusal would let a later pass mistake the refusal for a completed
/// backup — so this deletes exactly the current doomed set's files. Best
/// effort: a failed cleanup must never mask the refusal itself.
fn remove_run_export_files(export_dir: &Path, doomed_ids: &std::collections::HashSet<String>) {
    for id in doomed_ids {
        let _ = std::fs::remove_file(export_dir.join(format!("{id}.json")));
    }
}

/// One-shot re-grade of the live unanchored stock (issue #186 §2.4).
///
/// See the module docs for the full contract. Idempotent: a second pass on a
/// settled brain finds no flagged rows and returns a default report without
/// touching the export directory.
pub fn regrade_unanchored(
    conn: &Connection,
    db_dir: Option<&Path>,
    now_ms: i64,
) -> Result<RegradeReport> {
    regrade_unanchored_opts(conn, db_dir, now_ms, RegradeOpts::default())
}

/// Per-run options for the regrade (Task 10, spec §10).
#[derive(Debug, Clone, Copy, Default)]
pub struct RegradeOpts {
    /// Skip the bulk-deletion breaker for THIS one run (the pinned
    /// `--allow-bulk` escape). Nothing else changes.
    pub allow_bulk: bool,
}

/// [`regrade_unanchored`] with explicit [`RegradeOpts`] (the `ct evidence
/// regrade --allow-bulk` path).
pub fn regrade_unanchored_opts(
    conn: &Connection,
    db_dir: Option<&Path>,
    now_ms: i64,
    opts: RegradeOpts,
) -> Result<RegradeReport> {
    let mut report = RegradeReport::default();

    // 1. Live flagged rows only — soft-deleted stock is prune's business.
    //    Held rows (adjudication pending, PR #336 T3 M1) are invisible to the
    //    purge: the in-transaction recount below applies the identical guard,
    //    so the swap-race set comparison stays meaningful.
    let mut stmt = conn.prepare(
        "SELECT le.entry_id, le.evidence_json
           FROM librarian_evidence le
           JOIN llm_wiki_entries e ON e.id = le.entry_id
          WHERE le.unanchored = 1 AND e.deleted_at IS NULL
            AND COALESCE(le.adjudication_hold, 0) = 0",
    )?;
    let flagged: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    // 2. Re-grade each against CURRENT chunk state.
    let mut doomed: Vec<DoomedRow> = Vec::new();
    for (entry_id, evidence_json) in flagged {
        if crate::db::commit::evidence_has_live_chunk(conn, &evidence_json)? {
            conn.execute(
                "UPDATE librarian_evidence SET unanchored = 0 WHERE entry_id = ?1",
                [&entry_id],
            )?;
            report.regraded_anchored += 1;
        } else {
            let mut row = conn.query_row(
                "SELECT entity_id, title, body, source_ref, created_at
                   FROM llm_wiki_entries WHERE id = ?1",
                [&entry_id],
                |r| {
                    Ok(DoomedRow {
                        entry_id: entry_id.clone(),
                        entity_id: r.get(0)?,
                        title: r.get(1)?,
                        body: r.get(2)?,
                        source_ref: r.get(3)?,
                        created_at: r.get(4)?,
                        evidence_json: evidence_json.clone(),
                        proposal_id: String::new(),
                    })
                },
            )?;
            row.proposal_id = crate::db::commit::proposal_id_from_evidence_json(&evidence_json)
                .unwrap_or_default();
            doomed.push(row);
        }
    }

    // 3. Nothing doomed → done (idempotency early-out).
    if doomed.is_empty() {
        return Ok(report);
    }

    // 4. Export (backed path only). fs/backup failures take the V18 fail-safe
    //    posture (V18 review round 5, finding 4): WARN + skip the destructive
    //    phase + let migrate() stamp — blocking startup on a backup-path defect
    //    would turn a data defect into an availability outage. SQL errors still
    //    propagate (genuine DB faults fail loud and re-run on next open).
    match db_dir {
        Some(dir) => {
            let export_dir = dir.join(REGRADE_EXPORT_DIR);
            match export_doomed_rows(conn, &doomed, &export_dir) {
                Ok(n) => report.exported = n,
                Err(e) => {
                    eprintln!(
                        "[ct::repair WARN] #186 V20 re-grade SKIPPED: backup export \
                         failed: {e:#}. The destructive phase did not run; doomed rows \
                         survive as-is. This gate does NOT re-run automatically — fix \
                         the cause (disk space, permissions on {}/) and invoke the \
                         idempotent `ct evidence regrade` manually.",
                        export_dir.display()
                    );
                    report.skipped_destructive = true;
                    return Ok(report);
                }
            }
        }
        None => {
            eprintln!(
                "[ct::repair WARN] #186 V20 re-grade: database path unavailable \
                 (in-memory or unknown); re-grade ran unbacked and the destructive \
                 phase is SKIPPED — invoke the idempotent `ct evidence regrade` \
                 manually on the file-backed brain."
            );
            report.skipped_destructive = true;
            return Ok(report);
        }
    }

    // 5. Brain-completeness gate: a partial brain must not be mistaken for a
    //    brain full of orphans. Re-grades stand; the doomed rows stay.
    //    Task 10: the doomed ID SET snapshotted HERE is what the in-transaction
    //    recount (inside the purge txn) must still classify as doomed — any
    //    mismatch aborts the destructive phase (swap-race rule, spec §10).
    if !crate::db::evidence_repair::brain_is_complete(conn)? {
        eprintln!(
            "[ct::repair WARN] #186 V20 re-grade SKIPPED: database is not \
             brain-complete; destructive phase skipped — invoke the idempotent \
             `ct evidence regrade` manually after investigating."
        );
        report.skipped_destructive = true;
        return Ok(report);
    }
    let doomed_ids: std::collections::HashSet<String> =
        doomed.iter().map(|r| r.entry_id.clone()).collect();

    // 6. Purge — its disk-derived recount gate owns the final completeness
    //    check (spec I1). Unreachable with db_dir = None (step 4 early-returns
    //    above); the else arm keeps that invariant loud instead of silently
    //    mis-reporting skipped_destructive = false.
    let Some(dir) = db_dir else {
        eprintln!(
            "[ct::repair WARN] #186 V20 re-grade: database path became unavailable \
             before the purge; destructive phase SKIPPED — invoke the idempotent \
             `ct evidence regrade` manually."
        );
        report.skipped_destructive = true;
        return Ok(report);
    };
    let export_dir = dir.join(REGRADE_EXPORT_DIR);
    let (purged, skipped) =
        purge_doomed_rows_opts(conn, &doomed, &doomed_ids, &export_dir, now_ms, opts)?;
    report.purged = purged;
    report.skipped_destructive = skipped;

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connection::open_in_memory;
    use std::path::PathBuf;

    const ANCHOR_HASH: &str = "feedface00000000000000000000000000000000000000000000000000000000";

    /// Insert a documents+chunks pair so `evidence_has_live_chunk` can find
    /// the anchor, then seed one flagged librarian fact.
    fn seed_flagged(conn: &Connection, entry_id: &str, anchored: bool, deleted_at: Option<i64>) {
        if anchored {
            conn.execute(
                "INSERT OR IGNORE INTO documents (path, hash, tier, status)
                 VALUES ('/v/notes.md', 'h', 'user_doc', 'indexed')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT OR IGNORE INTO chunks (doc_id, chunk_text, position, entity_id, content_hash)
                 VALUES (1, 'c', 0, 'ent', ?1)",
                [ANCHOR_HASH],
            )
            .unwrap();
        }
        let evidence = if anchored {
            format!(
                r#"{{"evidence":[{{"chunk_id":1,"content_hash":"{ANCHOR_HASH}"}}],"proposal_id":"prop_{entry_id}"}}"#
            )
        } else {
            format!(r#"{{"evidence":[],"proposal_id":"prop_{entry_id}"}}"#)
        };
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence,
                 source_type, source_ref, created_at, updated_at, deleted_at)
             VALUES (?1, 'ent', 't', 'b', '[]', 'inferred', 'librarian_inferred',
                     NULL, 1, 1, ?2)",
            rusqlite::params![entry_id, deleted_at],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO librarian_evidence (entry_id, proposal_id, evidence_json,
                 unanchored, created_at)
             VALUES (?1, ?2, ?3, 1, 1)",
            rusqlite::params![entry_id, format!("prop_{entry_id}"), evidence],
        )
        .unwrap();
    }

    #[test]
    fn regrade_clears_anchored_exports_and_purges_doomed() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('/v/notes.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        seed_flagged(&conn, "fact_anchored_a", true, None);
        seed_flagged(&conn, "fact_anchored_b", true, None);
        seed_flagged(&conn, "fact_doomed_a", false, None);
        seed_flagged(&conn, "fact_doomed_b", false, None);
        seed_flagged(&conn, "fact_soft_a", false, Some(999));
        seed_flagged(&conn, "fact_soft_b", false, Some(999));
        seed_flagged(&conn, "fact_soft_c", false, Some(999));

        let dir = tempfile::TempDir::new().unwrap();
        let report = regrade_unanchored(&conn, Some(dir.path()), 1_000).unwrap();

        assert_eq!(report.regraded_anchored, 2);
        assert_eq!(report.exported, 2);
        assert_eq!(report.purged, 2);
        assert!(!report.skipped_destructive);

        // Anchored ones cleared.
        for id in ["fact_anchored_a", "fact_anchored_b"] {
            let unanchored: i64 = conn
                .query_row(
                    "SELECT unanchored FROM librarian_evidence WHERE entry_id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(unanchored, 0, "{id} must be re-graded to anchored");
        }

        // Doomed ones GONE: entry hard-deleted, evidence gone, outbox Delete
        // pushed, no dangling edges.
        for id in ["fact_doomed_a", "fact_doomed_b"] {
            let entries: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_entries WHERE id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(entries, 0, "{id} entry must be hard-deleted");
            let evidence: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM librarian_evidence WHERE entry_id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(evidence, 0, "{id} evidence must be gone");
            let deletes: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM llm_wiki_outbox
                      WHERE record_id = ?1 AND operation = 'DELETE'",
                    [id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(deletes, 1, "{id} must have exactly one outbox Delete");
        }

        // Soft-deleted flagged rows UNTOUCHED — prune owns them.
        let soft: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM librarian_evidence le
                  JOIN llm_wiki_entries e ON e.id = le.entry_id
                 WHERE le.unanchored = 1 AND e.deleted_at IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(soft, 3, "soft-deleted stock must be untouched");

        // Export dir holds exactly the doomed rows, as FULL-row JSON.
        let export_dir = dir.path().join(REGRADE_EXPORT_DIR);
        let mut names: Vec<String> = std::fs::read_dir(&export_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                "fact_doomed_a.json".to_string(),
                "fact_doomed_b.json".to_string()
            ]
        );
        let raw = std::fs::read_to_string(export_dir.join("fact_doomed_a.json")).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        for key in [
            "id",
            "entity_id",
            "title",
            "body",
            "source_ref",
            "created_at",
            "evidence_json",
            "proposal_id",
        ] {
            assert!(
                parsed.get(key).is_some(),
                "export must carry `{key}` (full-row backup, spec C1)"
            );
        }
        assert_eq!(parsed["proposal_id"], "prop_fact_doomed_a");
    }

    #[test]
    fn regrade_export_miss_gate_skips_purge_but_regrades_stand() {
        let conn = open_in_memory().unwrap();
        seed_flagged(&conn, "fact_doomed_a", false, None);
        seed_flagged(&conn, "fact_doomed_b", false, None);

        // Brain-completeness requires a documents row for the chunks to hang
        // off; nothing is anchored here so no chunks were seeded.
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('/v/notes.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();

        let dir = tempfile::TempDir::new().unwrap();
        let export_dir = dir.path().join(REGRADE_EXPORT_DIR);
        let doomed = vec![
            DoomedRow {
                entry_id: "fact_doomed_a".into(),
                entity_id: "ent".into(),
                title: "t".into(),
                body: "b".into(),
                source_ref: None,
                created_at: 1,
                evidence_json: r#"{"evidence":[],"proposal_id":"prop_a"}"#.into(),
                proposal_id: "prop_a".into(),
            },
            DoomedRow {
                entry_id: "fact_doomed_b".into(),
                entity_id: "ent".into(),
                title: "t".into(),
                body: "b".into(),
                source_ref: None,
                created_at: 1,
                evidence_json: r#"{"evidence":[],"proposal_id":"prop_b"}"#.into(),
                proposal_id: "prop_b".into(),
            },
        ];
        assert_eq!(export_doomed_rows(&conn, &doomed, &export_dir).unwrap(), 2);
        // Simulate a partial backup: one file vanishes after export.
        std::fs::remove_file(export_dir.join("fact_doomed_b.json")).unwrap();

        let (purged, skipped) = purge_doomed_rows(&conn, &doomed, &export_dir, 1_000).unwrap();
        assert_eq!(purged, 0, "a missed backup file must delete NOTHING");
        assert!(skipped);
        // Survivors on disk and in the DB.
        assert!(export_dir.join("fact_doomed_a.json").exists());
        let entries: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(entries, 2, "no rows may be purged behind a partial backup");
    }

    #[test]
    fn regrade_pathless_db_runs_regrade_skips_purge() {
        let conn = open_in_memory().unwrap();
        seed_flagged(&conn, "fact_doomed", false, None);
        seed_flagged(&conn, "fact_anchored", true, None);

        let report = regrade_unanchored(&conn, None, 1_000).unwrap();
        assert_eq!(report.regraded_anchored, 1);
        assert_eq!(report.exported, 0);
        assert_eq!(report.purged, 0);
        assert!(report.skipped_destructive);
        let still: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE id = 'fact_doomed'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(still, 1, "pathless DB must never destroy rows");
    }

    #[test]
    fn regrade_is_idempotent() {
        let conn = open_in_memory().unwrap();
        seed_flagged(&conn, "fact_doomed", false, None);
        seed_flagged(&conn, "fact_anchored", true, None);
        let dir = tempfile::TempDir::new().unwrap();

        let first = regrade_unanchored(&conn, Some(dir.path()), 1_000).unwrap();
        assert_eq!(first.purged, 1);
        let entries_before: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();

        let second = regrade_unanchored(&conn, Some(dir.path()), 2_000).unwrap();
        assert_eq!(
            second,
            RegradeReport::default(),
            "second pass must be a no-op"
        );
        let entries_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(entries_before, entries_after);
    }

    #[test]
    fn regrade_brain_incomplete_skips_destructive_phase() {
        let conn = open_in_memory().unwrap();
        // A chunk-derived source_ref with NO chunks table content is exactly
        // the "brain incomplete" signal brain_is_complete() detects — a
        // partial import that dropped its chunks.
        conn.execute(
            "INSERT INTO llm_wiki_entries
                (id, entity_id, title, body, tags, confidence, source_type,
                 source_ref, created_at, updated_at)
             VALUES ('trap', 'ent', 't', 'b', '[]', 'inferred',
                     'librarian_inferred',
                     'evidencechunk_id12content_hashdeadbeefquotehello', 1, 1)",
            [],
        )
        .unwrap();
        seed_flagged(&conn, "fact_doomed", false, None);

        let dir = tempfile::TempDir::new().unwrap();
        let report = regrade_unanchored(&conn, Some(dir.path()), 1_000).unwrap();
        assert_eq!(report.regraded_anchored, 0);
        assert_eq!(report.purged, 0);
        assert!(report.skipped_destructive);
        let still: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE id = 'fact_doomed'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(still, 1, "brain-incomplete must keep the doomed row");
    }

    #[test]
    fn regrade_purges_dangling_edges_of_doomed_rows() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('/v/notes.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        seed_flagged(&conn, "fact_doomed", false, None);
        seed_flagged(&conn, "fact_other", true, None);
        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id,
                 edge_type, created_at)
             VALUES ('edge-1', 'ent', 'fact_doomed', 'fact_other', 'supports', 1)",
            [],
        )
        .unwrap();

        let dir = tempfile::TempDir::new().unwrap();
        let report = regrade_unanchored(&conn, Some(dir.path()), 1_000).unwrap();
        assert_eq!(report.purged, 1);
        let edges: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            edges, 0,
            "edges anchored on a hard-deleted id must be swept"
        );
    }

    /// Fix round (task-reviewer IMPORTANT 2): the in-transaction
    /// classification recount must ABORT on a mismatch against the PRE-txn
    /// doomed ID SET: deletes aborted, re-anchor UPDATEs still committed (rev
    /// 9), no row hard-deleted. The mismatch is forced directly: the harness
    /// mutates the classification (grounds one flagged row via a live chunk)
    /// between the caller's snapshot and the purge, so the in-lock recount
    /// disagrees with the snapshot set. RED instrumentation (fix round): the
    /// mismatch arm of `purge_doomed_rows_opts` had NO coverage — this
    /// assertion proves the abort path is actually entered.
    #[test]
    fn recount_mismatch_against_pre_txn_doomed_set_aborts_deletes_but_keeps_re_anchors() {
        let conn = open_in_memory().unwrap();
        // One ANCHORED flagged row: the pre-txn snapshot will classify it as
        // doomed (it carries no live chunk YET), the in-txn recount will
        // re-classify it as anchored (the chunk exists by then) and re-anchor
        // it — exactly one mismatch, plus a re-anchor that must commit.
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('/v/notes.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        // The live chunk is seeded but the evidence does NOT reference it
        // yet, so the snapshot classification (shared SQL) says doomed.
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, entity_id, content_hash)
             VALUES (1, 'c', 0, 'ent', ?1)",
            [ANCHOR_HASH],
        )
        .unwrap();
        seed_flagged(&conn, "fact_flip", false, None);

        // PRE-txn classification (mirrors regrade_unanchored step 2): with
        // no chunk reference in its evidence blob, `fact_flip` is doomed.
        // Snapshot taken HERE, before the "concurrent writer" mutates the
        // classification below.
        let doomed_ids: std::collections::HashSet<String> =
            ["fact_flip".to_string()].into_iter().collect();

        // Export the doomed row (as regrade_unanchored step 4 would).
        let doomed = vec![DoomedRow {
            entry_id: "fact_flip".into(),
            entity_id: "ent".into(),
            title: "t".into(),
            body: "b".into(),
            source_ref: None,
            created_at: 1,
            evidence_json: r#"{"evidence":[],"proposal_id":"prop_flip"}"#.into(),
            proposal_id: "prop_flip".into(),
        }];
        let dir = tempfile::TempDir::new().unwrap();
        let export_dir = dir.path().join(REGRADE_EXPORT_DIR);
        assert_eq!(export_doomed_rows(&conn, &doomed, &export_dir).unwrap(), 1);

        // THE CONCURRENT WRITER: between the snapshot and the purge, the
        // classification flips — the evidence now anchors the live chunk we
        // seeded. (This is the exact mutation the recount exists to catch:
        // without the abort, `hard_delete_entries` would hard-delete a row
        // the recount just re-anchored.)
        conn.execute(
            "UPDATE librarian_evidence
             SET evidence_json = ?1
             WHERE entry_id = 'fact_flip'",
            [format!(
                r#"{{"evidence":[{{"chunk_id":1,"content_hash":"{ANCHOR_HASH}"}}],"proposal_id":"prop_flip"}}"#
            )],
        )
        .unwrap();

        // Mismatch is now unavoidable: the pre-txn set says {fact_flip} is
        // doomed, the in-txn recount will classify it anchored. RED proof the
        // abort arm is genuinely reached: check the outcome below asserts
        // deletion was aborted — if the mismatch arm never existed, the purge
        // would proceed and hard-delete the re-anchored row.
        let (purged, skipped) = purge_doomed_rows_opts(
            &conn,
            &doomed,
            &doomed_ids,
            &export_dir,
            1_000,
            // The recount-mismatch abort is independent of the breaker; skip
            // it so a |doomed|>=L full-population refusal can't mask the arm
            // under test (L=1 here — the single live flagged row IS the
            // whole selection).
            RegradeOpts { allow_bulk: true },
        )
        .unwrap();

        assert_eq!(purged, 0, "a recount mismatch must abort ALL hard-deletes");
        assert!(
            skipped,
            "the abort must be reported as a skipped destructive phase"
        );
        // No rows hard-deleted — the entry AND its evidence survive.
        let entries: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE id = 'fact_flip'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(entries, 1, "no rows may be hard-deleted on a mismatch");
        // Re-anchor UPDATEs still committed (rev 9: they are recovery
        // actions) — the recount cleared the (now false) unanchored flag.
        let unanchored: i64 = conn
            .query_row(
                "SELECT unanchored FROM librarian_evidence WHERE entry_id = 'fact_flip'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            unanchored, 0,
            "re-anchor UPDATEs must commit even though the deletes aborted"
        );
        // Export cleaned by the abort (no stale backup may masquerade as a
        // completed one behind a skipped destructive phase). pr283-review
        // finding 7: only THIS run's doomed files are removed — the shared
        // dir itself stays (prior runs' backups survive).
        let leftovers = std::fs::read_dir(&export_dir)
            .map(|rd| rd.count())
            .unwrap_or(0);
        assert_eq!(
            leftovers, 0,
            "the aborted destructive phase must clean THIS run's export files"
        );
    }

    // ── Task 10 (spec §10): the shared cross-process breaker on the purge ────

    /// Seed `n` UNANCHORED live flagged rows (all classified doomed) plus one
    /// anchored row so `regrade_unanchored` reaches the destructive phase with
    /// `|doomed| = n`.
    fn seed_doomed_batch(conn: &Connection, n: usize) {
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('/v/notes.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        seed_flagged(conn, "fact_anchored", true, None);
        for i in 0..n {
            seed_flagged(conn, &format!("fact_doomed_{i}"), false, None);
        }
    }

    /// Task 10 (spec §10): regrade's breaker is a single pre-delete check on
    /// `|doomed|`; a batch flagged as doomed that is within the budget and
    /// below L purges normally and spends the SHARED counter.
    #[test]
    fn purge_within_budget_proceeds_and_spends_shared_budget() {
        let conn = open_in_memory().unwrap();
        seed_doomed_batch(&conn, 2);
        let dir = tempfile::TempDir::new().unwrap();
        let report = regrade_unanchored(&conn, Some(dir.path()), 1_000).unwrap();
        assert_eq!(report.purged, 2);
        assert!(!report.skipped_destructive);
        let spent: i64 = conn
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM llm_wiki_meta WHERE key = 'breaker_spent'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            spent, 2,
            "each hard-deleted row spends the shared budget (rev 6, Opus r4 m3)"
        );
    }

    /// Task 10 (spec §10 + §9 error-handling `skipped_destructive=true`
    /// semantics): a TRIPPED breaker refuses the WHOLE destructive batch —
    /// re-anchors commit (benign recovery actions, rev 9), NO row is deleted,
    /// nothing further is spent, the refused export is CLEANED so a stale
    /// backup cannot masquerade as a completed one, and
    /// `skipped_destructive` is reported.
    #[test]
    fn purge_refuses_when_breaker_tripped_and_reports_skipped() {
        let conn = open_in_memory().unwrap();
        seed_doomed_batch(&conn, 5); // |doomed|=5 < L=6 and < budget 10 ⇒ size-legal...
                                     // ...so exercise the refusal via the SHARED budget: another writer
                                     // (reconcile) tripped the breaker first. Even a legal-size batch must
                                     // refuse whole — one shared counter, two thresholds.
        crate::db::breaker::breaker_spend(&conn, 10).unwrap();

        let dir = tempfile::TempDir::new().unwrap();
        let report = regrade_unanchored(&conn, Some(dir.path()), 1_000).unwrap();
        assert!(
            report.skipped_destructive,
            "tripped breaker ⇒ destructive skipped"
        );
        assert_eq!(
            report.purged, 0,
            "the WHOLE batch must be refused, never partial"
        );
        let alive: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE id LIKE 'fact_doomed_%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(alive, 5, "doomed rows must ALL survive the refusal");
        // Re-anchors are benign recovery actions and commit regardless (rev 9).
        let anchored: i64 = conn
            .query_row(
                "SELECT unanchored FROM librarian_evidence WHERE entry_id = 'fact_anchored'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            anchored, 0,
            "re-anchor UPDATEs commit regardless of the verdict"
        );
        // Export cleaned: THIS run's backup files are gone (pr283-review
        // finding 7: only the current doomed set's files — the shared dir
        // itself stays, since prior runs' backups must survive).
        let leftovers = std::fs::read_dir(dir.path().join(REGRADE_EXPORT_DIR))
            .map(|rd| rd.count())
            .unwrap_or(0);
        assert_eq!(
            leftovers, 0,
            "refused run's own export files must be cleaned up"
        );
        // Nothing was spent by the refused purge itself.
        let spent: i64 = conn
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM llm_wiki_meta WHERE key = 'breaker_spent'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(spent, 10, "the refused purge must not spend");
    }

    /// pr283-review finding 6: the refusal path must COMMIT the check
    /// transaction so `breaker_tripped` persists — otherwise every OTHER
    /// writer (reconcile.rs commits its check txn) misses the trip and runs on a
    /// fresh budget. After a regrade refusal the marker must be set and the
    /// next reconcile pass (no `--allow-bulk`) must refuse too.
    #[test]
    fn regrade_refusal_persists_breaker_trip_and_reconcile_refuses() {
        let conn = open_in_memory().unwrap();
        seed_doomed_batch(&conn, 5);
        // Another writer spends the shared budget out first, so regrade's
        // breaker check hits Rule 1 and writes the marker.
        crate::db::breaker::breaker_spend(&conn, 10).unwrap();

        let dir = tempfile::TempDir::new().unwrap();
        let report = regrade_unanchored(&conn, Some(dir.path()), 1_000).unwrap();
        assert!(report.skipped_destructive, "fixture: the purge must refuse");

        let tripped: i64 = conn
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM llm_wiki_meta WHERE key = 'breaker_tripped'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            tripped, 1,
            "a regrade refusal must PERSIST breaker_tripped (the check txn commits)"
        );

        // The persisted marker must refuse the next reconcile pass too. Reconcile
        // fixture: ONE ungrounded librarian_inferred row + 201 grounded
        // companions. reconcile's own threshold from L=202 is 11 > spent 10, so
        // the budget rule does NOT refuse — ONLY the persisted trip marker
        // does (this isolates finding 6: pre-fix the rolled-back marker let
        // the reconcile proceed).
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('documents/a.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries
               (id, entity_id, title, body, source_type, source_ref, created_at, updated_at, embedding_blob)
             VALUES ('reconcile_lost', 'e1', 'T', 'B', 'librarian_inferred', 'documents/vanished.md', 0, 0, x'00')",
            [],
        )
        .unwrap();
        for i in 0..201 {
            conn.execute(
                "INSERT INTO llm_wiki_entries
                   (id, entity_id, title, body, source_type, source_ref, created_at, updated_at, embedding_blob)
                 VALUES (?1, 'e1', 'T', 'B', 'librarian_inferred', 'documents/a.md', 0, 0, x'00')",
                [&format!("reconcile_live_{i}")],
            )
            .unwrap();
        }
        let mut reconcile_conn = conn;
        let summary = crate::db::reconcile::reconcile_invalid_sources_conn(
            &mut reconcile_conn,
            PathBuf::from("/vault"),
        )
        .unwrap();
        assert_eq!(
            summary.soft_deleted, 0,
            "a tripped breaker (persisted by regrade's refusal) must refuse the reconcile pass"
        );
    }

    /// pr283-review finding 7: the export dir is a FIXED shared location;
    /// a refusal/mismatch cleanup must remove ONLY the current run's doomed
    /// files — a prior run's surviving backups stay.
    #[test]
    fn refusal_cleanup_keeps_prior_runs_backups() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::TempDir::new().unwrap();
        let export_dir = dir.path().join(REGRADE_EXPORT_DIR);

        // Run 1: a doomed row that purges normally (an anchored companion
        // keeps L=2 > |doomed|=1, clear of the rev-34 Small-L rule); its
        // backup SURVIVES the successful purge (backups are never cleaned on
        // success).
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('/v/notes.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        seed_flagged(&conn, "fact_run1_kept", true, None);
        seed_flagged(&conn, "fact_run1", false, None);
        let report1 = regrade_unanchored(&conn, Some(dir.path()), 1_000).unwrap();
        assert_eq!(report1.purged, 1, "fixture: run 1 must purge");
        assert!(
            export_dir.join("fact_run1.json").exists(),
            "run 1's backup must exist after its purge"
        );

        // Run 2: a NEW doomed row, refused via the shared budget — run 1's
        // backup must survive the cleanup.
        seed_flagged(&conn, "fact_run2", false, None);
        crate::db::breaker::breaker_spend(&conn, 10).unwrap();
        let report2 = regrade_unanchored(&conn, Some(dir.path()), 1_000).unwrap();
        assert!(report2.skipped_destructive, "fixture: run 2 must refuse");
        assert!(
            export_dir.join("fact_run1.json").exists(),
            "run 1's backup must SURVIVE run 2's refusal cleanup"
        );
        assert!(
            !export_dir.join("fact_run2.json").exists(),
            "run 2's own export file must be cleaned on refusal"
        );
    }
}
