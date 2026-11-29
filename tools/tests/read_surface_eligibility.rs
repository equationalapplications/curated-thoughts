//! Lane 1 Task 5 (spec §5.2, §5.7, §6.1): the MCP sidecar's
//! `curated_get_wiki_entry` copy (`wiki_entry_sql` / `wiki_entry_rows_at`)
//! honors the shared temporal arms — superseded, expired and forgotten facts
//! hide; live rows stay visible — and the topic query orders by
//! `confidence_ordinal` desc, then `updated_at` asc, then `id` asc.
//! Seeds through the real migration path (`with_seeded_brain`).

mod common;

use common::{brain_db, seed_fact, with_seeded_brain};
use curated_thoughts_tools::queries::{wiki_entry_rows_at, wiki_entry_sql_at};

const NOW: i64 = 1_000;

fn ids(rows: &[curated_thoughts_tools::queries::WikiEntryRow]) -> Vec<String> {
    rows.iter().map(|r| r.id.clone()).collect()
}

fn bodies(rows: &[curated_thoughts_tools::queries::WikiEntryRow]) -> Vec<String> {
    rows.iter().map(|r| r.text.clone()).collect()
}

fn topic_rows() -> Vec<curated_thoughts_tools::queries::WikiEntryRow> {
    let conn = brain_db();
    wiki_entry_rows_at(&conn, false, "Body", NOW).unwrap()
}

fn entity_rows() -> Vec<curated_thoughts_tools::queries::WikiEntryRow> {
    let conn = brain_db();
    wiki_entry_rows_at(&conn, true, "ent_t", NOW).unwrap()
}

fn set_superseded(conn: &rusqlite::Connection, id: &str) {
    conn.execute(
        "UPDATE llm_wiki_entries SET superseded_by='x', superseded_at=500 WHERE id = ?1",
        [id],
    )
    .unwrap();
}

fn set_expired(conn: &rusqlite::Connection, id: &str) {
    conn.execute(
        "UPDATE llm_wiki_entries SET valid_to=500 WHERE id = ?1",
        [id],
    )
    .unwrap();
}

fn forget(conn: &rusqlite::Connection, id: &str) {
    conn.execute(
        "INSERT INTO llm_wiki_events
           (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
         VALUES (?1, 'ent_t', 'synthesized', 's', ?2, 100, 900)",
        rusqlite::params![format!("ev-{id}"), id],
    )
    .unwrap();
}

#[test]
fn topic_query_hides_superseded_and_keeps_live() {
    with_seeded_brain(|| {
        seed_fact("old");
        seed_fact("live");
        set_superseded(&brain_db(), "old");
        let rows = topic_rows();
        let b = bodies(&rows);
        assert!(
            !b.contains(&"Body old".to_string()),
            "superseded shown: {b:?}"
        );
        assert!(b.contains(&"Body live".to_string()), "live hidden: {b:?}");
    });
}

#[test]
fn topic_query_hides_expired_and_keeps_live() {
    with_seeded_brain(|| {
        seed_fact("stale");
        seed_fact("live");
        set_expired(&brain_db(), "stale");
        let rows = topic_rows();
        let b = bodies(&rows);
        assert!(
            !b.contains(&"Body stale".to_string()),
            "expired shown: {b:?}"
        );
        assert!(b.contains(&"Body live".to_string()), "live hidden: {b:?}");
    });
}

#[test]
fn topic_query_hides_forgotten_and_keeps_live() {
    with_seeded_brain(|| {
        seed_fact("gone");
        seed_fact("live");
        forget(&brain_db(), "gone");
        let rows = topic_rows();
        let b = bodies(&rows);
        assert!(
            !b.contains(&"Body gone".to_string()),
            "forgotten shown: {b:?}"
        );
        assert!(b.contains(&"Body live".to_string()), "live hidden: {b:?}");
    });
}

#[test]
fn entity_query_hides_all_three_states_and_keeps_live() {
    with_seeded_brain(|| {
        seed_fact("sup");
        seed_fact("exp");
        seed_fact("gone");
        seed_fact("live");
        let conn = brain_db();
        set_superseded(&conn, "sup");
        set_expired(&conn, "exp");
        forget(&conn, "gone");
        let rows = entity_rows();
        let got = ids(&rows);
        assert!(
            !got.contains(&"sup".to_string()),
            "superseded shown: {got:?}"
        );
        assert!(!got.contains(&"exp".to_string()), "expired shown: {got:?}");
        assert!(
            !got.contains(&"gone".to_string()),
            "forgotten shown: {got:?}"
        );
        assert!(got.contains(&"live".to_string()), "live hidden: {got:?}");
    });
}

/// Degraded shape 1: no `superseded_by`, no `valid_to`, no events
/// `forgotten_at` — no arm references `:now`, so it must NOT be bound
/// (rusqlite rejects an unused named parameter), and rows still return.
#[test]
fn degraded_fully_pre_migration_shape_still_returns_rows() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE llm_wiki_entries (
           id TEXT PRIMARY KEY, entity_id TEXT, title TEXT, body TEXT,
           tags TEXT, confidence TEXT, source_ref TEXT, updated_at INTEGER,
           deleted_at INTEGER);
         CREATE TABLE llm_wiki_events (id TEXT PRIMARY KEY, related_entry_id TEXT);
         INSERT INTO llm_wiki_entries
           (id, entity_id, title, body, tags, confidence, source_ref, updated_at, deleted_at)
         VALUES ('d1', 'ent', 'Title d1', 'Body d1', '[]', 'inferred', '', 100, NULL);",
    )
    .unwrap();
    let (sql, needs_now) = wiki_entry_sql_at(&conn, false, NOW).unwrap();
    assert!(!needs_now, "no temporal column: :now must not be bound");
    let rows = wiki_entry_rows_at(&conn, false, "Body", NOW).unwrap();
    assert_eq!(bodies(&rows), vec!["Body d1".to_string()]);
    let _ = sql;
}

