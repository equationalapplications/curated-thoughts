//! Kind-tagging eligibility + vocabulary core (Lane 5 T1). Pure
//! classification of `llm_wiki_entries` rows into Eligible / Unchanged /
//! Refused for the `ct wisdom kind set` verb (T2) and its commit path (T3).
//! Target validation and the batch cap run before any DB read; the SQL
//! liveness flags are composed from the SHARED arm text in
//! [`crate::wisdom_match`], never hand-typed copies.

use crate::wisdom_match::{FORGOTTEN_EVENT_EXISTS_SQL, LIVE_EVENT_EXISTS_SQL};

/// Maximum ids per run (run-level refusal above this, checked before any DB read).
pub const KIND_MAX_BATCH_IDS: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KindTarget {
    Set(String),
    Clear,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusalReason {
    NotFound,
    TaskId,
    Deleted,
    Superseded,
    Expired,
    Forgotten,
    ForeignType(String),
    Container,
}

#[derive(Debug, Clone)]
pub enum Outcome {
    Eligible { source_type: Option<String> },
    Unchanged,
    Refused(RefusalReason),
}

#[derive(Debug, Clone)]
pub struct Classification {
    pub id: String,
    pub outcome: Outcome,
}

#[derive(Debug, Clone)]
pub struct RowFacts {
    pub in_entries: bool,
    pub in_tasks: bool,
    pub deleted_at: Option<i64>,
    pub okf_type: Option<String>,
    pub source_type: Option<String>,
    pub id: String,
    pub entity_id: String,
    pub superseded_in_effect: bool,
    pub expired: bool,
    pub forgotten: bool,
}

/// Validate a target before any DB read: a `Set` slug must be a
/// KIND_VOCAB member (case-sensitive — `Fact` and `handoff` are refused).
/// Runs before any DB read, so a bad target fails even on a broken schema.
pub fn validate_target(t: &KindTarget) -> anyhow::Result<()> {
    if let KindTarget::Set(slug) = t {
        if !crate::wisdom_match::KIND_VOCAB.contains(&slug.as_str()) {
            anyhow::bail!(
                "kind must be one of {:?} (case-sensitive); got {slug:?}",
                crate::wisdom_match::KIND_VOCAB
            );
        }
    }
    Ok(())
}

/// Run-level batch cap ([`KIND_MAX_BATCH_IDS`]): checked before any DB read.
pub fn batch_too_large(ids: &[String]) -> bool {
    ids.len() > KIND_MAX_BATCH_IDS
}

/// Pure classification of one row's facts against the target kind. This is
/// the Q7 eligibility rule (spec §C. Eligibility rule), evaluated in
/// precedence order: presence → deleted → superseded → expired → forgotten →
/// container → foreign type → unchanged/eligible.
pub fn classify_row(row: &RowFacts, t: &KindTarget) -> Outcome {
    if !row.in_entries {
        return Outcome::Refused(if row.in_tasks {
            RefusalReason::TaskId
        } else {
            RefusalReason::NotFound
        });
    }
    if row.deleted_at.is_some() {
        return Outcome::Refused(RefusalReason::Deleted);
    }
    if row.superseded_in_effect {
        return Outcome::Refused(RefusalReason::Superseded);
    }
    if row.expired {
        return Outcome::Refused(RefusalReason::Expired);
    }
    if row.forgotten {
        return Outcome::Refused(RefusalReason::Forgotten);
    }
    // C6 structural containers: entity root or tier_* ids/entities.
    if row.id == row.entity_id || row.id.starts_with("tier_") || row.entity_id.starts_with("tier_")
    {
        return Outcome::Refused(RefusalReason::Container);
    }
    // C5: current okf_type must be NULL or a KIND_VOCAB slug (set AND clear).
    let foreign = |cur: &Option<String>| -> bool {
        cur.as_deref()
            .is_some_and(|s| !crate::wisdom_match::KIND_VOCAB.contains(&s))
    };
    if foreign(&row.okf_type) {
        return Outcome::Refused(RefusalReason::ForeignType(
            row.okf_type.clone().unwrap_or_default(),
        ));
    }
    match t {
        KindTarget::Set(slug) => {
            if row.okf_type.as_deref() == Some(slug.as_str()) {
                return Outcome::Unchanged;
            }
        }
        KindTarget::Clear => {
            if row.okf_type.is_none() {
                return Outcome::Unchanged;
            }
        }
    }
    Outcome::Eligible {
        source_type: row.source_type.clone(),
    }
}

/// Read one `okf_type` cell for classification: TEXT passes through, NULL
/// reads as absent, and a NON-TEXT cell reads as a foreign-type sentinel —
/// C5 refuses it (mirror of `wisdom_match::okf_type_text`, which instead
/// treats a wrongly typed cell as absent so the row is never dropped).
fn okf_type_cell(v: Option<rusqlite::types::Value>) -> Option<String> {
    match v {
        None | Some(rusqlite::types::Value::Null) => None,
        Some(rusqlite::types::Value::Text(t)) => Some(t),
        Some(rusqlite::types::Value::Integer(i)) => Some(format!("<integer {i}>")),
        Some(rusqlite::types::Value::Real(f)) => Some(format!("<real {f}>")),
        Some(rusqlite::types::Value::Blob(_)) => Some("<blob>".to_string()),
    }
}

/// Classify the given ids against the target on a live connection. Pure
/// wrapper around the row facts the SQL selects; no transaction is opened
/// here (the commit path is T3). Batch cap and target validation happen
/// before any DB read.
pub fn classify(
    conn: &rusqlite::Connection,
    ids: &[String],
    t: &KindTarget,
    now: i64,
) -> anyhow::Result<Vec<Classification>> {
    if batch_too_large(ids) {
        anyhow::bail!(
            "at most {KIND_MAX_BATCH_IDS} ids per run; got {}",
            ids.len()
        );
    }
    validate_target(t)?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    // N1 (ladder cycle 1 carry-forward): ONE column snapshot via
    // `entry_recall_arms` — its `RecallArms` flags (extended in
    // wisdom_match.rs for this fold) carry every shape bit the SELECT
    // composes from: okf_type/source_type presence and the superseded /
    // valid_to / forgotten arm conditions. The former second probe
    // (`ddl_compat::existing_columns` for `source_type`) is gone; and the
    // probe fails CLOSED now (strict_columns) instead of swallowing row
    // errors, so a probe without an `id` column is an error, not a
    // silent "no columns".
    let arms = crate::wisdom_match::entry_recall_arms(conn)?;
    let has_source_type = arms.has_source_type;

    // Liveness flags per row, composed from the SHARED arm text — never
    // copies. Shape-conditional exactly like `temporal_arms_sql`: a shape
    // missing the columns drops that arm (no such rows to refuse).
    // Column indices are tracked explicitly (no fixed 0..7 assumptions):
    // every branch occupies exactly one slot so the reads below stay in
    // step with the SELECT regardless of shape.
    let mut sql = String::from("SELECT e.id, e.entity_id, e.deleted_at");
    let mut col = 3usize;
    let col_okf_type = col;
    if arms.has_okf_type {
        sql.push_str(", e.okf_type");
    } else {
        sql.push_str(", NULL");
    }
    col += 1;
    let col_source_type = col;
    if has_source_type {
        sql.push_str(", e.source_type");
    } else {
        sql.push_str(", NULL");
    }
    col += 1;
    let col_superseded = col;
    if arms.has_superseded_by {
        // NOT (SUPERSEDED_ARM_CLAUSE): supersession already in effect.
        sql.push_str(&format!(
            ", NOT ({})",
            crate::wisdom_match::SUPERSEDED_ARM_CLAUSE
        ));
    } else {
        sql.push_str(", 0");
    }
    col += 1;
    let col_expired = col;
    if arms.has_valid_to {
        // NOT (VALID_TO_ARM_CLAUSE): validity window still open.
        sql.push_str(&format!(
            ", NOT ({})",
            crate::wisdom_match::VALID_TO_ARM_CLAUSE
        ));
    } else {
        sql.push_str(", 0");
    }
    col += 1;
    let col_forgotten = col;
    if arms.has_forgotten_at {
        // C4: built ONLY from the forgotten arm's two shared event
        // subqueries (FORGOTTEN_EVENT_EXISTS_SQL / LIVE_EVENT_EXISTS_SQL) —
        // NO carve-outs. A forgotten `user_stated`, entity-root or tier_*
        // row is still refused.
        sql.push_str(&format!(
            ", {FORGOTTEN_EVENT_EXISTS_SQL} AND NOT {LIVE_EVENT_EXISTS_SQL}",
        ));
    } else {
        sql.push_str(", 0");
    }
    sql.push_str(" FROM llm_wiki_entries e WHERE e.id IN (");
    sql.push_str(&vec!["?"; ids.len()].join(","));
    sql.push(')');

    // The flag expressions sit BEFORE the IN-list `?N` placeholders, so a
    // named `:now` would take slot 1 and collide (the exact hazard
    // `arms_with_now_literal` exists for) — inline the literal instead.
    let sql = crate::wisdom_match::arms_with_now_literal(&sql, now);

    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(rusqlite::params_from_iter(ids.iter()))?;
    let mut out = Vec::with_capacity(ids.len());
    while let Some(r) = rows.next()? {
        let row = RowFacts {
            in_entries: true,
            in_tasks: false,
            deleted_at: r.get(2)?,
            // F6 (Fable T4): read the cell as a `Value` — a non-TEXT cell
            // routes through the C5 foreign-type refusal instead of
            // aborting with a raw rusqlite InvalidColumnType error.
            okf_type: okf_type_cell(r.get::<_, Option<rusqlite::types::Value>>(col_okf_type)?),
            source_type: r.get(col_source_type)?,
            id: r.get(0)?,
            entity_id: r.get(1)?,
            superseded_in_effect: r.get::<_, i64>(col_superseded)? != 0,
            expired: r.get::<_, i64>(col_expired)? != 0,
            forgotten: r.get::<_, i64>(col_forgotten)? != 0,
        };
        out.push(Classification {
            id: row.id.clone(),
            outcome: classify_row(&row, t),
        });
    }
    // Ids that matched no entry row: task id vs truly absent.
    let seen: std::collections::HashSet<String> = out.iter().map(|c| c.id.clone()).collect();
    for id in ids {
        if !seen.contains(id.as_str()) {
            let in_tasks: i64 = conn.query_row(
                "SELECT COUNT(*) FROM llm_wiki_tasks WHERE id = ?1",
                [id],
                |r| r.get(0),
            )?;
            out.push(Classification {
                id: id.clone(),
                outcome: Outcome::Refused(if in_tasks > 0 {
                    RefusalReason::TaskId
                } else {
                    RefusalReason::NotFound
                }),
            });
        }
    }
    Ok(out)
}

/// The ids T3 may write: refused and unchanged rows never reach the write
/// set, so they can never reach outbox or audit either.
pub fn would_write_ids(out: &[Classification]) -> Vec<String> {
    out.iter()
        .filter(|c| matches!(c.outcome, Outcome::Eligible { .. }))
        .map(|c| c.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;
    use tempfile::TempDir;

    const NOW: i64 = 1_000_000;

    fn conn() -> (TempDir, rusqlite::Connection) {
        let brain = TempDir::new().unwrap();
        let conn =
            crate::db::connection::open_app_db(&brain.path().join("brain.db"), None).unwrap();
        (brain, conn)
    }

    /// Fixture options: everything defaults to a live, untyped, eligible row.
    #[derive(Default)]
    struct Seed<'a> {
        deleted_at: Option<i64>,
        superseded_by: Option<&'a str>,
        superseded_at: Option<i64>,
        valid_to: Option<i64>,
        okf_type: Option<&'a str>,
        source_type: &'a str,
    }

    fn seed_entry(conn: &rusqlite::Connection, id: &str, entity_id: &str, o: &Seed) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embedding,
                superseded_by, superseded_at, valid_to, okf_type
             ) VALUES (?1, ?2, ?3, ?3, '[]', 'inferred', ?4,
                       NULL, NULL, 100, 100, NULL, 0, ?5, NULL, NULL,
                       ?6, ?7, ?8, ?9)",
            params![
                id,
                entity_id,
                format!("T {id}"),
                o.source_type,
                o.deleted_at,
                o.superseded_by,
                o.superseded_at,
                o.valid_to,
                o.okf_type
            ],
        )
        .unwrap();
    }

    fn seed_event(conn: &rusqlite::Connection, id: &str, related: &str, forgotten_at: Option<i64>) {
        conn.execute(
            "INSERT INTO llm_wiki_events (
                id, entity_id, event_type, summary, related_entry_id,
                created_at, occurred_at, forgotten_at
             ) VALUES (?1, 'e', 'fact_add', 's', ?2, 1, 1, ?3)",
            params![id, related, forgotten_at],
        )
        .unwrap();
    }

    fn target(kind: &str) -> KindTarget {
        KindTarget::Set(kind.to_string())
    }

    // ---- KIND_VOCAB bound on target slugs (validated BEFORE any DB read) ----

    #[test]
    fn set_target_accepts_each_kind_vocab_slug() {
        for slug in ["rule", "decision", "lesson", "trap"] {
            assert!(
                validate_target(&target(slug)).is_ok(),
                "slug {slug} must be accepted"
            );
        }
        assert!(validate_target(&KindTarget::Clear).is_ok());
    }

    #[test]
    fn set_target_rejects_wrong_case_and_non_vocab_slugs() {
        for slug in ["Fact", "handoff", "Person"] {
            assert!(
                validate_target(&target(slug)).is_err(),
                "slug {slug} must be refused pre-DB"
            );
        }
    }

    // ---- Pure classification: refusal classes ----

    fn facts(okf_type: Option<&str>) -> RowFacts {
        RowFacts {
            in_entries: true,
            in_tasks: false,
            deleted_at: None,
            okf_type: okf_type.map(str::to_string),
            source_type: Some("librarian_inferred".to_string()),
            entity_id: "ent-1".to_string(),
            id: "f1".to_string(),
            superseded_in_effect: false,
            expired: false,
            forgotten: false,
        }
    }

    #[test]
    fn absent_id_is_not_found_and_task_id_is_refused() {
        let mut not_there = facts(None);
        not_there.in_entries = false;
        assert!(matches!(
            classify_row(&not_there, &target("rule")),
            Outcome::Refused(RefusalReason::NotFound)
        ));
        let mut task = facts(None);
        task.in_entries = false;
        task.in_tasks = true;
        assert!(matches!(
            classify_row(&task, &target("rule")),
            Outcome::Refused(RefusalReason::TaskId)
        ));
    }

    #[test]
    fn soft_deleted_row_is_refused() {
        let mut row = facts(None);
        row.deleted_at = Some(1);
        assert!(matches!(
            classify_row(&row, &target("rule")),
            Outcome::Refused(RefusalReason::Deleted)
        ));
    }

    #[test]
    fn superseded_in_effect_row_is_refused() {
        let mut row = facts(None);
        row.superseded_in_effect = true;
        assert!(matches!(
            classify_row(&row, &target("rule")),
            Outcome::Refused(RefusalReason::Superseded)
        ));
    }

    #[test]
    fn expired_row_is_refused() {
        let mut row = facts(None);
        row.expired = true;
        assert!(matches!(
            classify_row(&row, &target("rule")),
            Outcome::Refused(RefusalReason::Expired)
        ));
    }

    #[test]
    fn forgotten_rows_are_refused_with_no_carve_out() {
        // source_type != user_stated
        let mut row = facts(None);
        row.forgotten = true;
        assert!(matches!(
            classify_row(&row, &target("rule")),
            Outcome::Refused(RefusalReason::Forgotten)
        ));
        // user_stated: the arm's carve-out must NOT apply
        let mut stated = facts(None);
        stated.forgotten = true;
        stated.source_type = Some("user_stated".to_string());
        assert!(matches!(
            classify_row(&stated, &target("rule")),
            Outcome::Refused(RefusalReason::Forgotten)
        ));
        // entity-root forgotten row: still refused
        let mut root = facts(None);
        root.forgotten = true;
        root.id = "ent-1".to_string();
        assert!(matches!(
            classify_row(&root, &target("rule")),
            Outcome::Refused(RefusalReason::Forgotten)
        ));
    }

    #[test]
    fn structural_containers_are_refused() {
        let mut root = facts(None);
        root.id = "ent-1".to_string();
        assert!(matches!(
            classify_row(&root, &target("rule")),
            Outcome::Refused(RefusalReason::Container)
        ));
        let mut tier_id = facts(None);
        tier_id.id = "tier_alpha".to_string();
        assert!(matches!(
            classify_row(&tier_id, &target("rule")),
            Outcome::Refused(RefusalReason::Container)
        ));
        let mut tier_entity = facts(None);
        tier_entity.entity_id = "tier_beta".to_string();
        assert!(matches!(
            classify_row(&tier_entity, &target("rule")),
            Outcome::Refused(RefusalReason::Container)
        ));
    }

    #[test]
    fn foreign_okf_type_slugs_are_refused() {
        assert!(matches!(
            classify_row(&facts(Some("fact")), &target("rule")),
            Outcome::Refused(RefusalReason::ForeignType(_))
        ));
        assert!(matches!(
            classify_row(&facts(Some("Person")), &target("rule")),
            Outcome::Refused(RefusalReason::ForeignType(_))
        ));
        // ... and under clear too (C5 binds clear as well)
        assert!(matches!(
            classify_row(&facts(Some("Person")), &KindTarget::Clear),
            Outcome::Refused(RefusalReason::ForeignType(_))
        ));
    }

    // ---- Acceptance + unchanged (pure) ----

    #[test]
    fn live_null_and_kind_slug_rows_are_eligible() {
        assert!(matches!(
            classify_row(&facts(None), &target("rule")),
            Outcome::Eligible { .. }
        ));
        assert!(matches!(
            classify_row(&facts(Some("lesson")), &target("trap")),
            Outcome::Eligible { .. }
        ));
    }

    #[test]
    fn eligible_classification_reports_source_type_preserved() {
        let mut row = facts(None);
        row.source_type = Some("user_confirmed".to_string());
        match classify_row(&row, &target("rule")) {
            Outcome::Eligible { source_type } => {
                assert_eq!(source_type.as_deref(), Some("user_confirmed"));
            }
            other => panic!("expected Eligible, got {other:?}"),
        }
    }

    #[test]
    fn unchanged_rows_report_unchanged() {
        assert!(matches!(
            classify_row(&facts(Some("rule")), &target("rule")),
            Outcome::Unchanged
        ));
        assert!(matches!(
            classify_row(&facts(None), &KindTarget::Clear),
            Outcome::Unchanged
        ));
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    // ---- Batch cap (run-level, before any DB read) ----

    #[test]
    fn batch_cap_is_fifty() {
        assert!(!batch_too_large(&vec!["a".to_string(); 50]));
        assert!(batch_too_large(&vec!["a".to_string(); 51]));
    }

    // ---- DB-composed classification + would-write set ----

    #[test]
    fn db_classification_maps_each_refusal_class() {
        let (_dir, conn) = conn();
        seed_entry(
            &conn,
            "live-null",
            "ent-live",
            &Seed {
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "soft-deleted",
            "ent-sd",
            &Seed {
                deleted_at: Some(1),
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "superseded",
            "ent-sp",
            &Seed {
                superseded_by: Some("newer"),
                superseded_at: Some(50),
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "expired",
            "ent-ex",
            &Seed {
                valid_to: Some(50),
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "forgotten-inferred",
            "ent-fi",
            &Seed {
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_event(&conn, "ev-fi", "forgotten-inferred", Some(10));
        seed_entry(
            &conn,
            "forgotten-stated",
            "ent-fs",
            &Seed {
                source_type: "user_stated",
                ..Default::default()
            },
        );
        seed_event(&conn, "ev-fs", "forgotten-stated", Some(10));
        seed_entry(
            &conn,
            "forgotten-root",
            "forgotten-root",
            &Seed {
                source_type: "user_stated",
                ..Default::default()
            },
        );
        seed_event(&conn, "ev-fr", "forgotten-root", Some(10));
        seed_entry(
            &conn,
            "entity-root",
            "entity-root",
            &Seed {
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "tier_id",
            "ent-ti",
            &Seed {
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "tier_entity",
            "tier_ent",
            &Seed {
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "fact-row",
            "ent-fact",
            &Seed {
                okf_type: Some("fact"),
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "ontology-row",
            "ent-on",
            &Seed {
                okf_type: Some("Person"),
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        conn.execute(
            "INSERT INTO llm_wiki_tasks (id, entity_id, description, created_at, updated_at)
             VALUES ('task-1', 'ent-task', 'd', 1, 1)",
            [],
        )
        .unwrap();

        let ids: Vec<String> = [
            "live-null",
            "soft-deleted",
            "superseded",
            "expired",
            "forgotten-inferred",
            "forgotten-stated",
            "forgotten-root",
            "entity-root",
            "tier_id",
            "tier_entity",
            "fact-row",
            "ontology-row",
            "task-1",
            "absent-id",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();

        let out = classify(&conn, &ids, &target("rule"), NOW).unwrap();
        let reason = |id: &str| -> Option<RefusalReason> {
            out.iter()
                .find(|c| c.id == id)
                .and_then(|c| match &c.outcome {
                    Outcome::Refused(r) => Some(r.clone()),
                    _ => None,
                })
        };
        assert!(matches!(
            reason("soft-deleted"),
            Some(RefusalReason::Deleted)
        ));
        assert!(matches!(
            reason("superseded"),
            Some(RefusalReason::Superseded)
        ));
        assert!(matches!(reason("expired"), Some(RefusalReason::Expired)));
        assert!(matches!(
            reason("forgotten-inferred"),
            Some(RefusalReason::Forgotten)
        ));
        assert!(matches!(
            reason("forgotten-stated"),
            Some(RefusalReason::Forgotten)
        ));
        assert!(matches!(
            reason("forgotten-root"),
            Some(RefusalReason::Forgotten)
        ));
        assert!(matches!(
            reason("entity-root"),
            Some(RefusalReason::Container)
        ));
        assert!(matches!(reason("tier_id"), Some(RefusalReason::Container)));
        assert!(matches!(
            reason("tier_entity"),
            Some(RefusalReason::Container)
        ));
        assert!(matches!(
            reason("fact-row"),
            Some(RefusalReason::ForeignType(_))
        ));
        assert!(matches!(
            reason("ontology-row"),
            Some(RefusalReason::ForeignType(_))
        ));
        assert!(matches!(reason("task-1"), Some(RefusalReason::TaskId)));
        assert!(matches!(reason("absent-id"), Some(RefusalReason::NotFound)));
        assert!(matches!(
            out.iter().find(|c| c.id == "live-null").unwrap().outcome,
            Outcome::Eligible { .. }
        ));
    }

    #[test]
    fn db_acceptance_live_human_rows_keep_source_type() {
        let (_dir, conn) = conn();
        seed_entry(
            &conn,
            "stated-row",
            "ent-a",
            &Seed {
                source_type: "user_stated",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "confirmed-row",
            "ent-b",
            &Seed {
                okf_type: Some("lesson"),
                source_type: "user_confirmed",
                ..Default::default()
            },
        );
        let out = classify(
            &conn,
            &ids(&["stated-row", "confirmed-row"]),
            &target("trap"),
            NOW,
        )
        .unwrap();
        for c in &out {
            match &c.outcome {
                Outcome::Eligible { source_type } => match c.id.as_str() {
                    "stated-row" => assert_eq!(source_type.as_deref(), Some("user_stated")),
                    "confirmed-row" => assert_eq!(source_type.as_deref(), Some("user_confirmed")),
                    other => panic!("unexpected id {other}"),
                },
                other => panic!("{} must be eligible, got {other:?}", c.id),
            }
        }
    }

    #[test]
    fn db_unchanged_and_clear_classification() {
        let (_dir, conn) = conn();
        seed_entry(
            &conn,
            "already-rule",
            "ent-a",
            &Seed {
                okf_type: Some("rule"),
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "kind-row",
            "ent-b",
            &Seed {
                okf_type: Some("lesson"),
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "null-row",
            "ent-c",
            &Seed {
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        let out = classify(&conn, &ids(&["already-rule"]), &target("rule"), NOW).unwrap();
        let outcome_of = |out: &[Classification], id: &str| -> Outcome {
            out.iter()
                .find(|c| c.id == id)
                .unwrap_or_else(|| panic!("no classification for {id}"))
                .outcome
                .clone()
        };
        assert!(matches!(
            outcome_of(&out, "already-rule"),
            Outcome::Unchanged
        ));
        // clear: kind-typed row eligible, NULL row unchanged
        let out = classify(
            &conn,
            &ids(&["kind-row", "null-row"]),
            &KindTarget::Clear,
            NOW,
        )
        .unwrap();
        assert!(matches!(
            outcome_of(&out, "kind-row"),
            Outcome::Eligible { .. }
        ));
        assert!(matches!(outcome_of(&out, "null-row"), Outcome::Unchanged));
    }

    /// Validation runs BEFORE any DB read: even on a connection with no
    /// schema at all, a non-vocab target must yield the validation error,
    /// never a SQL error (test-plan item 1).
    #[test]
    fn classify_pre_db_validation_precedes_any_db_read() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let err = classify(&conn, &ids(&["some-id"]), &target("Fact"), NOW).unwrap_err();
        assert!(
            err.to_string().contains("KIND_VOCAB")
                || err.to_string().contains("kind must be one of"),
            "expected the validation error, got: {err}"
        );
    }

    /// A row with BOTH a forgotten event and a live event must stay
    /// Eligible — forgotten requires forgotten-AND-no-live (pins the
    /// NOT EXISTS half of the C4 flag).
    #[test]
    fn row_with_forgotten_and_live_event_is_eligible() {
        let (_dir, conn) = conn();
        seed_entry(
            &conn,
            "mixed-events",
            "ent-mixed",
            &Seed {
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_event(&conn, "ev-forgotten", "mixed-events", Some(10));
        seed_event(&conn, "ev-live", "mixed-events", None);
        let out = classify(&conn, &ids(&["mixed-events"]), &target("rule"), NOW).unwrap();
        assert!(matches!(
            out.iter().find(|c| c.id == "mixed-events").unwrap().outcome,
            Outcome::Eligible { .. }
        ));
    }

    #[test]
    fn run_level_refusal_over_cap_happens_before_db_read() {
        // N3 (ladder cycle 1 carry-forward): a BARE in-memory connection —
        // no schema at all. The cap check is classify's first statement, so
        // the run-level refusal must still fire (proving the cap precedes
        // any DB read: with the old seeded-schema setup this said nothing
        // about ordering).
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let ids: Vec<String> = (0..51).map(|i| format!("id{i}")).collect();
        let err = classify(&conn, &ids, &target("rule"), NOW).unwrap_err();
        assert!(
            err.to_string().contains("50"),
            "cap error must mention the cap: {err}"
        );
    }

    /// N2 (ladder cycle 1 carry-forward): degraded shape — a minimal
    /// `llm_wiki_entries` (id, entity_id, deleted_at only) and NO
    /// `llm_wiki_events` table. classify must still answer: Eligible with
    /// okf_type/source_type None and every liveness flag false (each
    /// missing column drops its arm, exactly like `temporal_arms_sql`).
    #[test]
    fn degraded_shape_without_optional_columns_is_eligible() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE llm_wiki_entries (
                 id TEXT PRIMARY KEY, entity_id TEXT, deleted_at INTEGER);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, deleted_at)
             VALUES ('f-min', 'ent-min', NULL)",
            [],
        )
        .unwrap();
        let out = classify(&conn, &ids(&["f-min"]), &target("rule"), NOW).unwrap();
        assert_eq!(out.len(), 1);
        match &out[0].outcome {
            Outcome::Eligible { source_type } => {
                assert!(source_type.is_none(), "no source_type column → None");
            }
            other => panic!("degraded shape must be Eligible, got {other:?}"),
        }
    }

    #[test]
    fn would_write_set_excludes_refused_and_unchanged() {
        let (_dir, conn) = conn();
        seed_entry(
            &conn,
            "eligible-row",
            "ent-a",
            &Seed {
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "already-rule",
            "ent-b",
            &Seed {
                okf_type: Some("rule"),
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        seed_entry(
            &conn,
            "soft-deleted",
            "ent-c",
            &Seed {
                deleted_at: Some(1),
                source_type: "librarian_inferred",
                ..Default::default()
            },
        );
        let out = classify(
            &conn,
            &ids(&["eligible-row", "already-rule", "soft-deleted"]),
            &target("rule"),
            NOW,
        )
        .unwrap();
        assert_eq!(would_write_ids(&out), vec!["eligible-row".to_string()]);
    }
}
