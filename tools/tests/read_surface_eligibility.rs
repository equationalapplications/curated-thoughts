//! Lane 1 Task 5 (spec §5.2, §5.7, §6.1): the MCP sidecar's
//! `curated_get_wiki_entry` copy (`wiki_entry_sql` / `wiki_entry_rows_at`)
//! honors the shared temporal arms — superseded, expired and forgotten facts
//! hide; live rows stay visible — and the topic query orders by
//! `confidence_ordinal` desc, then `updated_at` asc, then `id` asc.
//! Seeds through the real migration path (`with_seeded_brain`).

mod common;

use common::{brain_db, seed_fact, with_seeded_brain};
use curated_thoughts_tools::queries::{
    WikiRowsMode, wiki_entry_rows_at, wiki_entry_sql_at, wiki_rows,
};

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

// ---------------------------------------------------------------------------
// Lane 1 Task 6 (spec §5.3, §6.1): S2 `wiki_rows` Live/History modes and the
// SQL-derived `state` label on S3 rows (Q-D2 ruling: Label).
// ---------------------------------------------------------------------------

fn json_ids(rows: &[serde_json::Value]) -> Vec<String> {
    rows.iter()
        .map(|r| r["id"].as_str().unwrap().to_string())
        .collect()
}

fn wiki_row(conn: &rusqlite::Connection, mode: WikiRowsMode, id: &str) -> serde_json::Value {
    wiki_rows(conn, mode)
        .unwrap()
        .into_iter()
        .find(|r| r["id"] == *id)
        .unwrap_or_else(|| panic!("row {id} missing in {mode:?} mode"))
}