/// Degraded shape 2: half-migrated (`superseded_by` present, `valid_to`
/// absent) — `:now` IS referenced, so it is parameter 2 and the positional
/// bind `[topic, now]` must be used; rows still return.
#[test]
fn degraded_half_migrated_shape_binds_now_and_returns_rows() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE llm_wiki_entries (
           id TEXT PRIMARY KEY, entity_id TEXT, title TEXT, body TEXT,
           tags TEXT, confidence TEXT, source_ref TEXT, updated_at INTEGER,
           deleted_at INTEGER, superseded_by TEXT, superseded_at INTEGER);
         CREATE TABLE llm_wiki_events (id TEXT PRIMARY KEY, related_entry_id TEXT);
         INSERT INTO llm_wiki_entries
           (id, entity_id, title, body, tags, confidence, source_ref, updated_at, deleted_at)
         VALUES ('d1', 'ent', 'Title d1', 'Body d1', '[]', 'inferred', '', 100, NULL);",
    )
    .unwrap();
    let (sql, needs_now) = wiki_entry_sql_at(&conn, false, NOW).unwrap();
    assert!(needs_now, "superseded arm present: :now is parameter 2");
    assert!(
        sql.contains(":now"),
        "arm text must carry the :now bind: {sql}"
    );
    let rows = wiki_entry_rows_at(&conn, false, "Body", NOW).unwrap();
    assert_eq!(bodies(&rows), vec!["Body d1".to_string()]);
}

/// Q-G2 ordering: `confirmed`/`certain`/`verified` rank above `inferred` by
/// `confidence_ordinal` desc, then `updated_at` asc, then `id` asc. Distinct
/// `updated_at` values run OPPOSITE to the ordinal order so only the ordinal
/// can produce the expected sequence; the tie case has identical ordinal and
/// `updated_at` and is decided by `id` ascending.
#[test]
fn topic_query_orders_by_confidence_ordinal_then_updated_at_then_id() {
    with_seeded_brain(|| {
        let conn = brain_db();
        seed_fact("inf");
        seed_fact("ver");
        seed_fact("cer");
        seed_fact("con");
        conn.execute(
            "UPDATE llm_wiki_entries SET confidence='confirmed', updated_at=100 WHERE id='con'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE llm_wiki_entries SET confidence='certain', updated_at=200 WHERE id='cer'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE llm_wiki_entries SET confidence='verified', updated_at=300 WHERE id='ver'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE llm_wiki_entries SET confidence='inferred', updated_at=400 WHERE id='inf'",
            [],
        )
        .unwrap();
        // Ordinal 3 group ordered by updated_at ASC: con (100), cer (200),
        // ver (300); then the ordinal-2 inferred row.
        assert_eq!(ids(&topic_rows()), vec!["con", "cer", "ver", "inf"]);
    });
}

#[test]
fn topic_query_tie_breaks_by_id_ascending() {
    with_seeded_brain(|| {
        let conn = brain_db();
        for id in ["k", "a", "m"] {
            seed_fact(id);
            conn.execute(
                "UPDATE llm_wiki_entries SET confidence='confirmed', updated_at=100 WHERE id = ?1",
                [id],
            )
            .unwrap();
        }
        assert_eq!(ids(&topic_rows()), vec!["a", "k", "m"]);
    });
}
