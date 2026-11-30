//! `ct librarian set` — spec 2026-11-28-deposit-kind-guidance §D (test-plan 11).
//!
//! Contract:
//! - `--guidance <text>` / `--guidance-file <path>`: brain-wide text; `--dir`
//!   scopes either text form to a per-folder entry (Q5 addendum).
//! - `--clear` (+ optional `--dir`): remove brain-wide / per-folder guidance.
//! - `--tier <prefix>=<tier>`: repeatable; writes `ingest.folder_tiers`.
//! - `--schema <off|strict>`: routes through the SAME code path as
//!   `ontology_set_run` (no second writer).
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
            &["librarian", "set", "--guidance", &emoji_text, "--yes", "--json"],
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

/// `--schema <off|strict>` routes through `ontology_set_run`'s code path:
/// the write lands in `ingest.ontology_default` (NOT a manifest row).
#[test]
fn schema_routes_through_ontology_set_run() {
    with_brain(|dir| {
        let out = run_ct(dir, &["librarian", "set", "--schema", "strict", "--yes"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let cfg = cfg_json(dir);
        assert_eq!(cfg["ingest"]["ontology_default"], "strict", "{cfg}");
        let rows: i64 = rusqlite::Connection::open(dir.join("brain.db"))
            .unwrap()
            .query_row("SELECT COUNT(*) FROM llm_wiki_entity_manifests", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(rows, 0, "--schema is a config write, not a manifest row");

        let out = run_ct(dir, &["librarian", "set", "--schema", "bogus", "--yes"]);
        assert_ne!(out.status.code(), Some(0), "invalid schema must refuse");
    });
}

/// M-1 fold: `--schema` + `--json` + `--yes` prints ONLY the JSON object on
/// stdout — no human text from the ontology-set path may precede it (the
/// whole trimmed stdout must parse as one object).
#[test]
fn schema_with_json_prints_only_the_object() {
    with_brain(|dir| {
        let out = run_ct(
            dir,
            &["librarian", "set", "--schema", "strict", "--json", "--yes"],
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
        assert_eq!(v["schema"], "strict", "{v}");
        let cfg = cfg_json(dir);
        assert_eq!(cfg["ingest"]["ontology_default"], "strict", "{cfg}");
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
            &["librarian", "set", "--guidance", "folder text", "--dir", "notes", "--yes"],
        );
        assert_eq!(out.status.code(), Some(0));

        // Scoped clear: only the folder entry goes.
        let out = run_ct(dir, &["librarian", "set", "--clear", "--dir", "notes", "--yes"]);
        assert_eq!(out.status.code(), Some(0));
        let cfg = cfg_json(dir);
        assert_eq!(cfg["ingest"]["librarian_guidance"]["default"], "base", "{cfg}");
        assert!(
            cfg["ingest"]["librarian_guidance"]["folders"].get("notes").is_none(),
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
            &["librarian", "set", "--guidance", &long, "--dir", "notes", "--yes"],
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
