//! Task CRUD operations — mirrors facts.rs structure exactly.

use crate::db::commit::{
    generate_llm_id, now_timestamps, push_tasks_outbox, wiki_task_outbox_payload,
};
use crate::db::outbox_format::OutboxOperation;
use anyhow::{bail, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;

#[derive(Debug, Serialize, Clone)]
pub struct TaskRow {
    pub id: String,
    pub entity_id: String,
    pub entity_name: String,
    pub description: String,
    pub status: String,
    pub priority: i64,
    pub created_at: i64,
    pub resolved_at: Option<i64>,
}

/// List tasks filtered by status and archive state.
pub fn list_tasks(
    conn: &Connection,
    status: Option<&str>,
    include_archived: bool,
) -> Result<Vec<TaskRow>> {
    // Task 7 (R2.7.5): a task keyed by a merged-away loser entity maps
    // through its redirect (single hop — merge-time path compression keeps
    // healthy chains one hop deep) onto the survivor, whose live_entities
    // row supplies the name. Loser-keyed tasks therefore stay visible under
    // the survivor instead of vanishing from the JOIN.
    let mut stmt = conn.prepare(
        "SELECT t.id, t.entity_id, ce.name, t.description, t.status, t.priority, t.created_at, t.resolved_at
         FROM llm_wiki_tasks t
         JOIN live_entities ce
           ON ce.id = COALESCE((SELECT merged_into FROM entity_redirects r
                                WHERE r.entity_id = t.entity_id), t.entity_id)
         WHERE (t.status = :status OR :status IS NULL)
           AND (t.deleted_at IS NULL OR :include_archived)
         ORDER BY ce.name COLLATE NOCASE ASC, t.priority DESC, t.created_at ASC",
    )?;

    let rows = stmt.query_map(
        rusqlite::named_params! {
            ":status": status,
            ":include_archived": if include_archived { 1 } else { 0 },
        },
        |r| {
            Ok(TaskRow {
                id: r.get(0)?,
                entity_id: r.get(1)?,
                entity_name: r.get(2)?,
                description: r.get(3)?,
                status: r.get(4)?,
                priority: r.get(5)?,
                created_at: r.get(6)?,
                resolved_at: r.get(7)?,
            })
        },
    )?;

    let mut tasks = Vec::new();
    for row in rows {
        tasks.push(row?);
    }
    Ok(tasks)
}

/// Create a new task with status 'pending', priority 0.
pub fn create_task(conn: &mut Connection, entity_id: &str, description: &str) -> Result<TaskRow> {
    let description = description.trim();
    if description.is_empty() {
        bail!("task description must not be empty");
    }
    let (_now_secs, now_ms) = now_timestamps();
    let task_id = generate_llm_id("task_");
    let priority = 0i64;

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

    // Verify entity exists and is not archived. Task 7 (r13-MAJOR-1): a
    // loser id resolves to the survivor BEFORE the task is keyed to it, so
    // a task created via a stale loser link lands on the survivor.
    let resolved = crate::db::entities::resolve_entity_id(&tx, entity_id)?;
    let entity_name: Option<String> = tx
        .query_row(
            "SELECT name FROM live_entities WHERE id = ?1 AND deleted_at IS NULL",
            [&resolved],
            |r| r.get(0),
        )
        .optional()?;
    if entity_name.is_none() {
        bail!("entity not found or archived: {entity_id}");
    }
    let entity_name = entity_name.unwrap();

    tx.execute(
        "INSERT INTO llm_wiki_tasks (
            id, entity_id, description, status, priority,
            created_at, updated_at, resolved_at, deleted_at, stale_after_raw, okf_extra
         ) VALUES (?1, ?2, ?3, 'pending', ?4, ?5, ?5, NULL, NULL, ?6, ?7)",
        params![
            task_id,
            resolved,
            description,
            priority,
            now_ms,
            // Fresh-id INSERT: writer-authoritative.
            crate::db::commit::OkfV03Cols::absent_at_writer().stale_after_raw(),
            crate::db::commit::OkfV03Cols::absent_at_writer().okf_extra(),
        ],
    )?;

    push_tasks_outbox(
        &tx,
        &resolved,
        &task_id,
        OutboxOperation::Insert,
        wiki_task_outbox_payload(
            &task_id,
            // Fix round 1 (Important 1): the replica payload must carry the
            // SAME resolved survivor id the row persists under — a payload
            // keyed to the loser diverges the prisma-outbox replica (#132
            // class).
            &resolved,
            description,
            "pending",
            priority,
            now_ms,
            now_ms,
            None,
            None,
            None,
            None,
            None,
            None,
            // Manual tasks begin without OKF provenance — populate on
            // import, verified annotation, or generation later.
            // `lifecycle_status` defaults to "stable" so outbox consumers
            // reconstruct the persisted lifecycle state without an extra
            // round-trip to the database.
            Some("stable"),
            None,
            None,
            None,
            None,
            &crate::db::commit::OkfV03Cols::absent_at_writer(),
        ),
        now_ms,
    )?;

    tx.commit()?;

    Ok(TaskRow {
        id: task_id,
        // Fix round 1 (Important 1): report the row's ACTUAL owner, the
        // resolved survivor — never the stale loser link.
        entity_id: resolved.clone(),
        entity_name,
        description: description.to_string(),
        status: "pending".into(),
        priority,
        created_at: now_ms,
        resolved_at: None,
    })
}

