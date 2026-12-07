//! Lane 5 T2 RED-first tests: the `ct wisdom kind set` CLI surface
//! (spec specs/2026-12-06-lane5-kind-tagging §A, §E Q8/Q11). Written FIRST —
//! before the verb exists, every run below fails on its own assertion
//! (unrecognized subcommand), which is the behavioral RED evidence.

mod common;

use common::{brain_db, run_ct, seed_fact, with_seeded_brain};
use rusqlite::params;

fn out(output: &std::process::Output) -> (i32, String, String) {
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

/// Config-free wisdom facts: the kind verb needs no areas block.
fn seed_kind_fact(id: &str, okf_type: Option<&str>, last_accessed_at: i64, access_count: i64) {
    brain_db()
        .execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embedding, okf_type
             ) VALUES (?1, 'ent_t', ?2, ?3, '[]', 'inferred', 'librarian_inferred',
                       NULL, NULL, 100, 100, ?4, ?5, NULL, NULL, NULL, ?6)",
            params![
                id,
                format!("Title {id}"),
                format!("Body {id}"),
                last_accessed_at,
                access_count,
                okf_type
            ],
        )
        .unwrap();
}

/// Q11 door: 51 distinct ids are refused run-level with the cap named.
#[test]
fn cap_fifty_one_distinct_ids_refused() {
    with_seeded_brain(|| {
        let ids: Vec<String> = (0..51).map(|i| format!("fact-{i}")).collect();
        let idrefs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let mut args: Vec<&str> = vec!["wisdom", "kind", "set", "--kind", "rule"];
        for id in idrefs {
            args.push("--id");
            args.push(id);
        }
        let (code, stdout, stderr) = out(&run_ct(&args));
        let combined = format!("{stdout}{stderr}");
        assert!(code != 0, "51 ids must be refused: {combined}");
        assert!(
            combined.contains("50"),
            "cap error names the cap: {combined}"
        );
    });
}

/// Controller disclosure pin: duplicates are DEDUPED before the cap check —
/// 60 flags naming 50 distinct ids is accepted (dry run exits 0). F8 (Fable
/// T4): the flags actually name 50 distinct ids now (the single-id case is
/// the dedupe test's own shape, covered separately below/at unit level).
#[test]
fn duplicates_are_deduped_before_the_cap() {
    with_seeded_brain(|| {
        let ids: Vec<String> = (0..50).map(|i| format!("dup-fact-{i}")).collect();
        for id in &ids {
            seed_kind_fact(id, None, 0, 0);
        }
        let idrefs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let mut args: Vec<&str> = vec!["wisdom", "kind", "set", "--kind", "rule"];
        // Each of the 50 distinct ids once...
        for id in &idrefs {
            args.push("--id");
            args.push(id);
        }
        // ...plus 10 more repeats of the first 10 = 60 flags / 50 distinct.
        for id in idrefs.iter().take(10) {
            args.push("--id");
            args.push(id);
        }
        let (code, stdout, stderr) = out(&run_ct(&args));
        let combined = format!("{stdout}{stderr}");
        assert!(
            !combined.contains("at most 50"),
            "dedupe precedes the cap check: {combined}"
        );
        assert_eq!(
            code, 0,
            "60 flags / 1 distinct id is a legal dry run: {combined}"
        );
        assert!(
            stdout.contains("would-write"),
            "dry run classifies: {stdout}"
        );
    });
}

/// §A: `--kind` and `--clear` are mutually exclusive and one is required.
#[test]
fn kind_and_clear_are_mutually_exclusive() {
    with_seeded_brain(|| {
        seed_fact("f1");
        let (code, _o, stderr) = out(&run_ct(&[
            "wisdom", "kind", "set", "--id", "f1", "--kind", "rule", "--clear",
        ]));
        assert!(code != 0, "--kind with --clear must refuse");
        assert!(!stderr.is_empty(), "clap prints a usage error: {stderr}");
    });
}

#[test]
fn missing_target_is_a_parse_refusal() {
    with_seeded_brain(|| {
        seed_fact("f1");
        let (code, _o, _e) = out(&run_ct(&["wisdom", "kind", "set", "--id", "f1"]));
        assert!(code != 0, "neither --kind nor --clear must refuse at parse");
    });
}

