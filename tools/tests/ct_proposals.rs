//! Task 6: `ct proposals list|show` — headless proposal inspection.
//!
//! Seeded fixture uses the real AppDb schema plus direct SQL inserts matching
//! the curated_proposals DDL (two pending proposals, distinct created_at and
//! item counts).

use std::process::{Command, Output};

use temp_env::with_vars;
use tempfile::tempdir;

mod common;

use common::{init_brain_db, insert_pending_proposal};

/// Run `f` with a fresh proposal-seeded temp brain as CURATED_BRAIN_DIR.
fn with_seeded_proposals<F: FnOnce(&std::path::Path)>(f: F) {
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        init_brain_db(&dir);
        insert_pending_proposal(&dir, "prop-a", 2, 1_000);
        insert_pending_proposal(&dir, "prop-b", 1, 2_000);
        // Non-pending rows must be filtered out of `list`.
        insert_pending_proposal(&dir, "prop-approved", 5, 3_000);
        let conn = rusqlite::Connection::open(dir.join("brain.db")).unwrap();
        conn.execute(
            "UPDATE curated_proposals SET status='approved' WHERE id='prop-approved'",
            [],
        )
        .unwrap();
        drop(conn);
        f(&dir);
    });
}

fn run_ct(dir: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ct"))
        .env("CURATED_BRAIN_DIR", dir)
        .env_remove("CURATED_BRAIN_DB")
        .env_remove("CURATED_BRAIN_CONFIG")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn proposals_list_json_exits_zero_with_two_pending() {
    with_seeded_proposals(|dir| {
        let out = run_ct(dir, &["proposals", "list", "--json"]);
        assert!(
            out.status.success(),
            "ct proposals list failed: {} stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let arr = v.as_array().expect("list --json prints a bare JSON array");
        assert_eq!(arr.len(), 2, "only pending proposals: {v}");
        for entry in arr {
            assert!(entry.get("id").is_some(), "missing id: {entry}");
            assert!(
                entry.get("item_count").is_some(),
                "missing item_count: {entry}"
            );
            assert!(
                entry.get("created_at").is_some(),
                "missing created_at: {entry}"
            );
        }
        let ids: Vec<&str> = arr.iter().filter_map(|e| e["id"].as_str()).collect();
        assert_eq!(ids, ["prop-a", "prop-b"], "ordered by created_at");
        let counts: Vec<i64> = arr
            .iter()
            .filter_map(|e| e["item_count"].as_i64())
            .collect();
        assert_eq!(counts, [2, 1]);
    });
}

#[test]
fn proposals_show_json_contains_items() {
    with_seeded_proposals(|dir| {
        let out = run_ct(dir, &["proposals", "show", "prop-a", "--json"]);
        assert!(
            out.status.success(),
            "ct proposals show failed: {} stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["id"], "prop-a");
        let items = v["items"].as_array().expect("detail carries items");
        assert_eq!(items.len(), 2);
        assert!(items[0].get("payload").is_some(), "items include payloads");
    });
}

#[test]
fn proposals_show_text_mode_renders_summary() {
    with_seeded_proposals(|dir| {
        let out = run_ct(dir, &["proposals", "show", "prop-a"]);
        assert!(
            out.status.success(),
            "ct proposals show failed: {} stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.starts_with("prop-a\t"), "id line first: {text}");
        assert!(text.contains("2 item(s)"), "item count line: {text}");
    });
}

#[test]
fn proposals_show_unknown_id_exits_two() {
    with_seeded_proposals(|dir| {
        let out = run_ct(dir, &["proposals", "show", "no-such-id", "--json"]);
        assert_eq!(out.status.code(), Some(2), "unknown id must exit 2");
    });
}

// ---------------------------------------------------------------------------
// hvg Task 5: `ct proposals review` + evidence-rendering `proposals show`
// ---------------------------------------------------------------------------

use std::io::Write;
use std::path::Path;
use std::process::Stdio;

use tauri_app_lib::chunker::{Chunk, ChunkStrategyTag};
use tauri_app_lib::db::proposals::{
    insert_proposal, NewProposal, NewProposalItem, NewProposalSource, ProposalKind,
    ProposalSourceRole, StoredEvidenceChunk,
};

/// Seed a pending new_entity proposal with one anchored fact_add item via the
/// real `insert_proposal` path (same seam the librarian synthesis uses). The
/// evidence chunk lives in a real `documents`/`chunks` row so hydration
/// resolves `doc_path`; `content_hash` is set so the stable-hash lookup wins.
fn insert_anchored_proposal(dir: &Path, id: &str, created_at: i64) {
    let conn = rusqlite::Connection::open(dir.join("brain.db")).unwrap();
    // The anchor document row is shared; only insert it the first time
    // (seeding two proposals in one brain hits the documents.path UNIQUE).
    conn.execute(
        "INSERT OR IGNORE INTO documents (path, hash, tier, status) VALUES (?1, 'h_anchor', 'user_doc', 'indexed')",
        ["/vault/anchor-doc.md"],
    )
    .unwrap();
    let doc_id: i64 = conn
        .query_row(
            "SELECT id FROM documents WHERE path = ?1",
            ["/vault/anchor-doc.md"],
            |r| r.get(0),
        )
        .unwrap();
    let chunk = Chunk {
        text: "the quokka is a small macropod".into(),
        start_line: 3,
        end_line: 7,
        symbol_name: None,
        defined_symbol: None,
        strategy: ChunkStrategyTag::Prose,
    };
    let chunk_id: i64 = {
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM chunks WHERE doc_id = ?1 AND content_hash = 'hash-anchor'",
                [doc_id],
                |r| r.get(0),
            )
            .ok();
        match existing {
            Some(id) => id,
            None => tauri_app_lib::retrieval::insert_chunk(
                &conn,
                doc_id,
                &chunk,
                0,
                "ent_anchor",
                "hash-anchor",
            )
            .unwrap(),
        }
    };
    insert_proposal(
        &conn,
        &NewProposal {
            id: id.into(),
            kind: ProposalKind::NewEntity,
            entity_id: None,
            proposed_name: Some(format!("Project {id}")),
            proposed_type: Some("project".into()),
            reasoning: Some("Because.".into()),
            model: "fixture-model".into(),
        },
        &[NewProposalItem {
            id: format!("{id}-item-0"),
            item_type: "fact_add".into(),
            target_id: None,
            payload: serde_json::json!({
                "body": "A verified fact.",
                "tags": [],
                "confidence": "inferred"
            }),
            evidence: vec![StoredEvidenceChunk {
                chunk_id: Some(chunk_id),
                content_hash: "hash-anchor".into(),
                quote: "the quokka is a small macropod".into(),
                start_line: Some(3),
                end_line: Some(7),
                source_kind: None,
            }],
        }],
        &[NewProposalSource {
            doc_id,
            role: ProposalSourceRole::Trigger,
        }],
    )
    .unwrap();
    // insert_proposal stamps created_at with wall clock; the fixture wants a
    // deterministic, ordered value like the SQL-seeded rows above.
    conn.execute(
        "UPDATE curated_proposals SET created_at = ?1 WHERE id = ?2",
        rusqlite::params![created_at, id],
    )
    .unwrap();
}

/// `run_ct` with piped stdin: write `input` to the child, then collect the
/// full output (the harness extension the plan sketched).
fn run_ct_with_stdin(dir: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ct"))
        .env("CURATED_BRAIN_DIR", dir)
        .env_remove("CURATED_BRAIN_DB")
        .env_remove("CURATED_BRAIN_CONFIG")
        .env_remove("USER")
        // Windows has no standard `USER`; `cli_reviewer` falls back to
        // `USERNAME` before "cli-operator", so the fallback assertion needs
        // both stripped.
        .env_remove("USERNAME")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn ct");
    child
        .stdin
        .as_mut()
        .expect("piped stdin")
        .write_all(input)
        .expect("write review answers to ct stdin");
    child.wait_with_output().expect("ct proposals review")
}

fn proposal_status(dir: &Path, id: &str) -> String {
    let conn = rusqlite::Connection::open(dir.join("brain.db")).unwrap();
    conn.query_row(
        "SELECT status FROM curated_proposals WHERE id = ?1",
        [id],
        |r| r.get(0),
    )
    .unwrap()
}

/// #346 W2: the CLI review surface cannot accept a replacement of a
/// human-tier fact. `ct proposals review` is TTY-gated, so this drives the
/// library call the command makes after its gate.
#[test]
fn review_refuses_fact_update_on_human_target() {
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        init_brain_db(&dir);
        insert_anchored_proposal(&dir, "prop-h", 1_000);
        let mut conn = rusqlite::Connection::open(dir.join("brain.db")).unwrap();
        conn.execute_batch(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES ('ent_h', 'H', 'concept', '', 1, 1);
             INSERT INTO llm_wiki_entries
                 (id, entity_id, title, body, tags, confidence, source_type, created_at, updated_at)
             VALUES ('fact_h', 'ent_h', 't', 'Mine.', '[]', 'certain', 'user_confirmed', 1, 1);
             UPDATE curated_proposals SET kind = 'update_entity', entity_id = 'ent_h'
              WHERE id = 'prop-h';
             UPDATE curated_proposal_items SET item_type = 'fact_update', target_id = 'fact_h'
              WHERE proposal_id = 'prop-h';",
        )
        .unwrap();

        let err = tauri_app_lib::db::proposals_review::review_approve(&mut conn, "prop-h", "me")
            .expect_err("the CLI review surface must refuse");
        assert!(format!("{err:#}").contains("desktop app"), "{err:#}");
        assert_eq!(proposal_status(&dir, "prop-h"), "pending");
        let body: String = conn
            .query_row(
                "SELECT body FROM llm_wiki_entries WHERE id = 'fact_h'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(body, "Mine.");
    })
}

#[test]
fn review_gate_fires_before_queue_is_even_read() {
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        init_brain_db(&dir);
        let out = run_ct_with_stdin(&dir, &["proposals", "review"], b"");
        assert!(
            !out.status.success(),
            "gate is fail-closed even with an empty queue: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    })
}

#[test]
fn review_gate_refuses_piped_y_and_leaves_proposal_pending() {
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        init_brain_db(&dir);
        insert_anchored_proposal(&dir, "prop-y", 1_000);
        let out = run_ct_with_stdin(&dir, &["proposals", "review"], b"y\n");
        assert!(
            !out.status.success(),
            "the Human Verification Gate must refuse piped stdin: stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            text.contains("interactive terminal"),
            "refusal names the gate: {text}"
        );
        assert_eq!(
            proposal_status(&dir, "prop-y"),
            "pending",
            "no decision may be recorded through a pipe"
        );
    })
}

#[test]
fn review_gate_refuses_piped_n() {
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        init_brain_db(&dir);
        insert_anchored_proposal(&dir, "prop-n", 1_000);
        let out = run_ct_with_stdin(&dir, &["proposals", "review"], b"n\n");
        assert!(
            !out.status.success(),
            "piped rejection must also be refused: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            proposal_status(&dir, "prop-n"),
            "pending",
            "no decision may be recorded through a pipe"
        );
    })
}

