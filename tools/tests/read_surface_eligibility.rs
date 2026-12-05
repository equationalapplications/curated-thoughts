//! Lane 1 Task 5 (spec §5.2, §5.7, §6.1): the MCP sidecar's
//! `curated_get_wiki_entry` copy (`wiki_entry_sql` / `wiki_entry_rows_at`)
//! honors the shared temporal arms — superseded, expired and forgotten facts
//! hide; live rows stay visible — and the topic query orders by
//! `confidence_ordinal` desc, then `updated_at` asc, then `id` asc.
//! Seeds through the real migration path (`with_seeded_brain`).

mod common;

use common::{brain_db, seed_fact, with_seeded_brain};
use curated_thoughts_tools::queries::{
    wiki_entry_rows_at, wiki_entry_sql_at, wiki_rows, WikiRowsMode,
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
    let (sql, needs_now) = wiki_entry_sql_at(&conn, false).unwrap();
    assert!(!needs_now, "no temporal column: :now must not be bound");
    let rows = wiki_entry_rows_at(&conn, false, "Body", NOW).unwrap();
    assert_eq!(bodies(&rows), vec!["Body d1".to_string()]);
    let _ = sql;
}

// #413 W9: TEXT temporal values.

/// One TEXT-superseded fact, one TEXT-expired fact, one live control.
fn seed_text_temporal() {
    seed_fact("textsup");
    seed_fact("textexp");
    seed_fact("live");
    let conn = brain_db();
    conn.execute(
        "UPDATE llm_wiki_entries SET superseded_by='x', superseded_at='garbage' WHERE id='textsup'",
        [],
    )
    .unwrap();
    conn.execute(
        "UPDATE llm_wiki_entries SET valid_to='2099-01-01' WHERE id='textexp'",
        [],
    )
    .unwrap();
}

/// S1a (`curated_get_wiki_entry`, sidecar copy): topic and entity queries.
#[test]
fn wiki_entry_queries_hide_text_temporal_values() {
    with_seeded_brain(|| {
        seed_text_temporal();
        assert_eq!(ids(&topic_rows()), vec!["live"], "topic query");
        assert_eq!(ids(&entity_rows()), vec!["live"], "entity query");
    });
}

/// S2 (Live, `ct wiki list`).
#[test]
fn wiki_rows_live_mode_hides_text_temporal_values() {
    with_seeded_brain(|| {
        seed_text_temporal();
        let got = json_ids(&wiki_rows(&brain_db(), WikiRowsMode::Live).unwrap());
        assert_eq!(got, vec!["live"]);
    });
}

/// S3 (History, `ct wiki get`): TEXT values label like the arms exclude.
#[test]
fn wiki_rows_history_mode_labels_text_temporal_values() {
    with_seeded_brain(|| {
        seed_text_temporal();
        let conn = brain_db();
        let state = |id: &str| wiki_row(&conn, WikiRowsMode::History, id)["state"].clone();
        assert_eq!(state("textsup"), "superseded");
        assert_eq!(state("textexp"), "expired");
        assert_eq!(state("live"), "live");
    });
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
    let (sql, needs_now) = wiki_entry_sql_at(&conn, false).unwrap();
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
    // CodeRabbit round-1 fold (projection decoupled from the state guard):
    // `superseded_by` is still PROJECTED whenever its column exists, even
    // though the two-column state guard keeps the label `expired`.
    assert_eq!(
        history[0]["superseded_by"], "x",
        "half-migrated brain must still surface the superseded_by value it carries"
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

// --- Lane 1 Task 8 (spec §5.8): `recall_chunks` gates factless deposits ---

use curated_thoughts_tools::cli_common::recall_chunks;
use tauri_app_lib::chunker::{Chunk, ChunkStrategyTag};
use tauri_app_lib::embedder::embed_one;
use tauri_app_lib::retrieval::{
    self, insert_chunk, insert_embedding, mark_document_indexed, upsert_document, AppDb,
};
use temp_env::with_vars;
use tempfile::tempdir;

const DEPOSIT_MD: &str = "immutable-source-files/agents/note.md";

/// Seed one indexed markdown deposit chunk (Prose strategy) into the ambient
/// temp brain, optionally carrying live librarian evidence. Uses the real
/// retrieval API, like `common::seed_vault`.
fn seed_markdown_deposit(evidence: bool) -> i64 {
    let brain_dir = std::env::var("CURATED_BRAIN_DIR").expect("with_seeded_brain sets it");
    let paths = retrieval::resolve_brain_paths();
    let db = AppDb::open_with_config(&paths.db_path, &paths.config_path).expect("brain db open");
    let doc_id = upsert_document(&db.0, DEPOSIT_MD, "h-deposit").unwrap();
    let chunk = Chunk {
        text: "deposited markdown prose about my_fn".into(),
        start_line: 1,
        end_line: 1,
        symbol_name: None,
        defined_symbol: None,
        strategy: ChunkStrategyTag::Prose,
    };
    let chunk_id = insert_chunk(&db.0, doc_id, &chunk, 9, "ent_fixture", "chash-dep").unwrap();
    let profile = retrieval::load_embed_profile(&paths.config_path).unwrap();
    insert_embedding(
        &db.0,
        chunk_id,
        &embed_one(&profile, chunk.text.clone()).unwrap(),
    )
    .unwrap();
    mark_document_indexed(&db.0, doc_id, "seed-h").unwrap();

    if evidence {
        let conn =
            rusqlite::Connection::open(std::path::Path::new(&brain_dir).join("brain.db")).unwrap();
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, entity_id, proposed_name, proposed_type, \
                 reasoning, model, status, created_at) \
                 VALUES ('prop-dep', 'new_entity', NULL, 'P', NULL, NULL, 'fixture-model', 'pending', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence, \
                 source_type, source_hash, source_ref, created_at, updated_at, \
                 last_accessed_at, access_count, deleted_at, embedding_blob, embedding) \
                 VALUES ('fact-dep', 'ent_fixture', 'T', 'B', '[]', 'inferred', \
                 'librarian_inferred', NULL, NULL, 100, 100, NULL, 0, NULL, NULL, NULL)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO librarian_evidence (entry_id, proposal_id, evidence_json, created_at) \
                 VALUES ('fact-dep', 'prop-dep', '{\"evidence\":[]}', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role) \
                 VALUES ('prop-dep', ?1, 'evidence')",
            [doc_id],
        )
        .unwrap();
    }
    doc_id
}

