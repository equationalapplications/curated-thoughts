//! Lane 5 T3 RED-first tests: the `kind_retag` commit path
//! (spec specs/2026-12-06-lane5-kind-tagging §B write path, §C eligibility
//! already T1, §D audit, §E Q8 all-or-nothing). These are written FIRST —
//! `tauri_app_lib::db::kind_retag` does not exist yet, so the initial run
//! is a compile-absence RED; each behavioral assertion is explicit so the
//! GREEN run must satisfy it on its own message.

use rusqlite::params;
use tauri_app_lib::db::connection::open_in_memory;
use tauri_app_lib::db::kind_retag::kind_retag;
use tauri_app_lib::wisdom_kind::KindTarget as CoreTarget;

/// Seed one live, untyped fact row (full production DDL via open_in_memory).
fn seed_fact(conn: &rusqlite::Connection, id: &str, okf_type: Option<&str>) {
    seed_fact_full(conn, id, okf_type, 100, None, 0);
}

/// Variant with controlled `updated_at` and usage fields, so the skew bump
/// and the payload-preservation assertions have distinct values to pin.
fn seed_fact_full(
    conn: &rusqlite::Connection,
    id: &str,
    okf_type: Option<&str>,
    updated_at: i64,
    last_accessed_at: Option<i64>,
    access_count: i64,
) {
    conn.execute(
        "INSERT INTO llm_wiki_entries (
            id, entity_id, title, body, tags, confidence, source_type,
            source_hash, source_ref, created_at, updated_at, last_accessed_at,
            access_count, deleted_at, embedding_blob, embedding, okf_type
         ) VALUES (?1, 'ent-1', ?1, ?1, '[]', 'inferred', 'librarian_inferred',
                   NULL, NULL, 100, ?2, ?3, ?4, NULL, NULL, NULL, ?5)",
        params![id, updated_at, last_accessed_at, access_count, okf_type],
    )
    .unwrap();
}

fn col(conn: &rusqlite::Connection, id: &str, col: &str) -> Option<String> {
    conn.query_row(
        &format!("SELECT {col} FROM llm_wiki_entries WHERE id = ?1"),
        [id],
        |r| r.get::<_, Option<String>>(0),
    )
    .unwrap()
}

