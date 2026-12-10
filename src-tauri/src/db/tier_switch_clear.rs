//! Ontology-manifest switch typed-data clear with outbox parity
//! (issue #451, spec `specs/2026-12-08-ontology-manifest-switch` §4.1,
//! owner rulings Q1 emit / Q3 local-only, 2026-12-09).
//!
//! Replaces the frontend's raw-SQL `clearTierTypedData` UPDATE pair
//! (`src/lib/wiki.ts`) on the switch path. One `BEGIN IMMEDIATE`
//! transaction (the [`crate::db::kind_retag`] posture): per changed row —
//! NULL `okf_type`, skew-safe `updated_at` bump (Q5), and ONE full-row
//! outbox `Update` whose payload `okf_type` EQUALS the just-NULLed column
//! (Lane 2 parity) — so a peer apply clears its typed state instead of
//! keeping it silently (INTENT rule 5: machines share one set of facts).
//!
//! Carry-contract pin (owner ruling, spec §4.1): every payload carries
//! `okf_type` as an EXPLICIT `null` (key present — the OKF v0.3 contract in
//! `bundle_apply.rs` applies an explicit null as a clear and an omitted key
//! as preserve-absent) and replays the row's STORED carry fields —
//! `last_accessed_at` / `access_count` (entries, via [`OkfV03Cols::from_row`])
//! and `stale_after_raw` / `okf_extra` (entries and tasks) — so a peer apply
//! never wipes those fields. The carry struct from #459 provides the pair.
//!
//! Rows holding a [`crate::wisdom_match::KIND_VOCAB`] slug are SKIPPED (the
//! Lane 5 Q6 fold — kind rows survive the switch, whoever wrote them); rows
//! with no `okf_type` are skipped too (no bump, no event). The entity-wide
//! edge delete is NOT replicated (ruling Q3: `commit.rs` "No outbox rows:
//! edges are not replicated" stays authoritative) and stays frontend-side.
//!
//! NO schema change, no migration.

use anyhow::{bail, Result};
use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::db::commit::{
    push_entries_outbox, push_tasks_outbox, wiki_task_outbox_payload, FactTemporal, OkfV03Cols,
};
use crate::db::entry_outbox_payload::{entry_row_outbox_payload, ENTRY_PAYLOAD_COLUMNS};
use crate::db::outbox_format::OutboxOperation;
use crate::wisdom_match::KIND_VOCAB;

/// What one switch-clear run did. `cleared_*` are in SQL row order; a row is
/// listed only when it was NULLed, bumped, and emitted exactly one outbox
/// `Update`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SwitchClearReport {
    /// Entry ids whose `okf_type` was cleared (each with one outbox `Update`).
    pub cleared_entries: Vec<String>,
    /// Task ids whose `okf_type` was cleared (each with one outbox `Update`).
    pub cleared_tasks: Vec<String>,
}

/// Clear typed data for one ontology tier (`entity_id`) with outbox parity.
///
/// One `BEGIN IMMEDIATE` transaction; the write lock is held from BEGIN,
/// BEFORE any read, so the select → UPDATE → outbox sequence serializes
/// against concurrent writers (areas_rename posture).
pub fn clear_tier_typed_data(conn: &Connection, entity_id: &str) -> Result<SwitchClearReport> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let db: &Connection = &tx;

    // Eligible rows: entity-scoped, typed, NOT holding a KIND_VOCAB slug
    // (the Q6 skip). The vocab values ride as parameters — never
    // interpolated into the SQL text (the frontend posture, mirrored here
    // from Rust constants so both sides share one list: KIND_VOCAB).
    let entry_ids = select_typed_ids(db, "entries", entity_id)?;
    let task_ids = select_typed_ids(db, "tasks", entity_id)?;

    if entry_ids.is_empty() && task_ids.is_empty() {
        // Nothing typed to clear: commit (nothing was written inside the tx)
        // and report an empty run — no bump, no event.
        tx.commit()?;
        return Ok(SwitchClearReport {
            cleared_entries: Vec::new(),
            cleared_tasks: Vec::new(),
        });
    }

    // Skew-safe bump input stays wall-clock-separate from the outbox enqueue
    // timestamp (the kind_retag.rs CodeRabbit ruling): the drain orders on
    // created_at ASC, so the enqueue stamp must be the wall clock read once.
    let wall_now = now_ms();

    let cleared_entries = clear_table(db, "entries", &entry_ids, wall_now, push_entry_updates)?;
    let cleared_tasks = clear_table(db, "tasks", &task_ids, wall_now, push_task_updates)?;

    tx.commit()?;
    Ok(SwitchClearReport {
        cleared_entries,
        cleared_tasks,
    })
}

