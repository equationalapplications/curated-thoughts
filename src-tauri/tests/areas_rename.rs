//! Issue #452 RED-first pin: the `areas_rename` outbox enqueue timestamp
//! must stay on WALL-CLOCK — the skew-safe `updated_at` bump (§12.6, the
//! row-version token the remote orders on) must NOT be reused as the
//! outbox event's `created_at`. The mirror fix already landed for
//! `kind_retag` in PR #450 (tests/kind_retag.rs
//! `outbox_created_at_stays_wall_clock_not_the_updated_at_bump`); this file
//! pins the same ordering property for the areas rename path.
//!
//! Hazard (issue #452): a row stored with a far-future `updated_at`
//! (skewed clock) made the outbox Update's `created_at` far-future too, so
//! a later wall-clock forget-Delete (`commit::hard_delete_entries`) drains
//! BEFORE the older Update in the drain order (`ORDER BY created_at ASC,
//! rowid ASC` in the outbox drain query) — inverting the deletion-order
//! requirement (`restore_sync::sync` step 1).

use rusqlite::params;
use tauri_app_lib::config::WisdomConfig;
use tauri_app_lib::db::areas_rename::areas_rename;
use tauri_app_lib::db::connection::open_in_memory;

const FUTURE_TOKEN: i64 = 4102444800000; // 2100-01-01, far-future skew

/// Seed one live hub entity + one live fact row with `area = "deploy"` and
/// a far-future stored `updated_at` (the skewed-clock arm).
fn seed_hub_and_row(conn: &rusqlite::Connection, entry_id: &str) {
    conn.execute(
        "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
         VALUES ('hub-x', 'RepoHub', 'concept', 'A repo hub', 100, 100)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO llm_wiki_entries (
            id, entity_id, title, body, tags, confidence, source_type,
            source_hash, source_ref, created_at, updated_at,
            last_accessed_at, access_count, deleted_at, embedding_blob,
            embedding, okf_type, area
         ) VALUES (?1, 'hub-x', ?1, ?1, '[]', 'inferred', 'librarian_inferred',
                   NULL, NULL, 100, ?2, NULL, 0, NULL, NULL, NULL, NULL, 'deploy')",
        params![entry_id, FUTURE_TOKEN],
    )
    .unwrap();
}

fn hub_cfg(yaml: &std::path::Path) -> WisdomConfig {
    WisdomConfig {
        areas_paths: vec![("hub-x".to_string(), yaml.to_path_buf())],
        org_entity_id: None,
    }
}

/// Issue #452: with a far-future stored `updated_at`, the rename must bump
/// the ROW's `updated_at` to max_stored + 1 (the skew-safe §12.6 token)
/// while the pushed outbox Update's `created_at` stays near wall-clock, so
/// a later wall-clock forget-Delete sorts AFTER it in the created_at-ASC
/// drain and the deletion-order requirement cannot invert.
#[test]
fn areas_rename_outbox_created_at_stays_wall_clock_not_the_updated_at_bump() {
    let conn = open_in_memory().unwrap();
    seed_hub_and_row(&conn, "future-token");

    let dir = tempfile::tempdir().unwrap();
    let yaml = dir.path().join(".ct-areas.yaml");
    std::fs::write(
        &yaml,
        "areas:\n  deploy:\n    - infra/**\n  other:\n    - src/**\n",
    )
    .unwrap();
    let cfg = hub_cfg(&yaml);

    let report = areas_rename(&conn, &cfg, "hub-x", "deploy", "other", true)
        .expect("rename with a live hub and one matching row must succeed");
    assert!(report.executed);
    assert_eq!(report.rows, 1);

    // The ROW-version token carries the skew-safe bump…
    let updated_at: i64 = conn
        .query_row(
            "SELECT updated_at FROM llm_wiki_entries WHERE id = 'future-token'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        updated_at > FUTURE_TOKEN,
        "row updated_at must carry the skew-safe bump, got {updated_at}"
    );

    // …but the OUTBOX enqueue timestamp stays on wall-clock (strictly below
    // the far-future token, within a generous wall-clock bound).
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
        outbox_created_at < FUTURE_TOKEN,
        "outbox created_at must NOT reuse the bump, got {outbox_created_at}"
    );
    assert!(
        outbox_created_at >= 1700000000000 && outbox_created_at <= wall_now + 60_000,
        "outbox created_at must be sane wall-clock ms, got {outbox_created_at}"
    );
}