/// Open the ambient brain read-only and load the stub embed profile.
fn recall_env() -> (rusqlite::Connection, tauri_app_lib::embedder::EmbedProfile) {
    let paths = retrieval::resolve_brain_paths();
    let conn = retrieval::open_brain_readonly(&paths.db_path).unwrap();
    let profile = retrieval::load_embed_profile(&paths.config_path).unwrap();
    (conn, profile)
}

fn run_recall(ast_only: bool) -> Vec<curated_thoughts_tools::cli_common::ScoredChunk> {
    let (conn, profile) = recall_env();
    recall_chunks(&conn, &profile, "my_fn", 10, ast_only).expect("recall_chunks")
}

fn deposit_brain<F: FnOnce()>(f: F) {
    let brain = tempdir().unwrap();
    let brain_path = brain.path().to_path_buf();
    let brain_path_str = brain_path.to_str().unwrap().to_string();
    with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain_path_str.as_str())),
            ("CURATED_EMBED_STUB", Some("constant8")),
        ],
        move || {
            common::seed_vault(&brain_path);
            f();
        },
    );
}

#[test]
fn recall_chunks_hides_markdown_deposit_without_facts_and_shows_ordinary() {
    deposit_brain(|| {
        seed_markdown_deposit(false);

        let hits = run_recall(false);
        assert!(
            hits.iter().all(|h| h.doc_path != DEPOSIT_MD),
            "markdown deposit without facts must be hidden, got {hits:?}"
        );
        assert!(
            hits.iter().any(|h| h.doc_path == common::DOC_PATH),
            "ordinary documents (live-fact rows) must be unaffected, got {hits:?}"
        );
    });
}

#[test]
fn recall_chunks_shows_markdown_deposit_with_facts() {
    deposit_brain(|| {
        seed_markdown_deposit(true);

        let hits = run_recall(false);
        assert!(
            hits.iter().any(|h| h.doc_path == DEPOSIT_MD),
            "markdown deposit with live facts must be shown, got {hits:?}"
        );
    });
}

#[test]
fn recall_chunks_hides_deposit_whose_facts_are_all_archived() {
    deposit_brain(|| {
        seed_markdown_deposit(true);
        brain_db()
            .execute(
                "UPDATE llm_wiki_entries SET deleted_at = 200 WHERE id = 'fact-dep'",
                [],
            )
            .unwrap();

        let hits = run_recall(false);
        assert!(
            hits.iter().all(|h| h.doc_path != DEPOSIT_MD),
            "deposit whose only facts are archived must be hidden, got {hits:?}"
        );
        assert!(
            hits.iter().any(|h| h.doc_path == common::DOC_PATH),
            "ordinary documents (live-fact rows) must stay visible, got {hits:?}"
        );
    });
}

/// AST-filter confirmation duty (spec §2/§7): the
/// `curated_recall_context`/`curated_search_code` legs append
/// `RECALL_CHUNKS_AST_FILTER` (`strategy LIKE 'ast%'`), so markdown deposit
/// chunks never reach those legs — with or without evidence. The legs are
/// therefore already covered by the S8c gate through the shared base.
#[test]
fn recall_chunks_ast_leg_excludes_markdown_deposit_chunks() {
    deposit_brain(|| {
        seed_markdown_deposit(true);

        let hits = run_recall(true);
        assert!(
            hits.iter().all(|h| h.doc_path != DEPOSIT_MD),
            "AST leg must exclude markdown (prose) deposit chunks, got {hits:?}"
        );
        assert_eq!(
            hits.iter()
                .filter(|h| h.chunk_text == common::AST_CHUNK_TEXT)
                .count(),
            1,
            "AST leg still returns the ast-strategy chunk"
        );
    });
}

/// The shared base stays bindable with zero extra parameters (the deposit
/// prefix is folded in as a literal) and carries the deposit gate.
#[test]
fn recall_chunks_sql_base_carries_the_deposit_gate() {
    let conn = tauri_app_lib::db::connection::open_in_memory().unwrap();
    let sql = format!(
        "{} AND 1=0",
        curated_thoughts_tools::queries::recall_chunks_sql_base(&conn).expect("recall base sql")
    );
    tauri_app_lib::register_ct_functions(&conn);
    assert_eq!(conn.prepare(&sql).unwrap().parameter_count(), 0);
    assert!(sql.contains("immutable-source-files/agents/"));
    assert!(sql.contains("ps.doc_id = d.id"));
}