/// The shared clear skeleton for one table: chunked (SQLite bind limit,
/// the `FactTemporal::load_many` posture — 500 ids per IN-list, ONE
/// transaction across all chunks), a PER-ROW skew-safe bump
/// (`MAX(?1, updated_at + 1)` — one future-dated row no longer drags every
/// other cleared row's token into the future), with a changed-count check
/// (partial clears abort and roll back), then the caller's outbox push
/// loop per chunk.
fn clear_table(
    conn: &Connection,
    table: &str,
    ids: &[String],
    wall_now: i64,
    push: impl Fn(&Connection, &[String], i64) -> Result<Vec<String>>,
) -> Result<Vec<String>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut cleared = Vec::with_capacity(ids.len());
    for chunk in ids.chunks(CHUNK) {
        // Per-chunk fail-fast (T3 fold): the count check runs per chunk, not
        // once after all chunks — a mismatch bails before later chunks build
        // outbox rows. Harmless either way (the tx rolls back), but the
        // error names the failing chunk's size.
        let changed = update_okf_null(conn, table, chunk, wall_now)?;
        if changed != chunk.len() {
            bail!(
                "switch clear: UPDATE matched {changed} of {} typed row(s) in \
                 one llm_wiki_{table} chunk — refusing a partial clear; \
                 transaction rolled back",
                chunk.len()
            );
        }
        cleared.extend(push(conn, chunk, wall_now)?);
    }
    Ok(cleared)
}

