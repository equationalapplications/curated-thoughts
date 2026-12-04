//! #346 W3 (#328), end to end through the spawned `ct`: a proposed
//! supersession is applied by the ingest kick, with no generation model.
//! Stub embeddings keep ingest and matching offline.

mod common;

use common::{brain_db, run_ct};
use tauri_app_lib::db::commit::librarian_source_ref_token;
use tauri_app_lib::db::connection::AppDb;
use tauri_app_lib::retrieval;
use temp_env::with_vars;
use tempfile::tempdir;

const NEW_BODY: &str = "The deploy port is 9090.";

/// A brain with a vault, stub embeddings and one agent-tier fact.
fn with_brain_and_target<F: FnOnce()>(f: F) {
    let brain = tempdir().unwrap();
    let vault = tempdir().unwrap();
    let brain_dir = brain.path().to_str().unwrap().to_string();
    with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain_dir.as_str())),
            ("CURATED_EMBED_STUB", Some("constant8")),
            ("CURATED_BRAIN_CONFIG", None),
            ("CURATED_BRAIN_DB", None),
        ],
        || {
            std::fs::write(
                brain.path().join("config.json"),
                serde_json::json!({ "vault_path": vault.path() }).to_string(),
            )
            .unwrap();
            let paths = retrieval::resolve_brain_paths();
            drop(
                AppDb::open_with_config(&paths.db_path, &paths.config_path)
                    .expect("writable brain db open"),
            );
            common::seed_entity("ent_t");
            common::seed_fact("fact_t");
            brain_db()
                .execute(
                    "UPDATE llm_wiki_entries SET source_ref = ?1 WHERE id = 'fact_t'",
                    [librarian_source_ref_token("fact_t")],
                )
                .unwrap();
            f();
        },
    );
}

fn json_of(args: &[&str]) -> serde_json::Value {
    let out = run_ct(args);
    assert!(
        out.status.success(),
        "ct {args:?} failed: {} stderr={}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Returns the deposit's vault-relative path.
fn propose() -> String {
    let token = librarian_source_ref_token("fact_t");
    let v = json_of(&[
        "wisdom",
        "propose-supersession",
        "--ref",
        &token,
        "--title",
        "Deploy port",
        "--body",
        NEW_BODY,
        "--reason",
        "the port moved",
        "--yes",
    ]);
    v["path"].as_str().unwrap().to_string()
}

#[test]
fn propose_supersession_then_status_reads_ingested() {
    with_brain_and_target(|| {
        let path = propose();
        let status = json_of(&["wisdom", "status", &path, "--json"]);
        assert_eq!(status["state"], "ingested", "{status}");
        assert_eq!(status["outcome"]["verdict"], "retire", "{status}");
    });
}

/// #346 W6.1: a correction note takes effect at once and, end to end, waits in
/// the person's signature list.
#[test]
fn correction_note_flags_apply_and_wait_for_a_signature() {
    with_brain_and_target(|| {
        let token = librarian_source_ref_token("fact_t");
        let v = json_of(&[
            "wisdom",
            "propose-supersession",
            "--ref",
            &token,
            "--title",
            "Deploy port",
            "--body",
            NEW_BODY,
            "--reason",
            "the port moved",
            "--attributed-speaker",
            "kurt",
            "--attribution-kind",
            "verbatim",
            "--attribution-source",
            "discord:123",
            "--yes",
        ]);
        let path = v["path"].as_str().unwrap();
        let status = json_of(&["wisdom", "status", path, "--json"]);
        assert_eq!(status["outcome"]["verdict"], "retire", "{status}");
        let waiting = tauri_app_lib::db::queue::signature_list(&brain_db()).unwrap();
        assert_eq!(waiting.len(), 1, "{waiting:?}");
        assert_eq!(waiting[0].body, NEW_BODY);
        assert_eq!(waiting[0].attributed_speaker.as_deref(), Some("kurt"));
    });
}

#[test]
fn wisdom_match_delivers_replacement_as_correction() {
    with_brain_and_target(|| {
        propose();
        let v = json_of(&[
            "wisdom",
            "match",
            "--single-stage",
            "--json",
            "--exclude=fact_t",
            "--",
            "deploy port",
        ]);
        let corrections = v["corrections"].to_string();
        assert!(
            corrections.contains(NEW_BODY) && corrections.contains("fact_t"),
            "a caller holding the old id receives the replacement: {v}"
        );
    });
}
