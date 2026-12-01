//! `ct wisdom areas check` contract tests (spec 2026-11-28-wisdom-areas-cli
//! §5, §9 ct_areas_check cases 1–12, plus the brief's two adds: the clap
//! usage-error pin (case 13) and the dead/unresolvable-hub CLI refusal
//! (case 14 — LEDGER: the refusal-ladder CLI tests land HERE, task 7).
//!
//! Lib-side unit tests (the refusal ladder, exact compare, walk caps) live in
//! `src-tauri/src/db/areas_check.rs`'s `mod tests` (Tasks 5–6) — this file
//! pins the CLI surface: exit codes 0/3/1, the `--json` report shape, the
//! caught-refusal stdout JSON error object (never the dispatcher's
//! stderr-only path), and text-mode typed blocks.

mod common;

use common::{brain_db, run_ct, run_ct_with_env, seeded_fact_with_entity, with_seeded_brain};
use rusqlite::params;
use std::path::PathBuf;
use tempfile::TempDir;

fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string()
}

fn stdout(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// Parse stdout as one JSON object (the §5.3 `--json` contract — refusals
/// print their error object on stdout too).
fn stdout_json(out: &std::process::Output) -> serde_json::Value {
    serde_json::from_str(stdout(out).trim()).expect("stdout parses as JSON")
}

/// Fixture: a live `ent-hub` entity, a real checkout dir with `.ct-areas.yaml`
/// holding `yaml`, `files` created under the checkout, optional `.gitignore`
/// bytes — and the brain's config.json rewritten with the
/// `wisdom.areas_paths` block pointing at the areas file. Returns the
/// tempdir that owns the checkout (keep alive for the test body).
fn fixture_check_hub(yaml: &str, files: &[&str], gitignore: Option<&str>) -> TempDir {
    let dir = TempDir::new().unwrap();
    let checkout = dir.path().join("checkout");
    std::fs::create_dir_all(&checkout).unwrap();
    let areas_path = checkout.join(".ct-areas.yaml");
    std::fs::write(&areas_path, yaml).unwrap();
    for f in files {
        let p = checkout.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }
    if let Some(gi) = gitignore {
        std::fs::write(checkout.join(".gitignore"), gi).unwrap();
    }
    let brain_dir = std::env::var("CURATED_BRAIN_DIR").expect("with_seeded_brain sets it");
    std::fs::write(
        PathBuf::from(&brain_dir).join("config.json"),
        serde_json::json!({
            "vault_path": null,
            "wisdom": { "areas_paths": { "ent-hub": areas_path.display().to_string() } }
        })
        .to_string(),
    )
    .unwrap();
    brain_db()
        .execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES ('ent-hub', 'ent-hub', 'concept', 'summary', 100, 100)",
            [],
        )
        .unwrap();
    dir
}

/// A scratch PRE-V30 brain: old-era tables exist but `llm_wiki_entries` (the
/// V30 areas table) does not — plus a configured hub whose areas file parses.
fn fixture_pre_v30_brain() -> TempDir {
    let dir = TempDir::new().unwrap();
    let db = dir.path().join("brain.db");
    {
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE curated_entities (
                 id TEXT PRIMARY KEY, name TEXT, entity_type TEXT, summary TEXT,
                 created_at INTEGER, updated_at INTEGER, deleted_at INTEGER);
             CREATE TABLE entity_redirects (entity_id TEXT PRIMARY KEY, merged_into TEXT);
             CREATE VIEW live_entities AS
                 SELECT ce.* FROM curated_entities ce WHERE NOT EXISTS (
                     SELECT 1 FROM entity_redirects r WHERE r.entity_id = ce.id);",
        )
        .unwrap();
    }
    let checkout = dir.path().join("checkout");
    std::fs::create_dir_all(&checkout).unwrap();
    let areas_path = checkout.join(".ct-areas.yaml");
    std::fs::write(&areas_path, "areas:\n  deploy:\n    - \"**\"\n").unwrap();
    std::fs::write(
        dir.path().join("config.json"),
        serde_json::json!({
            "vault_path": null,
            "wisdom": { "areas_paths": { "ent-hub": areas_path.display().to_string() } }
        })
        .to_string(),
    )
    .unwrap();
    dir
}

