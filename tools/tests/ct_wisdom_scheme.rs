//! `ct wisdom scheme status|sweep|activate` contract tests (issue #265, plan
//! Task 4). The brain is a real migrated scratch DB (the shared fixture runs
//! the AppDb migration ladder); the cutover pre-condition rows are seeded via
//! SQL. No network, no real embedder.

mod common;

use common::{run_ct, with_seeded_brain};
use rusqlite::{params, Connection};

fn brain_db() -> Connection {
    let dir = std::env::var("CURATED_BRAIN_DIR").expect("with_seeded_brain sets it");
    Connection::open(std::path::Path::new(&dir).join("brain.db")).unwrap()
}

/// Seed a live non-null row stamped `scheme` (the cutover precondition class).
fn seed_stamped(id: &str, scheme: &str) {
    brain_db()
        .execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embed_scheme, embedding
             ) VALUES (?1, 'ent_t', ?2, 'Body', '[]', 'inferred',
                       'librarian_inferred', NULL, NULL, 100, 100, NULL, 0,
                       NULL, x'00000000', ?3, NULL)",
            params![id, format!("Title {id}"), scheme],
        )
        .unwrap();
}

/// Run `ct wisdom scheme sweep --json` (exit 0 expected) and parse its report.
fn sweep_json() -> serde_json::Value {
    let out = run_ct(&["wisdom", "scheme", "sweep", "--json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("stdout is JSON")
}

fn assert_status_counts(raw: i64, instr1: i64) {
    let out = run_ct(&["wisdom", "scheme", "status", "--json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("stdout is JSON");
    assert_eq!(v["raw"], raw);
    assert_eq!(v["instr1"], instr1);
    assert_eq!(v["other"], 0);
    assert_eq!(v["active_scheme"], "raw", "the window starts on raw");
}

#[test]
fn status_reflects_the_true_counts_before_and_after_the_sweep() {
    with_seeded_brain(|| {
        assert_status_counts(0, 0);

        seed_stamped("fact_raw_ct", "raw");
        seed_stamped("fact_instr_ct", "instr1");
        assert_status_counts(1, 1);

        // Scheme-sweep the raw row through the operator command, then
        // status must show the workset empty.
        let report = sweep_json();
        assert_eq!(report["reembedded"], 1);
        assert_eq!(report["failed"], 0);
        assert_eq!(report["remaining_raw"], 0);
        assert_status_counts(0, 2);

        // Resumable/idempotent: a second run finds an empty workset.
        let report = sweep_json();
        assert_eq!(report["reembedded"], 0);
        assert_eq!(report["remaining_raw"], 0);
    });
}

#[test]
fn activate_refuses_then_succeeds_and_is_idempotent() {
    with_seeded_brain(|| {
        seed_stamped("fact_raw_ct", "raw");

        // Refusal: non-zero exit, outstanding count on stderr, meta untouched.
        let out = run_ct(&["wisdom", "scheme", "activate", "instr1"]);
        assert_eq!(
            out.status.code(),
            Some(1),
            "must refuse while raw rows remain"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("refusing"), "stderr: {stderr}");
        let outstanding = "refusing: 1 live non-null row(s) not stamped 'instr1'";
        assert!(
            stderr.contains(outstanding),
            "outstanding count must be printed: {stderr}"
        );
        let v: String = brain_db()
            .query_row(
                "SELECT value FROM llm_wiki_meta WHERE key = 'wisdom_active_scheme'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v, "raw");

        // The refusal names the operator command that clears it.
        assert!(
            stderr.contains("ct wisdom scheme sweep"),
            "stderr: {stderr}"
        );

        // Sweep the raw row away, then activate: exit 0, meta flipped.
        assert_eq!(sweep_json()["remaining_raw"], 0);
        let out = run_ct(&["wisdom", "scheme", "activate", "instr1"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v: String = brain_db()
            .query_row(
                "SELECT value FROM llm_wiki_meta WHERE key = 'wisdom_active_scheme'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v, "instr1");

        // Idempotent: activating again is a 0-exit no-op.
        let out = run_ct(&["wisdom", "scheme", "activate", "instr1"]);
        assert_eq!(out.status.code(), Some(0));
        assert!(String::from_utf8_lossy(&out.stdout).contains("no-op"));
    });
}

#[test]
fn activate_rejects_non_instr1_targets() {
    with_seeded_brain(|| {
        for target in ["raw", "some_future_scheme", "INSTR1"] {
            let out = run_ct(&["wisdom", "scheme", "activate", target]);
            assert_eq!(
                out.status.code(),
                Some(1),
                "target {target} must fail closed"
            );
            assert!(
                String::from_utf8_lossy(&out.stderr).contains("fail-closed"),
                "target {target}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        let v: String = brain_db()
            .query_row(
                "SELECT value FROM llm_wiki_meta WHERE key = 'wisdom_active_scheme'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v, "raw", "nothing was flipped");
    });
}

#[test]
fn status_text_mode_prints_the_active_scheme_and_counts() {
    with_seeded_brain(|| {
        seed_stamped("fact_raw_ct", "raw");
        let out = run_ct(&["wisdom", "scheme", "status"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("active read scheme: raw"), "{text}");
        assert!(text.contains("raw:    1"), "{text}");
        assert!(text.contains("instr1: 0"), "{text}");
    });
}

#[test]
fn scheme_commands_migrate_a_pre_v27_brain_first() {
    // A brain last written by a pre-V27 release (no `embed_scheme` column, no
    // meta seed): the admin commands run during the upgrade window, possibly
    // before the new app ever opened the brain, so they must migrate first
    // rather than fail on `no such column: embed_scheme`.
    with_seeded_brain(|| {
        seed_stamped("fact_old", "raw");
        let db = brain_db();
        db.execute_batch(
            "ALTER TABLE llm_wiki_entries DROP COLUMN embed_scheme;
             DELETE FROM llm_wiki_meta WHERE key = 'wisdom_active_scheme';
             DELETE FROM schema_version WHERE version >= 27;",
        )
        .unwrap();
        drop(db);

        // The pre-existing non-null row is backfilled `raw` by the migration.
        assert_status_counts(1, 0);
        assert_eq!(sweep_json()["remaining_raw"], 0);
        assert_status_counts(0, 1);
    });
}

fn stored_scheme() -> String {
    brain_db()
        .query_row(
            "SELECT value FROM llm_wiki_meta WHERE key = 'wisdom_active_scheme'",
            [],
            |r| r.get(0),
        )
        .unwrap()
}

/// I5 (#414): read-only openers run no write check; only the H2 opener
/// (`ct wisdom pending` through `wisdom_ctx`) activates.
#[test]
fn i5_read_only_openers_leave_raw_then_pending_flips() {
    with_seeded_brain(|| {
        // The fixture's seeding open is itself an activating host open (H1),
        // so put the flip-eligible brain back on `raw` (zero live rows;
        // the stub's `stub:constant8:instr1` floor is calibrated).
        brain_db()
            .execute(
                "UPDATE llm_wiki_meta SET value = 'raw' WHERE key = 'wisdom_active_scheme'",
                [],
            )
            .unwrap();
        assert_eq!(stored_scheme(), "raw");
        let out = run_ct(&["wisdom", "match", "--json", "--", "q"]);
        assert_eq!(out.status.code(), Some(0), "match: {:?}", out);
        assert_eq!(stored_scheme(), "raw", "wisdom match must not activate");

        let out = run_ct(&["wisdom", "brief", "--json"]);
        // Exit asserted (review fold): Some(0) proves `brief` ran to
        // completion on this fixture, so the raw-scheme check below is not
        // vacuous — an early error would exit nonzero and fail here first.
        assert_eq!(out.status.code(), Some(0), "brief: {:?}", out);
        assert_eq!(stored_scheme(), "raw", "wisdom brief must not activate");

        let out = run_ct(&["wisdom", "scheme", "status", "--json"]);
        assert_eq!(out.status.code(), Some(0), "status: {:?}", out);
        assert_eq!(stored_scheme(), "raw", "scheme status must not activate");

        // `doctor` is a config-only diagnostic: it resolves the brain paths
        // and reports on the config file, but never opens the DB (doctor/
        // mod.rs returns at the config gates). On this block-less fixture it
        // exits 3 before any DB access, so the no-activation property holds
        // structurally — there is no open to assert against. Pin the
        // documented exit contract instead of a vacuous stored_scheme check
        // (review fold; probe showed Ok(3) on this fixture). The `_to`
        // variant captures the report instead of writing to stdout, keeping
        // the test output clean.
        let mut report = Vec::new();
        let code = tauri_app_lib::doctor::run_doctor_to(&mut report).unwrap();
        assert_eq!(
            code, 3,
            "doctor on a block-less fixture must exit 3 (blocks absent)"
        );

        // The fixture config has no vault root, so V22 defers and the later
        // migrations never create `deposit_kick_state`: `pending`'s query may
        // exit 1 AFTER its H2 open. Assert exit codes {0, 1} so a failure
        // inside the command itself (crash, abort) still trips, then assert
        // the activation.
        let out = run_ct(&["wisdom", "pending"]);
        assert!(
            matches!(out.status.code(), Some(0) | Some(1)),
            "pending exit: {:?}",
            out.status.code()
        );
        assert_eq!(stored_scheme(), "instr1", "pending (H2) activates");
    });
}