fn select_typed_ids(conn: &Connection, table: &str, entity_id: &str) -> Result<Vec<String>> {
    let vocab_placeholders = vec!["?"; KIND_VOCAB.len()].join(", ");
    let sql = format!(
        "SELECT id FROM llm_wiki_{table} \
          WHERE entity_id = ?1 AND okf_type IS NOT NULL \
            AND okf_type NOT IN ({vocab_placeholders})"
    );
    let mut params: Vec<&dyn rusqlite::ToSql> = vec![&entity_id];
    for slug in KIND_VOCAB {
        params.push(slug);
    }
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params.as_slice(), |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Chunk size for IN-listed id batches — SQLite's bind-variable limit is
/// far higher, but 500 matches `FactTemporal::load_many`'s proven posture
/// and keeps each statement's parameter count trivially safe.
const CHUNK: usize = 500;

fn update_okf_null(conn: &Connection, table: &str, ids: &[String], wall_now: i64) -> Result<usize> {
    // Per-ROW skew-safe bump (kind_retag Q5 posture, refined per the rung-2
    // fold): MAX(local clock, stored + 1) computed PER ROW inside the
    // UPDATE, so a skewed-back clock never lowers a row's ordering token
    // while one far-future row no longer drags every other cleared row's
    // token into the future. The CASE clamps at i64::MAX (T4 m4 fold):
    // SQLite promotes MAX+1 to REAL, which would fail the i64 read-back
    // on every later clear for that tier — kind_retag.rs:246 saturates
    // the same way. The payload's updated_at is read back from the
    // row AFTER this statement, so column and payload still never disagree.
    let sql = format!(
        "UPDATE llm_wiki_{table}
            SET okf_type = NULL, updated_at = MAX(?1, CASE
                  WHEN updated_at >= 9223372036854775806 THEN 9223372036854775807
                  ELSE updated_at + 1 END)
          WHERE id IN ({})",
        in_placeholders(ids)
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(wall_now)];
    params.extend(ids.iter().cloned().map(|id| Box::new(id) as _));
    Ok(stmt.execute(rusqlite::params_from_iter(
        params.iter().map(|b| b.as_ref()),
    ))?)
}

/// Step 6 (kind_retag posture): re-select the just-cleared entry rows and
/// push one full-row outbox `Update` per row. The payload's `okf_type` is
/// the EXPLICIT null matching the just-NULLed column (Lane 2 parity; the
/// OKF v0.3 apply contract clears on an explicit null and preserves on an
/// omitted key, so the key MUST be present-and-null) — the shared builder
/// reads it from the row, which the UPDATE above just NULLed. The carry
/// fields ride from the STORED row via the shared builder's
/// [`OkfV03Cols::from_row`] read.
fn push_entry_updates(conn: &Connection, ids: &[String], wall_now: i64) -> Result<Vec<String>> {
    let sql = format!(
        "SELECT {ENTRY_PAYLOAD_COLUMNS}
           FROM llm_wiki_entries
          WHERE id IN ({})",
        in_placeholders(ids)
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(rusqlite::params_from_iter(ids.iter()))?;
    let temporals = FactTemporal::load_many(conn, ids)?;
    let mut cleared = Vec::with_capacity(ids.len());
    while let Some(r) = rows.next()? {
        let id: String = r.get(0)?;
        let entity_id: String = r.get(1)?;
        let tags_raw: String = r.get(4)?;
        // Malformed tags JSON fails the transaction (T4 m3 fold): publishing
        // tags: [] while the local column stays intact makes column and
        // payload disagree and a peer apply would wipe the tags. This
        // intentionally DIVERGES from the kind_retag.rs precedent
        // (unwrap_or_default there): that writer is an id-capped batch; this
        // one sweeps every typed row in the tier, so silent [] on the wire
        // has tier-wide reach. A corrupt row blocks the tier's switch loudly.
        let tags = serde_json::from_str::<Vec<String>>(&tags_raw)?;
        // The column was JUST NULLed, so the shared builder's row read is
        // the explicit null: column and payload carry the same value by
        // construction (commit.rs parity shape; carry-contract pin, spec
        // §4.1).
        let payload = entry_row_outbox_payload(
            &r,
            &tags,
            temporals
                .get(&id)
                .ok_or(rusqlite::Error::QueryReturnedNoRows)?,
        )?;
        push_entries_outbox(
            conn,
            &entity_id,
            &id,
            OutboxOperation::Update,
            payload,
            wall_now,
        )?;
        cleared.push(id);
    }
    // Cheap invariant mirroring kind_retag F7: exactly one outbox row per
    // cleared id (the count-checked UPDATE above already guarantees the
    // SELECT matches).
    debug_assert_eq!(
        cleared.len(),
        ids.len(),
        "outbox rows must equal cleared entry ids"
    );
    Ok(cleared)
}

/// The task path mirrors the fact path: one full-row outbox `Update` per
/// cleared task row, explicit-null `okf_type`, stored `stale_after_raw` /
/// `okf_extra` replayed via [`OkfV03Cols::from_task_row`] (tasks carry no
/// usage pair on the wire — the #459 contract binds `{None, 0}`).
fn push_task_updates(conn: &Connection, ids: &[String], wall_now: i64) -> Result<Vec<String>> {
    let sql = format!(
        "SELECT id, entity_id, description, status, priority, created_at, updated_at,
                resolved_at, deleted_at, okf_type, okf_sources, okf_verified,
                okf_usage_window, lifecycle_status, stale_after, generated_by,
                last_verified_at, last_verified_by, stale_after_raw, okf_extra
           FROM llm_wiki_tasks
          WHERE id IN ({})",
        in_placeholders(ids)
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(rusqlite::params_from_iter(ids.iter()))?;
    let mut cleared = Vec::with_capacity(ids.len());
    while let Some(r) = rows.next()? {
        let id: String = r.get(0)?;
        let entity_id: String = r.get(1)?;
        let okf_v03 = OkfV03Cols::from_task_row(r, 18)?;
        let payload = wiki_task_outbox_payload(
            &id,
            &entity_id,
            &r.get::<_, String>(2)?,
            &r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, i64>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, Option<i64>>(7)?,
            r.get::<_, Option<i64>>(8)?,
            // okf_type: explicit null (carry-contract pin, spec §4.1).
            None,
            r.get::<_, Option<String>>(10)?.as_deref(),
            r.get::<_, Option<String>>(11)?.as_deref(),
            r.get::<_, Option<String>>(12)?.as_deref(),
            Some(r.get::<_, String>(13)?.as_str()),
            r.get::<_, Option<i64>>(14)?,
            r.get::<_, Option<String>>(15)?.as_deref(),
            r.get::<_, Option<i64>>(16)?,
            r.get::<_, Option<String>>(17)?.as_deref(),
            &okf_v03,
        );
        push_tasks_outbox(
            conn,
            &entity_id,
            &id,
            OutboxOperation::Update,
            payload,
            wall_now,
        )?;
        cleared.push(id);
    }
    debug_assert_eq!(
        cleared.len(),
        ids.len(),
        "outbox rows must equal cleared task ids"
    );
    Ok(cleared)
}

fn in_placeholders(ids: &[String]) -> String {
    vec!["?"; ids.len()].join(",")
}

/// Milliseconds since the epoch — the bump input and the outbox enqueue
/// stamp (the enqueue stamp stays WALL-CLOCK, kind_retag.rs).
fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seed one entity's rows the way the T1 scratch repro does: typed
    /// entries/tasks with populated carry fields, kind rows, untyped rows,
    /// and edges (edges must survive — ruling Q3 keeps the delete
    /// frontend-side; this command touches no edge row).
    struct Seed {
        conn: Connection,
    }

    impl Seed {
        fn new() -> Self {
            let conn = crate::db::connection::open_in_memory().unwrap();
            Self { conn }
        }

        fn entry(&self, id: &str, okf_type: Option<&str>, updated_at: i64) {
            self.conn
                .execute(
                    "INSERT INTO llm_wiki_entries (
                        id, entity_id, title, body, tags, confidence, source_type,
                        created_at, updated_at, last_accessed_at, access_count,
                        okf_type, stale_after_raw, okf_extra
                     ) VALUES (?1, 'ent-1', ?1, 'body', '[]', 'inferred',
                               'librarian_inferred', 100, ?2, 500, 7, ?3,
                               ?4, ?5)",
                    rusqlite::params![
                        id,
                        updated_at,
                        okf_type,
                        format!("{{\"days\":{}}}", 30),
                        format!("{{\"k\":\"{}\"}}", id),
                    ],
                )
                .unwrap();
        }

        fn task(&self, id: &str, okf_type: Option<&str>, updated_at: i64) {
            self.conn
                .execute(
                    "INSERT INTO llm_wiki_tasks (
                        id, entity_id, description, status, priority,
                        created_at, updated_at, okf_type,
                        stale_after_raw, okf_extra
                     ) VALUES (?1, 'ent-1', ?1, 'pending', 0, 100, ?2, ?3, ?4, ?5)",
                    rusqlite::params![
                        id,
                        updated_at,
                        okf_type,
                        format!("{{\"days\":{}}}", 14),
                        format!("{{\"k\":\"{}\"}}", id),
                    ],
                )
                .unwrap();
        }

        fn outbox_rows(&self, table: &str, record_id: &str) -> Vec<(String, serde_json::Value)> {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT operation, payload FROM llm_wiki_outbox
                      WHERE table_name = ?1 AND record_id = ?2
                      ORDER BY created_at, id",
                )
                .unwrap();
            let rows = stmt
                .query_map([table, record_id], |r| {
                    Ok((
                        r.get::<_, String>(0).unwrap(),
                        serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(1).unwrap())
                            .unwrap(),
                    ))
                })
                .unwrap();
            rows.collect::<rusqlite::Result<Vec<_>>>().unwrap()
        }

        fn outbox_total(&self) -> i64 {
            self.conn
                .query_row("SELECT COUNT(*) FROM llm_wiki_outbox", [], |r| r.get(0))
                .unwrap()
        }
    }

    /// #487 helper-level pin: `entry_row_outbox_payload` reads `okf_type`
    /// from the ROW — payload and column carry the same value whether the
    /// row is typed (kind_retag: column just updated to the retagged value)
    /// or NULL (switch-clear: column just NULLed → explicit null on the
    /// wire, key present).
    #[test]
    fn entry_payload_helper_reads_okf_type_from_the_row() {
        let seed = Seed::new();
        seed.entry("e-typed", Some("decision"), 200);
        seed.entry("e-cleared", Some("rule"), 200);
        seed.conn
            .execute(
                "UPDATE llm_wiki_entries SET okf_type = NULL WHERE id = 'e-cleared'",
                [],
            )
            .unwrap();
        let temporals = FactTemporal::load_many(
            &seed.conn,
            &["e-typed".to_string(), "e-cleared".to_string()],
        )
        .unwrap();
        let sql = format!("SELECT {ENTRY_PAYLOAD_COLUMNS} FROM llm_wiki_entries WHERE id = ?1");
        for (id, expected) in [
            ("e-typed", serde_json::json!("decision")),
            ("e-cleared", serde_json::Value::Null),
        ] {
            let tags_raw: String = seed
                .conn
                .query_row(
                    "SELECT tags FROM llm_wiki_entries WHERE id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .unwrap();
            let tags = serde_json::from_str::<Vec<String>>(&tags_raw).unwrap();
            let payload = seed
                .conn
                .query_row(&sql, [id], |r| {
                    entry_row_outbox_payload(r, &tags, temporals.get(id).unwrap())
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.to_string().into()))
                })
                .unwrap();
            assert_eq!(
                payload["okf_type"], expected,
                "payload okf_type must equal the row column for {id}"
            );
            assert!(
                payload.get("okf_type").is_some(),
                "okf_type key must be PRESENT (explicit null for cleared rows): {payload}"
            );
        }
    }

    /// Spec §7 core RED→GREEN: per changed row, ONE full-row `Update`
    /// payload whose `okf_type` is an EXPLICIT null (key present, value
    /// null) — not an omitted key (the OKF v0.3 apply contract clears on
    /// explicit null, preserves on omitted).
    #[test]
    fn switch_clear_emits_one_full_row_update_per_changed_row_with_explicit_null() {
        let seed = Seed::new();
        seed.entry("e-typed", Some("component"), 100);
        let report = clear_tier_typed_data(&seed.conn, "ent-1").unwrap();
        assert_eq!(report.cleared_entries, vec!["e-typed".to_string()]);
        assert!(report.cleared_tasks.is_empty());

        let rows = seed.outbox_rows("entries", "e-typed");
        assert_eq!(rows.len(), 1, "exactly one outbox row per changed entry");
        assert_eq!(rows[0].0, "UPDATE");
        let payload = &rows[0].1;
        assert!(
            payload.get("okf_type").is_some(),
            "okf_type key must be PRESENT (explicit null, not omitted): {payload}"
        );
        assert_eq!(
            payload["okf_type"],
            serde_json::Value::Null,
            "cleared type rides as explicit null: {payload}"
        );
        // Full-row snapshot: column and payload never disagree.
        assert_eq!(payload["id"], "e-typed");
        assert_eq!(payload["entity_id"], "ent-1");
        assert_eq!(payload["title"], "e-typed");
        assert_eq!(payload["body"], "body");
        // The row was updated: payload updated_at matches the column.
        let stored: i64 = seed
            .conn
            .query_row(
                "SELECT updated_at FROM llm_wiki_entries WHERE id = 'e-typed'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(payload["updated_at"], serde_json::json!(stored));
    }

    /// Carry-contract pin (spec §4.1): the payload replays the row's STORED
    /// `last_accessed_at`, `access_count`, `stale_after_raw`, `okf_extra`,
    /// so a peer apply never wipes those fields.
    #[test]
    fn switch_clear_payload_replays_stored_carry_fields() {
        let seed = Seed::new();
        seed.entry("e-carry", Some("interface"), 100);
        clear_tier_typed_data(&seed.conn, "ent-1").unwrap();
        let payload = &seed.outbox_rows("entries", "e-carry")[0].1;
        assert_eq!(
            payload["last_accessed_at"],
            serde_json::json!(500),
            "stored last_accessed_at replayed: {payload}"
        );
        assert_eq!(
            payload["access_count"],
            serde_json::json!(7),
            "stored access_count replayed: {payload}"
        );
        assert_eq!(
            payload["stale_after_raw"],
            serde_json::json!("{\"days\":30}"),
            "stored stale_after_raw replayed: {payload}"
        );
        assert_eq!(
            payload["okf_extra"],
            serde_json::json!("{\"k\":\"e-carry\"}"),
            "stored okf_extra replayed: {payload}"
        );
    }

    /// Spec §7: kind rows (KIND_VOCAB) produce no event and no NULL; the
    /// Q6 fold — kind rows survive the switch, whoever wrote them.
    #[test]
    fn switch_clear_skips_kind_rows_and_untyped_rows() {
        let seed = Seed::new();
        seed.entry("e-kind", Some("rule"), 100);
        seed.entry("e-untyped", None, 100);
        seed.task("t-kind", Some("trap"), 100);
        let report = clear_tier_typed_data(&seed.conn, "ent-1").unwrap();
        assert!(report.cleared_entries.is_empty(), "kind + untyped skipped");
        assert!(report.cleared_tasks.is_empty(), "kind task skipped");
        assert_eq!(seed.outbox_total(), 0, "no outbox event for skipped rows");
        let kind_type: String = seed
            .conn
            .query_row(
                "SELECT okf_type FROM llm_wiki_entries WHERE id = 'e-kind'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kind_type, "rule", "kind slug survives");
        let untyped: i64 = seed
            .conn
            .query_row(
                "SELECT updated_at FROM llm_wiki_entries WHERE id = 'e-untyped'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(untyped, 100, "unchanged row: no bump");
    }

    /// Spec §7: unchanged rows produce no bump and no event; changed rows
    /// get the skew-safe bump (never below the stored token) while the
    /// outbox enqueue stamp stays wall-clock.
    #[test]
    fn switch_clear_bumps_updated_at_skew_safe_and_enqueues_wall_clock() {
        let seed = Seed::new();
        // A row whose stored token is far in the future: the bump must not
        // lower it.
        seed.entry("e-skew", Some("component"), 9_000_000_000_000);
        let before_wall = chrono::Utc::now().timestamp_millis();
        clear_tier_typed_data(&seed.conn, "ent-1").unwrap();
        let bumped: i64 = seed
            .conn
            .query_row(
                "SELECT updated_at FROM llm_wiki_entries WHERE id = 'e-skew'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            bumped > 9_000_000_000_000,
            "skew-safe bump stays above the stored token: {bumped}"
        );
        let created_at: i64 = seed
            .conn
            .query_row(
                "SELECT created_at FROM llm_wiki_outbox WHERE record_id = 'e-skew'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            created_at >= before_wall && created_at < 9_000_000_000_000,
            "outbox enqueue stamp is wall-clock, not the bumped token \
             (lower AND upper bound — T4 m1 fold): {created_at}"
        );
    }

    /// Spec §7: the task path mirrors the fact path — explicit-null
    /// `okf_type`, stored `stale_after_raw` / `okf_extra` replayed, one
    /// `Update` per changed task row.
    #[test]
    fn switch_clear_task_path_mirrors_fact_path() {
        let seed = Seed::new();
        seed.task("t-typed", Some("component"), 100);
        let report = clear_tier_typed_data(&seed.conn, "ent-1").unwrap();
        assert_eq!(report.cleared_tasks, vec!["t-typed".to_string()]);
        assert!(report.cleared_entries.is_empty());

        let rows = seed.outbox_rows("tasks", "t-typed");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, "UPDATE");
        let payload = &rows[0].1;
        assert_eq!(
            payload["okf_type"],
            serde_json::Value::Null,
            "task payload carries explicit null: {payload}"
        );
        assert!(
            payload.get("okf_type").is_some(),
            "task okf_type key must be present-and-null: {payload}"
        );
        assert_eq!(
            payload["stale_after_raw"],
            serde_json::json!("{\"days\":14}"),
            "task stored stale_after_raw replayed: {payload}"
        );
        assert_eq!(
            payload["okf_extra"],
            serde_json::json!("{\"k\":\"t-typed\"}"),
            "task stored okf_extra replayed: {payload}"
        );
        assert_eq!(payload["description"], "t-typed");
        assert_eq!(payload["status"], "pending");
    }

    /// Entity scoping: rows of other entities are never touched.
    #[test]
    fn switch_clear_is_entity_scoped() {
        let seed = Seed::new();
        seed.entry("e-other", Some("component"), 100);
        // Re-entity the row to a different tier.
        seed.conn
            .execute(
                "UPDATE llm_wiki_entries SET entity_id = 'ent-2' WHERE id = 'e-other'",
                [],
            )
            .unwrap();
        let report = clear_tier_typed_data(&seed.conn, "ent-1").unwrap();
        assert!(report.cleared_entries.is_empty());
        assert_eq!(seed.outbox_total(), 0);
        let other: String = seed
            .conn
            .query_row(
                "SELECT okf_type FROM llm_wiki_entries WHERE id = 'e-other'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(other, "component", "other-entity row untouched");
    }

    /// Tombstoned rows (deleted_at set) are IN scope for the clear (Q5:
    /// parity kept — undeny_fact_at resurrects tombstones across replicas,
    /// so no deleted_at filter): the payload must carry `deleted_at` so a
    /// peer apply KEEPS the tombstone rather than resurrecting the row as
    /// a live untyped fact. Q5 also flagged an untraced theoretical race —
    /// a concurrent undeny on a peer losing to this fresher token under
    /// LWW apply — recorded in spec §10 E3 pending a focused apply-path
    /// trace.
    #[test]
    fn switch_clear_payload_carries_deleted_at_for_tombstones() {
        let seed = Seed::new();
        seed.entry("e-tomb", Some("component"), 100);
        seed.conn
            .execute(
                "UPDATE llm_wiki_entries SET deleted_at = 900 WHERE id = 'e-tomb'",
                [],
            )
            .unwrap();
        let report = clear_tier_typed_data(&seed.conn, "ent-1").unwrap();
        assert_eq!(report.cleared_entries, vec!["e-tomb".to_string()]);
        let payload = &seed.outbox_rows("entries", "e-tomb")[0].1;
        assert_eq!(
            payload["deleted_at"],
            serde_json::json!(900),
            "tombstone deleted_at rides the payload: {payload}"
        );
        assert_eq!(payload["okf_type"], serde_json::Value::Null);
    }

    /// Spec §7 + ruling Q3: the clear command writes NO edge row and
    /// deletes none — the entity-wide edge delete stays frontend-side,
    /// local-only.
    #[test]
    fn switch_clear_touches_no_edge_row() {
        let seed = Seed::new();
        seed.entry("e1", Some("component"), 100);
        seed.entry("e2", Some("component"), 100);
        seed.conn
            .execute(
                "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id,
                                             edge_type, created_at)
                 VALUES ('ed1', 'ent-1', 'e1', 'e2', 'depends_on', 100)",
                [],
            )
            .unwrap();
        clear_tier_typed_data(&seed.conn, "ent-1").unwrap();
        let edges: i64 = seed
            .conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_edges", [], |r| r.get(0))
            .unwrap();
        assert_eq!(edges, 1, "edge row untouched (Q3 local-only delete)");
        assert_eq!(
            seed.outbox_rows("edges", "ed1").len(),
            0,
            "no outbox event for edges"
        );
    }

    /// Spec §7: an empty tier is a clean no-op run — no bump, no event, no
    /// error.
    #[test]
    fn switch_clear_empty_tier_is_noop() {
        let seed = Seed::new();
        let report = clear_tier_typed_data(&seed.conn, "ent-1").unwrap();
        assert!(report.cleared_entries.is_empty());
        assert!(report.cleared_tasks.is_empty());
        assert_eq!(seed.outbox_total(), 0);
    }

    /// T4 m2 fold: the chunked path is exercised end-to-end — 600 typed
    /// rows (crosses one CHUNK=500 boundary), every row cleared, exactly
    /// 600 outbox Updates, no partial-clear bail.
    #[test]
    fn switch_clear_crosses_the_chunk_boundary() {
        let seed = Seed::new();
        for i in 0..600 {
            seed.entry(&format!("e-{i:03}"), Some("component"), 100 + i as i64);
        }
        let report = clear_tier_typed_data(&seed.conn, "ent-1").unwrap();
        assert_eq!(report.cleared_entries.len(), 600);
        let total: i64 = seed
            .conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_outbox WHERE table_name = 'entries'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            total, 600,
            "one outbox Update per changed row across chunks"
        );
        let untyped: i64 = seed
            .conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries
                  WHERE entity_id = 'ent-1' AND okf_type IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(untyped, 0);
    }

    /// T4 m2 fold: the PER-ROW bump — one far-future row does NOT drag a
    /// normal row's token into the future; the normal row lands at the
    /// wall clock while the skewed row still gets stored+1.
    #[test]
    fn switch_clear_per_row_bump_does_not_spread_one_skewed_token() {
        let seed = Seed::new();
        seed.entry("e-normal", Some("component"), 100);
        seed.entry("e-skew", Some("component"), 9_000_000_000_000);
        let before_wall = chrono::Utc::now().timestamp_millis();
        clear_tier_typed_data(&seed.conn, "ent-1").unwrap();
        let normal: i64 = seed
            .conn
            .query_row(
                "SELECT updated_at FROM llm_wiki_entries WHERE id = 'e-normal'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            normal >= before_wall && normal < 9_000_000_000_000,
            "normal row bumps to wall clock, NOT to the skewed token: {normal}"
        );
        let skew: i64 = seed
            .conn
            .query_row(
                "SELECT updated_at FROM llm_wiki_entries WHERE id = 'e-skew'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(skew, 9_000_000_000_001, "skewed row still gets stored+1");
    }

    /// Carry-contract regression rail (plan T2): EVERY typed column the
    /// UPDATE NULLs rides the payload as an explicit null. Today that is
    /// `okf_type` alone — this test fails if the UPDATE set grows without
    /// the payload following (re-check posture, spec §4.1). LINT-STYLE
    /// RAIL (T3 note): parses the module's own source; renamed to what it
    /// actually pins — the SET clause, not the payload (T4 m5).
    #[test]
    fn switch_clear_update_nulls_exactly_okf_type() {
        // Structural pin: the UPDATE statements in this module set exactly
        // `okf_type` (plus the updated_at token); the payload builders used
        // here publish `okf_type` as explicit null. This is a LINT-STYLE
        // RAIL, not a behaviour test (T3 note): it parses the module's own
        // source and is coupled to formatting — rustfmt or a refactor that
        // moves the SQL breaks the anchor, loudly (the zero-match assert
        // fails), not silently.
        let src = include_str!("tier_switch_clear.rs");
        let cut = src.split("#[cfg(test)]").next().unwrap();
        // The UPDATE rides a format! TEMPLATE shared by the entries and tasks
        // arms (`UPDATE llm_wiki_{table}` in `update_okf_null`) — match the
        // LITERAL placeholder (T1.5 rung-1 fold: `\w+` cannot match `{`, so
        // the rail previously captured nothing and passed unconditionally).
        // A zero-match run now FAILS, so losing the anchor turns the rail
        // red instead of silently green.
        let update_re =
            regex::Regex::new(r"UPDATE llm_wiki_\{table\}\s*\n?\s*SET ([^\n]+)").unwrap();
        let caps: Vec<_> = update_re.captures_iter(cut).collect();
        assert!(
            !caps.is_empty(),
            "carry-contract rail lost its anchor: no \
             `UPDATE llm_wiki_{{table}} … SET` statement found in the \
             non-test source — re-derive this regex BY SYMBOL NAME (the \
             statement template lives in `update_okf_null`) before trusting \
             the rail again"
        );
        for cap in caps {
            let set_clause = cap[1].replace('\n', " ");
            assert!(
                set_clause.contains("okf_type = NULL"),
                "the switch-clear UPDATE NULLs okf_type: {set_clause}"
            );
            let nulled: Vec<&str> = set_clause
                .split(',')
                .map(|s| s.trim())
                .filter(|s| s.contains("= NULL"))
                .collect();
            assert_eq!(
                nulled,
                vec!["okf_type = NULL"],
                "carry-contract pin: the UPDATE NULLs exactly okf_type today — \
                 if this grew, the payload builders must publish every new \
                 nulled column as explicit null too (spec §4.1): {nulled:?}"
            );
        }
    }
}