/// §A door (Q7/C5): a slug outside KIND_VOCAB is refused before any DB read.
#[test]
fn bad_slug_refused_pre_db() {
    with_seeded_brain(|| {
        seed_fact("f1");
        for slug in ["Fact", "handoff", "Person"] {
            let (code, stdout, stderr) = out(&run_ct(&[
                "wisdom", "kind", "set", "--id", "f1", "--kind", slug, "--yes",
            ]));
            let combined = format!("{stdout}{stderr}");
            assert!(code != 0, "slug {slug} must refuse: {combined}");
            assert!(
                combined.contains("rule") && combined.contains("kind"),
                "error names the vocabulary: {combined}"
            );
            let okf: Option<String> = brain_db()
                .query_row(
                    "SELECT okf_type FROM llm_wiki_entries WHERE id = 'f1'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(okf, None, "bad slug must never write");
        }
    });
}

/// Q11: NO filter/wildcard selector exists — the parse definition accepts no
/// `--filter`/`--entity`/`--all` style args.
#[test]
fn no_filter_or_wildcard_selector_exists() {
    with_seeded_brain(|| {
        let (code, stdout, _e) = out(&run_ct(&["wisdom", "kind", "set", "--help"]));
        assert_eq!(code, 0);
        for banned in ["--filter", "--entity", "--all", "--where", "--query"] {
            assert!(
                !stdout.contains(banned),
                "selector arg {banned} must not exist (Q11): {stdout}"
            );
        }
        // And an attempt to use one fails at parse.
        let (code, _o, _e) = out(&run_ct(&[
            "wisdom", "kind", "set", "--id", "f1", "--kind", "rule", "--all",
        ]));
        assert!(code != 0, "unknown selector args must fail to parse");
    });
}

/// §A/Q2: dry run is the DEFAULT — full classification printed, database
/// byte-state unchanged (no column write, no outbox, no audit, no schema
/// migration side effect on the seeded user_version).
#[test]
fn dry_run_is_default_and_does_not_mutate() {
    with_seeded_brain(|| {
        seed_kind_fact("f-dry", None, 0, 0);
        // F8 (Fable T4): fingerprint the db AND the WAL sidecar — hashing
        // only brain.db depends on a checkpoint when the last connection
        // closes.
        let before = db_fingerprint_with_wal();
        let (code, stdout, stderr) = out(&run_ct(&[
            "wisdom", "kind", "set", "--id", "f-dry", "--kind", "rule",
        ]));
        let combined = format!("{stdout}{stderr}");
        assert_eq!(code, 0, "dry run succeeds: {combined}");
        assert!(
            stdout.contains("would-write"),
            "per-id would-write line: {stdout}"
        );
        assert!(
            stdout.contains("f-dry"),
            "per-id line names the id: {stdout}"
        );
        assert!(
            stdout.to_lowercase().contains("summary"),
            "summary line: {stdout}"
        );
        assert_eq!(
            before,
            db_fingerprint_with_wal(),
            "dry run must not mutate the database (incl. WAL sidecar)"
        );
        // F8 (Fable T4): a dry run writes no outbox and no audit rows.
        let db = brain_db();
        let outbox: i64 = db
            .query_row("SELECT COUNT(*) FROM llm_wiki_outbox", [], |r| r.get(0))
            .unwrap();
        assert_eq!(outbox, 0, "dry run pushes no outbox rows");
        let audit: i64 = db
            .query_row("SELECT COUNT(*) FROM curated_agent_log", [], |r| r.get(0))
            .unwrap();
        assert_eq!(audit, 0, "dry run writes no audit rows");
    });
}

/// §E Q8 all-or-nothing: one refused id + `--yes` writes nothing, exits
/// non-zero, and the classification + reasons are printed.
#[test]
fn yes_run_with_one_refused_id_writes_nothing() {
    with_seeded_brain(|| {
        seed_kind_fact("f-ok", None, 0, 0);
        let (code, stdout, stderr) = out(&run_ct(&[
            "wisdom",
            "kind",
            "set",
            "--id",
            "f-ok",
            "--id",
            "absent-id",
            "--kind",
            "rule",
            "--yes",
        ]));
        let combined = format!("{stdout}{stderr}");
        assert!(code != 0, "one refused id refuses the run: {combined}");
        assert!(
            combined.contains("absent-id"),
            "refused id listed: {combined}"
        );
        let db = brain_db();
        let okf: Option<String> = db
            .query_row(
                "SELECT okf_type FROM llm_wiki_entries WHERE id = 'f-ok'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(okf, None, "nothing written");
        let outbox: i64 = db
            .query_row("SELECT COUNT(*) FROM llm_wiki_outbox", [], |r| r.get(0))
            .unwrap();
        assert_eq!(outbox, 0, "outbox empty");
        let audit: i64 = db
            .query_row("SELECT COUNT(*) FROM curated_agent_log", [], |r| r.get(0))
            .unwrap();
        assert_eq!(audit, 0, "audit empty");
    });
}

/// §B steps 4-7 end-to-end through the CLI: `--yes` commits the tag, one
/// outbox Update with the new kind and stored usage fields, one audit row.
#[test]
fn yes_run_commits_tag_outbox_and_audit() {
    with_seeded_brain(|| {
        seed_kind_fact("f-go", None, 555, 7);
        let (code, stdout, stderr) = out(&run_ct(&[
            "wisdom", "kind", "set", "--id", "f-go", "--kind", "rule", "--yes",
        ]));
        let combined = format!("{stdout}{stderr}");
        assert_eq!(code, 0, "commit succeeds: {combined}");
        assert!(
            stdout.contains("written f-go"),
            "committed run labels the per-id line \"written\" (F7, Fable T4): {stdout}"
        );
        assert!(
            !stdout.contains("would-write"),
            "a committed run never prints would-write: {stdout}"
        );
        let db = brain_db();
        let okf: Option<String> = db
            .query_row(
                "SELECT okf_type FROM llm_wiki_entries WHERE id = 'f-go'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(okf, Some("rule".into()), "column carries the kind");
        let payload: String = db
            .query_row(
                "SELECT payload FROM llm_wiki_outbox
                  WHERE table_name = 'entries' AND operation = 'UPDATE'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(v["okf_type"], serde_json::json!("rule"), "payload parity");
        assert_eq!(
            v["last_accessed_at"],
            serde_json::json!(555),
            "stored usage copied"
        );
        assert_eq!(
            v["access_count"],
            serde_json::json!(7),
            "stored usage copied"
        );
        let (tool, entity_id): (String, Option<String>) = db
            .query_row("SELECT tool, entity_id FROM curated_agent_log", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(tool, "wisdom_kind_set");
        assert!(entity_id.is_none(), "audit target None");
    });
}

/// §B step 3: a run whose ids are all unchanged is a successful no-op with
/// an explicit nothing-to-write summary.
#[test]
fn all_unchanged_is_a_no_op_success() {
    with_seeded_brain(|| {
        seed_kind_fact("f-same", Some("rule"), 0, 0);
        let (code, stdout, stderr) = out(&run_ct(&[
            "wisdom", "kind", "set", "--id", "f-same", "--kind", "rule", "--yes",
        ]));
        let combined = format!("{stdout}{stderr}");
        assert_eq!(code, 0, "no-op succeeds: {combined}");
        assert!(
            stdout.to_lowercase().contains("nothing to write"),
            "explicit nothing-to-write summary: {stdout}"
        );
        let db = brain_db();
        let outbox: i64 = db
            .query_row("SELECT COUNT(*) FROM llm_wiki_outbox", [], |r| r.get(0))
            .unwrap();
        assert_eq!(outbox, 0);
        let audit: i64 = db
            .query_row("SELECT COUNT(*) FROM curated_agent_log", [], |r| r.get(0))
            .unwrap();
        assert_eq!(audit, 0);
    });
}

/// Q8 clear end-to-end: `--clear --yes` NULLs a kind-typed row.
#[test]
fn clear_run_nulls_the_column() {
    with_seeded_brain(|| {
        seed_kind_fact("f-clr", Some("lesson"), 0, 0);
        let (code, stdout, stderr) = out(&run_ct(&[
            "wisdom", "kind", "set", "--id", "f-clr", "--clear", "--yes",
        ]));
        let combined = format!("{stdout}{stderr}");
        assert_eq!(code, 0, "clear succeeds: {combined}");
        let okf: Option<String> = brain_db()
            .query_row(
                "SELECT okf_type FROM llm_wiki_entries WHERE id = 'f-clr'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(okf, None, "clear NULLs the column");
    });
}

/// F1 (ladder c2): under `--json --yes` a refused run prints ONE parseable
/// JSON object on stdout (with the refused id), not the plain-text lines,
/// and exits non-zero.
#[test]
fn json_yes_refusal_prints_json_listing_the_refused_id() {
    with_seeded_brain(|| {
        seed_kind_fact("f-json", None, 0, 0);
        let (code, stdout, stderr) = out(&run_ct(&[
            "wisdom",
            "kind",
            "set",
            "--id",
            "f-json",
            "--id",
            "absent-id",
            "--kind",
            "rule",
            "--yes",
            "--json",
        ]));
        let combined = format!("{stdout}{stderr}");
        assert!(code != 0, "refused run exits non-zero: {combined}");
        let v: serde_json::Value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("stdout must be ONE JSON object ({e}): {stdout:?}"));
        assert_eq!(v["executed"], serde_json::json!(false));
        let refused = v["refused"].as_array().expect("refused array");
        assert!(
            refused
                .iter()
                .any(|r| r["id"] == serde_json::json!("absent-id")),
            "refused list carries the bad id: {v}"
        );
        // Nothing written (all-or-nothing).
        let okf: Option<String> = brain_db()
            .query_row(
                "SELECT okf_type FROM llm_wiki_entries WHERE id = 'f-json'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(okf, None);
    });
}

/// F2 (ladder c3): under `--json --yes`, a NON-refusal error (SQLITE_BUSY
/// from a second writer holding the db) must NOT render as the refusal
/// object — the JSON arm is gated on the same all-or-nothing condition the
/// text path uses, so the raw error surfaces and the exit is non-zero.
#[test]
fn json_yes_busy_error_is_not_a_refusal_object() {
    with_seeded_brain(|| {
        seed_kind_fact("f-busy", None, 0, 0);
        // Hold an exclusive write lock on the same brain.db file across the
        // spawned `ct` process; its 5s busy_timeout then expires with BUSY.
        let lock = brain_db();
        lock.execute_batch("BEGIN EXCLUSIVE;").unwrap();
        let (code, stdout, stderr) = out(&run_ct(&[
            "wisdom", "kind", "set", "--id", "f-busy", "--kind", "rule", "--yes", "--json",
        ]));
        drop(lock);
        assert!(code != 0, "a busy db under --json --yes must exit non-zero");
        assert!(
            !stdout.contains("\"executed\""),
            "stdout must NOT be a refusal/execution object: {stdout}"
        );
        assert!(!stderr.is_empty(), "the raw error must surface on stderr");
        // The run wrote nothing.
        let okf: Option<String> = brain_db()
            .query_row(
                "SELECT okf_type FROM llm_wiki_entries WHERE id = 'f-busy'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(okf, None, "busy run wrote nothing");
    });
}

/// F7 (fable confirm): a committed `--json --yes` run prints ONE parseable
/// JSON object with `executed == true` AND keeps the `would_write` key —
/// one key for both modes (Errata: committed-run JSON key; the text label
/// reads `written`).
#[test]
fn json_yes_committed_run_reports_executed_with_would_write_key() {
    with_seeded_brain(|| {
        seed_kind_fact("f-json-ok", None, 0, 0);
        let (code, stdout, stderr) = out(&run_ct(&[
            "wisdom",
            "kind",
            "set",
            "--id",
            "f-json-ok",
            "--kind",
            "rule",
            "--yes",
            "--json",
        ]));
        let combined = format!("{stdout}{stderr}");
        assert_eq!(code, 0, "committed run exits zero: {combined}");
        let v: serde_json::Value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|e| panic!("stdout must be ONE JSON object ({e}): {stdout:?}"));
        assert_eq!(v["executed"], serde_json::json!(true), "committed: {v}");
        assert!(
            v.get("would_write").is_some(),
            "committed run keeps the would_write key: {v}"
        );
        // The run actually wrote the kind.
        let okf: Option<String> = brain_db()
            .query_row(
                "SELECT okf_type FROM llm_wiki_entries WHERE id = 'f-json-ok'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(okf.as_deref(), Some("rule"), "committed run wrote the kind");
    });
}

/// F2 (ladder c2): `--id` is required — the parse layer refuses a bare
/// `kind set` before any file or db touch.
#[test]
fn missing_id_is_a_parse_refusal() {
    with_seeded_brain(|| {
        let (code, _o, stderr) = out(&run_ct(&["wisdom", "kind", "set", "--kind", "rule"]));
        assert!(code != 0, "no --id must refuse at parse");
        assert!(!stderr.is_empty(), "clap prints a usage error");
    });
}

/// F3 (ladder c2): test-plan item 2 legs — a dry run against a TOO-OLD
/// schema (entries table absent, `user_version` lowered) bails with the
/// upgrade hint, leaves `user_version` unchanged, and leaves the file bytes
/// unchanged (WAL checkpointed so the fingerprint is complete).
#[test]
fn dry_run_on_old_schema_hints_and_does_not_migrate() {
    with_seeded_brain(|| {
        // Simulate a pre-migration brain: drop the entries table and lower
        // the schema version (the dry run opens READ-ONLY, so it must refuse
        // rather than migrate underneath the preview).
        {
            let db = brain_db();
            db.execute("DROP TABLE llm_wiki_entries", []).unwrap();
            db.pragma_update(None, "user_version", 1).unwrap();
            // F4 (ladder c3): a blocked checkpoint must fail, not pass
            // silently — assert the busy flag (column 0) is 0.
            let busy: i64 = db
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
                .unwrap();
            assert_eq!(busy, 0, "fixture checkpoint must not be busy");
        }
        let before = db_fingerprint_with_wal();
        let (code, stdout, stderr) = out(&run_ct(&[
            "wisdom",
            "kind",
            "set",
            "--id",
            "f-old",
            "--kind",
            "rule",
        ]));
        let combined = format!("{stdout}{stderr}");
        assert!(code != 0, "old-schema dry run refuses: {combined}");
        assert!(
            combined.contains("too old") && combined.contains("ct ingest"),
            "upgrade hint appears: {combined}"
        );
        assert!(
            !combined.contains("would-write"),
            "no classification is printed: {combined}"
        );
        let after = db_fingerprint_with_wal();
        assert_eq!(before, after, "file bytes unchanged (no migration)");
        let uv: i64 = brain_db()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(uv, 1, "user_version unchanged by the dry run");
    });
}

/// Byte-level fingerprint of brain.db PLUS the `-wal` sidecar size (F3;
/// Fable T4 F8 made this the only fingerprint helper — the WAL-less variant
/// was removed as dead code): the db runs in WAL mode, so hashing only
/// brain.db depends on a checkpoint when the last connection closes.
fn db_fingerprint_with_wal() -> (Vec<u8>, u64) {
    // Checkpoint first so pending WAL frames fold into the main file.
    {
        let db = brain_db();
        // F4 (ladder c3): a blocked checkpoint must fail the fingerprint,
        // not pass silently — assert the busy flag (column 0) is 0.
        let busy: i64 = db
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))
            .unwrap();
        assert_eq!(busy, 0, "fingerprint checkpoint must not be busy");
    }
    let dir = std::env::var("CURATED_BRAIN_DIR").unwrap();
    let bytes = std::fs::read(std::path::Path::new(&dir).join("brain.db")).unwrap();
    let wal = std::fs::metadata(std::path::Path::new(&dir).join("brain.db-wal"))
        .map(|m| m.len())
        .unwrap_or(0);
    (bytes, wal)
}
