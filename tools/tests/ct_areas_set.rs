//! `ct wisdom areas set` contract tests (spec 2026-11-28-wisdom-areas-cli
//! §4, §9 ct_areas_set cases 1–13 + the three `--file` registration
//! contracts).
//!
//! Lib-side unit tests (duplicate-YAML-key pin, engine preview/atomic write,
//! registration through `BrainConfig::write`) live in
//! `src-tauri/src/db/areas_set.rs`'s `mod tests` (Tasks 2–3) — this file pins
//! the CLI surface: flag wiring, the `--stdin` / `--area` clap conflict,
//! dry-run DEFAULT, `--yes`/`--force`, and refusal error text.

mod common;

use common::{brain_db, run_ct, run_ct_with_env, with_seeded_brain};
use rusqlite::params;
use std::path::PathBuf;
use std::process::{Command, Output};
use tempfile::TempDir;

fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string()
}

fn stdout(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// Run the built `ct` binary with `input` piped to stdin (for `--stdin`).
/// stdout/stderr MUST be piped explicitly: `spawn()` defaults them to
/// INHERIT, so without this the assertions see empty buffers while the
/// child's output interleaves into the test log (the 12-failure bug).
fn run_ct_stdin(args: &[&str], input: &str) -> Output {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_ct"))
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("spawn ct");
    child
        .stdin
        .as_mut()
        .expect("stdin piped")
        .write_all(input.as_bytes())
        .expect("write stdin");
    child.wait_with_output().expect("ct finishes")
}

/// Fixture: config.json carries `wisdom.areas_paths` mapping `ent-hub` to a
/// NOT-YET-EXISTING areas file under a real checkout dir, and the brain holds
/// live entity `ent-hub`. Returns the tempdir that owns the checkout dir
/// (keep alive for the test body) plus the target areas path.
fn fixture_config_with_hub() -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let checkout = dir.path().join("checkout");
    std::fs::create_dir_all(&checkout).unwrap();
    let areas_path = checkout.join(".ct-areas.yaml");
    let config = serde_json::json!({
        "vault_path": null,
        "wisdom": {
            "areas_paths": { "ent-hub": areas_path.display().to_string() }
        }
    });
    let brain_dir = std::env::var("CURATED_BRAIN_DIR").expect("with_seeded_brain sets it");
    std::fs::write(
        PathBuf::from(&brain_dir).join("config.json"),
        config.to_string(),
    )
    .unwrap();

    {
        let conn = brain_db();
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES ('ent-hub', 'ent-hub', 'concept', 'summary', 100, 100)",
            [],
        )
        .unwrap();
    }
    (dir, areas_path)
}

/// Insert a second LIVE hub entity (for the `--file` registration cases —
/// unregistered in `wisdom.areas_paths`).
fn seed_live_entity(id: &str) {
    brain_db()
        .execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES (?1, ?1, 'concept', 'summary', 100, 100)",
            params![id],
        )
        .unwrap();
}

fn config_json() -> serde_json::Value {
    let brain_dir = std::env::var("CURATED_BRAIN_DIR").expect("with_seeded_brain sets it");
    let raw = std::fs::read_to_string(PathBuf::from(&brain_dir).join("config.json")).unwrap();
    serde_json::from_str(&raw).unwrap()
}

const VALID_YAML: &str = "areas:\n  deploy:\n    - \"src/**\"\n  docs:\n    - \"docs/**\"\n";

// ---- spec §9 ct_areas_set 1: happy `--stdin --yes` on a new file ----

