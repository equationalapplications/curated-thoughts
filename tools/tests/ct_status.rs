use std::process::Command;
use tempfile::TempDir;

/// Seed a minimal brain.db with the tables `ct status` reads.
fn seed_db(dir: &std::path::Path) {
    let conn = rusqlite::Connection::open(dir.join("brain.db")).unwrap();
    conn.execute_batch(
        r#"
        CREATE TABLE documents (id INTEGER PRIMARY KEY, path TEXT);
        CREATE TABLE chunks (id INTEGER PRIMARY KEY, doc_id INTEGER, chunk_text TEXT, position INTEGER);
        CREATE TABLE llm_wiki_entries (id INTEGER PRIMARY KEY, deleted_at INTEGER NULL);
        CREATE TABLE curated_proposals (id INTEGER PRIMARY KEY, status TEXT);
        CREATE TABLE schema_version (version INTEGER PRIMARY KEY);
        INSERT INTO schema_version (version) VALUES (10);
        INSERT INTO documents (path) VALUES ('a.md'), ('b.md');
        INSERT INTO chunks (doc_id) VALUES (1), (2), (1);
        INSERT INTO llm_wiki_entries (deleted_at) VALUES (NULL), (7);
        INSERT INTO curated_proposals (status) VALUES ('pending'), ('approved');
        "#,
    )
    .unwrap();
}

#[test]
fn status_json_exits_zero_and_prints_expected_keys() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().to_str().unwrap().to_string();
    seed_db(tmp.path());

    let out = Command::new(env!("CARGO_BIN_EXE_ct"))
        .env("CURATED_BRAIN_DIR", &dir)
        .env_remove("CURATED_BRAIN_DB")
        .env_remove("CURATED_BRAIN_CONFIG")
        .args(["status", "--json"])
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "ct status --json failed: {} stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    for key in [
        "docs",
        "chunks",
        "wiki_entries",
        "proposals_pending",
        "db_path",
        "schema_version",
        "last_ingest_run",
    ] {
        assert!(v.get(key).is_some(), "missing key {key} in {v}");
    }
    assert_eq!(v["docs"], 2);
    assert_eq!(v["chunks"], 3);
    assert_eq!(v["wiki_entries"], 1); // deleted_at IS NULL only
    assert_eq!(v["proposals_pending"], 1);
    assert_eq!(v["schema_version"], 10);
}

// RED (spec §10 item 6, written BEFORE the `ct status` implementation):
// these asserts fail until `status()` carries `wisdom_floor`.

/// Default profile (no embed_profile key, no scheme meta): the gate key
/// `local:nomic-embed-code` has no floor row yet, so `ct status --json`
/// must report `wisdom_floor: "uncalibrated"`.
#[test]
fn status_json_reports_wisdom_floor_uncalibrated_by_default() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().to_str().unwrap().to_string();
    seed_db(tmp.path());

    let out = Command::new(env!("CARGO_BIN_EXE_ct"))
        .env("CURATED_BRAIN_DIR", &dir)
        .env_remove("CURATED_BRAIN_DB")
        .env_remove("CURATED_BRAIN_CONFIG")
        .env_remove("CURATED_EMBED_STUB")
        .args(["status", "--json"])
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "ct status --json failed: {} stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v["wisdom_floor"], "uncalibrated",
        "expected uncalibrated wisdom_floor under the default profile"
    );
}

/// With `CURATED_EMBED_STUB=constant8` the gate key becomes
/// `stub:constant8`, which the stub floors calibrate — the same helper
/// semantics the doctor uses. Seeded via the stub floors, NOT by editing
/// `WISDOM_GATE_FLOORS`.
#[test]
fn status_json_reports_wisdom_floor_calibrated_with_stub_floors() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().to_str().unwrap().to_string();
    seed_db(tmp.path());

    let out = Command::new(env!("CARGO_BIN_EXE_ct"))
        .env("CURATED_BRAIN_DIR", &dir)
        .env_remove("CURATED_BRAIN_DB")
        .env_remove("CURATED_BRAIN_CONFIG")
        .env("CURATED_EMBED_STUB", "constant8")
        .args(["status", "--json"])
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "ct status --json failed: {} stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v["wisdom_floor"], "calibrated",
        "expected calibrated wisdom_floor with the stub floors"
    );
}

