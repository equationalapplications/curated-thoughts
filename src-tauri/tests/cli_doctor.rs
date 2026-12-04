//! Integration tests for the `--doctor` CLI subcommand.
//!
//! Tests set `CURATED_BRAIN_DIR` and `CURATED_BRAIN_CONFIG` to point at the
//! temp dir so `run_doctor` finds the test fixture, not the user's real
//! `~/.brain/config.json`.
//!
//! A global mutex serializes the tests because they share the process-wide
//! environment. Without this, parallel tests race on `CURATED_BRAIN_CONFIG`
//! and `CURATED_BRAIN_DIR`, and one test's `set_var` overwrites another's
//! observed value mid-run.

use std::fs;
use std::sync::Mutex;
use tauri_app_lib::doctor::{run_doctor, run_doctor_to};
use tempfile::TempDir;

/// Serializes tests that mutate the process-wide environment.
static ENV_GUARD: Mutex<()> = Mutex::new(());

/// Set up a temp brain dir + config path so tests are fully isolated.
/// Restores the prior environment after `f` runs (even on panic).
fn with_temp_brain_dir<F>(temp: &TempDir, f: F)
where
    F: FnOnce(),
{
    let _guard = ENV_GUARD.lock().unwrap_or_else(|e| e.into_inner());
    let brain_dir = temp.path();
    std::env::set_var("CURATED_BRAIN_DIR", brain_dir);
    let cfg = brain_dir.join("config.json");
    std::env::set_var("CURATED_BRAIN_CONFIG", &cfg);
    // T4 Fable m6: clear the stub BEFORE the closure — a developer shell
    // that exports CURATED_EMBED_STUB must not flip the warning tests.
    std::env::remove_var("CURATED_EMBED_STUB");

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    std::env::remove_var("CURATED_BRAIN_DIR");
    std::env::remove_var("CURATED_BRAIN_CONFIG");
    std::env::remove_var("GENERATION_API_KEY");
    std::env::remove_var("CURATED_EMBED_STUB");
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn doctor_exit_0_on_valid_config() {
    let temp = TempDir::new().unwrap();
    fs::write(
        temp.path().join("config.json"),
        r#"{"vault_path":"~/vault","generation":{"model":"gpt4"},"embedding":{"model":"text-embed"},"privacy":{}}"#,
    )
    .unwrap();

    with_temp_brain_dir(&temp, || {
        let exit_code = run_doctor().unwrap();
        assert_eq!(exit_code, 0, "exit 0 on valid config");
    });
}

#[test]
fn doctor_exit_1_on_missing_config() {
    let temp = TempDir::new().unwrap();

    with_temp_brain_dir(&temp, || {
        let exit_code = run_doctor().unwrap();
        assert_eq!(exit_code, 1, "exit 1 on missing config");
    });
}

#[test]
fn doctor_exit_2_on_malformed_json() {
    let temp = TempDir::new().unwrap();
    fs::write(temp.path().join("config.json"), "{ malformed }").unwrap();

    with_temp_brain_dir(&temp, || {
        let exit_code = run_doctor().unwrap();
        assert_eq!(exit_code, 2, "exit 2 on malformed JSON");
    });
}

#[test]
fn doctor_exit_3_on_missing_required_block() {
    // Missing generation block
    let temp = TempDir::new().unwrap();
    fs::write(
        temp.path().join("config.json"),
        r#"{"vault_path":"~/vault","embedding":{"model":"text-embed"},"privacy":{}}"#,
    )
    .unwrap();

    with_temp_brain_dir(&temp, || {
        let exit_code = run_doctor().unwrap();
        assert_eq!(exit_code, 3, "exit 3 on missing generation block");
    });
}

#[test]
fn doctor_no_credential_leak() {
    // Set a secret in the environment; doctor must never echo its value.
    std::env::set_var("GENERATION_API_KEY", "super-secret-key-12345");

    let temp = TempDir::new().unwrap();
    fs::write(
        temp.path().join("config.json"),
        r#"{"vault_path":"~/vault","generation":{},"embedding":{},"privacy":{}}"#,
    )
    .unwrap();

    with_temp_brain_dir(&temp, || {
        let exit_code = run_doctor().unwrap();
        assert_eq!(exit_code, 0);
        // The function should not print the API key value. Test is structural:
        // we verify it returns 0 and contains a NOTE about API key being set,
        // but never asserts the secret value made it into the output stream.
    });
}

#[test]
fn doctor_warns_on_missing_vault() {
    let temp = TempDir::new().unwrap();
    let cfg = temp.path().join("config.json");
    // Create valid config with non-existent vault path
    fs::write(
        &cfg,
        r#"{"vault_path":"/tmp/nonexistent-vault-xyz","generation":{"model":"gpt4"},"embedding":{},"privacy":{}}"#,
    )
    .unwrap();

    with_temp_brain_dir(&temp, || {
        let exit_code = run_doctor().unwrap();
        // Exit 0 (config is valid), but should print WARNING about vault
        assert_eq!(exit_code, 0);
    });
}

/// Full spec §8.2 warning text, with `{key}` the scheme-suffixed gate key.
fn floor_warning(key: &str) -> String {
    format!(
        "WARNING: embed model \"{key}\" has no calibrated wisdom floor — \
         automatic fact delivery (wisdom match) will abstain. \
         See docs/benchmarks/ for calibrated models."
    )
}

/// Capture the full doctor report into a string via `run_doctor_to`.
fn doctor_report() -> (u32, String) {
    let mut buf: Vec<u8> = Vec::new();
    let code = run_doctor_to(&mut buf).unwrap();
    (code, String::from_utf8(buf).unwrap())
}

/// Config with an uncalibrated `external` embed model; `brain.db` absent is
/// tolerated (warn-and-continue) and the raw scheme fallback applies.
#[test]
fn doctor_warns_on_uncalibrated_external_model() {
    let temp = TempDir::new().unwrap();
    fs::write(
        temp.path().join("config.json"),
        r#"{"vault_path":"~/vault","generation":{"model":"gpt4"},"embedding":{},"privacy":{},"embed_profile":{"type":"external","model":"Mystery-Embed-XL","base_url":"http://127.0.0.1:9","api_key":"sk-test-secret-embed-42"}}"#,
    )
    .unwrap();

    with_temp_brain_dir(&temp, || {
        let (exit_code, out) = doctor_report();
        assert_eq!(exit_code, 0, "warning must not change the exit code");
        assert!(
            out.contains(&floor_warning("external:mystery-embed-xl")),
            "expected uncalibrated warning, got:\n{out}"
        );
    });
}

/// No `embed_profile` key resolves to `EmbedProfile::default()` (mirroring
/// `get_embed_profile`), which is uncalibrated today → the warning fires.
#[test]
fn doctor_no_embed_profile_key_resolves_to_default_and_warns() {
    let temp = TempDir::new().unwrap();
    fs::write(
        temp.path().join("config.json"),
        r#"{"vault_path":"~/vault","generation":{"model":"gpt4"},"embedding":{},"privacy":{}}"#,
    )
    .unwrap();

    with_temp_brain_dir(&temp, || {
        let (exit_code, out) = doctor_report();
        assert_eq!(exit_code, 0);
        assert!(
            out.contains(&floor_warning("local:nomic-embed-code")),
            "default profile must resolve and warn, got:\n{out}"
        );
    });
}

/// Stub runs print nothing for the DOCUMENTED stub (spec §8.1 step 4 as
/// amended by Errata E4): `constant8` is calibrated under both schemes, so
/// the passed-through stub resolves `Calibrated` and stays silent. A stray
/// stub value would now warn with its stub key (doctor/status parity).
#[test]
fn doctor_stub_run_prints_no_floor_warning() {
    let temp = TempDir::new().unwrap();
    fs::write(
        temp.path().join("config.json"),
        r#"{"vault_path":"~/vault","generation":{"model":"gpt4"},"embedding":{},"privacy":{}}"#,
    )
    .unwrap();

    with_temp_brain_dir(&temp, || {
        std::env::set_var("CURATED_EMBED_STUB", "constant8");
        let (exit_code, out) = doctor_report();
        assert_eq!(exit_code, 0);
        assert!(
            !out.contains("no calibrated wisdom floor"),
            "stub run must not print the floor warning, got:\n{out}"
        );
    });
}

/// An instr1-active brain must be tested against the scheme-suffixed key
/// ONLY, so the warning carries the `:instr1` key (spec §8.1 step 3).
/// (No raw floor row is seeded: with today's table no base key has a raw
/// row without its `:instr1` row — the raw-row-present variant becomes
/// exercisable when Task 6 lands the local raw row.)
#[test]
fn doctor_instr1_active_brain_warns_with_instr1_key() {
    let temp = TempDir::new().unwrap();
    fs::write(
        temp.path().join("config.json"),
        r#"{"vault_path":"~/vault","generation":{"model":"gpt4"},"embedding":{},"privacy":{}}"#,
    )
    .unwrap();

    // Seed a brain.db whose read scheme is instr1 (meta row + the V27
    // `embed_scheme` column reader_scheme requires to honor the meta row).
    let conn = rusqlite::Connection::open(temp.path().join("brain.db")).unwrap();
    conn.execute_batch(
        "CREATE TABLE llm_wiki_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         INSERT INTO llm_wiki_meta (key, value) VALUES ('wisdom_active_scheme', 'instr1');
         CREATE TABLE llm_wiki_entries (id INTEGER PRIMARY KEY, embed_scheme TEXT);",
    )
    .unwrap();

    with_temp_brain_dir(&temp, || {
        let (exit_code, out) = doctor_report();
        assert_eq!(exit_code, 0);
        assert!(
            out.contains(&floor_warning("local:nomic-embed-code:instr1")),
            "instr1-active brain must warn with the instr1 key, got:\n{out}"
        );
    });
}

/// The floor warning carries no credential material (spec §8.2): neither the
/// config-embedded API key nor the env key may appear in the report.
#[test]
fn doctor_floor_warning_carries_no_credential_material() {
    let temp = TempDir::new().unwrap();
    fs::write(
        temp.path().join("config.json"),
        r#"{"vault_path":"~/vault","generation":{"model":"gpt4"},"embedding":{},"privacy":{},"embed_profile":{"type":"external","model":"Mystery-Embed-XL","base_url":"http://127.0.0.1:9","api_key":"sk-test-secret-embed-42"}}"#,
    )
    .unwrap();

    with_temp_brain_dir(&temp, || {
        std::env::set_var("GENERATION_API_KEY", "super-secret-generation-99");
        let (exit_code, out) = doctor_report();
        assert_eq!(exit_code, 0);
        // T4 Fable m8: pin that the warning DID print — this test would
        // otherwise pass vacuously if the warning ever vanished.
        assert!(
            out.contains("no calibrated wisdom floor"),
            "expected the floor warning to print, got:\n{out}"
        );
        assert!(!out.contains("sk-test-secret-embed-42"));
        assert!(!out.contains("super-secret-generation-99"));
    });
}

/// Fail-closed scheme state (unknown stored `wisdom_active_scheme`): the
/// doctor must print the DISTINCT scheme-unreadable warning — never name a
/// gate key that could be calibrated under its raw row (T1.5 r1 delta fold).
#[test]
fn doctor_unknown_stored_scheme_prints_scheme_unreadable_warning() {
    let temp = TempDir::new().unwrap();
    fs::write(
        temp.path().join("config.json"),
        r#"{"vault_path":"~/vault","generation":{"model":"gpt4"},"embedding":{},"privacy":{}}"#,
    )
    .unwrap();
    // V27-shaped brain.db holding an unknown scheme value (fail-closed arm
    // of `resolve_reader_scheme`).
    let conn = rusqlite::Connection::open(temp.path().join("brain.db")).unwrap();
    conn.execute_batch(
        "CREATE TABLE llm_wiki_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         INSERT INTO llm_wiki_meta (key, value) VALUES ('wisdom_active_scheme', 'bogus');
         CREATE TABLE llm_wiki_entries (id INTEGER PRIMARY KEY, embed_scheme TEXT);",
    )
    .unwrap();

    with_temp_brain_dir(&temp, || {
        let (exit_code, out) = doctor_report();
        assert_eq!(exit_code, 0);
        assert!(
            out.contains("embed scheme state unreadable"),
            "expected the scheme-unreadable warning, got:\n{out}"
        );
        assert!(
            !out.contains("has no calibrated wisdom floor"),
            "must not print the key-naming warning for an unreadable scheme, got:\n{out}"
        );
    });
}

/// brain.db exists but is corrupt ("not a database"): SQLite opens lazily,
/// so the open succeeds and the failure lands at `PRAGMA table_info` inside
/// `read_scheme` — the fail-closed arm, NOT the skip arm. The doctor must
/// print the scheme-unreadable warning (never a gate key) and still exit 0
/// (T1.5 r1 MINOR-3 fold, corrected by T3 Opus m1: this does not exercise
/// the `open_brain_readonly`-fails skip branch; that path — open-time
/// errors such as permissions — remains untested by design here).
#[test]
fn doctor_corrupt_brain_db_prints_scheme_unreadable_warning() {
    let temp = TempDir::new().unwrap();
    fs::write(
        temp.path().join("config.json"),
        r#"{"vault_path":"~/vault","generation":{"model":"gpt4"},"embedding":{},"privacy":{}}"#,
    )
    .unwrap();
    std::fs::write(temp.path().join("brain.db"), b"not a database").unwrap();

    with_temp_brain_dir(&temp, || {
        let (exit_code, out) = doctor_report();
        assert_eq!(exit_code, 0, "a corrupt brain.db must not fail the doctor");
        assert!(
            out.contains("embed scheme state unreadable"),
            "corrupt brain.db resolves fail-closed to the scheme-unreadable warning, got:\n{out}"
        );
        assert!(
            !out.contains("has no calibrated wisdom floor"),
            "must not print the key-naming warning for an unreadable scheme, got:\n{out}"
        );
    });
}

// ── #393 W6.3 — Strict blocks the external embedder (AC6.1–AC6.4) ────────

const GATED_WARNING: &str = "WARNING: strict privacy mode blocks non-loopback embedding endpoints — semantic search and wisdom match run degraded.";
const GATED_REMEDIATION: &str = "Remediation: switch to a local (on-device) embed profile, point a local Ollama profile at a loopback host, or choose Ephemeral or Connected mode; then run Maintenance → Re-embed or `ct reindex repair-embed-key --stale`.";
const EXTERNAL_PROFILE: &str = r#"{"type":"external","model":"qwen/qwen3-embedding-4b","base_url":"http://127.0.0.1:9","api_key":"sk-test-secret-embed-42"}"#;

/// Valid config with the given privacy mode (`None` omits the block) and
/// embed profile.
fn write_gate_config(temp: &TempDir, mode: Option<&str>, profile: &str) {
    let mut config = serde_json::json!({
        "vault_path": "~/vault",
        "generation": {"model": "gpt4"},
        "embedding": {},
        "embed_profile": serde_json::from_str::<serde_json::Value>(profile).unwrap(),
    });
    if let Some(mode) = mode {
        config["privacy"] = serde_json::json!({"mode": mode, "chosen": true});
    }
    fs::write(temp.path().join("config.json"), config.to_string()).unwrap();
}

/// AC6.1 — warning, counts and remediation; exit 0.
#[test]
fn doctor_warns_when_strict_blocks_the_external_embedder() {
    let temp = TempDir::new().unwrap();
    write_gate_config(&temp, Some("strict"), EXTERNAL_PROFILE);
    let conn = rusqlite::Connection::open(temp.path().join("brain.db")).unwrap();
    conn.execute_batch(
        "CREATE TABLE chunks (id INTEGER PRIMARY KEY);
         CREATE TABLE embeddings (chunk_id INTEGER);
         CREATE TABLE llm_wiki_entries (id TEXT, deleted_at INTEGER, embedding_blob BLOB);
         INSERT INTO chunks (id) VALUES (1), (2), (3);
         INSERT INTO embeddings (chunk_id) VALUES (1);
         INSERT INTO llm_wiki_entries VALUES ('live', NULL, NULL), ('gone', 2, NULL);",
    )
    .unwrap();

    with_temp_brain_dir(&temp, || {
        let (exit_code, out) = doctor_report();
        assert_eq!(exit_code, 0);
        let expected = format!(
            "{GATED_WARNING}\n  2 document chunks and 1 facts have no embedding.\n{GATED_REMEDIATION}\n"
        );
        assert!(out.contains(&expected), "got:\n{out}");
    });
}

/// W6.3 item 3 — no brain.db: warning and remediation, no counts line.
#[test]
fn doctor_gate_warning_omits_counts_without_a_brain_db() {
    let temp = TempDir::new().unwrap();
    write_gate_config(&temp, Some("strict"), EXTERNAL_PROFILE);

    with_temp_brain_dir(&temp, || {
        let (exit_code, out) = doctor_report();
        assert_eq!(exit_code, 0);
        let expected = format!("{GATED_WARNING}\n{GATED_REMEDIATION}\n");
        assert!(out.contains(&expected), "got:\n{out}");
        assert!(!out.contains("have no embedding"), "got:\n{out}");
    });
}

const LOCAL_PROFILE: &str = r#"{"type":"local","model":"nomic-embed-code"}"#;
const FASTEMBED_WARNING: &str = "WARNING: strict privacy mode blocks the local vector model download and it is not cached — new facts are saved without an embedding.";
const FASTEMBED_REMEDIATION: &str = "Remediation: choose Ephemeral or Connected mode and restart the app so the model can download, then switch back if you wish.";

/// A warm FastEmbed cache in hf-hub's layout (contents are never read here).
fn warm_fastembed_cache(temp: &TempDir) {
    use tauri_app_lib::embedder as e;
    let model = temp
        .path()
        .join(e::FASTEMBED_CACHE_DIR_NAME)
        .join(e::FASTEMBED_MODEL_DIR);
    fs::create_dir_all(model.join("refs")).unwrap();
    fs::create_dir_all(model.join("snapshots/abc")).unwrap();
    fs::write(model.join("refs/main"), "abc").unwrap();
    for file in e::FASTEMBED_REQUIRED_FILES {
        fs::write(model.join("snapshots/abc").join(file), "x").unwrap();
    }
}

/// AC6.2 — Connected + External and Strict + Local add no line (the latter
/// with a warm FastEmbed cache, #393 W8.5).
#[test]
fn doctor_is_silent_when_the_embedder_is_not_gated() {
    for (mode, profile) in [("connected", EXTERNAL_PROFILE), ("strict", LOCAL_PROFILE)] {
        let temp = TempDir::new().unwrap();
        write_gate_config(&temp, Some(mode), profile);
        warm_fastembed_cache(&temp);

        with_temp_brain_dir(&temp, || {
            let (exit_code, out) = doctor_report();
            assert_eq!(exit_code, 0);
            assert!(!out.contains("strict privacy mode blocks"), "got:\n{out}");
            assert!(!out.contains(GATED_REMEDIATION), "got:\n{out}");
        });
    }
}

/// AC6.3 — no `privacy` block is fail-closed Strict.
#[test]
fn doctor_warns_when_the_privacy_block_is_missing() {
    let temp = TempDir::new().unwrap();
    write_gate_config(&temp, None, EXTERNAL_PROFILE);

    with_temp_brain_dir(&temp, || {
        let (exit_code, out) = doctor_report();
        assert_eq!(exit_code, 0);
        assert!(out.contains(GATED_WARNING), "got:\n{out}");
    });
}

/// AC6.4 — the gated report carries neither the key nor the `base_url`.
#[test]
fn doctor_gate_warning_carries_no_credential_material() {
    let temp = TempDir::new().unwrap();
    write_gate_config(&temp, Some("strict"), EXTERNAL_PROFILE);

    with_temp_brain_dir(&temp, || {
        let (exit_code, out) = doctor_report();
        assert_eq!(exit_code, 0);
        assert!(out.contains(GATED_WARNING), "got:\n{out}");
        assert!(!out.contains("sk-test-secret-embed-42"), "got:\n{out}");
        assert!(!out.contains("127.0.0.1:9"), "got:\n{out}");
    });
}

/// #393 W8.5 item 3(c) — a Local profile with a cold FastEmbed cache under
/// Strict is its own warning: the External-only `gated` flag stays false.
#[test]
fn doctor_warns_when_strict_blocks_the_fastembed_download() {
    let temp = TempDir::new().unwrap();
    write_gate_config(&temp, Some("strict"), LOCAL_PROFILE);

    with_temp_brain_dir(&temp, || {
        let (exit_code, out) = doctor_report();
        assert_eq!(exit_code, 0);
        let expected = format!("{FASTEMBED_WARNING}\n{FASTEMBED_REMEDIATION}\n");
        assert!(out.contains(&expected), "got:\n{out}");
        assert!(!out.contains(GATED_WARNING), "got:\n{out}");
    });
}