/// `set --stdin --yes` on a hub whose key is configured but whose file does
/// not exist yet writes the file; the bytes parse through
/// `parse_areas_file`; the summary line prints (§9 set-1).
#[test]
fn happy_stdin_yes_writes_file_and_summarizes() {
    with_seeded_brain(|| {
        let _guard = fixture_config_with_hub();
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-hub",
                "--stdin",
                "--yes",
            ],
            VALID_YAML,
        );
        assert_eq!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let so = stdout(&out);
        assert!(so.contains("set 2 area(s)"), "stdout={so}");
        assert!(so.contains("ent-hub"), "summary names the hub: {so}");

        let areas_path = fixture_target();
        let bytes = std::fs::read_to_string(&areas_path).expect("file written");
        let parsed = tauri_app_lib::config::hub_resolver::parse_areas_file(&bytes)
            .expect("written bytes parse");
        assert_eq!(parsed.areas.len(), 2);
        assert_eq!(parsed.areas[0].0, "deploy");
    });
}

/// Re-read the target path from the ambient config.json (the fixture wrote
/// it; this keeps the assertions in sync with what `ct` actually saw).
/// T4 fold (review m4): returned a duplicated tuple; one `PathBuf` is enough.
fn fixture_target() -> PathBuf {
    let cfg = config_json();
    let p = cfg["wisdom"]["areas_paths"]["ent-hub"]
        .as_str()
        .expect("ent-hub registered")
        .to_string();
    PathBuf::from(p)
}

// ---- spec §4 inline contract: multi-pattern via repeated --pattern ----

/// T4 fold (review M1): the inline form must give an area more than one
/// pattern — `--pattern` binds to the most recent `--area`, so repeating
/// `--pattern` after an area accumulates under it (previously the shell
/// demanded `areas.len() == patterns.len()` and refused; the repeat-the-area
/// workaround hit the duplicate-key refusal).
#[test]
fn inline_multi_pattern_accumulates_under_most_recent_area() {
    with_seeded_brain(|| {
        let _guard = fixture_config_with_hub();
        let out = run_ct(&[
            "wisdom",
            "areas",
            "set",
            "--hub",
            "ent-hub",
            "--area",
            "deploy",
            "--pattern",
            "src/**",
            "--pattern",
            "ci/**",
            "--area",
            "docs",
            "--pattern",
            "docs/**",
            "--yes",
        ]);
        assert_eq!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let so = stdout(&out);
        assert!(so.contains("set 2 area(s)"), "stdout={so}");

        let areas_path = fixture_target();
        let bytes = std::fs::read_to_string(&areas_path).expect("file written");
        let parsed = tauri_app_lib::config::hub_resolver::parse_areas_file(&bytes)
            .expect("written bytes parse");
        assert_eq!(parsed.areas.len(), 2);
        assert_eq!(parsed.areas[0].0, "deploy");
        assert_eq!(
            parsed.areas[0].1,
            vec!["src/**".to_string(), "ci/**".to_string()],
            "deploy carries BOTH patterns"
        );
        assert_eq!(parsed.areas[1].0, "docs");
        assert_eq!(parsed.areas[1].1, vec!["docs/**".to_string()]);
    });
}

/// T4 fold (review M1, m1 restructure): repeating an area name in the
/// inline form refuses on the duplicate name (same contract as the
/// `--stdin` duplicate-key refusal) — it does NOT silently merge.
#[test]
fn inline_duplicate_area_name_refuses() {
    with_seeded_brain(|| {
        let (_guard, areas_path) = fixture_config_with_hub();
        let out = run_ct(&[
            "wisdom",
            "areas",
            "set",
            "--hub",
            "ent-hub",
            "--area",
            "deploy",
            "--pattern",
            "src/**",
            "--area",
            "deploy",
            "--pattern",
            "ci/**",
            "--yes",
        ]);
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(
            err.contains("duplicate area name"),
            "stderr={}",
            stderr(&out)
        );
        assert!(!areas_path.exists(), "nothing written");
    });
}