// ---- spec §9 ct_areas_check 1: clean happy path ----

/// A hub whose pattern covers the checkout (and whose stored areas all
/// resolve) exits 0 and prints `check: 0 finding(s)` (§9 check-1).
#[test]
fn clean_hub_exits_zero_with_zero_findings() {
    with_seeded_brain(|| {
        let _guard = fixture_check_hub(
            "areas:\n  deploy:\n    - \"**\"\n",
            &["src/a.rs", "docs/b.md"],
            None,
        );
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-hub"]);
        assert_eq!(out.status.code(), Some(0), "stderr={}", stderr(&out));
        let so = stdout(&out);
        assert!(so.contains("check: 0 finding(s)"), "stdout={so}");
        assert!(so.contains("hub: ent-hub"), "stdout={so}");
        assert!(so.contains("file: "), "stdout names the areas file: {so}");
    });
}

// ---- spec §9 ct_areas_check 2: finding (a), uncovered file ----

/// A file under the checkout matching no pattern appears under `uncovered`;
/// exit 3, relative path reported (§9 check-2).
#[test]
fn uncovered_file_is_finding_a_exit_three() {
    with_seeded_brain(|| {
        let _guard = fixture_check_hub(
            "areas:\n  deploy:\n    - \"src/**\"\n",
            &["src/a.rs", "docs/b.md"],
            None,
        );
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-hub"]);
        assert_eq!(out.status.code(), Some(3), "stderr={}", stderr(&out));
        let so = stdout(&out);
        assert!(so.contains("uncovered (1):"), "stdout={so}");
        assert!(so.contains("docs/b.md"), "relative path reported: {so}");
        assert!(so.contains("check: 1 finding(s)"), "stdout={so}");
    });
}

// ---- spec §9 ct_areas_check 3: finding (b), dead pattern ----

/// A pattern matching nothing on disk appears under `dead patterns`; exit 3
/// (§9 check-3).
#[test]
fn dead_pattern_is_finding_b_exit_three() {
    with_seeded_brain(|| {
        let _guard = fixture_check_hub(
            "areas:\n  deploy:\n    - \"docs/**\"\n",
            &["src/a.rs"],
            None,
        );
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-hub"]);
        assert_eq!(out.status.code(), Some(3), "stderr={}", stderr(&out));
        let so = stdout(&out);
        assert!(so.contains("dead patterns (1):"), "stdout={so}");
        assert!(so.contains("deploy: docs/**"), "stdout={so}");
        // src/a.rs is ALSO uncovered by the lone dead pattern (T7 review
        // m4: pin the block AND the cross-class total, not just a substring
        // that proves nothing about which block it sits in).
        assert!(so.contains("uncovered (1):"), "stdout={so}");
        assert!(so.contains("src/a.rs"), "stdout={so}");
        assert!(so.contains("check: 2 finding(s)"), "stdout={so}");
    });
}

// ---- spec §9 ct_areas_check 4: finding (c), EXACT compare + case-only ----