/// Update task status to 'pending' or 'done'; 'done' sets resolved_at.
pub fn set_task_status(conn: &mut Connection, task_id: &str, status: &str) -> Result<()> {
    if !matches!(status, "pending" | "done") {
        bail!("status must be 'pending' or 'done'");
    }
    let (_now_secs, now_ms) = now_timestamps();

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

    // Load current task to verify it exists and get full row for outbox.
    let task = tx
        .query_row(
            "SELECT id, entity_id, description, priority, created_at,
                    okf_type, okf_sources, okf_verified, okf_usage_window,
                    lifecycle_status, stale_after, generated_by,
                    last_verified_at, last_verified_by, stale_after_raw, okf_extra
             FROM llm_wiki_tasks
             WHERE id = ?1 AND deleted_at IS NULL",
            [task_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, Option<i64>>(10)?,
                    r.get::<_, Option<String>>(11)?,
                    r.get::<_, Option<i64>>(12)?,
                    r.get::<_, Option<String>>(13)?,
                    crate::db::commit::OkfV03Cols::from_task_row(r, 14)?,
                ))
            },
        )
        .optional()?;
    let Some((
        id,
        entity_id,
        description,
        priority,
        created_at,
        existing_okf_type,
        existing_okf_sources,
        existing_okf_verified,
        existing_okf_usage_window,
        existing_lifecycle_status,
        existing_stale_after,
        existing_generated_by,
        existing_last_verified_at,
        existing_last_verified_by,
        existing_okf_v03,
    )) = task
    else {
        bail!("task not found or archived: {task_id}");
    };

    let resolved_at = if status == "done" { Some(now_ms) } else { None };

    tx.execute(
        "UPDATE llm_wiki_tasks SET status = ?1, updated_at = ?2, resolved_at = ?3 WHERE id = ?4",
        params![status, now_ms, resolved_at, task_id],
    )?;

    push_tasks_outbox(
        &tx,
        &entity_id,
        task_id,
        OutboxOperation::Update,
        wiki_task_outbox_payload(
            &id,
            &entity_id,
            &description,
            status,
            priority,
            created_at,
            now_ms,
            resolved_at,
            None,
            existing_okf_type.as_deref(),
            existing_okf_sources.as_deref(),
            existing_okf_verified.as_deref(),
            existing_okf_usage_window.as_deref(),
            Some(existing_lifecycle_status.as_str()),
            existing_stale_after,
            existing_generated_by.as_deref(),
            existing_last_verified_at,
            existing_last_verified_by.as_deref(),
            &existing_okf_v03,
        ),
        now_ms,
    )?;

    tx.commit()?;
    Ok(())
}