/// T4 delta fold (review M1): an area given WITHOUT any `--pattern` refuses
/// loudly — `parse_areas_file` accepts an empty pattern list, so the old
/// silent behavior would write an area that can never match anything. Both
/// orderings pinned: the TRAILING area (`--area a --pattern p --area b`) and
/// the MIDDLE area (`--area a --area b --pattern p`).
#[test]
fn inline_area_without_pattern_refuses() {
    with_seeded_brain(|| {
        let (_guard, areas_path) = fixture_config_with_hub();
        let trailing = run_ct(&[
            "wisdom", "areas", "set", "--hub", "ent-hub",
            "--area", "deploy", "--pattern", "src/**",
            "--area", "docs",
            "--yes",
        ]);
        assert_ne!(trailing.status.code(), Some(0), "stderr={}", stderr(&trailing));
        assert!(
            stderr(&trailing).contains("has no --pattern"),
            "stderr={}",
            stderr(&trailing)
        );
        assert!(!areas_path.exists(), "nothing written");

        let middle = run_ct(&[
            "wisdom", "areas", "set", "--hub", "ent-hub",
            "--area", "deploy",
            "--area", "docs", "--pattern", "docs/**",
            "--yes",
        ]);
        assert_ne!(middle.status.code(), Some(0), "stderr={}", stderr(&middle));
        let mid_err = stderr(&middle);
        // T5 review m3 fold: pin that the refusal names the RIGHT area —
        // `deploy` (first) is the one left with no pattern, not `docs`.
        assert!(mid_err.contains("has no --pattern"), "stderr={mid_err}");
        assert!(mid_err.contains("deploy"), "must name the refused area: {mid_err}");
        assert!(!areas_path.exists(), "nothing written");
    });
}

/// T4 delta fold (review m1): the clap-layer refusal for a `--pattern`
/// before any `--area` is pinned by a CLI test (it moved out of the shell in
/// the M1 restructure and had no coverage).
#[test]
fn pattern_before_area_refuses() {
    with_seeded_brain(|| {
        let _guard = fixture_config_with_hub();
        let out = run_ct(&[
            "wisdom", "areas", "set", "--hub", "ent-hub",
            "--pattern", "src/**",
            "--area", "deploy",
            "--yes",
        ]);
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        assert!(
            stderr(&out).contains("--pattern before any --area"),
            "stderr={}",
            stderr(&out)
        );
    });
}

/// T5 delta m4 fold (re-homed by T4 cycle-1 fold M1): the empty-list
/// refusal is reachable end-to-end through the CLI's `--stdin` form (not
/// just the lib unit pin) — `--stdin` bytes with an empty pattern list
/// refuse with `areas_set`'s wording (the refusal moved out of the shared
/// parser), nothing written.
#[test]
fn stdin_empty_pattern_list_refuses() {
    with_seeded_brain(|| {
        let (_guard, areas_path) = fixture_config_with_hub();
        let out = run_ct_stdin(
            &["wisdom", "areas", "set", "--hub", "ent-hub", "--stdin", "--yes"],
            "areas:\n  docs: []\n",
        );
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(err.contains("empty pattern list"), "stderr={err}");
        assert!(!areas_path.exists(), "nothing written");
    });
}

// ---- spec §9 ct_areas_set 2: unknown hub ----

/// Unknown `--hub` id: nonzero exit, stderr lists ALL configured keys.
#[test]
fn unknown_hub_refusal_lists_configured_keys() {
    with_seeded_brain(|| {
        let _guard = fixture_config_with_hub();
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-nope",
                "--stdin",
                "--yes",
            ],
            VALID_YAML,
        );
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(err.contains("set refused"), "stderr={err}");
        assert!(err.contains("ent-hub"), "must list configured keys: {err}");
    });
}

// ---- spec §9 ct_areas_set 3: unconfigured wisdom.areas_paths ----

/// No `wisdom.areas_paths` in config.json: the rename refusal text form
/// (`... is not configured ...`), nonzero exit.
#[test]
fn unconfigured_areas_paths_refuses() {
    with_seeded_brain(|| {
        let brain_dir = std::env::var("CURATED_BRAIN_DIR").unwrap();
        std::fs::write(
            PathBuf::from(&brain_dir).join("config.json"),
            serde_json::json!({ "vault_path": null }).to_string(),
        )
        .unwrap();
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-hub",
                "--stdin",
                "--yes",
            ],
            VALID_YAML,
        );
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(
            err.contains("wisdom.areas_paths is not configured"),
            "stderr={err}"
        );
    });
}