/// Human Verification Gate: piped `s` is refused before the queue is read,
/// so both seeded proposals stay pending.
#[test]
fn review_gate_refuses_piped_s_without_state_change() {
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        init_brain_db(&dir);
        insert_anchored_proposal(&dir, "prop-a", 1_000);
        insert_anchored_proposal(&dir, "prop-b", 2_000);
        let out = run_ct_with_stdin(&dir, &["proposals", "review"], b"s\n");
        assert!(
            !out.status.success(),
            "piped skip must be refused: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(proposal_status(&dir, "prop-a"), "pending");
        assert_eq!(proposal_status(&dir, "prop-b"), "pending");
    })
}

#[test]
fn review_gate_refusal_exits_nonzero_with_guidance() {
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        init_brain_db(&dir);
        insert_anchored_proposal(&dir, "prop-x", 1_000);
        let out = run_ct_with_stdin(&dir, &["proposals", "review"], b"y\n");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            text.contains("Human Verification Gate") || text.contains("human-at-keyboard"),
            "refusal explains why: {text}"
        );
        assert_eq!(proposal_status(&dir, "prop-x"), "pending");
    })
}

/// PR #441 §7.3 (D12: "log refused attempts"): a piped-stdin refusal writes
/// ONE `curated_agent_log` row naming the gate, and the refusal message the
/// operator sees stays byte-identical to the pre-logging string.
#[test]
fn review_gate_refusal_writes_audit_row_and_keeps_message() {
    let refusal_message = "ct proposals review requires an interactive terminal (the Human Verification Gate is human-at-keyboard); piped/redirected stdin is refused";
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        init_brain_db(&dir);
        insert_anchored_proposal(&dir, "prop-log", 1_000);
        let out = run_ct_with_stdin(&dir, &["proposals", "review"], b"y\n");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains(refusal_message),
            "refusal message must stay byte-identical: {stderr}"
        );
        let conn = rusqlite::Connection::open(dir.join("brain.db")).unwrap();
        let (client, tool, operation, summary): (String, String, String, Option<String>) = conn
            .query_row(
                "SELECT client, tool, operation, summary FROM curated_agent_log
                  WHERE tool = 'proposals_review_gate'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .expect("the refusal must write exactly the gate audit row");
        assert_eq!(client, "cli");
        assert_eq!(tool, "proposals_review_gate");
        assert_eq!(operation, "write");
        assert!(
            summary
                .as_deref()
                .unwrap_or_default()
                .contains("is_terminal=false"),
            "summary names the refused stdin state: {summary:?}"
        );
        let extra: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM curated_agent_log WHERE tool = 'proposals_review'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(extra, 0, "no resolution rows on a refused session");
        let gate_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM curated_agent_log WHERE tool = 'proposals_review_gate'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(gate_rows, 1, "EXACTLY one refusal row (T4 review item 9)");
    })
}

