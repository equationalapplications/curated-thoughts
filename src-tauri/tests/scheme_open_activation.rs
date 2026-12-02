//! Open-time embed-scheme activation, brain-file level (issue #414).

use std::path::{Path, PathBuf};

use rusqlite::OptionalExtension;
use tauri_app_lib::db::connection::{migrate_and_activate_brain_db, migrate_brain_db, AppDb};

const CALIBRATED_CONFIG: &str = r#"{"vault_path":"~/vault","generation":{"model":"gpt4"},"embedding":{},"privacy":{},"embed_profile":{"type":"external","model":"qwen/qwen3-embedding-4b","base_url":"http://127.0.0.1:9","api_key":"sk-test"}}"#;

fn stored_scheme(db: &Path) -> Option<String> {
    let conn = rusqlite::Connection::open(db).unwrap();
    conn.query_row(
        "SELECT value FROM llm_wiki_meta WHERE key = 'wisdom_active_scheme'",
        [],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .expect("stored_scheme query should succeed on the fixture schema")
}

/// Flip-eligible brain: V27+ schema, zero live unstamped rows, plus a
/// calibrated profile config beside it.
fn eligible_brain(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    let db = dir.join(format!("{name}.db"));
    let cfg = dir.join(format!("{name}.json"));
    std::fs::write(&cfg, CALIBRATED_CONFIG).unwrap();
    drop(AppDb::open_with_config_without_activation(&db, &cfg).unwrap());
    assert_eq!(stored_scheme(&db).as_deref(), Some("raw"));
    (db, cfg)
}

#[test]
fn i8_sidecar_migrate_and_activate_flips_but_plain_migrate_does_not() {
    // Isolate the stub env: an arbitrary CURATED_EMBED_STUB in the runner
    // would re-key the gate to an uncalibrated `stub:<v>:instr1` and flip the
    // expected outcome (the calibrated fixture relies on the profile alone).
    temp_env::with_vars([("CURATED_EMBED_STUB", None::<&str>)], || {
        let dir = tempfile::tempdir().unwrap();
        let (db_a, cfg_a) = eligible_brain(dir.path(), "a");
        let (db_b, _cfg_b) = eligible_brain(dir.path(), "b");

        migrate_brain_db(&db_b);
        assert_eq!(stored_scheme(&db_b).as_deref(), Some("raw"));

        migrate_and_activate_brain_db(&db_a, &cfg_a);
        assert_eq!(stored_scheme(&db_a).as_deref(), Some("instr1"));
    });
}