/// S2 (Live, `ct wiki list`): superseded, expired and forgotten rows hide;
/// a live row stays visible.
#[test]
fn wiki_rows_live_mode_hides_all_three_states_and_keeps_live() {
    with_seeded_brain(|| {
        seed_fact("sup");
        seed_fact("exp");
        seed_fact("gone");
        seed_fact("live");
        let conn = brain_db();
        set_superseded(&conn, "sup");
        set_expired(&conn, "exp");
        forget(&conn, "gone");
        let got = json_ids(&wiki_rows(&conn, WikiRowsMode::Live).unwrap());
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

/// S3 (History, `ct wiki get`): a superseded row returns, labeled
/// `superseded`, with additive `superseded_by`/`valid_to` keys.
#[test]
fn wiki_rows_history_mode_labels_superseded() {
    with_seeded_brain(|| {
        seed_fact("old");
        let conn = brain_db();
        set_superseded(&conn, "old");
        let r = wiki_row(&conn, WikiRowsMode::History, "old");
        assert_eq!(r["state"], "superseded");
        assert_eq!(r["superseded_by"], "x");
        assert!(r.get("valid_to").is_some(), "valid_to key missing");
    });
}

/// S3: an expired row returns, labeled `expired`.
#[test]
fn wiki_rows_history_mode_labels_expired() {
    with_seeded_brain(|| {
        seed_fact("stale");
        let conn = brain_db();
        set_expired(&conn, "stale");
        let r = wiki_row(&conn, WikiRowsMode::History, "stale");
        assert_eq!(r["state"], "expired");
    });
}

/// Supersession wins (spec §3 pin): a row both superseded and expired reads
/// `superseded`.
#[test]
fn wiki_rows_history_mode_superseded_wins_over_expired() {
    with_seeded_brain(|| {
        seed_fact("both");
        let conn = brain_db();
        set_superseded(&conn, "both");
        set_expired(&conn, "both");
        let r = wiki_row(&conn, WikiRowsMode::History, "both");
        assert_eq!(r["state"], "superseded");
    });
}

/// A live row reads `live` with the additive keys present.
#[test]
fn wiki_rows_history_mode_labels_live() {
    with_seeded_brain(|| {
        seed_fact("live");
        let conn = brain_db();
        let r = wiki_row(&conn, WikiRowsMode::History, "live");
        assert_eq!(r["state"], "live");
        assert!(r.get("superseded_by").is_some());
        assert!(r.get("valid_to").is_some());
    });
}

/// Forgotten is never returned by either mode (INTENT rule 4).
#[test]
fn wiki_rows_history_mode_never_returns_forgotten() {
    with_seeded_brain(|| {
        seed_fact("gone");
        let conn = brain_db();
        forget(&conn, "gone");
        let got = json_ids(&wiki_rows(&conn, WikiRowsMode::History).unwrap());
        assert!(
            !got.contains(&"gone".to_string()),
            "forgotten shown: {got:?}"
        );
    });
}

/// Drift guard (spec §5.3): `state == "live"` iff the row passes the shared
/// arms — checked against the arms SQL itself, for every seeded state. The
/// label never drifts from the predicate it mirrors.
#[test]
fn state_label_matches_shared_arms_for_every_seeded_state() {
    with_seeded_brain(|| {
        seed_fact("sup");
        seed_fact("exp");
        seed_fact("both");
        seed_fact("live");
        let conn = brain_db();
        set_superseded(&conn, "sup");
        set_expired(&conn, "exp");
        set_superseded(&conn, "both");
        set_expired(&conn, "both");
        let now = curated_thoughts_tools::cmds::now_ms();
        let arms = tauri_app_lib::wisdom_match::entry_recall_arms(&conn).unwrap();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT e.id FROM llm_wiki_entries e WHERE 1=1{}",
                arms.sql
            ))
            .unwrap();
        let arms_live_ids: Vec<String> = if arms.needs_now {
            stmt.query_map(rusqlite::params![now], |r| r.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        } else {
            stmt.query_map([], |r| r.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        for r in wiki_rows(&conn, WikiRowsMode::History).unwrap() {
            let id = r["id"].as_str().unwrap();
            let passes = arms_live_ids.iter().any(|i| i == id);
            let labeled_live = r["state"] == "live";
            assert_eq!(
                passes, labeled_live,
                "state/arms drift on {id}: state={}",
                r["state"]
            );
        }
    });
}

/// Degraded shape: a fully pre-migration `llm_wiki_entries` (no
/// `superseded_by`, no `valid_to`, no events `forgotten_at`) still returns
/// rows in both modes, labeled `live`.
#[test]
fn wiki_rows_degraded_fully_pre_migration_shape_returns_rows() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE llm_wiki_entries (
           id TEXT PRIMARY KEY, entity_id TEXT, title TEXT, body TEXT,
           tags TEXT, confidence TEXT, updated_at INTEGER, deleted_at INTEGER);
         CREATE TABLE llm_wiki_events (id TEXT PRIMARY KEY, related_entry_id TEXT);
         INSERT INTO llm_wiki_entries
           (id, entity_id, title, body, tags, confidence, updated_at, deleted_at)
         VALUES ('d1', 'ent', 'Title d1', 'Body d1', '[]', 'inferred', 100, NULL);",
    )
    .unwrap();
    let live = wiki_rows(&conn, WikiRowsMode::Live).unwrap();
    assert_eq!(json_ids(&live), vec!["d1".to_string()]);
    let history = wiki_rows(&conn, WikiRowsMode::History).unwrap();
    assert_eq!(json_ids(&history), vec!["d1".to_string()]);
    assert_eq!(history[0]["state"], "live");
}

// ---------------------------------------------------------------------------
// Task 6 review folds: the non-live label must mirror the core's dual probe
// (`superseded_by` AND `superseded_at`) and only fire when supersession is
// IN EFFECT (`superseded_at` NULL or `<= :now`).
// ---------------------------------------------------------------------------

/// Finding 1: on the half-migrated shape (`superseded_by` present,
/// `superseded_at` absent, `valid_to` present) the core emits no superseded
/// arm, so a row with `superseded_by` set that fails only the `valid_to` arm
/// is `expired` per the arms — never labeled `superseded`.
#[test]
fn wiki_rows_history_half_migrated_shape_labels_expired_not_superseded() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE llm_wiki_entries (
           id TEXT PRIMARY KEY, entity_id TEXT, title TEXT, body TEXT,
           tags TEXT, confidence TEXT, updated_at INTEGER, deleted_at INTEGER,
           superseded_by TEXT, valid_to INTEGER);
         CREATE TABLE llm_wiki_events (id TEXT PRIMARY KEY, related_entry_id TEXT);
         INSERT INTO llm_wiki_entries
           (id, entity_id, title, body, tags, confidence, updated_at, deleted_at,
            superseded_by, valid_to)
         VALUES ('half', 'ent', 'Title half', 'Body half', '[]', 'inferred', 100,
                 NULL, 'x', 500);",
    )
    .unwrap();
    let history = wiki_rows(&conn, WikiRowsMode::History).unwrap();
    assert_eq!(json_ids(&history), vec!["half".to_string()]);
    assert_eq!(
        history[0]["state"], "expired",
        "no superseded_at column: no superseded arm, so the label must be expired, not superseded"
    );
}