/// EXACT compare: a stored area naming an undefined area appears under
/// `unknown stored areas` with its row count; a stored `Deploy` against a
/// file defining `deploy` IS a finding labeled case-only; exit 3 (§9
/// check-4).
#[test]
fn unknown_stored_area_exact_compare_with_case_only_label() {
    with_seeded_brain(|| {
        let _guard = fixture_check_hub(
            "areas:\n  deploy:\n    - \"**\"\n",
            &["src/a.rs"],
            None,
        );
        seeded_fact_with_entity("c-rust", "ent-hub", Some("Rust"));
        seeded_fact_with_entity("c-deploy", "ent-hub", Some("Deploy"));
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-hub"]);
        assert_eq!(out.status.code(), Some(3), "stderr={}", stderr(&out));
        let so = stdout(&out);
        assert!(so.contains("unknown stored areas (2):"), "stdout={so}");
        assert!(so.contains("Rust (1 fact rows)"), "stdout={so}");
        assert!(so.contains("Deploy (1 fact rows)"), "stdout={so}");
        // `Deploy` vs defined `deploy` is labeled case-only; `Rust` is not.
        // Lines are anchored on the finding-line shape (T7 review m5: a bare
        // substring could match the `file:` line by tempdir-path accident).
        let deploy_line = so
            .lines()
            .find(|l| l.trim_start().starts_with("Deploy ("))
            .expect("Deploy finding line");
        assert!(deploy_line.contains("case-only"), "line={deploy_line}");
        let rust_line = so
            .lines()
            .find(|l| l.trim_start().starts_with("Rust ("))
            .expect("Rust finding line");
        assert!(!rust_line.contains("case-only"), "line={rust_line}");
        assert!(so.contains("check: 2 finding(s)"), "stdout={so}");
    });
}

// ---- spec §9 ct_areas_check 5: gitignored + hard-skipped dirs ----

/// Gitignored dirs (`ign/`) and the hard-skipped `target/` produce NO
/// uncovered findings — the only uncovered file is the walked `.gitignore`
/// itself (LEDGER Q1: dot-files ARE walked, spec-literal) — and the walk
/// stays inside the checkout (§9 check-5).
#[test]
fn gitignored_and_hard_skipped_dirs_produce_no_findings() {
    with_seeded_brain(|| {
        let _guard = fixture_check_hub(
            "areas:\n  deploy:\n    - \"src/**\"\n",
            &["src/a.rs", "ign/x.txt", "target/lib.js"],
            Some("ign/\n"),
        );
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-hub"]);
        assert_eq!(out.status.code(), Some(3), "stderr={}", stderr(&out));
        let so = stdout(&out);
        assert!(
            !so.contains("ign/x.txt"),
            "gitignored file never uncovered: {so}"
        );
        assert!(
            !so.contains("target/lib.js"),
            "hard-skipped target/ never uncovered: {so}"
        );
        assert!(so.contains(".gitignore"), "walked dot-file IS uncovered: {so}");
        assert!(so.contains("check: 1 finding(s)"), "stdout={so}");
    });
}

// ---- spec §9 ct_areas_check 6: unconfigured wisdom.areas_paths ----

/// No `wisdom.areas_paths` in config.json: exit 1 with PARSEABLE error
/// output (the `--json` error object on stdout, §9 check-6).
#[test]
fn unconfigured_areas_paths_refuses_with_parseable_error() {
    with_seeded_brain(|| {
        let brain_dir = std::env::var("CURATED_BRAIN_DIR").unwrap();
        std::fs::write(
            PathBuf::from(&brain_dir).join("config.json"),
            serde_json::json!({ "vault_path": null }).to_string(),
        )
        .unwrap();
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-hub", "--json"]);
        assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
        let v = stdout_json(&out);
        assert!(
            v["error"]
                .as_str()
                .unwrap()
                .contains("wisdom.areas_paths is not configured"),
            "json={v}"
        );
    });
}

/// CR#12 (spec §6.1): `wisdom` PRESENT with an EMPTY `areas_paths` map is
/// the UNCONFIGURED row of §9 — not the check-7 unknown-hub refusal (which
/// would list zero "configured keys").
#[test]
fn empty_areas_paths_map_refuses_as_unconfigured() {
    with_seeded_brain(|| {
        let brain_dir = std::env::var("CURATED_BRAIN_DIR").unwrap();
        std::fs::write(
            PathBuf::from(&brain_dir).join("config.json"),
            serde_json::json!({ "vault_path": null, "wisdom": { "areas_paths": {} } })
                .to_string(),
        )
        .unwrap();
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-hub"]);
        assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(err.contains("not configured"), "stderr={err}");
        assert!(!err.contains("configured keys"), "wrong refusal row: {err}");
        assert!(
            !err.contains("dropped"),
            "an empty map is NOT a dropped block — no drop diagnostic: {err}"
        );
    });
}

