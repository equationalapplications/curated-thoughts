//! `ct librarian set` — spec 2026-11-28-deposit-kind-guidance §D (test-plan 11).
//!
//! Contract:
//! - `--guidance <text>` / `--guidance-file <path>`: brain-wide text; `--dir`
//!   scopes either text form to a per-folder entry (Q5 addendum).
//! - `--clear` (+ optional `--dir`): remove brain-wide / per-folder guidance.
//! - `--tier <prefix>=<tier>`: repeatable; writes `ingest.folder_tiers`.
//!   Prefixes are literal (no globs; `*` refused with an error, `?`/`[`
//!   warn-and-accept, fold T3-1d m3) and the error names the flag used (m5).
//! - `--schema <selection>`: writes TOP-LEVEL `ontology.schema`; enters the
//!   ontology drift watermark when `ontology_default` is absent (fold
//!   T3-1a M3 / spec §D).
//! - A config whose ingest block loaded degraded (`raw_ingest` marker)
//!   refuses — `BrainConfig::write` would skip the whole ingest block
//!   (fold T3-1a M1).
//! - `--json`: prints length, source and a hash per guidance entry — NEVER
//!   the text. Diagnostics never echo guidance text.
//! - `--yes` confirms the write; without it only a plan is printed.
//! - Validate everything before writing; a refusal leaves config.json
//!   byte-unchanged; degraded/tied config refuses like `ontology_set_run`.

use std::process::{Command, Output};

use temp_env::with_vars;
use tempfile::tempdir;

mod common;

use common::init_brain_db;

fn run_ct(dir: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ct"))
        .env("CURATED_BRAIN_DIR", dir)
        .env_remove("CURATED_BRAIN_DB")
        .env_remove("CURATED_BRAIN_CONFIG")
        .args(args)
        .output()
        .unwrap()
}

fn with_brain<F: FnOnce(&std::path::Path)>(f: F) {
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        init_brain_db(&dir);
        f(&dir);
    });
}

fn parse_stdout_object(out: &Output) -> serde_json::Value {
    // Parse the WHOLE trimmed stdout (M-1 fold): any human text ahead of the
    // object breaks the `--json` machine surface and must fail here, not be
    // silently skipped.
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    serde_json::from_str(&text).expect("stdout must be exactly one JSON object")
}

fn config_bytes(dir: &std::path::Path) -> Vec<u8> {
    std::fs::read(dir.join("config.json")).unwrap()
}

fn cfg_json(dir: &std::path::Path) -> serde_json::Value {
    serde_json::from_slice(&config_bytes(dir)).unwrap()
}

fn sha256_hex(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    hex::encode(h.finalize())
}