/// Finding 2: supersession that has not taken effect yet (`superseded_at`
/// in the future) must not label the row `superseded` — a row with a future
/// `superseded_at` and a past `valid_to` fails the arms because it is
/// expired, and reads `expired`.
#[test]
fn wiki_rows_history_future_superseded_at_labels_expired_not_superseded() {
    with_seeded_brain(|| {
        seed_fact("future");
        let conn = brain_db();
        let future = curated_thoughts_tools::cmds::now_ms() + 1_000_000;
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by='x', superseded_at=?1, valid_to=500
             WHERE id='future'",
            rusqlite::params![future],
        )
        .unwrap();
        let r = wiki_row(&conn, WikiRowsMode::History, "future");
        assert_eq!(
            r["state"], "expired",
            "supersession not yet in effect: must read expired, not superseded"
        );
    });
}

/// Drift guard for the fold states (finding 3): `state == "live"` iff the
/// row passes the shared arms, for the half-migrated and future-`superseded_at`
/// states the bugs live in.
#[test]
fn state_label_matches_shared_arms_for_fold_states() {
    with_seeded_brain(|| {
        seed_fact("future");
        seed_fact("live");
        let conn = brain_db();
        let future = curated_thoughts_tools::cmds::now_ms() + 1_000_000;
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by='x', superseded_at=?1, valid_to=500
             WHERE id='future'",
            rusqlite::params![future],
        )
        .unwrap();
        let now = curated_thoughts_tools::cmds::now_ms();
        let arms = tauri_app_lib::wisdom_match::entry_recall_arms(&conn).unwrap();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT e.id FROM llm_wiki_entries e WHERE 1=1{}",
                arms.sql
            ))
            .unwrap();
        let arms_live_ids: Vec<String> = if arms.needs_now {
            stmt.query_map(rusqlite::params![now], |r| r.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        } else {
            stmt.query_map([], |r| r.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        for r in wiki_rows(&conn, WikiRowsMode::History).unwrap() {
            let id = r["id"].as_str().unwrap();
            let passes = arms_live_ids.iter().any(|i| i == id);
            let labeled_live = r["state"] == "live";
            assert_eq!(
                passes, labeled_live,
                "state/arms drift on {id}: state={}",
                r["state"]
            );
        }
    });
}
/// Degraded half-migrated shape (`superseded_by` present, `valid_to` absent):
/// `:now` is referenced by the arms and must be bound; rows still return.
#[test]
fn wiki_rows_degraded_half_migrated_shape_binds_now() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE llm_wiki_entries (
           id TEXT PRIMARY KEY, entity_id TEXT, title TEXT, body TEXT,
           tags TEXT, confidence TEXT, updated_at INTEGER, deleted_at INTEGER,
           superseded_by TEXT, superseded_at INTEGER);
         CREATE TABLE llm_wiki_events (id TEXT PRIMARY KEY, related_entry_id TEXT);
         INSERT INTO llm_wiki_entries
           (id, entity_id, title, body, tags, confidence, updated_at, deleted_at)
         VALUES ('d1', 'ent', 'Title d1', 'Body d1', '[]', 'inferred', 100, NULL);",
    )
    .unwrap();
    let history = wiki_rows(&conn, WikiRowsMode::History).unwrap();
    assert_eq!(json_ids(&history), vec!["d1".to_string()]);
    assert_eq!(history[0]["state"], "live");
}