/// PR #441 owner-approved edge case 2: a refusal against a
/// nonexistent/uninitialized brain must NOT create a brand-new brain.db —
/// the audit precondition skips the write when the DB file is absent, and
/// the operator still gets the byte-identical refusal message.
#[test]
fn review_gate_refusal_never_creates_a_brain() {
    let refusal_message = "ct proposals review requires an interactive terminal (the Human Verification Gate is human-at-keyboard); piped/redirected stdin is refused";
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        // Deliberately NO init_brain_db: the brain path does not exist.
        assert!(!dir.join("brain.db").exists());
        let out = run_ct_with_stdin(&dir, &["proposals", "review"], b"y\n");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains(refusal_message),
            "refusal message must stay byte-identical with no brain: {stderr}"
        );
        assert!(
            !dir.join("brain.db").exists(),
            "a refusal must never create a brain.db"
        );
    })
}

/// PR #441 review MAJOR (T1.5 rung 1): an EXISTING brain.db that predates
/// `curated_agent_log` (or any audit-insert failure: locked DB, missing
/// table) must NOT replace the operator-facing refusal with an insert
/// error. The gate refuses with the byte-identical message and the audit
/// failure is disclosed on stderr instead (spec §7.3, as amended).
#[test]
fn review_gate_refusal_message_survives_unmigrated_brain() {
    let refusal_message = "ct proposals review requires an interactive terminal (the Human Verification Gate is human-at-keyboard); piped/redirected stdin is refused";
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        // A brain.db file that exists but carries NO curated_agent_log
        // table — the "older build touched it" shape.
        let conn = rusqlite::Connection::open(dir.join("brain.db")).unwrap();
        conn.execute_batch("CREATE TABLE unrelated_legacy (id INTEGER);")
            .unwrap();
        drop(conn);
        let out = run_ct_with_stdin(&dir, &["proposals", "review"], b"y\n");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "the gate itself stays fail-closed: {stderr}"
        );
        assert!(
            stderr.contains(refusal_message),
            "the operator-facing refusal must stay byte-identical even when the audit insert cannot run: {stderr}"
        );
        assert!(
            stderr.contains("refused-attempt audit row not written"),
            "the audit failure must be disclosed on stderr (spec §9.1): {stderr}"
        );
    })
}