/// CR#14 (spec §6.1): a wisdom block dropped fail-closed at load surfaces
/// the ACTUAL parse error, not a hardcoded list of known causes.
#[test]
fn dropped_wisdom_block_reports_actual_parse_error() {
    with_seeded_brain(|| {
        let brain_dir = std::env::var("CURATED_BRAIN_DIR").unwrap();
        std::fs::write(
            PathBuf::from(&brain_dir).join("config.json"),
            serde_json::json!({
                "vault_path": null,
                "wisdom": { "areas_paths": { "ent-hub": 42 } }
            })
            .to_string(),
        )
        .unwrap();
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-hub"]);
        assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(err.contains("not configured"), "stderr={err}");
        assert!(
            err.contains("wisdom.areas_paths[ent-hub] must be a string path"),
            "must carry the real parse cause: {err}"
        );
        assert!(
            !err.contains("duplicate areas-file directories, or a relative"),
            "hardcoded cause list must be gone: {err}"
        );
    });
}

// ---- spec §9 ct_areas_check 7: unknown hub key ----

/// Unknown `--hub` id: exit 1; the refusal lists ALL configured keys
/// (mirroring set-2, §9 check-7).
#[test]
fn unknown_hub_refusal_lists_configured_keys() {
    with_seeded_brain(|| {
        let _guard = fixture_check_hub(
            "areas:\n  deploy:\n    - \"**\"\n",
            &["src/a.rs"],
            None,
        );
        // Text mode: the refusal text goes to STDERR (§5.3).
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-nope"]);
        assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
        let err = stderr(&out);
        assert!(err.contains("check refused"), "stderr={err}");
        assert!(err.contains("ent-hub"), "must list configured keys: {err}");

        // JSON mode: the SAME refusal parses as {"error": ...} on STDOUT.
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-nope", "--json"]);
        assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
        let v = stdout_json(&out);
        assert!(v["error"].as_str().unwrap().contains("ent-nope"), "json={v}");
    });
}

// ---- spec §9 ct_areas_check 8: unloadable areas file ----

/// A configured hub whose areas file does not parse (missing file): exit 1,
/// NEVER a false clean (§5.4 loud-failure, §9 check-8).
#[test]
fn unloadable_areas_file_refuses_never_false_clean() {
    with_seeded_brain(|| {
        let brain_dir = std::env::var("CURATED_BRAIN_DIR").unwrap();
        let nowhere = PathBuf::from(&brain_dir).join("checkout");
        std::fs::create_dir_all(&nowhere).unwrap();
        std::fs::write(
            PathBuf::from(&brain_dir).join("config.json"),
            serde_json::json!({
                "vault_path": null,
                "wisdom": { "areas_paths": { "ent-hub":
                    nowhere.join(".ct-areas.yaml").display().to_string() } }
            })
            .to_string(),
        )
        .unwrap();
        brain_db()
            .execute(
                "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
                 VALUES ('ent-hub', 'ent-hub', 'concept', 'summary', 100, 100)",
                [],
            )
            .unwrap();
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-hub", "--json"]);
        assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
        let v = stdout_json(&out);
        let msg = v["error"].as_str().unwrap();
        assert!(msg.contains("check refused"), "json={v}");
        // The ONLY stdout object is the error object: no report keys can
        // smuggle a false-clean past a JSON caller (T7 review m3 — the old
        // `!msg.contains("check: 0")` could never fail).
        assert!(v.get("clean").is_none(), "no clean key on refusal: {v}");
        assert!(
            v.get("truncated").is_none(),
            "no report keys on refusal: {v}"
        );
    });
}

// ---- spec §9 ct_areas_check 9: pre-V30 schema, never migrates ----

