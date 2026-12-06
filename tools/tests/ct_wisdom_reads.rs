//! CLI contract of `ct wisdom contradictions` / `ct wisdom signatures`
//! (issue #440): row shape, DD9-empty, shared-validation and cursor
//! refusals, and old-schema behavior. Refusals exit 1 with a JSON object.

mod common;

use common::{brain_db, run_ct, seeded_fact_with_entity, with_seeded_brain};
use serde_json::{json, Value};

fn run_json(args: &[&str]) -> (Option<i32>, Value) {
    let out = run_ct(args);
    let value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {} / stderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out.status.code(), value)
}

fn assert_refused(args: &[&str], code: &str) {
    let (exit, value) = run_json(args);
    assert_eq!(exit, Some(1), "{args:?}: {value}");
    assert_eq!(value["error"], code, "{args:?}: {value}");
    assert!(value["hint"].as_str().is_some_and(|h| !h.is_empty()));
}

fn write_config(config: Value) {
    let dir = std::env::var("CURATED_BRAIN_DIR").unwrap();
    std::fs::write(
        std::path::Path::new(&dir).join("config.json"),
        config.to_string(),
    )
    .unwrap();
}

fn seed_log() {
    let conn = brain_db();
    for (id, at) in [("clog_a", 10), ("clog_b", 20)] {
        conn.execute(
            "INSERT INTO contradiction_log
                (id, created_at, verdict, reason, detector, target_id, incoming_id)
             VALUES (?1, ?2, 'retire', 'r', 'synthesis', 't', 'i')",
            rusqlite::params![id, at],
        )
        .unwrap();
    }
}

/// A routed correction whose live target is `fact_t`.
fn seed_routed() {
    seeded_fact_with_entity("fact_t", "ent", None);
    brain_db()
        .execute_batch(
            "INSERT INTO documents (id, path, hash, tier, status)
                 VALUES (900, '/v/r.md', 'h', 'user_doc', 'indexed');
             INSERT INTO deposit_attribution (document_path, speaker, kind, source, deposited_at)
                 VALUES ('/v/r.md', 'kurt', 'stated', 'chat', '2026-12-05');
             INSERT INTO curated_proposals
                 (id, kind, entity_id, reasoning, model, status, created_at)
                 VALUES ('prop_r', 'update_entity', 'ent', 'route/human_target: r',
                         'precedence-rules', 'pending', 1);
             INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
                 VALUES ('prop_r', 900, 'trigger');
             INSERT INTO curated_proposal_items (id, proposal_id, item_type, target_id, payload)
                 VALUES ('item_r', 'prop_r', 'fact_update', 'fact_t', '{\"body\":\"9090\"}');",
        )
        .unwrap();
}

#[test]
fn contradictions_json_rows_and_pages() {
    with_seeded_brain(|| {
        seed_log();
        let (exit, rows) = run_json(&["wisdom", "contradictions", "--json"]);
        assert_eq!(exit, Some(0), "{rows}");
        assert_eq!(rows.as_array().unwrap().len(), 2);
        assert_eq!(rows[0]["id"], "clog_b", "newest first");
        let mut keys: Vec<&str> = rows[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "can_retire_older",
                "can_reverse",
                "created_at",
                "detector",
                "id",
                "incoming_id",
                "incoming_title",
                "proposal_id",
                "proposal_status",
                "reason",
                "reverses_id",
                "source_path",
                "target_id",
                "target_title",
                "verdict",
            ]
        );

        let (exit, page) = run_json(&[
            "wisdom",
            "contradictions",
            "--json",
            "--before-ms",
            "20",
            "--before-id",
            "clog_b",
        ]);
        assert_eq!(exit, Some(0), "{page}");
        assert_eq!(page.as_array().unwrap().len(), 1);
        assert_eq!(page[0]["id"], "clog_a");
    });
}

#[test]
fn contradictions_refuses_bad_params_and_cursors() {
    with_seeded_brain(|| {
        seed_log();
        let base = ["wisdom", "contradictions", "--json"];
        for (extra, code) in [
            (&["--before-ms", "20"][..], "invalid_params"),
            (&["--before-id", "clog_b"][..], "invalid_params"),
            (&["--limit", "0"][..], "invalid_params"),
            // T4 r1 m3: a negative limit is NOT a clap parse refusal (exit 2,
            // usage on stderr) — it reaches the shared validation and returns
            // the JSON error object with exit 1 like any other limit < 1.
            (&["--limit", "-1"][..], "invalid_params"),
            // T4 delta r3 m3: negative --before-ms parses too (reaching the
            // cursor check, hence unknown_cursor) instead of a clap exit-2
            // refusal on `-10`.
            (
                &["--before-ms", "-10", "--before-id", "clog_none"][..],
                "unknown_cursor",
            ),
            (
                &["--before-ms", "20", "--before-id", "clog_none"][..],
                "unknown_cursor",
            ),
            (
                &["--before-ms", "10", "--before-id", "clog_b"][..],
                "unknown_cursor",
            ),
        ] {
            assert_refused(&[&base[..], extra].concat(), code);
        }

        // Text mode: the hint on stdout, exit 1.
        let out = run_ct(&["wisdom", "contradictions", "--limit", "0"]);
        assert_eq!(out.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&out.stdout).contains("`limit` must be at least 1"));
    });
}

#[test]
fn signatures_json_shape_and_confirmations_off() {
    with_seeded_brain(|| {
        seed_routed();
        let (exit, rows) = run_json(&["wisdom", "signatures", "--json"]);
        assert_eq!(exit, Some(0), "{rows}");
        assert_eq!(
            rows,
            json!([{
                "fact_id": null,
                "proposal_id": "prop_r",
                "item_ids": ["item_r"],
                "title": "Title fact_t",
                "body": "9090",
                "attributed_speaker": "kurt",
                "source_document": "/v/r.md",
            }])
        );

        write_config(json!({ "confirmations": { "enabled": false } }));
        let (exit, rows) = run_json(&["wisdom", "signatures", "--json"]);
        assert_eq!((exit, rows), (Some(0), json!([])));
    });
}

#[test]
fn old_brain_refusals_and_successes() {
    with_seeded_brain(|| {
        brain_db()
            .execute_batch("DROP TABLE contradiction_log")
            .unwrap();

        assert_refused(&["wisdom", "contradictions", "--json"], "schema_too_old");

        // auto mode never touches the log.
        let (exit, rows) = run_json(&["wisdom", "signatures", "--json"]);
        assert_eq!((exit, rows), (Some(0), json!([])));

        write_config(json!({ "contradiction": { "mode": "flag_unsigned" } }));
        assert_refused(&["wisdom", "signatures", "--json"], "schema_too_old");

        // The confirmations gate comes before the probe.
        write_config(json!({
            "confirmations": { "enabled": false },
            "contradiction": { "mode": "flag_unsigned" },
        }));
        let (exit, rows) = run_json(&["wisdom", "signatures", "--json"]);
        assert_eq!((exit, rows), (Some(0), json!([])));

        // Neither command migrated the brain.
        let tables: i64 = brain_db()
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'contradiction_log'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0);
    });
}