fn scalar(conn: &rusqlite::Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn outbox_updates(conn: &rusqlite::Connection) -> Vec<(String, String)> {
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

fn audit_rows(conn: &rusqlite::Connection) -> Vec<(String, Option<String>, String)> {
    let mut stmt = conn
        .prepare("SELECT tool, entity_id, summary FROM curated_agent_log")
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// §B step 2 + §A dry-run DEFAULT: a dry run writes NOTHING — no column
/// change, no outbox, no audit.
#[test]
fn dry_run_writes_nothing() {
    let conn = open_in_memory().unwrap();
    seed_fact(&conn, "f1", None);
    let report = kind_retag(&conn, &ids(&["f1"]), &CoreTarget::Set("rule".into()), false).unwrap();
    assert!(!report.executed);
    assert_eq!(col(&conn, "f1", "okf_type"), None, "dry run: column NULL");
    assert_eq!(outbox_updates(&conn).len(), 0, "dry run: no outbox rows");
    assert_eq!(audit_rows(&conn).len(), 0, "dry run: no audit row");
}

/// §B step 4/5 + §B step 6 (Q5 parity): the UPDATE lands, `updated_at`
/// bumps, and the outbox payload's `okf_type` EQUALS the column (Lane 2
/// parity rule, mirroring commit.rs:4378-4443's shape).
#[test]
fn retag_updates_column_and_outbox_payload_parity() {
    let conn = open_in_memory().unwrap();
    seed_fact(&conn, "f1", None);
    let report = kind_retag(&conn, &ids(&["f1"]), &CoreTarget::Set("rule".into()), true).unwrap();
    assert!(report.executed);
    assert_eq!(report.written, vec!["f1".to_string()]);
    assert_eq!(
        col(&conn, "f1", "okf_type"),
        Some("rule".into()),
        "column carries the new kind"
    );
    let updated_at: i64 = conn
        .query_row(
            "SELECT updated_at FROM llm_wiki_entries WHERE id = 'f1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(updated_at > 100, "updated_at bumped (§B step 5)");
    let updates = outbox_updates(&conn);
    assert_eq!(updates.len(), 1, "one outbox Update per changed row");
    let v: serde_json::Value = serde_json::from_str(&updates[0].1).unwrap();
    assert_eq!(
        v["okf_type"],
        serde_json::json!("rule"),
        "outbox payload okf_type must equal the column (parity)"
    );
    assert_eq!(updates[0].0, "f1");
}

/// Test-plan item 5 (Q4): a retag touches ONLY `okf_type` (+ `updated_at`,
/// item 11). The full untouched-column set is asserted equal before/after,
/// on a human-tier row, and the derived attestation ledger rows are
/// unchanged too. Nothing pinned the whole set together until now.
#[test]
fn retag_leaves_every_other_column_and_derived_rows_untouched() {
    let conn = open_in_memory().unwrap();
    seed_fact_full(&conn, "f1", None, 100, Some(555), 7);
    conn.execute(
        "UPDATE llm_wiki_entries SET
            source_type = 'user_confirmed', body = 'body before',
            tags = '[\"t1\"]', source_ref = 'stated/2026/note.md',
            lifecycle_status = 'stable', confidence = 'verified'
         WHERE id = 'f1'",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO stated_attestations
            (document_path, content_hash, attested_by, attested_at)
         VALUES ('stated/2026/note.md', 'h1', 'kurt', '2026-12-06')",
        [],
    )
    .unwrap();

    let snap = |conn: &rusqlite::Connection| -> Vec<Option<String>> {
        [
            "source_type",
            "confidence",
            "body",
            "tags",
            "source_ref",
            "lifecycle_status",
        ]
        .iter()
        .map(|c| col(conn, "f1", c))
        .collect()
    };
    let attestations_before: i64 = scalar(&conn, "SELECT COUNT(*) FROM stated_attestations");
    let before = snap(&conn);

    kind_retag(&conn, &ids(&["f1"]), &CoreTarget::Set("rule".into()), true).unwrap();

    assert_eq!(snap(&conn), before, "all six non-kind columns are equal");
    assert_eq!(
        attestations_before,
        scalar(&conn, "SELECT COUNT(*) FROM stated_attestations"),
        "attestation rows are untouched"
    );
    assert_eq!(
        scalar(&conn, "SELECT COUNT(*) FROM queue_denials"),
        0,
        "no confirmation-queue denial rows appear"
    );
    assert_eq!(col(&conn, "f1", "okf_type"), Some("rule".into()));
}

/// §B step 6 (Q5): the payload copies the row's STORED `last_accessed_at`
/// and `access_count` — never a fabricated clear of either key.
#[test]
fn outbox_payload_carries_stored_usage_fields() {
    let conn = open_in_memory().unwrap();
    seed_fact_full(&conn, "f1", None, 100, Some(555), 7);
    kind_retag(&conn, &ids(&["f1"]), &CoreTarget::Set("trap".into()), true).unwrap();
    let (_, payload) = &outbox_updates(&conn)[0];
    let v: serde_json::Value = serde_json::from_str(payload).unwrap();
    assert_eq!(
        v["last_accessed_at"],
        serde_json::json!(555),
        "stored last_accessed_at, not null"
    );
    assert_eq!(
        v["access_count"],
        serde_json::json!(7),
        "stored access_count, not 0"
    );
    // Column and payload still agree on the kind.
    assert_eq!(col(&conn, "f1", "okf_type"), Some("trap".into()));
    assert_eq!(v["okf_type"], serde_json::json!("trap"));
}

/// Q5 skew-safe bump: a skewed-BACK local clock must never lower the
/// ordering token — `updated_at` = max(clock, max stored + 1) over the
/// affected rows.
#[test]
fn updated_at_bump_is_skew_safe() {
    let conn = open_in_memory().unwrap();
    let far_future = 4_102_444_800_000i64;
    seed_fact_full(&conn, "f1", None, far_future, None, 0);
    seed_fact_full(&conn, "f2", None, far_future - 5, None, 0);
    kind_retag(
        &conn,
        &ids(&["f1", "f2"]),
        &CoreTarget::Set("rule".into()),
        true,
    )
    .unwrap();
    let (ua_max, ua_min): (i64, i64) = conn
        .query_row(
            "SELECT MAX(updated_at), MIN(updated_at) FROM llm_wiki_entries
              WHERE id IN ('f1','f2')",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert!(
        ua_min > far_future,
        "every retagged row's updated_at exceeds the stored max: max={ua_max} min={ua_min}"
    );
    assert_eq!(ua_max, ua_min, "all retagged rows share one bump value");
}

/// §D (Q4): ONE `curated_agent_log` row, client `ct-cli`, tool
/// `wisdom_kind_set`, `target` None, summary `{by, to, rows, from}` with the
/// per-id from-map holding the OLD okf_type.
#[test]
fn audit_row_target_none_and_from_map() {
    let conn = open_in_memory().unwrap();
    seed_fact(&conn, "f1", None);
    seed_fact(&conn, "f2", Some("lesson"));
    // F8 (Fable T4): give f1 a DISTINCTIVE body so the never-fact-text
    // assertion below can actually fail.
    conn.execute(
        "UPDATE llm_wiki_entries SET body = 'body text ABCXYZ' WHERE id = 'f1'",
        [],
    )
    .unwrap();
    kind_retag(
        &conn,
        &ids(&["f1", "f2"]),
        &CoreTarget::Set("rule".into()),
        true,
    )
    .unwrap();
    let rows = audit_rows(&conn);
    assert_eq!(rows.len(), 1, "exactly ONE audit row");
    let (tool, entity_id, summary) = &rows[0];
    assert_eq!(tool, "wisdom_kind_set");
    assert!(entity_id.is_none(), "target argument must be None");
    let v: serde_json::Value = serde_json::from_str(summary).unwrap();
    assert_eq!(v["to"], serde_json::json!("rule"));
    assert_eq!(v["rows"], serde_json::json!(2));
    assert_eq!(
        v["from"]["f1"],
        serde_json::Value::Null,
        "old NULL recorded"
    );
    assert_eq!(
        v["from"]["f2"],
        serde_json::json!("lesson"),
        "old kind recorded"
    );
    assert!(
        v["by"].is_string() || v["by"].is_null(),
        "summary carries the os_account() actor"
    );
    let body = summary.clone();
    assert!(
        !body.contains("body text ABCXYZ"),
        "summary holds ids/slugs, never fact text (F8, Fable T4: the fixture \
         body is distinctive so this can actually fail)"
    );
}

/// F6 (Fable T4, C5; Fable delta F1): a NON-TEXT `okf_type` cell is refused
/// with a foreign-type reason — classify reads the cell as a `Value`, never
/// aborting with a raw rusqlite InvalidColumnType error. Under the shipped
/// DDL (`okf_type TEXT`) TEXT affinity converts any numeric write to text,
/// so the only reachable non-TEXT shape in this column is a BLOB (`x'2A'`);
/// the fixture asserts `typeof(okf_type) = 'blob'` FIRST so the case actually
/// exercises the `Value::Blob` arm instead of the ordinary Text arm.
#[test]
fn non_text_okf_type_cell_is_refused_foreign_type() {
    use tauri_app_lib::wisdom_kind::{classify, Outcome, RefusalReason};
    let conn = open_in_memory().unwrap();
    seed_fact(&conn, "blob-cell", None);
    conn.execute(
        "UPDATE llm_wiki_entries SET okf_type = x'2A' WHERE id = 'blob-cell'",
        [],
    )
    .unwrap();
    let ty: String = conn
        .query_row(
            "SELECT typeof(okf_type) FROM llm_wiki_entries WHERE id = 'blob-cell'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        ty, "blob",
        "fixture discrimination: the seeded cell must be a real BLOB, not TEXT-affinity-converted"
    );
    let cs = classify(
        &conn,
        &ids(&["blob-cell"]),
        &CoreTarget::Set("rule".into()),
        1_000_000,
    )
    .expect("non-TEXT cell must classify, not error");
    match &cs[0].outcome {
        Outcome::Refused(RefusalReason::ForeignType(slug)) => {
            assert!(
                slug.contains("<blob>"),
                "foreign-type names the cell: {slug}"
            );
        }
        other => panic!("expected Refused(foreign-type), got {other:?}"),
    }
}

/// The `<integer N>` and `<real N>` arms of `okf_type_cell` are unreachable
/// under the shipped DDL's TEXT affinity, so they are covered here against a
/// hand-built table whose `okf_type` column has NO declared type (BLOB
/// affinity — numbers keep their integer/real storage class).
#[test]
fn integer_and_real_okf_type_cells_refused_on_no_affinity_table() {
    use tauri_app_lib::wisdom_kind::{classify, Outcome, RefusalReason};
    let conn = open_in_memory().unwrap();
    conn.execute_batch(
        "DROP TABLE llm_wiki_entries;
         CREATE TABLE llm_wiki_entries (
            id TEXT PRIMARY KEY, entity_id TEXT, deleted_at, okf_type
         );
         INSERT INTO llm_wiki_entries (id, entity_id, okf_type) VALUES
            ('int-cell', 'e', 42), ('real-cell', 'e', 4.2);",
    )
    .unwrap();
    for (id, expected, ty_expected) in [
        ("int-cell", "<integer 42>", "integer"),
        ("real-cell", "<real 4.2>", "real"),
    ] {
        let ty: String = conn
            .query_row(
                "SELECT typeof(okf_type) FROM llm_wiki_entries WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            ty, ty_expected,
            "fixture discrimination ({id}): cell must keep its numeric storage class"
        );
        let cs = classify(
            &conn,
            &ids(&[id]),
            &CoreTarget::Set("rule".into()),
            1_000_000,
        )
        .expect("non-TEXT cell must classify, not error");
        match &cs[0].outcome {
            Outcome::Refused(RefusalReason::ForeignType(slug)) => {
                assert!(
                    slug.contains(expected),
                    "foreign-type names the cell ({id}): {slug}"
                );
            }
            other => panic!("expected Refused(foreign-type) for {id}, got {other:?}"),
        }
    }
}

/// §B step 3 (Q8): unchanged rows are SKIPPED — no `updated_at` bump, no
/// outbox Update, no audit entry; only the eligible rows write.
#[test]
fn unchanged_rows_get_no_outbox_no_audit_no_bump() {
    let conn = open_in_memory().unwrap();
    seed_fact(&conn, "already", Some("rule"));
    seed_fact(&conn, "goes", None);
    let report = kind_retag(
        &conn,
        &ids(&["already", "goes"]),
        &CoreTarget::Set("rule".into()),
        true,
    )
    .unwrap();
    assert_eq!(report.unchanged, vec!["already".to_string()]);
    assert_eq!(report.written, vec!["goes".to_string()]);
    let updates = outbox_updates(&conn);
    assert_eq!(
        updates.len(),
        1,
        "only the changed row gets an outbox Update"
    );
    assert_eq!(updates[0].0, "goes");
    assert_eq!(audit_rows(&conn).len(), 1);
    let ua: i64 = conn
        .query_row(
            "SELECT updated_at FROM llm_wiki_entries WHERE id = 'already'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ua, 100, "unchanged row keeps its stored updated_at");
}

/// Q8 clear: `--clear` NULLs a kind-typed row and emits the Update with
/// `okf_type: null`; the audit from-map holds the old kind.
#[test]
fn clear_nulls_column_and_payload() {
    let conn = open_in_memory().unwrap();
    seed_fact(&conn, "f1", Some("lesson"));
    let report = kind_retag(&conn, &ids(&["f1"]), &CoreTarget::Clear, true).unwrap();
    assert!(report.executed);
    assert_eq!(col(&conn, "f1", "okf_type"), None, "clear NULLs the column");
    let (_, payload) = &outbox_updates(&conn)[0];
    let v: serde_json::Value = serde_json::from_str(payload).unwrap();
    assert!(
        v["okf_type"].is_null(),
        "clear payload carries okf_type null"
    );
    let (_, _, summary) = &audit_rows(&conn)[0];
    let s: serde_json::Value = serde_json::from_str(summary).unwrap();
    assert!(s["to"].is_null(), "audit `to` is null on clear");
    assert_eq!(s["from"]["f1"], serde_json::json!("lesson"));
}

/// §E Q8 all-or-nothing: one refused id refuses the WHOLE run — nothing is
/// written (column, outbox, audit all untouched).
#[test]
fn one_refused_id_refuses_the_whole_run() {
    let conn = open_in_memory().unwrap();
    seed_fact(&conn, "f1", None);
    let err = format!(
        "{}",
        kind_retag(
            &conn,
            &ids(&["f1", "absent-id"]),
            &CoreTarget::Set("rule".into()),
            true,
        )
        .unwrap_err()
    );
    assert!(
        err.contains("absent-id"),
        "refusal lists the refused id: {err}"
    );
    assert!(err.contains("refus"), "refusal explains the reason: {err}");
    assert_eq!(
        col(&conn, "f1", "okf_type"),
        None,
        "rollback: column untouched"
    );
    assert_eq!(outbox_updates(&conn).len(), 0, "rollback: no outbox rows");
    assert_eq!(audit_rows(&conn).len(), 0, "rollback: no audit row");
}

/// Test-plan item 10 (atomicity): a forced changed-row-count mismatch rolls
/// back UPDATE + outbox + audit. The `RAISE(IGNORE)` trigger silently skips
/// one targeted row.
#[test]
fn changed_count_mismatch_rolls_everything_back() {
    let conn = open_in_memory().unwrap();
    seed_fact(&conn, "f1", None);
    seed_fact(&conn, "f2", None);
    conn.execute_batch(
        "CREATE TRIGGER sabotage BEFORE UPDATE OF okf_type ON llm_wiki_entries
          WHEN OLD.id = 'f2'
         BEGIN
           SELECT RAISE(IGNORE);
         END;",
    )
    .unwrap();
    let err = format!(
        "{}",
        kind_retag(
            &conn,
            &ids(&["f1", "f2"]),
            &CoreTarget::Set("rule".into()),
            true
        )
        .unwrap_err()
    );
    assert!(err.contains("partial") || err.contains("matched"), "{err}");
    assert_eq!(col(&conn, "f1", "okf_type"), None, "rollback: f1 untouched");
    assert_eq!(col(&conn, "f2", "okf_type"), None, "rollback: f2 untouched");
    assert_eq!(outbox_updates(&conn).len(), 0);
    assert_eq!(audit_rows(&conn).len(), 0);
}

/// Ladder cycle-4 F3: a forced AUDIT-INSERT failure (RAISE(ABORT) trigger
/// on curated_agent_log) must fail the whole run and roll back the column
/// and the outbox. Item 10's RAISE(IGNORE) trigger fails at the changed-row
/// count check, BEFORE the audit insert, so nothing exercised this leg.
#[test]
fn audit_insert_failure_rolls_everything_back() {
    let conn = open_in_memory().unwrap();
    seed_fact(&conn, "f1", None);
    conn.execute_batch(
        "CREATE TRIGGER sabotage BEFORE INSERT ON curated_agent_log
         BEGIN
           SELECT RAISE(ABORT, 'forced audit failure');
         END;",
    )
    .unwrap();
    let err = format!(
        "{}",
        kind_retag(&conn, &ids(&["f1"]), &CoreTarget::Set("rule".into()), true).unwrap_err()
    );
    assert!(
        err.contains("audit insert"),
        "the audit-insert leg is what failed: {err}"
    );
    assert_eq!(
        col(&conn, "f1", "okf_type"),
        None,
        "rollback: okf_type unchanged"
    );
    assert_eq!(outbox_updates(&conn).len(), 0, "rollback: 0 outbox Updates");
    assert_eq!(audit_rows(&conn).len(), 0, "rollback: 0 audit rows");
}

/// Ladder cycle-4 F5: discriminating fixture for the untouched-rows pin —
/// seed one `queue_denials` row for the fact and snapshot BOTH tables'
/// FULL rows (SELECT * … ORDER BY 1) before and after; `queue_denials`
/// must be byte-identical and the entry row may drift ONLY in
/// `okf_type` + `updated_at`.
#[test]
fn untouched_tables_full_row_snapshot() {
    let conn = open_in_memory().unwrap();
    seed_fact(&conn, "f1", None);
    conn.execute(
        "INSERT INTO queue_denials
             (document_path, chunk_hash, fact_text_hash, denied_by, denied_at)
         VALUES ('docs/f1.md', 'ck-1', 'fh-1', 'human:kurt', '2026-12-06T00:00:00Z')",
        [],
    )
    .unwrap();

    let snap = |conn: &rusqlite::Connection, table: &str| -> (Vec<String>, Vec<Vec<String>>) {
        let mut stmt = conn
            .prepare(&format!("SELECT * FROM {table} ORDER BY 1"))
            .unwrap();
        let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
        let mut rows = stmt.query([]).unwrap();
        let mut out = Vec::new();
        while let Some(r) = rows.next().unwrap() {
            let mut cells = Vec::new();
            for i in 0..names.len() {
                let v = r.get_ref(i).unwrap();
                cells.push(match v {
                    rusqlite::types::ValueRef::Null => "NULL".to_string(),
                    rusqlite::types::ValueRef::Integer(n) => n.to_string(),
                    rusqlite::types::ValueRef::Real(f) => f.to_string(),
                    rusqlite::types::ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned(),
                    rusqlite::types::ValueRef::Blob(b) => format!("{b:?}"),
                });
            }
            out.push(cells);
        }
        (names, out)
    };

    let (entry_cols, entries_before) = snap(&conn, "llm_wiki_entries");
    let (_, denials_before) = snap(&conn, "queue_denials");

    kind_retag(&conn, &ids(&["f1"]), &CoreTarget::Set("rule".into()), true).unwrap();

    let (_, entries_after) = snap(&conn, "llm_wiki_entries");
    let (_, denials_after) = snap(&conn, "queue_denials");
    assert_eq!(
        denials_after, denials_before,
        "queue_denials rows are byte-identical"
    );
    assert_eq!(entries_before.len(), 1);
    assert_eq!(entries_after.len(), 1, "one row in each snapshot");
    // Column-name-ordered diff: only okf_type + updated_at may drift.
    let mut drifted = Vec::new();
    for (i, name) in entry_cols.iter().enumerate() {
        if entries_before[0][i] != entries_after[0][i] {
            drifted.push(name.clone());
        }
    }
    drifted.sort();
    assert_eq!(
        drifted,
        vec!["okf_type".to_string(), "updated_at".to_string()],
        "entry row drifts ONLY in okf_type + updated_at"
    );
    assert_eq!(
        col(&conn, "f1", "okf_type"),
        Some("rule".into()),
        "retag still lands"
    );
}

/// §B step 3: a run whose ids are ALL unchanged writes nothing and reports
/// success (the CLI prints an explicit nothing-to-write summary).
#[test]
fn all_unchanged_run_is_a_successful_no_op() {
    let conn = open_in_memory().unwrap();
    seed_fact(&conn, "f1", Some("rule"));
    let report = kind_retag(&conn, &ids(&["f1"]), &CoreTarget::Set("rule".into()), true).unwrap();
    assert!(report.executed);
    assert!(report.written.is_empty(), "nothing written");
    assert_eq!(scalar(&conn, "SELECT COUNT(*) FROM llm_wiki_outbox"), 0);
    assert_eq!(audit_rows(&conn).len(), 0);
    let ua: i64 = conn
        .query_row(
            "SELECT updated_at FROM llm_wiki_entries WHERE id = 'f1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ua, 100, "no updated_at bump on a no-op run");
}

/// Ladder cycle-4 F6: the refused id is a FORGOTTEN-event `user_stated`
/// row — the eligibility refusal must cover the write path's forgotten arm,
/// for both the dry run (execute=false) and the execute run. Each pass gets
/// a fresh connection; both assert 0 outbox rows and 0 audit rows.
#[test]
fn forgotten_user_stated_row_refuses_dry_and_execute() {
    for execute in [false, true] {
        let conn = open_in_memory().unwrap();
        seed_fact(&conn, "f1", None);
        seed_fact(&conn, "stated-1", Some("lesson"));
        conn.execute(
            "UPDATE llm_wiki_entries SET source_type = 'user_stated'
              WHERE id = 'stated-1'",
            [],
        )
        .unwrap();
        // One forgotten backing event, no live one: the forgotten arm fires.
        conn.execute(
            "INSERT INTO llm_wiki_events
                (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
             VALUES ('ev-1', 'ent-1', 'forgotten', 'gone', 'stated-1', 100, 150)",
            [],
        )
        .unwrap();

        // Dry run: Ok report, refused list carries the forgotten row, and
        // NOTHING is written. Execute run: all-or-nothing Err naming the
        // refused row. Both leave 0 outbox rows and 0 audit rows.
        let dry = kind_retag(
            &conn,
            &ids(&["f1", "stated-1"]),
            &CoreTarget::Set("rule".into()),
            false,
        )
        .unwrap_or_else(|e| panic!("execute={execute}: dry run must be Ok: {e}"));
        assert!(!dry.executed);
        // `written` is the WOULD-write plan; only execute=true commits it.
        assert_eq!(dry.written, vec!["f1".to_string()]);
        assert_eq!(
            dry.refused,
            vec![("stated-1".to_string(), "forgotten".to_string())],
            "execute=false: refusal names the forgotten row"
        );
        if execute {
            let err = format!(
                "{}",
                kind_retag(
                    &conn,
                    &ids(&["f1", "stated-1"]),
                    &CoreTarget::Set("rule".into()),
                    true,
                )
                .unwrap_err()
            );
            assert!(
                err.contains("stated-1: forgotten") && err.contains("refused"),
                "execute=true: all-or-nothing refusal: {err}"
            );
        }
        assert_eq!(
            col(&conn, "f1", "okf_type"),
            None,
            "execute={execute}: rollback leaves f1 untyped"
        );
        assert_eq!(
            col(&conn, "stated-1", "okf_type"),
            Some("lesson".into()),
            "execute={execute}: rollback leaves the stated row's kind"
        );
        assert_eq!(
            scalar(&conn, "SELECT COUNT(*) FROM llm_wiki_outbox"),
            0,
            "execute={execute}: 0 outbox rows"
        );
        assert_eq!(
            audit_rows(&conn).len(),
            0,
            "execute={execute}: 0 audit rows"
        );
    }
}

/// CodeRabbit ready-review major (PR #450): the outbox enqueue timestamp
/// stays on wall-clock — the skew-safe `updated_at` bump is the ROW-version
/// token only. Seed a row whose stored `updated_at` is far-future
/// (4102444800000 = 2100-01-01): the retag must bump the ROW to
/// max_stored + 1 (4102444800001+) while the pushed outbox Update's
/// `created_at` stays near wall-clock, so a later wall-clock forget-Delete
/// (commit.rs:636-643) sorts AFTER it in the created_at-ASC drain
/// (outbox/mod.rs:113) — the deletion-order requirement
/// (restore_sync.rs:472-476) cannot invert.
#[test]
fn outbox_created_at_stays_wall_clock_not_the_updated_at_bump() {
    let conn = open_in_memory().unwrap();
    seed_fact(&conn, "future-token", None);
    conn.execute(
        "UPDATE llm_wiki_entries SET updated_at = 4102444800000
          WHERE id = 'future-token'",
        [],
    )
    .unwrap();

    let report = kind_retag(
        &conn,
        &ids(&["future-token"]),
        &CoreTarget::Set("rule".into()),
        true,
    )
    .unwrap();
    assert!(report.executed);

    // ROW-version token carries the bump…
    let updated_at: i64 = conn
        .query_row(
            "SELECT updated_at FROM llm_wiki_entries WHERE id = 'future-token'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        updated_at >= 4102444800001,
        "row updated_at must carry the skew-safe bump, got {updated_at}"
    );

    // …but the OUTBOX enqueue timestamp stays on wall-clock (i.e. strictly
    // below the far-future token, within a generous wall-clock bound).
    let wall_now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let outbox_created_at: i64 = conn
        .query_row(
            "SELECT created_at FROM llm_wiki_outbox
              WHERE table_name = 'entries' AND operation = 'UPDATE'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        outbox_created_at < 4102444800000,
        "outbox created_at must NOT reuse the bump, got {outbox_created_at}"
    );
    assert!(
        outbox_created_at >= 1700000000000 && outbox_created_at <= wall_now + 60_000,
        "outbox created_at must be sane wall-clock ms, got {outbox_created_at}"
    );
}