// ---- spec §9 ct_areas_set 4: existing file without --force ----

/// Existing file + `--yes` without `--force`: refuse, and the file's bytes
/// are untouched (never merge, Decision 2).
#[test]
fn existing_file_without_force_writes_nothing() {
    with_seeded_brain(|| {
        let (_guard, areas_path) = fixture_config_with_hub();
        let original = "areas:\n  deploy:\n    - \"**\"\n";
        std::fs::write(&areas_path, original).unwrap();

        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-hub",
                "--stdin",
                "--yes",
            ],
            VALID_YAML,
        );
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(err.contains("--force"), "stderr={err}");
        assert_eq!(
            std::fs::read_to_string(&areas_path).unwrap(),
            original,
            "nothing written"
        );
    });
}

// ---- spec §9 ct_areas_set 5: `--force --yes` verbatim replace ----

/// `--force --yes` replaces the WHOLE file with the stdin bytes VERBATIM —
/// developer comments survive (no re-render).
#[test]
fn force_yes_replaces_verbatim_preserving_comments() {
    with_seeded_brain(|| {
        let (_guard, areas_path) = fixture_config_with_hub();
        std::fs::write(&areas_path, "areas:\n  deploy:\n    - \"**\"\n").unwrap();

        let candidate = "# my curated areas\nareas:\n  deploy:\n    - \"src/**\"\n";
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-hub",
                "--stdin",
                "--force",
                "--yes",
            ],
            candidate,
        );
        assert_eq!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        assert_eq!(
            std::fs::read_to_string(&areas_path).unwrap(),
            candidate,
            "bytes replaced verbatim — comment preserved"
        );
    });
}

// ---- spec §9 ct_areas_set 6: duplicate area names ----

/// Duplicate area names in the `--stdin` input: refused by
/// `parse_areas_file` (serde_yaml DuplicateKeyError), nothing written. The
/// duplicate-key UNIT pin lives in the engine (`areas_set.rs` mod tests,
/// Task 2) — this is the CLI-surface contract.
#[test]
fn duplicate_area_names_refuse_and_write_nothing() {
    with_seeded_brain(|| {
        let (_guard, areas_path) = fixture_config_with_hub();
        let dup = "areas:\n  deploy:\n    - \"src/**\"\n  deploy:\n    - \"docs/**\"\n";
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-hub",
                "--stdin",
                "--yes",
            ],
            dup,
        );
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(err.contains("set refused"), "stderr={err}");
        assert!(
            !areas_path.exists(),
            "refused before any write: no file created"
        );
    });
}

// ---- spec §9 ct_areas_set 7: case-only near-duplicate ----

/// Case-only near-duplicate names (`Deploy` + `deploy`): refuse loudly
/// (§6.5 NOCASE union); nothing written.
#[test]
fn case_only_near_duplicate_refuses() {
    with_seeded_brain(|| {
        let (_guard, areas_path) = fixture_config_with_hub();
        let near_dup = "areas:\n  Deploy:\n    - \"src/**\"\n  deploy:\n    - \"docs/**\"\n";
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-hub",
                "--stdin",
                "--yes",
            ],
            near_dup,
        );
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(err.contains("case-only near-duplicate"), "stderr={err}");
        assert!(!areas_path.exists(), "nothing written");
    });
}

// ---- spec §9 ct_areas_set 8: invalid glob ----

/// Invalid glob pattern: refused by the parser, nothing written.
#[test]
fn invalid_glob_refuses() {
    with_seeded_brain(|| {
        let (_guard, areas_path) = fixture_config_with_hub();
        let bad = "areas:\n  deploy:\n    - \"src/[**\"\n";
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-hub",
                "--stdin",
                "--yes",
            ],
            bad,
        );
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        assert!(stderr(&out).contains("set refused"), "stderr={}", stderr(&out));
        assert!(!areas_path.exists(), "nothing written");
    });
}