/// T1.5 r1 MAJOR regression: a malformed config.json must NOT hard-fail
/// `ct status` — it degrades to the default embed profile (stderr note) and
/// still exits 0 with `wisdom_floor` present (spec §8.4 degrade-don't-fail).
#[test]
fn status_json_survives_malformed_config_with_wisdom_floor() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().to_str().unwrap().to_string();
    seed_db(tmp.path());
    std::fs::write(
        tmp.path().join("config.json"),
        "{\"vault_path\":\"~/vault\",\"generation\":{,}}", // malformed JSON
    )
    .unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_ct"))
        .env("CURATED_BRAIN_DIR", &dir)
        .env_remove("CURATED_BRAIN_DB")
        .env_remove("CURATED_BRAIN_CONFIG")
        .env_remove("CURATED_EMBED_STUB")
        .args(["status", "--json"])
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "ct status must degrade, not fail, on malformed config: {} stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("embed profile unreadable"),
        "expected the degrade note on stderr, got: {stderr}"
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["wisdom_floor"], "uncalibrated");
}

/// T4 Fable m5: the `SchemeUnreadable` fail-closed arm must collapse to
/// `wisdom_floor: "uncalibrated"` in `ct status --json` (Errata E2's
/// two-value rule), on a V27-shaped brain whose stored scheme is unknown.
#[test]
fn status_json_maps_scheme_unreadable_to_uncalibrated() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().to_str().unwrap().to_string();
    seed_db(tmp.path());
    // Upgrade the fixture to V27 shape + an UNKNOWN stored scheme value:
    // the `embed_scheme` column makes reader_scheme honor the meta row, and
    // the unknown value makes it fail closed (Err -> SchemeUnreadable).
    let conn = rusqlite::Connection::open(tmp.path().join("brain.db")).unwrap();
    conn.execute_batch(
        "ALTER TABLE llm_wiki_entries ADD COLUMN embed_scheme TEXT;
         CREATE TABLE llm_wiki_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         INSERT INTO llm_wiki_meta (key, value) VALUES ('wisdom_active_scheme', 'bogus');",
    )
    .unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_ct"))
        .env("CURATED_BRAIN_DIR", &dir)
        .env_remove("CURATED_BRAIN_DB")
        .env_remove("CURATED_BRAIN_CONFIG")
        .env_remove("CURATED_EMBED_STUB")
        .args(["status", "--json"])
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "ct status must not fail on an unreadable scheme: {} stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["wisdom_floor"], "uncalibrated");
}

/// Text mode prints the same state as JSON, one `wisdom_floor` line.
#[test]
fn status_text_prints_wisdom_floor_state() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().to_str().unwrap().to_string();
    seed_db(tmp.path());

    let out = Command::new(env!("CARGO_BIN_EXE_ct"))
        .env("CURATED_BRAIN_DIR", &dir)
        .env_remove("CURATED_BRAIN_DB")
        .env_remove("CURATED_BRAIN_CONFIG")
        .env_remove("CURATED_EMBED_STUB")
        .args(["status"])
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "ct status failed: {} stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("wisdom_floor"),
        "text mode missing wisdom_floor line: {stdout}"
    );
    assert!(
        stdout.contains("uncalibrated"),
        "text mode missing uncalibrated state: {stdout}"
    );
}

#[test]
fn unknown_subcommand_exits_one() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().to_str().unwrap().to_string();

    let out = Command::new(env!("CARGO_BIN_EXE_ct"))
        .env("CURATED_BRAIN_DIR", &dir)
        .arg("bogus-subcommand")
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(1));
}
