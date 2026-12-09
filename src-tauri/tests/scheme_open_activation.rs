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

// ---------------------------------------------------------------------------
// Task 6 additions: I1, I4, I6, I7, I9 (spec §Integration tests).
// ---------------------------------------------------------------------------

use rusqlite::Connection;
use tauri_app_lib::db::connection::{activate_scheme_on_open_with, open_app_db};
use tauri_app_lib::embed_scheme::{read_scheme_for_reader, OpenActivation, Scheme, WRITE_SCHEME};
use tauri_app_lib::embedder::{embed_one, EmbedProfile};
use tauri_app_lib::vault::VaultConfig;
use tauri_app_lib::wisdom_match::{
    gate_model_key, two_stage_pre_embed_check, wisdom_match, wisdom_match_with_floor, QueryKind,
    TwoStageEmbedPlan, WisdomMatch, GATE_UNCALIBRATED,
};

const UNCALIBRATED_CONFIG: &str =
    r#"{"vault_path":"~/vault","generation":{"model":"gpt4"},"embedding":{},"privacy":{}}"#;
const STUB: &str = "constant8";
const NOW: i64 = 1_000_000;

type EntryRow = (String, Option<String>, Option<Vec<u8>>);

fn meta_rows(db: &Path) -> Vec<(String, String)> {
    let conn = Connection::open(db).unwrap();
    let mut stmt = conn
        .prepare("SELECT key, value FROM llm_wiki_meta ORDER BY key")
        .unwrap();
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    rows
}

fn entry_rows(db: &Path) -> Vec<EntryRow> {
    let conn = Connection::open(db).unwrap();
    let mut stmt = conn
        .prepare("SELECT id, embed_scheme, embedding_blob FROM llm_wiki_entries ORDER BY id")
        .unwrap();
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    rows
}

fn profile_of(cfg: &Path) -> EmbedProfile {
    VaultConfig::new(cfg.to_path_buf())
        .get_embed_profile()
        .unwrap()
}

/// Insert a live fact row stamped `scheme` carrying the stub vector of its
/// text. Mirrors the production fact writer's INSERT (the `db/commit.rs`
/// add-fact statement; the writer fn itself is private to the crate, so this
/// integration binary reuses the same column list and `WRITE_SCHEME`).
fn write_fact(db: &Path, id: &str, scheme: &str) {
    let text = format!("T {id}");
    // The constant8 stub vector for a single-text batch (no embed call).
    let vec = [1e-4_f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let blob = tauri_app_lib::wiki_graph::f32_vec_to_blob(&vec);
    let conn = Connection::open(db).unwrap();
    conn.execute(
        "INSERT INTO llm_wiki_entries (
            id, entity_id, title, body, tags, confidence, source_type,
            source_hash, source_ref, okf_type, created_at, updated_at, last_accessed_at,
            access_count, deleted_at, embedding_blob, embed_scheme, embedding, tier, area
         ) VALUES (?1, 'ent', ?2, ?2, '[]', 'inferred', 'librarian_inferred', NULL, NULL, NULL,
                   100, 100, NULL, 0, NULL, ?3, ?4, NULL, NULL, NULL)",
        rusqlite::params![id, text, blob, scheme],
    )
    .unwrap();
}

/// The `ct wisdom match` read path: resolve the read scheme, embed the query
/// under the stub, run the gate under the active scheme's floor.
fn run_gate(db: &Path, cfg: &Path, query_text: &str) -> WisdomMatch {
    let conn = Connection::open(db).unwrap();
    let profile = profile_of(cfg);
    let q = embed_one(&profile, query_text.to_string()).unwrap();
    let key = gate_model_key(&profile, Some(STUB));
    wisdom_match(&conn, &q, &key, 5, &[], NOW).unwrap()
}

fn assert_scheme(db: &Path, want: Scheme) {
    let conn = Connection::open(db).unwrap();
    assert_eq!(read_scheme_for_reader(&conn).unwrap(), want);
}