// ---- spec §9 ct_areas_set 9: dry-run default ----

/// Dry-run DEFAULT: `set --stdin` (no `--yes`) validates and previews; the
/// file does not exist afterward.
#[test]
fn dry_run_default_validates_and_writes_nothing() {
    with_seeded_brain(|| {
        let (_guard, areas_path) = fixture_config_with_hub();
        let out = run_ct_stdin(
            &["wisdom", "areas", "set", "--hub", "ent-hub", "--stdin"],
            VALID_YAML,
        );
        assert_eq!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let so = stdout(&out);
        assert!(so.contains("dry-run"), "stdout={so}");
        assert!(so.contains("deploy") && so.contains("docs"), "preview lists areas: {so}");
        assert!(!areas_path.exists(), "dry run writes NOTHING");
    });
}

// ---- spec §4.3.2: walk-based overlap warnings (CR#8) ----

/// Two areas with DISTINCT (non-substring) patterns that both match one real
/// file (`docs/b.md`) warn — in the preview AND under `--yes` — and overlap
/// stays LEGAL (exit 0). The old pattern-string-equality form missed this.
#[test]
fn walk_based_overlap_warns_for_distinct_patterns_on_one_file() {
    with_seeded_brain(|| {
        let (_guard, areas_path) = fixture_config_with_hub();
        let checkout = areas_path.parent().unwrap();
        std::fs::create_dir_all(checkout.join("docs")).unwrap();
        std::fs::write(checkout.join("docs/b.md"), b"x").unwrap();
        let yaml = "areas:\n  guides:\n    - \"docs/**/*.md\"\n  named:\n    - \"**/b.md\"\n";
        for yes in [false, true] {
            let mut args = vec!["wisdom", "areas", "set", "--hub", "ent-hub", "--stdin"];
            if yes {
                args.push("--yes");
            }
            let out = run_ct_stdin(&args, yaml);
            assert_eq!(out.status.code(), Some(0), "yes={yes} stderr={}", stderr(&out));
            let so = stdout(&out);
            assert!(
                so.contains("warning: files matched by pattern `docs/**/*.md` of area `guides` are also matched by area `named`"),
                "yes={yes} stdout={so}"
            );
        }
        assert!(areas_path.exists(), "overlap is legal — the --yes run wrote the file");
    });
}

/// The SAME pattern string in two areas that matches no file on disk is NOT
/// an overlap — the old string-equality form falsely warned.
#[test]
fn walk_based_overlap_no_warning_without_a_shared_file() {
    with_seeded_brain(|| {
        let (_guard, areas_path) = fixture_config_with_hub();
        let checkout = areas_path.parent().unwrap();
        std::fs::create_dir_all(checkout.join("src")).unwrap();
        std::fs::write(checkout.join("src/a.rs"), b"x").unwrap();
        let yaml = "areas:\n  one:\n    - \"docs/**/*.md\"\n  two:\n    - \"docs/**/*.md\"\n";
        let out = run_ct_stdin(&["wisdom", "areas", "set", "--hub", "ent-hub", "--stdin"], yaml);
        assert_eq!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        assert!(!stdout(&out).contains("warning"), "stdout={}", stdout(&out));
    });
}

// ---- spec §9 ct_areas_set 10: --stdin + --area mutual exclusion ----

/// `--stdin` together with inline `--area`: clap-level mutual-exclusion
/// usage error (nonzero, before any command logic runs).
#[test]
fn stdin_and_area_are_mutually_exclusive() {
    with_seeded_brain(|| {
        let _guard = fixture_config_with_hub();
        let out = run_ct(&[
            "wisdom",
            "areas",
            "set",
            "--hub",
            "ent-hub",
            "--stdin",
            "--area",
            "deploy",
            "--pattern",
            "src/**",
        ]);
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(
            err.contains("cannot be used with") || err.contains("conflict"),
            "clap conflict error: {err}"
        );
    });
}