/// Pre-V30 schema: exit 1 with the UPGRADE_HINT text, and the db file's
/// bytes are untouched — check opens READ-ONLY and never migrates (§9
/// check-9; the `areas_rename_dry_run_on_pre_v30_db_writes_nothing`
/// precedent).
#[test]
fn pre_v30_schema_refuses_with_upgrade_hint_and_writes_nothing() {
    let dir = fixture_pre_v30_brain();
    let db = dir.path().join("brain.db");
    let before = std::fs::read(&db).unwrap();
    let out = run_ct_with_env(
        &["wisdom", "areas", "check", "--hub", "ent-hub", "--json"],
        [("CURATED_BRAIN_DIR", dir.path().to_str().unwrap())],
    );
    assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
    let v = stdout_json(&out);
    let msg = v["error"].as_str().unwrap();
    assert!(msg.contains("schema is too old"), "json={v}");
    assert!(
        msg.contains("never migrates"),
        "UPGRADE_HINT text present: {v}"
    );
    assert_eq!(
        std::fs::read(&db).unwrap(),
        before,
        "db bytes untouched — no migration"
    );
}

// ---- spec §9 ct_areas_check 10: --json report shape ----

/// `--json` mode: the report object parses and carries the §5.3 shape —
/// `hub`, `file`, `clean`, `truncated`, `uncovered_files`, `dead_patterns`,
/// `unknown_stored_areas` (incl. `case_only`) — and a refusal in JSON mode
/// parses as `{"error": ...}` on stdout (§9 check-10).
#[test]
fn json_mode_report_shape_and_refusal_object() {
    with_seeded_brain(|| {
        let _guard = fixture_check_hub(
            "areas:\n  deploy:\n    - \"src/**\"\n",
            &["src/a.rs", "docs/b.md"],
            None,
        );
        seeded_fact_with_entity("c-case", "ent-hub", Some("Deploy"));
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-hub", "--json"]);
        assert_eq!(out.status.code(), Some(3), "stderr={}", stderr(&out));
        let v = stdout_json(&out);
        assert_eq!(v["hub"], serde_json::json!("ent-hub"), "json={v}");
        assert!(v["file"].as_str().unwrap().ends_with(".ct-areas.yaml"));
        assert_eq!(v["clean"], serde_json::json!(false), "json={v}");
        assert_eq!(v["truncated"], serde_json::json!(false), "json={v}");
        assert_eq!(
            v["uncovered_files"],
            serde_json::json!(["docs/b.md"]),
            "json={v}"
        );
        assert_eq!(v["dead_patterns"], serde_json::json!([]), "json={v}");
        let unknown = v["unknown_stored_areas"].as_array().unwrap();
        assert_eq!(unknown.len(), 1, "json={v}");
        assert_eq!(unknown[0]["area"], serde_json::json!("Deploy"));
        assert_eq!(unknown[0]["fact_rows"], serde_json::json!(1));
        assert_eq!(unknown[0]["case_only"], serde_json::json!(true));
    });
}

// ---- spec §9 ct_areas_check 11: same-survivor collision (LEDGER) ----