#[test]
fn i1_fresh_external_brain_recalls_after_first_write() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("c.json");
    std::fs::write(&cfg, CALIBRATED_CONFIG).unwrap();

    // (a) fresh brain through H1 -> instr1; write one fact; gate delivers.
    let db_a = dir.path().join("a.db");
    temp_env::with_vars([("CURATED_EMBED_STUB", Some(STUB))], || {
        drop(AppDb::open_with_config(&db_a, &cfg).unwrap());
        assert_scheme(&db_a, Scheme::Instr1);
        write_fact(&db_a, "fact_a", WRITE_SCHEME);
        let m = run_gate(&db_a, &cfg, "T fact_a");
        assert_eq!(
            m.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            vec!["fact_a"],
            "gate must deliver the first written fact"
        );
    });

    // (b) pre-fix populated brain: no hook -> gate closes; H1 flips -> delivers.
    let db_b = dir.path().join("b.db");
    temp_env::with_vars([("CURATED_EMBED_STUB", Some(STUB))], || {
        drop(open_app_db(&db_b, None).unwrap());
        write_fact(&db_b, "fact_b", WRITE_SCHEME);
        assert_scheme(&db_b, Scheme::Raw);
        assert!(
            run_gate(&db_b, &cfg, "T fact_b").entries.is_empty(),
            "pre-fix: raw read scheme filters out the instr1 row"
        );
        drop(AppDb::open_with_config(&db_b, &cfg).unwrap());
        assert_scheme(&db_b, Scheme::Instr1);
        let m = run_gate(&db_b, &cfg, "T fact_b");
        assert_eq!(m.entries.len(), 1);
        assert_eq!(m.entries[0].id, "fact_b");
    });

    // (c) activity leg on the flipped brain, keys from the external profile.
    temp_env::with_vars([("CURATED_EMBED_STUB", None::<&str>)], || {
        let conn = Connection::open(&db_a).unwrap();
        let profile = profile_of(&cfg);
        let key = gate_model_key(&profile, None);
        let pre = two_stage_pre_embed_check(
            &conn,
            &key,
            read_scheme_for_reader(&conn).unwrap(),
            NOW,
            QueryKind::Activity,
        )
        .unwrap();
        assert_eq!(pre.projected_cell, 2);
        assert_eq!(pre.embed_plan, TwoStageEmbedPlan::None);
        // No `:activity:instr1` floor -> the gate abstains, delivers nothing.
        // (Key format is production-built in wisdom_match.rs `gate_key` —
        // `QueryKind::Activity` appends `:activity` (~line 77) and the scheme
        // suffix composes after it; hard-coding the string here is the point:
        // a format change must fail loudly here.)
        let floor = tauri_app_lib::wisdom_match::gate_floor(&format!("{key}:activity:instr1"));
        assert!(floor.is_none(), "no activity floor exists for instr1");
        let m = wisdom_match_with_floor(
            &conn,
            &[1e-4, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            &key,
            Scheme::Instr1,
            floor,
            5,
            &[],
            NOW,
        )
        .unwrap();
        assert_eq!(m.gate, GATE_UNCALIBRATED);
        assert!(m.entries.is_empty());
    });
}

#[test]
fn i4_deliberately_raw_brain_is_untouched_with_no_marker() {
    temp_env::with_vars([("CURATED_EMBED_STUB", None::<&str>)], || {
        let dir = tempfile::tempdir().unwrap();
        let (db, cfg) = eligible_brain(dir.path(), "r");
        write_fact(&db, "fact_raw", "raw");
        let (meta_before, rows_before) = (meta_rows(&db), entry_rows(&db));
        assert_eq!(stored_scheme(&db).as_deref(), Some("raw"));

        drop(AppDb::open_with_config(&db, &cfg).unwrap());
        assert_eq!(meta_rows(&db), meta_before, "H1 must not touch meta");
        assert_eq!(entry_rows(&db), rows_before, "H1 must not touch rows");

        migrate_and_activate_brain_db(&db, &cfg);
        assert_eq!(meta_rows(&db), meta_before, "H2 must not touch meta");
        assert_eq!(entry_rows(&db), rows_before, "H2 must not touch rows");
    });
}

#[test]
fn i6_uncalibrated_profile_brain_is_untouched_with_no_marker() {
    // Flip-eligible in every other way: the only live row is instr1-stamped.
    temp_env::with_vars([("CURATED_EMBED_STUB", None::<&str>)], || {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("brain.db");
        let cfg = dir.path().join("config.json");
        std::fs::write(&cfg, UNCALIBRATED_CONFIG).unwrap();
        drop(AppDb::open_with_config_without_activation(&db, &cfg).unwrap());
        write_fact(&db, "fact_i", WRITE_SCHEME);
        let (meta_before, rows_before) = (meta_rows(&db), entry_rows(&db));

        drop(AppDb::open_with_config(&db, &cfg).unwrap());
        assert_eq!(stored_scheme(&db).as_deref(), Some("raw"));
        assert_eq!(meta_rows(&db), meta_before);
        assert_eq!(entry_rows(&db), rows_before);

        migrate_and_activate_brain_db(&db, &cfg);
        assert_eq!(stored_scheme(&db).as_deref(), Some("raw"));
        assert_eq!(meta_rows(&db), meta_before);
        assert_eq!(entry_rows(&db), rows_before);
    });
}