// ---- spec §9 ct_areas_set 11: missing parent directory ----

/// A configured path whose parent directory is missing: refuse naming the
/// missing directory; nothing written.
#[test]
fn missing_parent_directory_refuses_naming_the_directory() {
    with_seeded_brain(|| {
        let brain_dir = std::env::var("CURATED_BRAIN_DIR").unwrap();
        let missing_root = PathBuf::from(&brain_dir).join("no-such-dir");
        let areas_path = missing_root.join(".ct-areas.yaml");
        std::fs::write(
            PathBuf::from(&brain_dir).join("config.json"),
            serde_json::json!({
                "vault_path": null,
                "wisdom": {
                    "areas_paths": { "ent-hub": areas_path.display().to_string() }
                }
            })
            .to_string(),
        )
        .unwrap();
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-hub",
                "--stdin",
                "--yes",
            ],
            VALID_YAML,
        );
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(
            err.contains(missing_root.to_str().unwrap()),
            "refusal names the missing directory: {err}"
        );
        assert!(!areas_path.exists(), "nothing written");
    });
}

// ---- spec §9 ct_areas_set 12: missing brain.db ----

/// Missing `brain.db`: the "run ingest first" refusal form (§6.8).
#[test]
fn missing_brain_db_refuses_with_run_ingest_first() {
    let empty = TempDir::new().unwrap();
    let out = run_ct_with_env(
        &[
            "wisdom",
            "areas",
            "set",
            "--hub",
            "ent-hub",
            "--stdin",
            "--yes",
        ],
        [("CURATED_BRAIN_DIR", empty.path().to_str().unwrap())],
    );
    assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
    let err = stderr(&out);
    assert!(err.contains("run ingest first"), "stderr={err}");
}

// ---- spec §9 ct_areas_set 13 ----
// Case 13 (the duplicate-YAML-key `parse_areas_file` unit pin) lives in the
// engine's `mod tests` (`src-tauri/src/db/areas_set.rs`, Task 2) — linked,
// not duplicated here (per the plan's test-split rule).

// ---- `--file` registration contracts (decision 5, spec §4.3.7) ----

/// Unregistered hub + `--file <abs-path>` + `--yes`: writes the areas file
/// AND records `wisdom.areas_paths[<hub>]` in config.json.
#[test]
fn file_registration_yes_writes_config_key() {
    with_seeded_brain(|| {
        let _guard = fixture_config_with_hub();
        seed_live_entity("ent-reg");
        let dir = TempDir::new().unwrap();
        let target = dir.path().join(".ct-areas.yaml");
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-reg",
                "--stdin",
                "--yes",
                "--file",
                target.to_str().unwrap(),
            ],
            VALID_YAML,
        );
        assert_eq!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        assert!(target.exists(), "areas file written");
        let cfg = config_json();
        assert_eq!(
            cfg["wisdom"]["areas_paths"]["ent-reg"],
            serde_json::json!(target.display().to_string()),
            "config key registered"
        );
        assert!(stdout(&out).contains("registered"), "stdout={}", stdout(&out));
    });
}

/// Unregistered hub + `--file` WITHOUT `--yes`: dry-run preview (including
/// the registration preview); config.json's bytes are untouched and no file
/// is written.
#[test]
fn file_registration_dry_run_writes_no_config() {
    with_seeded_brain(|| {
        let _guard = fixture_config_with_hub();
        seed_live_entity("ent-reg");
        let brain_dir = std::env::var("CURATED_BRAIN_DIR").unwrap();
        let config_path = PathBuf::from(&brain_dir).join("config.json");
        let before = std::fs::read(&config_path).unwrap();
        let dir = TempDir::new().unwrap();
        let target = dir.path().join(".ct-areas.yaml");
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-reg",
                "--stdin",
                "--file",
                target.to_str().unwrap(),
            ],
            VALID_YAML,
        );
        assert_eq!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let so = stdout(&out);
        assert!(so.contains("dry-run"), "stdout={so}");
        assert!(
            so.contains("would register"),
            "registration is previewed: {so}"
        );
        assert_eq!(
            std::fs::read(&config_path).unwrap(),
            before,
            "config.json untouched"
        );
        assert!(!target.exists(), "no areas file written");
    });
}