/// Same-survivor collision between two configured keys (`ent-b` redirects to
/// live `ent-a`): exit 1 — the CLI refusal LEDGER says lands HERE (§9
/// check-11, §3.3 fail-closed).
#[test]
fn same_survivor_collision_refuses_exit_one() {
    with_seeded_brain(|| {
        let a = TempDir::new().unwrap();
        let b = TempDir::new().unwrap();
        let fa = a.path().join(".ct-areas.yaml");
        let fb = b.path().join(".ct-areas.yaml");
        std::fs::write(&fa, "areas:\n  deploy:\n    - \"**\"\n").unwrap();
        std::fs::write(&fb, "areas:\n  deploy:\n    - \"**\"\n").unwrap();
        let brain_dir = std::env::var("CURATED_BRAIN_DIR").unwrap();
        std::fs::write(
            PathBuf::from(&brain_dir).join("config.json"),
            serde_json::json!({
                "vault_path": null,
                "wisdom": { "areas_paths": {
                    "ent-a": fa.display().to_string(),
                    "ent-b": fb.display().to_string()
                } }
            })
            .to_string(),
        )
        .unwrap();
        {
            let conn = brain_db();
            conn.execute(
                "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
                 VALUES ('ent-a', 'ent-a', 'concept', 's', 100, 100)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
                 VALUES ('ent-b', 'ent-b', 'concept', 's', 100, 100)",
                [],
            )
            .unwrap();
            conn.execute(
                // Controller fixup (T7 gate 1, 12/2): the seeded V30 brain's
                // entity_redirects carries NOT NULL created_at — the raw
                // 2-column INSERT here failed the constraint (the child
                // modeled its pre-V30 scratch schema instead). Same fix as
                // the engine's own merge() (areas_check.rs:793).
                "INSERT INTO entity_redirects (entity_id, merged_into, created_at) VALUES ('ent-b', 'ent-a', 1)",
                [],
            )
            .unwrap();
        }
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-a", "--json"]);
        assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
        let v = stdout_json(&out);
        assert!(
            v["error"]
                .as_str()
                .unwrap()
                .contains("configured hubs collide"),
            "json={v}"
        );
    });
}

// ---- spec §9 ct_areas_check 12: missing brain.db ----

/// Missing `brain.db`: exit 1 with its OWN JSON error object on stdout
/// ("run ingest first") — never the dispatcher's stderr-only path (§9
/// check-12, §6.8).
#[test]
fn missing_brain_db_refuses_with_own_json_error_object() {
    let empty = TempDir::new().unwrap();
    let out = run_ct_with_env(
        &["wisdom", "areas", "check", "--hub", "ent-hub", "--json"],
        [("CURATED_BRAIN_DIR", empty.path().to_str().unwrap())],
    );
    assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
    let v = stdout_json(&out);
    assert!(
        v["error"]
            .as_str()
            .unwrap()
            .contains("run ingest first"),
        "json={v}"
    );
}

// ---- brief add 1 (case 13): clap usage error pins the §5.3 contract ----

/// Missing `--hub`: clap usage error exits 1 with NOTHING on stdout — pins
/// "stdout-without-parseable-JSON at exit 1 = usage/infra, not drift" (§5.3).
#[test]
fn missing_hub_clap_usage_error_stdout_empty() {
    let out = run_ct(&["wisdom", "areas", "check"]);
    assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
    assert!(
        stdout(&out).is_empty(),
        "usage error writes NOTHING to stdout: {:?}",
        stdout(&out)
    );
}

// ---- brief add 2 (case 14, LEDGER): dead/unresolvable hub ----

/// A configured hub whose redirect chain dead-ends (`ent-hub` → `ent-gone`,
/// which does not exist): exit 1, refusal names the unresolvable hub (§6.6;
/// the LEDGER refusal-ladder CLI test).
#[test]
fn dead_hub_refuses_exit_one() {
    with_seeded_brain(|| {
        let _guard = fixture_check_hub(
            "areas:\n  deploy:\n    - \"**\"\n",
            &["src/a.rs"],
            None,
        );
        brain_db()
            .execute(
                // Controller fixup (T7 gate 1, 12/2): NOT NULL created_at on
                // the seeded V30 brain's entity_redirects (see the collision
                // test's fixup note).
                "INSERT INTO entity_redirects (entity_id, merged_into, created_at) VALUES ('ent-hub', 'ent-gone', 1)",
                params![],
            )
            .unwrap();
        let out = run_ct(&["wisdom", "areas", "check", "--hub", "ent-hub", "--json"]);
        assert_eq!(out.status.code(), Some(1), "stderr={}", stderr(&out));
        let v = stdout_json(&out);
        assert!(
            v["error"]
                .as_str()
                .unwrap()
                .contains("unresolvable"),
            "json={v}"
        );
    });
}