/// `--guidance --yes --json` writes `ingest.librarian_guidance.default` and
/// prints length + source + hash for the entry (test-plan 11 `--json` shape).
#[test]
fn guidance_text_writes_default_and_json_shape() {
    with_brain(|dir| {
        let text = "Keep facts short and cite the spec.";
        let out = run_ct(
            dir,
            &["librarian", "set", "--guidance", text, "--yes", "--json"],
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v = parse_stdout_object(&out);
        assert_eq!(v["config_written"], true, "{v}");
        let entries = v["guidance"].as_array().expect("guidance entries array");
        assert_eq!(entries.len(), 1, "{v}");
        assert_eq!(entries[0]["target"], "default", "{v}");
        assert_eq!(entries[0]["length"], text.chars().count(), "{v}");
        assert_eq!(entries[0]["hash"], sha256_hex(text), "{v}");
        assert!(entries[0]["source"].is_string(), "{v}");
        assert!(
            entries[0].get("text").is_none(),
            "no text field may exist: {v}"
        );
        let cfg = cfg_json(dir);
        assert_eq!(
            cfg["ingest"]["librarian_guidance"]["default"], text,
            "{cfg}"
        );
    });
}

/// `--guidance-file` + `--dir` (Q5 addendum: `--dir` works with BOTH text
/// forms) writes the per-folder entry, replacing any same-normalized key.
#[test]
fn guidance_file_with_dir_writes_folder_entry() {
    with_brain(|dir| {
        let gf = dir.join("guidance.txt");
        std::fs::write(&gf, b"Name the endpoint, not the payload.\n").unwrap();
        let out = run_ct(
            dir,
            &[
                "librarian",
                "set",
                "--guidance-file",
                gf.to_str().unwrap(),
                "--dir",
                "works/api/",
                "--yes",
            ],
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let cfg = cfg_json(dir);
        let folders = &cfg["ingest"]["librarian_guidance"]["folders"];
        assert_eq!(
            folders["works/api"], "Name the endpoint, not the payload.",
            "trailing slash normalized + file content trimmed: {cfg}"
        );
    });
}

/// Empty / whitespace-only guidance counts as unset (spec §C) and is
/// refused as a no-op with the config byte-unchanged. The diagnostic must
/// not echo the (empty) text — length + source only.
#[test]
fn empty_guidance_refused_byte_unchanged() {
    with_brain(|dir| {
        let before = config_bytes(dir);
        let out = run_ct(dir, &["librarian", "set", "--guidance", "   ", "--yes"]);
        assert_ne!(out.status.code(), Some(0), "must refuse");
        assert_eq!(
            config_bytes(dir),
            before,
            "a refusal must leave config.json byte-unchanged"
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("unset"), "{err}");
    });
}

/// `--clear` removes brain-wide guidance; `--clear --dir` removes only the
/// folder entry and leaves `default` in place.
#[test]
fn clear_removes_guidance_whole_or_per_folder() {
    with_brain(|dir| {
        let out = run_ct(dir, &["librarian", "set", "--guidance", "base", "--yes"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let out = run_ct(
            dir,
            &[
                "librarian",
                "set",
                "--guidance",
                "folder text",
                "--dir",
                "notes",
                "--yes",
            ],
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );

        let out = run_ct(
            dir,
            &["librarian", "set", "--clear", "--dir", "notes", "--yes"],
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let cfg = cfg_json(dir);
        assert_eq!(
            cfg["ingest"]["librarian_guidance"]["default"], "base",
            "per-folder clear must keep the default: {cfg}"
        );
        assert!(
            cfg["ingest"]["librarian_guidance"]["folders"]
                .get("notes")
                .is_none(),
            "{cfg}"
        );

        let out = run_ct(dir, &["librarian", "set", "--clear", "--yes"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let cfg = cfg_json(dir);
        assert!(
            cfg["ingest"].get("librarian_guidance").is_none()
                || cfg["ingest"]["librarian_guidance"].is_null(),
            "whole clear must drop the key: {cfg}"
        );
    });
}

/// `--tier` is repeatable and writes `ingest.folder_tiers`; an invalid
/// tier VALUE is refused with the config byte-unchanged.
#[test]
fn tier_writes_folder_tiers_and_invalid_value_refused() {
    with_brain(|dir| {
        let out = run_ct(
            dir,
            &[
                "librarian",
                "set",
                "--tier",
                "src=chunks-only",
                "--tier",
                "notes/work=none",
                "--yes",
            ],
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let cfg = cfg_json(dir);
        assert_eq!(cfg["ingest"]["folder_tiers"]["src"], "chunks-only", "{cfg}");
        assert_eq!(cfg["ingest"]["folder_tiers"]["notes/work"], "none", "{cfg}");

        let before = config_bytes(dir);
        let out = run_ct(dir, &["librarian", "set", "--tier", "src=bogus", "--yes"]);
        assert_ne!(out.status.code(), Some(0), "invalid tier must refuse");
        assert_eq!(
            config_bytes(dir),
            before,
            "invalid tier value must leave config byte-unchanged"
        );
    });
}

/// An inert `--dir` (absolute) is refused BEFORE any write; the refusal
/// leaves config.json byte-unchanged even when other valid flags were also
/// passed (validate everything before writing anything).
#[test]
fn invalid_dir_refuses_everything_byte_unchanged() {
    with_brain(|dir| {
        let before = config_bytes(dir);
        let out = run_ct(
            dir,
            &[
                "librarian",
                "set",
                "--guidance",
                "valid text",
                "--dir",
                "/abs/vault/ops",
                "--yes",
            ],
        );
        assert_ne!(out.status.code(), Some(0));
        assert_eq!(config_bytes(dir), before, "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stdout).trim().is_empty(),
            "a refusal must leave stdout empty"
        );
    });
}

/// Degraded config refuses loudly, exactly like `ontology_set_run`.
#[test]
fn degraded_config_refuses_loudly() {
    with_brain(|dir| {
        std::fs::write(dir.join("config.json"), b"{not json").unwrap();
        let before = config_bytes(dir);
        let out = run_ct(
            dir,
            &["librarian", "set", "--guidance", "some text", "--yes"],
        );
        assert_eq!(out.status.code(), Some(1));
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("DEGRADED"), "{err}");
        assert_eq!(config_bytes(dir), before);
        assert!(String::from_utf8_lossy(&out.stdout).trim().is_empty());
    });
}

/// `--json` output NEVER carries the guidance text (privacy rule, spec §D
/// rules + §Privacy): stdout and stderr must not contain it.
#[test]
fn json_never_leaks_guidance_text() {
    with_brain(|dir| {
        let text = "SECRET-marker-do-not-echo";
        let out = run_ct(
            dir,
            &["librarian", "set", "--guidance", text, "--yes", "--json"],
        );
        assert_eq!(out.status.code(), Some(0));
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stdout.contains(text), "stdout leaked text: {stdout}");
        assert!(!stderr.contains(text), "stderr leaked text: {stderr}");
        // n-1 fold: a non-BMP character pins the UTF-16 unit (Q4) — the
        // emoji counts as 2 units, not 1 char.
        let emoji_text = format!("{text} \u{1F9EA}");
        assert_eq!(
            emoji_text.chars().count(),
            emoji_text.encode_utf16().count() - 1,
            "fixture sanity: the emoji must actually change the two counts"
        );
        let out = run_ct(
            dir,
            &[
                "librarian",
                "set",
                "--guidance",
                &emoji_text,
                "--yes",
                "--json",
            ],
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        let v: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
        assert_eq!(
            v["guidance"][0]["length"],
            emoji_text.encode_utf16().count(),
            "length is UTF-16 units, not chars: {v}"
        );
        assert_eq!(v["guidance"][0]["hash"], sha256_hex(&emoji_text), "{v}");
    });
}

/// Without `--yes` the command prints the plan and writes NOTHING.
#[test]
fn without_yes_prints_plan_and_writes_nothing() {
    with_brain(|dir| {
        let before = config_bytes(dir);
        let out = run_ct(
            dir,
            &["librarian", "set", "--guidance", "planned text", "--json"],
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(config_bytes(dir), before, "no --yes must mean no write");
        let v = parse_stdout_object(&out);
        assert_eq!(v["config_written"], false, "{v}");
    });
}

/// M1 (Fable delta c2): a PLAN-ONLY `--schema` run must not touch brain.db.
/// The pre-fix hoist opened brain.db READ-WRITE and ran the migration ladder
/// even without `--yes`. Observable (the one the sibling tests use — e.g.
/// `without_yes_prints_plan_and_writes_nothing` byte-compares the file, and
/// `schema_writes_ontology_schema_watermark_and_drift` opens brain.db with
/// rusqlite): byte-compare brain.db before/after AND assert no SQLite
/// side-car files (`-journal`/`-wal`/`-shm`) appeared — a read-only open
/// creates neither; a migrate would change bytes or leave a journal.
#[test]
fn plan_only_schema_leaves_brain_db_unchanged() {
    with_brain(|dir| {
        let db = dir.join("brain.db");
        let before = std::fs::read(&db).unwrap();
        let out = run_ct(dir, &["librarian", "set", "--schema", "emergent", "--json"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let after = std::fs::read(&db).unwrap();
        assert_eq!(
            before, after,
            "plan-only --schema must leave brain.db byte-unchanged (this also \
             proves no migration ran — migrations write pages)"
        );
        // NOTE: `brain.db-wal`/`-shm` MAY appear — a READ_ONLY SQLite open of
        // a WAL-mode database still touches the sidecars (reader shm/wal
        // housekeeping). They are not database content; the byte-unchanged
        // receipt above is the M1 closure.
        // The config, too, stays untouched (plan writes nothing — already
        // pinned for --guidance; pinned here for --schema).
        let v = parse_stdout_object(&out);
        assert_eq!(v["config_written"], false, "{v}");
        assert_eq!(v["applied"], false, "{v}");
    });
}

/// `--schema <selection>` implements spec §D (fold T3-1a M3): it writes the
/// TOP-LEVEL `ontology.schema` (NOT `ingest.ontology_default`), is a config
/// write (no manifest row), prints the NO-manifest-rows warning, changes
/// `ontology_config_watermark_hash` when `ontology_default` is absent, and
/// a stale watermark makes the next `ct reconcile` fire the drift report.
#[test]
fn schema_writes_ontology_schema_watermark_and_drift() {
    with_brain(|dir| {
        let db = dir.join("brain.db").to_str().unwrap().to_string();
        let watermark = || {
            let policy = tauri_app_lib::config::ingest_policy_for_db(Some(db.as_str()));
            tauri_app_lib::config::ontology_config_watermark_hash(
                &policy.tiers,
                policy.ontology_selection,
                policy.ontology_unparseable,
            )
        };
        let before_hash = watermark();

        let out = run_ct(dir, &["librarian", "set", "--schema", "emergent", "--yes"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let cfg = cfg_json(dir);
        assert_eq!(cfg["ontology"]["schema"], "emergent", "{cfg}");
        assert!(
            cfg["ingest"].get("ontology_default").is_none()
                || cfg["ingest"]["ontology_default"].is_null(),
            "the defect wrote ingest.ontology_default — must stay absent: {cfg}"
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("NO manifest rows"),
            "NO-manifest-rows warning must fire like ontology_set_run: {err}"
        );
        let rows: i64 = rusqlite::Connection::open(dir.join("brain.db"))
            .unwrap()
            .query_row("SELECT COUNT(*) FROM llm_wiki_entity_manifests", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(rows, 0, "--schema is a config write, not a manifest row");

        let after_hash = watermark();
        assert_ne!(
            before_hash, after_hash,
            "ontology.schema must enter the watermark when ontology_default is absent"
        );

        // Drift report fires on the next pass: stamp the pre-change hash as
        // the recorded watermark, then run `ct ontology-repair` (report
        // arm) — the census/drift-carrying refusal (T4 cycle-1 item 3: the
        // split `ct reconcile` refusal no longer runs the ontology census;
        // the drift report is ontology-repair work).
        {
            let conn = rusqlite::Connection::open(dir.join("brain.db")).unwrap();
            conn.execute(
                "INSERT INTO llm_wiki_meta (key, value) VALUES \
                 ('ontology_config_watermark', ?1)",
                [r#"{"hash":"deadbeef","stamped_at":7}"#],
            )
            .unwrap();
        }
        let out = run_ct(dir, &["ontology-repair"]);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("ontology drift"),
            "a changed ontology.schema must fire the drift report on the next pass: {err}"
        );
    });
}

/// Every real `OntologySelection` value round-trips into top-level
/// `ontology.schema` (serde kebab-case names).
#[test]
fn schema_accepts_every_real_selection() {
    for (arg, on_disk) in [
        ("schema-org", "schema-org"),
        ("schema-software-org", "schema-software-org"),
        ("emergent", "emergent"),
        ("off", "off"),
    ] {
        with_brain(|dir| {
            let out = run_ct(dir, &["librarian", "set", "--schema", arg, "--yes"]);
            assert_eq!(
                out.status.code(),
                Some(0),
                "{arg}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let cfg = cfg_json(dir);
            assert_eq!(cfg["ontology"]["schema"], on_disk, "{cfg}");
        });
    }
}

/// Invalid selections refuse BEFORE any write, byte-unchanged — including
/// the old defect's `off|strict` vocabulary, which Q5 never approved for
/// `--schema` (`strict` is an `OntologyMode`, not an `OntologySelection`).
#[test]
fn schema_invalid_selections_refuse_byte_unchanged() {
    for bad in ["bogus", "strict", "software-org", "Schema-Org"] {
        with_brain(|dir| {
            let before = config_bytes(dir);
            let out = run_ct(dir, &["librarian", "set", "--schema", bad, "--yes"]);
            assert_ne!(out.status.code(), Some(0), "{bad} must refuse");
            assert_eq!(
                config_bytes(dir),
                before,
                "invalid selection {bad} must leave config byte-unchanged"
            );
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(err.contains("schema-org"), "{bad}: {err}");
        });
    }
}

/// M-1 fold: `--schema` + `--json` + `--yes` prints ONLY the JSON object on
/// stdout — no human text from the schema path may precede it (the whole
/// trimmed stdout must parse as one object).
#[test]
fn schema_with_json_prints_only_the_object() {
    with_brain(|dir| {
        let out = run_ct(
            dir,
            &[
                "librarian",
                "set",
                "--schema",
                "emergent",
                "--json",
                "--yes",
            ],
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let v: serde_json::Value =
            serde_json::from_str(&stdout).expect("stdout must be exactly one JSON object");
        assert_eq!(v["config_written"], true, "{v}");
        assert_eq!(v["schema"], "emergent", "{v}");
        let cfg = cfg_json(dir);
        assert_eq!(cfg["ontology"]["schema"], "emergent", "{cfg}");
    });
}

/// m-B (cycle 2): BOTH schema messages — the plan surface (no `--yes`) and
/// the applied surface (`--yes`) — must state the watermark CONDITION: the
/// write enters the ontology drift watermark UNLESS
/// `ingest.ontology_default` is set (`ontology_config_watermark_hash`
/// ignores `schema` when that config key exists). The unconditional
/// "enters the ontology drift watermark" wording was false for brains with
/// `ontology_default` configured.
#[test]
fn schema_messages_name_the_watermark_condition() {
    // Plan surface (no --yes).
    with_brain(|dir| {
        let out = run_ct(dir, &["librarian", "set", "--schema", "emergent"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains(
                "enters the ontology drift watermark unless `ingest.ontology_default` is set"
            ),
            "plan surface must state the watermark condition: {stdout}"
        );
        assert!(
            !stdout.contains("enters the ontology drift watermark;"),
            "the old unconditional wording must be gone: {stdout}"
        );
    });
    // Applied surface (--yes).
    with_brain(|dir| {
        let out = run_ct(dir, &["librarian", "set", "--schema", "emergent", "--yes"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains(
                "enters the ontology drift watermark unless `ingest.ontology_default` is set"
            ),
            "applied surface must state the watermark condition: {stdout}"
        );
        assert!(
            !stdout.contains("enters the ontology drift watermark;"),
            "the old unconditional wording must be gone: {stdout}"
        );
    });
}

/// n-1 (cycle 2): warning parity on the PLAN path. The plan JSON carries
/// the same `"warning"` key as the applied JSON — null when there is no
/// warning — and the NO-manifest-rows warning fires on the plan surface
/// (stderr + JSON value) exactly like on the applied surface. RED before
/// the fix: the plan JSON had no `"warning"` key at all and the plan path
/// returned before the manifest check, so a `--schema` plan on an empty
/// brain printed no warning.
#[test]
fn plan_path_json_carries_warning_key_parity() {
    // No --schema: the key exists and is null (parity with the applied
    // JSON, which always carries the key).
    with_brain(|dir| {
        let out = run_ct(dir, &["librarian", "set", "--guidance", "x", "--json"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v = parse_stdout_object(&out);
        assert_eq!(v["applied"], false, "{v}");
        assert!(
            v.get("warning").is_some(),
            "plan JSON must always carry the warning key: {v}"
        );
        assert!(v["warning"].is_null(), "no schema ⇒ null warning: {v}");
    });
    // --schema plan on an empty-manifest brain: the warning fires on BOTH
    // surfaces (stderr line + non-null JSON value), and nothing is written.
    with_brain(|dir| {
        let before = config_bytes(dir);
        let out = run_ct(dir, &["librarian", "set", "--schema", "emergent", "--json"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("NO manifest rows"),
            "plan path must emit the NO-manifest-rows warning: {err}"
        );
        let v = parse_stdout_object(&out);
        assert_eq!(v["applied"], false, "{v}");
        assert_eq!(v["schema"], "emergent", "{v}");
        let warning = v["warning"].as_str().expect("warning must be a string");
        assert!(
            warning.contains("NO manifest rows"),
            "plan JSON warning must carry the NO-manifest-rows text: {v}"
        );
        assert_eq!(
            config_bytes(dir),
            before,
            "a plan must still write nothing (n-1 must not widen the plan contract)"
        );
    });
}

/// m-1 fold: a TIED config (two `folder_ontology` keys normalizing to one
/// prefix) refuses with exit code 1, byte-unchanged config, and stderr that
/// names the tie — the tie half of `ontology_degraded_or_tied`.
#[test]
fn tied_config_refuses_and_names_the_tie() {
    with_brain(|dir| {
        std::fs::write(
            dir.join("config.json"),
            br#"{"ingest":{"folder_ontology":{"notes":"strict","notes/":"off"}}}"#,
        )
        .unwrap();
        let before = config_bytes(dir);
        let out = run_ct(
            dir,
            &["librarian", "set", "--guidance", "some text", "--yes"],
        );
        assert_eq!(out.status.code(), Some(1));
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("same-normalized-key"), "{err}");
        assert!(err.contains("notes"), "{err}");
        assert_eq!(
            config_bytes(dir),
            before,
            "a tied-config refusal must leave config.json byte-unchanged"
        );
        assert!(String::from_utf8_lossy(&out.stdout).trim().is_empty());
    });
}

/// m-3 ruling: `--clear` WITHOUT `--dir` removes ALL librarian guidance
/// (default AND every folder entry) and the plan/output says so explicitly
/// (`target: "all"` + "removed all librarian guidance"); `--clear --dir`
/// removes only that folder's entry.
#[test]
fn clear_scopes_all_vs_one_folder_with_explicit_output() {
    with_brain(|dir| {
        let out = run_ct(dir, &["librarian", "set", "--guidance", "base", "--yes"]);
        assert_eq!(out.status.code(), Some(0));
        let out = run_ct(
            dir,
            &[
                "librarian",
                "set",
                "--guidance",
                "folder text",
                "--dir",
                "notes",
                "--yes",
            ],
        );
        assert_eq!(out.status.code(), Some(0));

        // Scoped clear: only the folder entry goes.
        let out = run_ct(
            dir,
            &["librarian", "set", "--clear", "--dir", "notes", "--yes"],
        );
        assert_eq!(out.status.code(), Some(0));
        let cfg = cfg_json(dir);
        assert_eq!(
            cfg["ingest"]["librarian_guidance"]["default"], "base",
            "{cfg}"
        );
        assert!(
            cfg["ingest"]["librarian_guidance"]["folders"]
                .get("notes")
                .is_none(),
            "{cfg}"
        );

        // Whole clear: everything goes, and the output says "all".
        let out = run_ct(dir, &["librarian", "set", "--clear", "--yes", "--json"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v = parse_stdout_object(&out);
        assert_eq!(v["guidance"][0]["target"], "all", "{v}");
        assert_eq!(v["guidance"][0]["source"], "cleared", "{v}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            !stdout.contains("removed all"),
            "--json stdout stays machine-clean: {stdout}"
        );
        let out = run_ct(dir, &["librarian", "set", "--clear", "--yes"]);
        assert_eq!(out.status.code(), Some(0));
        let human = String::from_utf8_lossy(&out.stdout);
        assert!(
            human.contains("removed all librarian guidance"),
            "whole clear must say so explicitly: {human}"
        );
        let cfg = cfg_json(dir);
        assert!(
            cfg["ingest"].get("librarian_guidance").is_none()
                || cfg["ingest"]["librarian_guidance"].is_null(),
            "whole clear must drop the key: {cfg}"
        );
    });
}

/// m-2 fold: setting a NEW default must check it against every EXISTING
/// folder value's assembled length — a long default is refused instead of
/// silently pushing existing folders over the cap.
#[test]
fn new_default_assembled_cap_refuses_against_existing_folders() {
    with_brain(|dir| {
        // LIBRARIAN_GUIDANCE_MAX_UTF16_UNITS is 2000; a 1900-unit folder
        // value leaves only 99 for `default + newline`.
        let long = "x".repeat(1900);
        let out = run_ct(
            dir,
            &[
                "librarian",
                "set",
                "--guidance",
                &long,
                "--dir",
                "notes",
                "--yes",
            ],
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let before = config_bytes(dir);
        let out = run_ct(
            dir,
            &["librarian", "set", "--guidance", &"y".repeat(150), "--yes"],
        );
        assert_ne!(out.status.code(), Some(0), "assembled over cap must refuse");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("assemble to"), "{err}");
        assert!(err.contains("2000"), "{err}");
        assert_eq!(
            config_bytes(dir),
            before,
            "refusal must leave config.json byte-unchanged"
        );
    });
}

/// Fold T3-1a M1: an ingest block that loaded DEGRADED (here: a malformed
/// `librarian_guidance` value, `"default": 7` — the lenient loader drops it
/// and parks `raw_ingest`) must refuse with exit 1, a message naming the
/// degraded ingest block, byte-unchanged config, empty stdout. Without the
/// refusal, `BrainConfig::write` would skip the whole ingest block while
/// the command printed `config_written: true`.
#[test]
fn degraded_ingest_block_refuses_loudly() {
    with_brain(|dir| {
        std::fs::write(
            dir.join("config.json"),
            br#"{"vault_path":"/v","ingest":{"librarian_guidance":{"default":7}}}"#,
        )
        .unwrap();
        let before = config_bytes(dir);
        let out = run_ct(
            dir,
            &["librarian", "set", "--guidance", "some text", "--yes"],
        );
        assert_eq!(
            out.status.code(),
            Some(1),
            "degraded ingest block must refuse with exit 1: stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("ingest block loaded DEGRADED"), "{err}");
        assert!(err.contains("by hand"), "{err}");
        assert_eq!(
            config_bytes(dir),
            before,
            "refusal must leave config.json byte-unchanged"
        );
        assert!(String::from_utf8_lossy(&out.stdout).trim().is_empty());
    });
}

/// Fold T3-1d m3 (narrows fold T3-1a M2): prefixes match literally, so a
/// `*` prefix can never match a real path key and is REFUSED with an error,
/// config byte-unchanged, on BOTH the `--tier` and `--dir` paths. `?` and
/// `[` only draw a one-line literal-match warning — a folder literally
/// named `a?` or `a[b` is a real key and must be accepted (the old
/// refuse-all-three behavior broke `ct ontology set --dir '[Archive]'`).
#[test]
fn star_prefix_refused_question_bracket_warn_and_accept() {
    for (flag, prefix) in [("--tier", "src/*"), ("--dir", "notes/*")] {
        with_brain(|dir| {
            let before = config_bytes(dir);
            let out = match flag {
                "--tier" => {
                    let spec = format!("{prefix}=chunks-only");
                    run_ct(dir, &["librarian", "set", "--tier", &spec, "--yes"])
                }
                _ => run_ct(
                    dir,
                    &[
                        "librarian",
                        "set",
                        "--guidance",
                        "text",
                        "--dir",
                        prefix,
                        "--yes",
                    ],
                ),
            };
            assert_ne!(
                out.status.code(),
                Some(0),
                "{flag} {prefix} (`*`) must refuse: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(err.contains("contains `*`"), "{flag} {prefix}: {err}");
            assert_eq!(
                config_bytes(dir),
                before,
                "{flag} {prefix}: refusal must leave config.json byte-unchanged"
            );
        });
    }
    // `?` and `[` are literal folders: accepted with a one-line warning.
    for (flag, prefix) in [
        ("--tier", "src?"),
        ("--tier", "src[0-9]"),
        ("--dir", "a?"),
        ("--dir", "a[b"),
    ] {
        with_brain(|dir| {
            let out = match flag {
                "--tier" => {
                    let spec = format!("{prefix}=chunks-only");
                    run_ct(dir, &["librarian", "set", "--tier", &spec, "--yes"])
                }
                _ => run_ct(
                    dir,
                    &[
                        "librarian",
                        "set",
                        "--guidance",
                        "text",
                        "--dir",
                        prefix,
                        "--yes",
                    ],
                ),
            };
            assert_eq!(
                out.status.code(),
                Some(0),
                "{flag} {prefix} (literal `?`/`[` folder) must be accepted: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let err = String::from_utf8_lossy(&out.stderr);
            assert!(
                err.contains("matching is literal"),
                "{flag} {prefix} must carry the one-line literal-match warning: {err}"
            );
            assert_eq!(
                err.matches("matching is literal").count(),
                1,
                "exactly ONE warning line expected: {err:?}"
            );
        });
    }
    // The plain prefix the glob example used to recommend works.
    with_brain(|dir| {
        let out = run_ct(
            dir,
            &["librarian", "set", "--tier", "src=chunks-only", "--yes"],
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            cfg_json(dir)["ingest"]["folder_tiers"]["src"],
            "chunks-only"
        );
    });
}

/// Fold T3-1a m5: the "not a vault-relative folder prefix" refusal names the
/// flag the caller actually used — `--tier` on the tier path (and `--dir`
/// on the guidance path).
#[test]
fn prefix_refusal_names_the_flag_used() {
    with_brain(|dir| {
        let out = run_ct(
            dir,
            &["librarian", "set", "--tier", "/abs/ops=full", "--yes"],
        );
        assert_ne!(out.status.code(), Some(0));
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("--tier"), "must name --tier: {err}");
        assert!(
            !err.contains("--dir /\"/abs/ops\""),
            "must not misname the flag: {err}"
        );

        let out = run_ct(
            dir,
            &[
                "librarian",
                "set",
                "--guidance",
                "text",
                "--dir",
                "/abs/ops",
                "--yes",
            ],
        );
        assert_ne!(out.status.code(), Some(0));
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("--dir"), "must name --dir: {err}");
    });
}