/// PR #441 §7.4: every CLI review RESOLUTION writes one in-transaction
/// `curated_agent_log` row (client `cli`, tool `proposals_review`,
/// operation `write`) — an agent-tier queue drain becomes visible and
/// reviewable after the fact. Approvals still resolve at AGENT tier
/// (`user_confirmed` stays app-only, spec §3.7-A).
#[test]
fn run_review_decision_writes_resolution_audit_rows() {
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        init_brain_db(&dir);
        insert_anchored_proposal(&dir, "prop-approve", 1_000);
        insert_anchored_proposal(&dir, "prop-reject", 2_000);
        let mut conn = rusqlite::Connection::open(dir.join("brain.db")).unwrap();

        // Approve: agent tier + reviewed_by + one audit row.
        let out = curated_thoughts_tools::cmds::run_review_decision(
            &mut conn,
            "y",
            "prop-approve",
            "audit-tester",
            None,
        )
        .expect("approve resolves");
        assert_eq!(out.status, "approved");
        assert_eq!(out.reviewed_by, "audit-tester");
        let source_type: String = conn
            .query_row(
                "SELECT le.entry_id FROM librarian_evidence le WHERE le.proposal_id = 'prop-approve' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .ok()
            .and_then(|fact_id: String| {
                conn.query_row(
                    "SELECT source_type FROM llm_wiki_entries WHERE id = ?1",
                    [&fact_id],
                    |r| r.get(0),
                )
                .ok()
            })
            .expect("approved fact committed");
        assert_ne!(
            source_type, "user_confirmed",
            "CLI approvals never confer the human tier"
        );

        // Reject: same audit row shape, default reason recorded.
        let out = curated_thoughts_tools::cmds::run_review_decision(
            &mut conn,
            "n",
            "prop-reject",
            "audit-tester",
            None,
        )
        .expect("reject resolves");
        assert_eq!(out.status, "rejected");

        let rows: Vec<(String, String, String, Option<String>)> = conn
            .prepare(
                "SELECT client, tool, operation, entity_id FROM curated_agent_log
                  WHERE tool = 'proposals_review' ORDER BY rowid",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        // `entity_id` is what links an audit row to its decision.
        assert_eq!(
            rows,
            vec![
                (
                    "cli".into(),
                    "proposals_review".into(),
                    "write".into(),
                    Some("prop-approve".into())
                ),
                (
                    "cli".into(),
                    "proposals_review".into(),
                    "write".into(),
                    Some("prop-reject".into())
                ),
            ],
            "one audit row per resolution, entity_id = proposal_id: {rows:?}"
        );
        let reason: String = conn
            .query_row(
                "SELECT reject_reason FROM curated_proposals WHERE id = 'prop-reject'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!reason.is_empty(), "reject records its reason");
    })
}

/// PR #441 §9.5 (rung-2 fold): a forced audit failure mid-resolution rolls
/// BOTH writes back — the proposal stays pending and no facts commit.
#[test]
fn run_review_decision_audit_failure_rolls_back() {
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        init_brain_db(&dir);
        insert_anchored_proposal(&dir, "prop-rollback", 1_000);
        let mut conn = rusqlite::Connection::open(dir.join("brain.db")).unwrap();
        // Force the in-transaction audit INSERT to fail.
        conn.execute("DROP TABLE curated_agent_log", []).unwrap();
        let err = curated_thoughts_tools::cmds::run_review_decision(
            &mut conn,
            "y",
            "prop-rollback",
            "audit-tester",
            None,
        )
        .expect_err("the audit failure must abort the resolution");
        assert!(
            format!("{err:#}").contains("audit log insert failed"),
            "the failure names the audit: {err:#}"
        );
        assert_eq!(
            proposal_status(&dir, "prop-rollback"),
            "pending",
            "the decision rolled back with its audit row"
        );
        let committed: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries le
                  JOIN librarian_evidence ev ON ev.entry_id = le.id
                  WHERE ev.proposal_id = 'prop-rollback'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(committed, 0, "no facts may survive a rolled-back resolve");
    })
}