/// CR#9 (spec §3.3 / §6.5): a `--file` first-registration whose hub resolves
/// (via its redirect chain) to the SAME survivor as an already-configured key
/// would make the wisdom block fail closed on the next load. `set` refuses
/// BEFORE anything is written — in the preview AND under `--yes`.
#[test]
fn file_registration_creating_same_survivor_collision_refuses() {
    with_seeded_brain(|| {
        let _guard = fixture_config_with_hub();
        seed_live_entity("ent-dup");
        brain_db()
            .execute(
                // entity_redirects carries NOT NULL created_at (seeded V30
                // schema) — same shape as ct_areas_check's collision seeding.
                "INSERT INTO entity_redirects (entity_id, merged_into, created_at) VALUES ('ent-dup', 'ent-hub', 1)",
                [],
            )
            .unwrap();
        let brain_dir = std::env::var("CURATED_BRAIN_DIR").unwrap();
        let config_path = PathBuf::from(&brain_dir).join("config.json");
        let before = std::fs::read(&config_path).unwrap();
        let dir = TempDir::new().unwrap();
        let target = dir.path().join(".ct-areas.yaml");
        for yes in [false, true] {
            let mut args = vec![
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-dup",
                "--stdin",
                "--file",
                target.to_str().unwrap(),
            ];
            if yes {
                args.push("--yes");
            }
            let out = run_ct_stdin(&args, VALID_YAML);
            assert_eq!(out.status.code(), Some(1), "yes={yes} stderr={}", stderr(&out));
            let err = stderr(&out);
            assert!(err.contains("same-survivor collision"), "yes={yes} stderr={err}");
            assert!(err.contains("ent-dup") && err.contains("ent-hub"), "{err}");
            assert!(!target.exists(), "yes={yes}: NO areas file written");
            assert_eq!(
                std::fs::read(&config_path).unwrap(),
                before,
                "yes={yes}: NO config change"
            );
        }
    });
}

/// Unregistered hub with NO `--file`: refuse — set never infers a path
/// (decision 5).
#[test]
fn unregistered_hub_without_file_refuses() {
    with_seeded_brain(|| {
        let _guard = fixture_config_with_hub();
        seed_live_entity("ent-reg");
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-reg",
                "--stdin",
                "--yes",
            ],
            VALID_YAML,
        );
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(
            err.contains("never infers a path"),
            "stderr={err}"
        );
    });
}

/// T4 fold (review m5): a RELATIVE `--file` is refused with the
/// must-be-absolute error (engine bail, `areas_set.rs` decision-5 branch) —
/// the CLI's missing-parent pre-check only runs for absolute paths, so this
/// contract is otherwise pinned only engine-side.
#[test]
fn relative_file_path_refuses() {
    with_seeded_brain(|| {
        let _guard = fixture_config_with_hub();
        seed_live_entity("ent-reg");
        let out = run_ct(&[
            "wisdom",
            "areas",
            "set",
            "--hub",
            "ent-reg",
            "--stdin",
            "--file",
            "relative/.ct-areas.yaml",
            "--yes",
        ]);
        assert_ne!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(
            err.contains("must be absolute"),
            "stderr={err}"
        );
    });
}

// ---- T3 cycle-1 fold 2: registered hub + `--file` reaches the engine ----