#[test]
fn i7_steady_state_open_takes_no_write_lock() {
    temp_env::with_vars([("CURATED_EMBED_STUB", None::<&str>)], || {
        let dir = tempfile::tempdir().unwrap();
        let (db, cfg) = eligible_brain(dir.path(), "a");
        migrate_and_activate_brain_db(&db, &cfg);
        assert_eq!(stored_scheme(&db).as_deref(), Some("instr1"));

        let holder = Connection::open(&db).unwrap();
        holder.execute_batch("BEGIN IMMEDIATE").unwrap();

        let conn = Connection::open(&db).unwrap();
        conn.busy_timeout(std::time::Duration::from_millis(0))
            .unwrap();
        let out = activate_scheme_on_open_with(&conn, || Ok(profile_of(&cfg)), None);
        assert_eq!(out.unwrap(), OpenActivation::SkippedAlreadyInstr1);

        holder
            .execute_batch("COMMIT")
            .expect("the second connection's transaction still commits");
    });
}

#[cfg(unix)]
#[test]
fn i9_write_protected_brain_is_not_flipped_and_does_not_panic() {
    use std::os::unix::fs::PermissionsExt;
    temp_env::with_vars([("CURATED_EMBED_STUB", None::<&str>)], || {
        let dir = tempfile::tempdir().unwrap();
        let (db, cfg) = eligible_brain(dir.path(), "ro");
        let before = meta_rows(&db);
        std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o444)).unwrap();
        // Root (and some CI containers) ignore the mode: skip there.
        if std::fs::OpenOptions::new().append(true).open(&db).is_ok() {
            std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o644)).unwrap();
            eprintln!("i9: skipped, mode 0444 is not enforced for this user");
            return;
        }
        // Either migrate Ok -> SkippedReadOnly, or migrate Err -> helper never runs.
        migrate_and_activate_brain_db(&db, &cfg);
        std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(stored_scheme(&db).as_deref(), Some("raw"), "no flip");
        assert_eq!(meta_rows(&db), before, "meta unchanged");
    });
}

/// T6 review fold (I1 drift guard): `write_fact` above hand-rolls the INSERT
/// it mirrors — the production fact writer is crate-private, so these
/// integration tests stamp rows the way the writer does. The regression this
/// guards (the writer starts stamping a scheme the read gate filters out) is
/// invisible to the tests above, which supply the stamp themselves. This
/// inventory assertion pins the writer's statement in `db/commit.rs`: the
/// same 20-column list, and the `embed_scheme` param bound to `WRITE_SCHEME`
/// (never a literal) — if the writer drifts, update the `write_fact` mirror
/// in the same change.
#[test]
fn i1_writer_mirror_source_inventory_commit_rs() {
    let src = include_str!("../src/db/commit.rs");
    let insert = src
        .find("INSERT INTO llm_wiki_entries (")
        .expect("fact-writer INSERT present in db/commit.rs");
    // End the window at THIS statement's closing `)?;` (the `conn.execute`
    // call's tail) rather than a fixed byte span: a reformatted comment or a
    // longer SQL string can no longer push the `WRITE_SCHEME` binding out of
    // view. First `)?;` after the INSERT is the statement tail — the SQL
    // string itself contains none.
    let stmt_end = insert
        + src[insert..]
            .find(")?;")
            .expect("fact-writer execute statement tail present");
    let window = &src[insert..stmt_end];
    for line in [
        "id, entity_id, title, body, tags, confidence, source_type,",
        "source_hash, source_ref, okf_type, created_at, updated_at, last_accessed_at,",
        "access_count, deleted_at, embedding_blob, embed_scheme, embedding, tier, area",
    ] {
        assert!(
            window.contains(line),
            "fact-writer column list drifted; update the write_fact mirror in \
             scheme_open_activation.rs too: {line:?}"
        );
    }
    assert!(
        window.contains("crate::embed_scheme::WRITE_SCHEME"),
        "fact writer must bind crate::embed_scheme::WRITE_SCHEME for embed_scheme, \
         not a literal scheme"
    );
    // Param ORDER is part of the mirror contract (rung-3 fold): the scheme
    // binding must sit immediately after the blob argument in the params!
    // block — a swapped embedding_blob/embed_scheme pair would otherwise
    // pass the presence checks above while `write_fact` diverges.
    // Whitespace-normalized before matching: a CRLF checkout must not
    // masquerade as a param-order drift (T4 M1).
    let flat = window.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("embedding_blob, crate::embed_scheme::WRITE_SCHEME,"),
        "fact writer param order drifted: WRITE_SCHEME must follow embedding_blob"
    );
}