#[test]
fn proposals_show_renders_evidence_quotes() {
    let brain = tempdir().unwrap();
    let dir = brain.path().to_path_buf();
    let dir_str = dir.to_str().unwrap().to_string();
    with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], move || {
        init_brain_db(&dir);
        insert_anchored_proposal(&dir, "prop-quote", 1_000);
        let out = run_ct(&dir, &["proposals", "show", "prop-quote"]);
        assert!(
            out.status.success(),
            "show failed: {} stderr={}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("prop-quote"), "id: {text}");
        assert!(text.contains("new_entity"), "kind: {text}");
        assert!(text.contains("Project prop-quote"), "proposed_name: {text}");
        assert!(
            text.contains("the quokka is a small macropod"),
            "hydrated evidence quote: {text}"
        );
        assert!(text.contains("3-7"), "line range: {text}");
        assert!(text.contains("/vault/anchor-doc.md"), "doc path: {text}");
    });
}

/// Issue #211 spec D3: `show` names sources deleted while the proposal was
/// pending, in both text and JSON modes.
#[test]
fn proposals_show_reports_deleted_sources() {
    with_seeded_proposals(|dir| {
        let conn = rusqlite::Connection::open(dir.join("brain.db")).unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_deleted_sources
                 (proposal_id, doc_path, doc_hash, role, deleted_at)
             VALUES ('prop-a', '/vault/gone.md', 'h-gone', 'trigger', 1)",
            [],
        )
        .unwrap();
        drop(conn);

        let text_out = run_ct(dir, &["proposals", "show", "prop-a"]);
        assert!(text_out.status.success());
        let text = String::from_utf8_lossy(&text_out.stdout);
        assert!(
            text.contains("deleted source: /vault/gone.md"),
            "text mode must list deleted sources: {text}"
        );

        let json_out = run_ct(dir, &["proposals", "show", "prop-a", "--json"]);
        assert!(json_out.status.success());
        let v: serde_json::Value = serde_json::from_slice(&json_out.stdout).unwrap();
        assert_eq!(v["deleted_source_paths"][0], "/vault/gone.md");
    });
}

/// Issue #211 spec D3: the full card (`show`, and the review loop's `d`
/// verb) warns that approving a stranded proposal skips its facts — but only
/// while the proposal is still pending, since resolved ones cannot be
/// approved. The seeded proposals cite no live sources, so both are stranded.
#[test]
fn proposals_show_warns_on_stranded_pending_only() {
    const WARNING: &str = "All sources deleted — approving will skip facts";
    with_seeded_proposals(|dir| {
        let pending = run_ct(dir, &["proposals", "show", "prop-a"]);
        assert!(pending.status.success());
        let text = String::from_utf8_lossy(&pending.stdout);
        assert!(
            text.contains(WARNING),
            "stranded pending card must warn: {text}"
        );

        let resolved = run_ct(dir, &["proposals", "show", "prop-approved"]);
        assert!(resolved.status.success());
        let text = String::from_utf8_lossy(&resolved.stdout);
        assert!(
            !text.contains(WARNING),
            "a resolved proposal cannot be approved, so no warning: {text}"
        );
    });
}