/// `--hub <REGISTERED hub> --file <other path>` is the RE-POINT problem and
/// must surface the engine's re-point refusal — NOT the shell's
/// "parent directory … does not exist" pre-check (which only applies to
/// paths the engine would actually write).
#[test]
fn reprefuse_registered_hub_with_file_refuses_repoint() {
    with_seeded_brain(|| {
        let (guard, areas_path) = fixture_config_with_hub();
        let elsewhere = guard.path().join("nonexistent-dir/x.yaml");
        let before = std::fs::read(
            PathBuf::from(std::env::var("CURATED_BRAIN_DIR").unwrap()).join("config.json"),
        )
        .unwrap();
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-hub",
                "--stdin",
                "--yes",
                "--file",
                elsewhere.to_str().unwrap(),
            ],
            VALID_YAML,
        );
        assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(
            err.contains("refusing to re-point"),
            "names the RE-POINT problem: {err}"
        );
        assert!(
            !err.contains("parent directory"),
            "must not surface the parent-dir pre-check: {err}"
        );
        assert!(!areas_path.exists() && !elsewhere.exists(), "nothing written");
        assert_eq!(
            std::fs::read(
                PathBuf::from(std::env::var("CURATED_BRAIN_DIR").unwrap()).join("config.json")
            )
            .unwrap(),
            before,
            "config untouched"
        );
    });
}

/// T4 cycle-1 fold m3: a registered hub given an EQUIVALENT but
/// differently-spelled `--file` (`<brain>/other/../no-such-dir/...`, a
/// lexical `..` component that raw `Path ==` does NOT fold) whose parent
/// is missing must be treated as the SAME
/// path — the shell's set-11 "parent directory … does not exist" refusal
/// naming the directory, NOT the raw atomic-write IO error that leaked
/// when the shell compared raw `Path` equality while the engine
/// normalizes.
#[test]
fn registered_hub_equivalent_spelling_missing_parent_refuses_naming_directory() {
    with_seeded_brain(|| {
        let brain_dir = std::env::var("CURATED_BRAIN_DIR").unwrap();
        let missing_root = PathBuf::from(&brain_dir).join("no-such-dir");
        let areas_path = missing_root.join(".ct-areas.yaml");
        std::fs::write(
            PathBuf::from(&brain_dir).join("config.json"),
            serde_json::json!({
                "vault_path": null,
                "wisdom": {
                    "areas_paths": { "ent-hub": areas_path.display().to_string() }
                }
            })
            .to_string(),
        )
        .unwrap();
        let equivalent = PathBuf::from(&brain_dir)
            .join("other")
            .join("..")
            .join("no-such-dir")
            .join(".ct-areas.yaml");
        assert_ne!(equivalent, areas_path, "fixture must differ in raw spelling");
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-hub",
                "--stdin",
                "--yes",
                "--file",
                equivalent.to_str().unwrap(),
            ],
            VALID_YAML,
        );
        assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(
            err.contains("parent directory") && err.contains(missing_root.to_str().unwrap()),
            "set-11 refusal naming the missing directory (not a raw IO error): {err}"
        );
        assert!(!areas_path.exists(), "nothing written");
    });
}

/// A configured key + `--file` at the SAME path is not a re-point and not a
/// registration: the areas file is written and `config.json` is
/// byte-unchanged (the "no config write" case).
#[test]
fn registered_hub_file_same_path_writes_no_config() {
    with_seeded_brain(|| {
        let (_guard, areas_path) = fixture_config_with_hub();
        let config_path =
            PathBuf::from(std::env::var("CURATED_BRAIN_DIR").unwrap()).join("config.json");
        let before = std::fs::read(&config_path).unwrap();
        let out = run_ct_stdin(
            &[
                "wisdom",
                "areas",
                "set",
                "--hub",
                "ent-hub",
                "--stdin",
                "--yes",
                "--file",
                areas_path.to_str().unwrap(),
            ],
            VALID_YAML,
        );
        assert_eq!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        assert_eq!(
            std::fs::read(&areas_path).unwrap(),
            VALID_YAML.as_bytes(),
            "areas file written verbatim"
        );
        assert_eq!(
            std::fs::read(&config_path).unwrap(),
            before,
            "config.json byte-unchanged (no registration write)"
        );
    });
}