/// Soft-delete a task by setting deleted_at.
pub fn archive_task(conn: &mut Connection, task_id: &str) -> Result<()> {
    let (_now_secs, now_ms) = now_timestamps();

    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;

    // Load current task to verify it exists and get full row for outbox.
    let task = tx
        .query_row(
            "SELECT id, entity_id, description, status, priority, created_at, updated_at, resolved_at,
                    okf_type, okf_sources, okf_verified, okf_usage_window,
                    lifecycle_status, stale_after, generated_by,
                    last_verified_at, last_verified_by, stale_after_raw, okf_extra
             FROM llm_wiki_tasks
             WHERE id = ?1 AND deleted_at IS NULL",
            [task_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, Option<i64>>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, Option<String>>(9)?,
                    r.get::<_, Option<String>>(10)?,
                    r.get::<_, Option<String>>(11)?,
                    r.get::<_, String>(12)?,
                    r.get::<_, Option<i64>>(13)?,
                    r.get::<_, Option<String>>(14)?,
                    r.get::<_, Option<i64>>(15)?,
                    r.get::<_, Option<String>>(16)?,
                    crate::db::commit::OkfV03Cols::from_task_row(r, 17)?,
                ))
            },
        )
        .optional()?;
    let Some((
        id,
        entity_id,
        description,
        status,
        priority,
        created_at,
        _updated_at,
        resolved_at,
        existing_okf_type,
        existing_okf_sources,
        existing_okf_verified,
        existing_okf_usage_window,
        existing_lifecycle_status,
        existing_stale_after,
        existing_generated_by,
        existing_last_verified_at,
        existing_last_verified_by,
        existing_okf_v03,
    )) = task
    else {
        bail!("task not found or already archived: {task_id}");
    };

    tx.execute(
        "UPDATE llm_wiki_tasks SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2",
        params![now_ms, task_id],
    )?;

    push_tasks_outbox(
        &tx,
        &entity_id,
        task_id,
        OutboxOperation::Update,
        wiki_task_outbox_payload(
            &id,
            &entity_id,
            &description,
            &status,
            priority,
            created_at,
            now_ms,
            resolved_at,
            Some(now_ms),
            existing_okf_type.as_deref(),
            existing_okf_sources.as_deref(),
            existing_okf_verified.as_deref(),
            existing_okf_usage_window.as_deref(),
            Some(existing_lifecycle_status.as_str()),
            existing_stale_after,
            existing_generated_by.as_deref(),
            existing_last_verified_at,
            existing_last_verified_by.as_deref(),
            &existing_okf_v03,
        ),
        now_ms,
    )?;

    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connection::open_in_memory;
    use crate::db::entities::{create_entity, CreateEntityInput};
    use rusqlite::params;

    fn make_entity(conn: &mut Connection) -> String {
        create_entity(
            conn,
            &CreateEntityInput {
                name: "TestEntity".into(),
                entity_type: None,
                summary: None,
            },
        )
        .unwrap()
        .id
    }

    fn outbox_count(conn: &Connection, record_id: &str, operation: &str) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM llm_wiki_outbox
             WHERE record_id = ?1 AND table_name = 'tasks' AND operation = ?2",
            params![record_id, operation],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn outbox_payload(conn: &Connection, record_id: &str, operation: &str) -> serde_json::Value {
        let raw: String = conn
            .query_row(
                "SELECT payload FROM llm_wiki_outbox
                 WHERE record_id = ?1 AND table_name = 'tasks' AND operation = ?2",
                params![record_id, operation],
                |r| r.get(0),
            )
            .unwrap();
        serde_json::from_str(&raw).unwrap()
    }

    /// Task 4 RED (spec §4 Task 4): create_task mints a fresh id — writer
    /// authoritative — so its Insert payload must carry BOTH keys present as
    /// explicit null. RED on main: keys absent.
    #[test]
    fn create_task_okf_v03_insert_payload_explicit_null() {
        let mut conn = open_in_memory().unwrap();
        let ent = make_entity(&mut conn);
        let task = create_task(&mut conn, &ent, "Do the thing").unwrap();
        let payload = outbox_payload(&conn, &task.id, "INSERT");
        assert!(
            payload.as_object().unwrap().contains_key("stale_after_raw")
                && payload["stale_after_raw"].is_null(),
            "create_task Insert carries stale_after_raw as explicit null: {payload}"
        );
        assert!(
            payload.as_object().unwrap().contains_key("okf_extra")
                && payload["okf_extra"].is_null(),
            "create_task Insert carries okf_extra as explicit null: {payload}"
        );
    }

    /// Issue #459 GUARD D (I3): the task wire format does not change — the
    /// create_task Insert, set_task_status Update and archive_task Update
    /// payloads carry NO usage keys.
    #[test]
    fn task_payloads_carry_no_usage_keys() {
        let mut conn = open_in_memory().unwrap();
        let ent = make_entity(&mut conn);
        let task = create_task(&mut conn, &ent, "No usage keys").unwrap();
        let insert = outbox_payload(&conn, &task.id, "INSERT");
        set_task_status(&mut conn, &task.id, "done").unwrap();
        let status_update = outbox_payload(&conn, &task.id, "UPDATE");
        archive_task(&mut conn, &task.id).unwrap();
        let raw_updates: Vec<String> = {
            let mut stmt = conn
                .prepare(
                    "SELECT payload FROM llm_wiki_outbox
                     WHERE record_id = ?1 AND table_name = 'tasks' AND operation = 'UPDATE'
                     ORDER BY created_at ASC, rowid ASC",
                )
                .unwrap();
            stmt.query_map([&task.id], |r| r.get(0))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        assert_eq!(raw_updates.len(), 2, "status Update + archive Update");
        let archive_update: serde_json::Value = serde_json::from_str(&raw_updates[1]).unwrap();
        for (label, payload) in [
            ("create_task Insert", &insert),
            ("set_task_status Update", &status_update),
            ("archive_task Update", &archive_update),
        ] {
            let obj = payload.as_object().unwrap();
            assert!(
                !obj.contains_key("last_accessed_at"),
                "{label} must carry NO last_accessed_at key: {payload}"
            );
            assert!(
                !obj.contains_key("access_count"),
                "{label} must carry NO access_count key: {payload}"
            );
        }
    }

    /// Task 4 RED: set_task_status is a snapshot emitter — its Update
    /// payload must carry the row's engine-written values. RED on main.
    #[test]
    fn set_task_status_okf_v03_snapshot_carries_engine_written() {
        let mut conn = open_in_memory().unwrap();
        let ent = make_entity(&mut conn);
        let task = create_task(&mut conn, &ent, "Check me").unwrap();
        conn.execute(
            "UPDATE llm_wiki_tasks SET stale_after_raw = ?1, okf_extra = ?2 WHERE id = ?3",
            params!["2027-02-01", r#"{"x":"y"}"#, &task.id],
        )
        .unwrap();
        set_task_status(&mut conn, &task.id, "done").unwrap();
        let payload = outbox_payload(&conn, &task.id, "UPDATE");
        assert_eq!(
            payload["stale_after_raw"],
            serde_json::json!("2027-02-01"),
            "status snapshot must carry engine-written stale_after_raw: {payload}"
        );
        assert_eq!(
            payload["okf_extra"],
            serde_json::json!(r#"{"x":"y"}"#),
            "status snapshot must carry engine-written okf_extra: {payload}"
        );
    }

    #[test]
    fn list_tasks_groups_carry_entity_names_and_filter_by_status() {
        let mut conn = open_in_memory().unwrap();
        let ent1 = make_entity(&mut conn);
        let ent2_id = "ent_second";
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, created_at, updated_at)
             VALUES (?1, 'SecondEntity', 'concept', 1, 1)",
            [ent2_id],
        )
        .unwrap();

        // Task 1: pending
        conn.execute(
            "INSERT INTO llm_wiki_tasks
             (id, entity_id, description, status, priority, created_at, updated_at)
             VALUES ('task_1', ?1, 'Do something', 'pending', 0, 100, 100)",
            [&ent1],
        )
        .unwrap();

        // Task 2: done
        conn.execute(
            "INSERT INTO llm_wiki_tasks
             (id, entity_id, description, status, priority, created_at, updated_at, resolved_at)
             VALUES ('task_2', ?1, 'Finished it', 'done', 1, 200, 200, 250)",
            [&ent1],
        )
        .unwrap();

        // Task 3: pending on second entity
        conn.execute(
            "INSERT INTO llm_wiki_tasks
             (id, entity_id, description, status, priority, created_at, updated_at)
             VALUES ('task_3', ?1, 'Another task', 'pending', 0, 300, 300)",
            [ent2_id],
        )
        .unwrap();

        let pending = list_tasks(&conn, Some("pending"), false).unwrap();
        assert_eq!(pending.len(), 2);
        assert_eq!(pending[0].entity_name, "SecondEntity"); // Sorted by name
        assert_eq!(pending[0].id, "task_3");
        assert_eq!(pending[1].entity_name, "TestEntity");
        assert_eq!(pending[1].id, "task_1");

        let done = list_tasks(&conn, Some("done"), false).unwrap();
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].id, "task_2");
        assert_eq!(done[0].status, "done");
        assert_eq!(done[0].resolved_at, Some(250));

        let all = list_tasks(&conn, None, false).unwrap();
        assert_eq!(all.len(), 3);
    }

    #[test]
    fn create_task_inserts_row_and_outbox() {
        let mut conn = open_in_memory().unwrap();
        let entity_id = make_entity(&mut conn);

        let task = create_task(&mut conn, &entity_id, "  Create a test  ").unwrap();
        assert!(task.id.starts_with("task_"));
        assert_eq!(task.description, "Create a test");
        assert_eq!(task.status, "pending");
        assert_eq!(task.priority, 0);
        assert_eq!(task.entity_name, "TestEntity");

        let row_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_tasks WHERE id = ?1",
                [&task.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(row_count, 1);

        let outbox_count_val = outbox_count(&conn, &task.id, "INSERT");
        assert_eq!(outbox_count_val, 1);

        // Outbox payload must carry the persisted lifecycle_status so a
        // consumer that reconstructs records from insert events does not
        // lose it.
        let payload_lifecycle: String = conn
            .query_row(
                "SELECT json_extract(payload, '$.lifecycle_status')
                 FROM llm_wiki_outbox
                 WHERE record_id = ?1 AND table_name = 'tasks' AND operation = 'INSERT'",
                [&task.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(payload_lifecycle, "stable");
    }

    #[test]
    fn set_task_status_done_sets_resolved_at_and_outbox_update() {
        let mut conn = open_in_memory().unwrap();
        let entity_id = make_entity(&mut conn);
        let task = create_task(&mut conn, &entity_id, "Task to resolve").unwrap();

        set_task_status(&mut conn, &task.id, "done").unwrap();

        let (status, resolved_at): (String, Option<i64>) = conn
            .query_row(
                "SELECT status, resolved_at FROM llm_wiki_tasks WHERE id = ?1",
                [&task.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "done");
        assert!(resolved_at.is_some());

        let outbox_count_val = outbox_count(&conn, &task.id, "UPDATE");
        assert_eq!(outbox_count_val, 1);
    }

    #[test]
    fn archive_task_sets_deleted_at_and_outbox_update() {
        let mut conn = open_in_memory().unwrap();
        let entity_id = make_entity(&mut conn);
        let task = create_task(&mut conn, &entity_id, "Task to archive").unwrap();

        archive_task(&mut conn, &task.id).unwrap();

        let deleted_at: Option<i64> = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_tasks WHERE id = ?1",
                [&task.id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(deleted_at.is_some());

        let archived_tasks = list_tasks(&conn, None, false).unwrap();
        assert!(archived_tasks.iter().all(|t| t.id != task.id));

        let outbox_count_val = outbox_count(&conn, &task.id, "UPDATE");
        assert_eq!(outbox_count_val, 1);
    }

    /// Fix round 1 (Important 1): a task created via a stale loser link
    /// persists on the survivor AND its outbox payload + TaskRow carry the
    /// survivor id — a payload keyed to the loser diverges the prisma-outbox
    /// replica (#132 class).
    #[test]
    fn create_task_via_loser_keys_row_outbox_and_result_to_survivor() {
        let mut conn = open_in_memory().unwrap();
        let surv = make_entity(&mut conn);
        let loser = make_entity(&mut conn);
        conn.execute(
            "INSERT INTO entity_redirects (entity_id, merged_into, created_at)
             VALUES (?1, ?2, 1)",
            params![loser, surv],
        )
        .unwrap();

        let row = create_task(&mut conn, &loser, "Via a stale loser link").unwrap();
        assert_eq!(row.entity_id, surv, "TaskRow reports the survivor owner");

        let (stored_entity, payload): (String, String) = conn
            .query_row(
                "SELECT t.entity_id, o.payload FROM llm_wiki_tasks t
                 JOIN llm_wiki_outbox o ON o.record_id = t.id
                 WHERE t.id = ?1 AND o.table_name = 'tasks'
                 ORDER BY o.id DESC LIMIT 1",
                [&row.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(stored_entity, surv, "the row persists on the survivor");
        let payload_json: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(
            payload_json["entity_id"].as_str().unwrap(),
            surv,
            "the replica payload is keyed to the survivor, never the loser"
        );
        assert_ne!(payload_json["entity_id"].as_str().unwrap(), loser);
    }
}
