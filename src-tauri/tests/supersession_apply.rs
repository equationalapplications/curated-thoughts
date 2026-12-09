//! #346 W3 (#328): the Librarian applies supersession deposits.
//!
//! Drives the real ingest-side entry point, `librarian::generate_summary`,
//! over a scratch brain whose config carries NO generation model.

use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use tauri_app_lib::chunker::{Chunk, ChunkStrategyTag};
use tauri_app_lib::db::commit::librarian_source_ref_token;
use tauri_app_lib::db::connection::open_app_db;
use tauri_app_lib::db::queries::{insert_chunk, upsert_document};

const TARGET: &str = "fact_target";
const OLD: &str = "the deploy port is 8080";
const NEW: &str = "the deploy port is 9090";

struct Vault {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn vault() -> Vault {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("immutable-source-files/agents/supersessions")).unwrap();
    Vault { _dir: dir, root }
}

/// A supersession file in the `render_supersession_file` shape. Returns the
/// canonical absolute path, the `documents.path` key the kick stages.
fn deposit(vault: &Vault, name: &str, token: &str, stamp: &str, body: &str) -> String {
    let path = vault
        .root
        .join("immutable-source-files/agents/supersessions")
        .join(name);
    std::fs::write(
        &path,
        format!(
            "# Supersession: Deploy port\n\n- supersedes: `{token}`\n\
             - deposited_at: {stamp}\n- reason: the port moved\n\n# Deploy port\n\n{body}\n"
        ),
    )
    .unwrap();
    path.to_string_lossy().into_owned()
}

/// Run `f` against a fresh brain pointed at `vault`, with one target fact.
fn with_brain(vault: &Vault, source_type: &str, f: impl FnOnce(&mut Connection)) {
    with_brain_config(vault, source_type, serde_json::json!({}), f);
}

/// [`with_brain`] with extra top-level config keys.
fn with_brain_config(
    vault: &Vault,
    source_type: &str,
    mut config: serde_json::Value,
    f: impl FnOnce(&mut Connection),
) {
    config["vault_path"] = serde_json::json!(vault.root);
    let brain = tempfile::TempDir::new().unwrap();
    let brain_dir = brain.path().to_string_lossy().into_owned();
    std::fs::write(brain.path().join("config.json"), config.to_string()).unwrap();
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain_dir.as_str())),
            ("CURATED_BRAIN_CONFIG", None),
            ("CURATED_BRAIN_DB", None),
        ],
        || {
            let mut conn = open_app_db(&brain.path().join("brain.db"), None).unwrap();
            conn.execute(
                "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
                 VALUES ('ent', 'Deploy', 'concept', '', 1, 1)",
                [],
            )
            .unwrap();
            // Dated 2026-01-01.
            conn.execute(
                "INSERT INTO llm_wiki_entries
                    (id, entity_id, title, body, tags, confidence, source_type, source_ref,
                     created_at, updated_at)
                 VALUES (?1, 'ent', ?2, ?2, '[]', 'inferred', ?3, ?4,
                         1767225600000, 1767225600000)",
                params![TARGET, OLD, source_type, librarian_source_ref_token(TARGET)],
            )
            .unwrap();
            f(&mut conn);
        },
    );
}

/// The ingest side of one deposit: document + chunk rows, then the Librarian.
fn ingest(conn: &mut Connection, path: &str) {
    stage(conn, path);
    tauri_app_lib::librarian::generate_summary(conn, path, "no-model", false).unwrap();
}

/// The file's hash as the pipeline records it.
fn content_hash(path: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(std::fs::read(path).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The app's attestation of the file as it is now.
fn attest(conn: &Connection, path: &str) {
    conn.execute(
        "INSERT OR REPLACE INTO stated_attestations
           (document_path, content_hash, attested_by, attested_at)
         VALUES (?1, ?2, 'human:test', '2026-10-21T00:00:00Z')",
        [path, content_hash(path).as_str()],
    )
    .unwrap();
}

/// The document + chunk rows alone.
fn stage(conn: &mut Connection, path: &str) {
    let content = std::fs::read_to_string(path).unwrap();
    let existing: Option<i64> = conn
        .query_row("SELECT id FROM documents WHERE path = ?1", [path], |r| {
            r.get(0)
        })
        .optional()
        .unwrap();
    if existing.is_none() {
        let doc_id = upsert_document(conn, path, &content_hash(path)).unwrap();
        let chunk = Chunk {
            text: content,
            start_line: 1,
            end_line: 10,
            symbol_name: None,
            defined_symbol: None,
            strategy: ChunkStrategyTag::Prose,
        };
        insert_chunk(conn, doc_id, &chunk, 0, "user_doc", "").unwrap();
    }
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn target_link(conn: &Connection) -> Option<String> {
    conn.query_row(
        "SELECT superseded_by FROM llm_wiki_entries WHERE id = ?1",
        [TARGET],
        |r| r.get(0),
    )
    .unwrap()
}

/// (verdict, reason code) of every contradiction-log row.
fn log_rows(conn: &Connection) -> Vec<(String, String)> {
    let filter = tauri_app_lib::db::contradiction::ReportFilter::default();
    tauri_app_lib::db::contradiction::report(conn, &filter)
        .unwrap()
        .into_iter()
        .map(|r| (r.verdict, r.reason))
        .collect()
}

/// (status, reasoning) of every proposal.
fn proposals(conn: &Connection) -> Vec<(String, String)> {
    let mut stmt = conn
        .prepare("SELECT status, COALESCE(reasoning, '') FROM curated_proposals")
        .unwrap();
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    rows.map(Result::unwrap).collect()
}

fn live_bodies(conn: &Connection) -> Vec<String> {
    let mut stmt = conn
        .prepare(
            "SELECT body FROM llm_wiki_entries
              WHERE deleted_at IS NULL AND superseded_by IS NULL ORDER BY body",
        )
        .unwrap();
    let rows = stmt.query_map([], |r| r.get(0)).unwrap();
    rows.map(Result::unwrap).collect()
}

const LATER: &str = "2026-06-01T00:00:00Z";

#[test]
fn agent_target_is_retired_and_linked() {
    let v = vault();
    let path = deposit(&v, "s.md", &librarian_source_ref_token(TARGET), LATER, NEW);
    with_brain(&v, "librarian_inferred", |conn| {
        ingest(conn, &path);
        let (new_id, body, valid_from): (String, String, i64) = conn
            .query_row(
                "SELECT id, body, valid_from FROM llm_wiki_entries WHERE id != ?1",
                [TARGET],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(body, NEW);
        assert_eq!(valid_from, 1_780_272_000_000, "the deposit's own date");
        assert_eq!(target_link(conn), Some(new_id));
        assert_eq!(live_bodies(conn), vec![NEW.to_string()]);
        let got = proposals(conn);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0, "approved");
        assert!(
            got[0].1.starts_with("retire/newer_replaces_older"),
            "{got:?}"
        );
        // The recall predicate every read surface shares hides the old fact.
        assert_eq!(
            count(
                conn,
                "SELECT COUNT(*) FROM llm_wiki_entries
                  WHERE id = 'fact_target' AND (superseded_by IS NULL
                        OR superseded_at > CAST(unixepoch() AS INTEGER) * 1000 + 1000)"
            ),
            0
        );
    });
}

#[test]
fn human_target_routes_to_queue() {
    for source_type in ["user_stated", "user_confirmed"] {
        let v = vault();
        let path = deposit(&v, "s.md", &librarian_source_ref_token(TARGET), LATER, NEW);
        with_brain(&v, source_type, |conn| {
            ingest(conn, &path);
            assert_eq!(target_link(conn), None);
            assert_eq!(live_bodies(conn), vec![OLD.to_string()]);
            let got = proposals(conn);
            assert_eq!(got.len(), 1);
            assert_eq!(got[0].0, "pending");
            assert!(got[0].1.starts_with("route/human_target"), "{got:?}");
            assert_eq!(
                count(
                    conn,
                    "SELECT COUNT(*) FROM curated_proposal_items
                      WHERE item_type = 'fact_update' AND target_id = 'fact_target'"
                ),
                1
            );
        });
    }
}

/// DD3: an older-dated deposit against a newer target keeps both.
#[test]
fn older_deposit_keeps_both_as_target_newer() {
    let v = vault();
    let path = deposit(
        &v,
        "s.md",
        &librarian_source_ref_token(TARGET),
        "2025-06-01T00:00:00Z",
        NEW,
    );
    with_brain(&v, "librarian_inferred", |conn| {
        ingest(conn, &path);
        assert_eq!(target_link(conn), None);
        assert_eq!(live_bodies(conn), vec![OLD.to_string(), NEW.to_string()]);
        let got = proposals(conn);
        assert!(got[0].1.starts_with("keep_both/target_newer"), "{got:?}");
    });
}

#[test]
fn reingest_is_idempotent() {
    for source_type in ["librarian_inferred", "user_confirmed"] {
        let v = vault();
        let path = deposit(&v, "s.md", &librarian_source_ref_token(TARGET), LATER, NEW);
        with_brain(&v, source_type, |conn| {
            ingest(conn, &path);
            let facts = count(conn, "SELECT COUNT(*) FROM llm_wiki_entries");
            let before = proposals(conn);
            assert_eq!(before.len(), 1, "the first ingest applies");
            ingest(conn, &path);
            assert_eq!(count(conn, "SELECT COUNT(*) FROM llm_wiki_entries"), facts);
            assert_eq!(proposals(conn), before);
            assert_eq!(log_rows(conn).len(), 1, "no second log row");
        });
    }
}

/// A missing target writes no fact and no proposal, only its log row.
#[test]
fn missing_target_logs_target_gone() {
    let v = vault();
    let path = deposit(
        &v,
        "s.md",
        &librarian_source_ref_token("fact_nobody"),
        LATER,
        NEW,
    );
    with_brain(&v, "librarian_inferred", |conn| {
        ingest(conn, &path);
        assert_eq!(
            log_rows(conn),
            [("no_target".to_string(), "target_gone".to_string())]
        );
        // The row keeps a re-ingest from judging it again (W3.5).
        let again = tauri_app_lib::librarian::supersession::apply_supersession_deposit(conn, &path);
        assert!(again.unwrap().is_none());
        assert_eq!(log_rows(conn).len(), 1);
        assert!(proposals(conn).is_empty());
        assert_eq!(count(conn, "SELECT COUNT(*) FROM llm_wiki_entries"), 1);
    });
}

#[test]
fn second_deposit_on_a_replaced_target_writes_nothing() {
    let v = vault();
    let token = librarian_source_ref_token(TARGET);
    let first = deposit(&v, "a.md", &token, LATER, NEW);
    let second = deposit(&v, "b.md", &token, LATER, "the deploy port is 7070");
    with_brain(&v, "librarian_inferred", |conn| {
        ingest(conn, &first);
        let link = target_link(conn);
        assert!(link.is_some());
        ingest(conn, &second);
        assert_eq!(target_link(conn), link);
        assert_eq!(proposals(conn).len(), 1);
        assert_eq!(count(conn, "SELECT COUNT(*) FROM llm_wiki_entries"), 2);
    });
}

#[test]
fn two_brains_one_vault_same_verdict() {
    let v = vault();
    let path = deposit(&v, "s.md", &librarian_source_ref_token(TARGET), LATER, NEW);
    let mut shapes = Vec::new();
    for _ in 0..2 {
        with_brain(&v, "librarian_inferred", |conn| {
            ingest(conn, &path);
            let shape: (String, String, i64, bool) = conn
                .query_row(
                    "SELECT o.body, n.body, n.valid_from, o.superseded_by = n.id
                       FROM llm_wiki_entries o
                       JOIN llm_wiki_entries n ON n.id = o.superseded_by
                      WHERE o.id = ?1",
                    [TARGET],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            shapes.push((shape, proposals(conn)));
        });
    }
    assert_eq!(shapes.len(), 2);
    assert_eq!(shapes[0], shapes[1]);
}

/// Owner guardrail 1: a reached verdict is logged even when approving it fails.
#[test]
fn failed_approval_still_logs_the_verdict() {
    let v = vault();
    let path = deposit(&v, "s.md", &librarian_source_ref_token(TARGET), LATER, NEW);
    with_brain(&v, "librarian_inferred", |conn| {
        stage(conn, &path);
        conn.execute_batch(
            "CREATE TRIGGER refuse_new_fact BEFORE INSERT ON llm_wiki_entries
             BEGIN SELECT RAISE(ABORT, 'refused by test'); END",
        )
        .unwrap();
        let applied =
            tauri_app_lib::librarian::supersession::apply_supersession_deposit(conn, &path);
        assert!(applied.is_err(), "the approval failure still surfaces");
        assert_eq!(target_link(conn), None);
        assert_eq!(
            log_rows(conn),
            [("retire".to_string(), "newer_replaces_older".to_string())]
        );
    });
}

/// W3: the applier preempts the `summarize` rule only — the F4 tiers and the
/// per-note `wisdom: false` override still win. The `summarize` side is
/// `agent_target_is_retired_and_linked`.
#[test]
fn extraction_opt_outs_do_not_apply_supersessions() {
    let nothing_applied = |conn: &mut Connection, case: &str| {
        assert_eq!(target_link(conn), None, "{case}");
        assert!(proposals(conn).is_empty(), "{case}");
        assert!(log_rows(conn).is_empty(), "{case}");
    };
    for tier in ["chunks-only", "none"] {
        let v = vault();
        let path = deposit(&v, "s.md", &librarian_source_ref_token(TARGET), LATER, NEW);
        let config = serde_json::json!({
            "ingest": { "folder_tiers": { "immutable-source-files": tier } }
        });
        with_brain_config(&v, "librarian_inferred", config, |conn| {
            ingest(conn, &path);
            nothing_applied(conn, tier);
        });
    }

    let v = vault();
    let path = deposit(&v, "s.md", &librarian_source_ref_token(TARGET), LATER, NEW);
    let body = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("---\nwisdom: false\n---\n{body}")).unwrap();
    with_brain(&v, "librarian_inferred", |conn| {
        ingest(conn, &path);
        nothing_applied(conn, "wisdom: false");
    });
}

/// A deposit carries no tags of its own; the replacement keeps the target's.
#[test]
fn replacement_inherits_target_tags() {
    let v = vault();
    let path = deposit(&v, "s.md", &librarian_source_ref_token(TARGET), LATER, NEW);
    with_brain(&v, "librarian_inferred", |conn| {
        conn.execute(
            r#"UPDATE llm_wiki_entries SET tags = '["ops","net"]' WHERE id = ?1"#,
            [TARGET],
        )
        .unwrap();
        ingest(conn, &path);
        let tags: String = conn
            .query_row(
                "SELECT tags FROM llm_wiki_entries WHERE id != ?1",
                [TARGET],
                |r| r.get(0),
            )
            .unwrap();
        let tags: Vec<String> = serde_json::from_str(&tags).unwrap();
        assert_eq!(tags, ["ops", "net"]);
    });
}

/// D1: a failed attempt's row does not block the retry, which appends the one
/// terminal, reversible row; later runs append nothing.
#[test]
fn retry_after_a_failed_approval_appends_the_terminal_row() {
    use tauri_app_lib::db::contradiction::{report, ReportFilter};
    use tauri_app_lib::librarian::supersession::apply_supersession_deposit;
    let v = vault();
    let path = deposit(&v, "s.md", &librarian_source_ref_token(TARGET), LATER, NEW);
    with_brain(&v, "librarian_inferred", |conn| {
        let rows = |conn: &Connection| report(conn, &ReportFilter::default()).unwrap();
        stage(conn, &path);
        conn.execute_batch(
            "CREATE TRIGGER refuse_new_fact BEFORE INSERT ON llm_wiki_entries
             BEGIN SELECT RAISE(ABORT, 'refused by test'); END",
        )
        .unwrap();
        assert!(apply_supersession_deposit(conn, &path).is_err());
        let failed = rows(conn).remove(0);
        assert_eq!(
            (failed.incoming_id.as_deref(), failed.can_reverse),
            (None, false)
        );

        conn.execute_batch("DROP TRIGGER refuse_new_fact").unwrap();
        apply_supersession_deposit(conn, &path).unwrap();
        let after = rows(conn);
        assert_eq!(after.len(), 2, "the retry appends its row");
        let (terminal, untouched): (Vec<_>, Vec<_>) =
            after.into_iter().partition(|r| r.incoming_id.is_some());
        assert_eq!((terminal.len(), untouched.len()), (1, 1));
        assert_eq!(terminal[0].incoming_id, target_link(conn));
        assert_eq!(terminal[0].verdict, "retire");
        assert_eq!(terminal[0].reason, "newer_replaces_older");
        assert!(terminal[0].can_reverse);
        assert_eq!(untouched[0].id, failed.id);
        assert!(!untouched[0].can_reverse);

        apply_supersession_deposit(conn, &path).unwrap();
        assert_eq!(rows(conn).len(), 2, "nothing after a terminal row");
    });
}

/// CR-6: a refused retry (another deposit replaced the target meanwhile) does
/// not fail the ingest. The proposal stays pending, and the log gets one
/// terminal `already_replaced` row, after which a re-ingest does nothing.
#[test]
fn refused_retry_logs_already_replaced_once() {
    for first_logged in [false, true] {
        refused_retry(first_logged);
    }
}

/// `first_logged`: whether the failed first attempt got its log row.
fn refused_retry(first_logged: bool) {
    use tauri_app_lib::librarian::supersession::apply_supersession_deposit;
    let v = vault();
    let token = librarian_source_ref_token(TARGET);
    let first = deposit(&v, "a.md", &token, LATER, NEW);
    let second = deposit(&v, "b.md", &token, LATER, "the deploy port is 7070");
    with_brain(&v, "librarian_inferred", |conn| {
        // The second deposit stops with a pending proposal.
        stage(conn, &second);
        conn.execute_batch(
            "CREATE TRIGGER refuse_new_fact BEFORE INSERT ON llm_wiki_entries
             BEGIN SELECT RAISE(ABORT, 'refused by test'); END;
             CREATE TRIGGER refuse_log BEFORE INSERT ON contradiction_log
             BEGIN SELECT RAISE(ABORT, 'refused by test'); END;",
        )
        .unwrap();
        if first_logged {
            conn.execute_batch("DROP TRIGGER refuse_log").unwrap();
        }
        assert!(apply_supersession_deposit(conn, &second).is_err());
        assert_eq!(log_rows(conn).len(), usize::from(first_logged));
        conn.execute_batch("DROP TRIGGER refuse_new_fact; DROP TRIGGER IF EXISTS refuse_log;")
            .unwrap();

        ingest(conn, &first);
        let link = target_link(conn);
        assert!(link.is_some());

        let second_rows = |conn: &Connection| -> Vec<(String, String, Option<String>)> {
            let mut stmt = conn
                .prepare(
                    // The reason code, without any stored remainders.
                    "SELECT verdict, substr(reason, 1, instr(reason || ' ', ' ') - 1), incoming_id
                       FROM contradiction_log
                      WHERE source_path = ?1 ORDER BY rowid",
                )
                .unwrap();
            let rows = stmt
                .query_map([&second], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap();
            rows.map(Result::unwrap).collect()
        };
        let row = |verdict: &str, reason: &str| (verdict.to_string(), reason.to_string(), None);
        let mut caught_up = Vec::new();
        if first_logged {
            caught_up.push(row("retire", "newer_replaces_older"));
        }
        caught_up.push(row("already_replaced", "target_replaced"));
        for run in ["first re-run", "second re-run"] {
            ingest(conn, &second);
            let applied = apply_supersession_deposit(conn, &second);
            assert!(matches!(applied, Ok(None)), "{run}: {applied:?}");
            assert_eq!(target_link(conn), link, "{run}");
            assert_eq!(second_rows(conn), caught_up, "{run}");
            let mut statuses: Vec<String> = proposals(conn).into_iter().map(|p| p.0).collect();
            statuses.sort();
            assert_eq!(statuses, ["approved", "pending"], "{run}");
        }
        // The row is terminal: even a freed target is not retried.
        conn.execute(
            "UPDATE llm_wiki_entries SET superseded_by = NULL, superseded_at = NULL
              WHERE id = ?1",
            [TARGET],
        )
        .unwrap();
        assert!(matches!(
            apply_supersession_deposit(conn, &second),
            Ok(None)
        ));
        assert_eq!(target_link(conn), None);
        assert_eq!(second_rows(conn), caught_up);
    });
}

/// Only the typed refusal is swallowed: any other error of a retried approval
/// (a lock timeout, IO) fails the ingest, and the next run retries.
#[test]
fn transient_retry_error_fails_the_ingest() {
    use tauri_app_lib::librarian::supersession::apply_supersession_deposit;
    let v = vault();
    let path = deposit(&v, "s.md", &librarian_source_ref_token(TARGET), LATER, NEW);
    with_brain(&v, "librarian_inferred", |conn| {
        stage(conn, &path);
        conn.execute_batch(
            "CREATE TRIGGER refuse_new_fact BEFORE INSERT ON llm_wiki_entries
             BEGIN SELECT RAISE(ABORT, 'refused by test'); END",
        )
        .unwrap();
        assert!(apply_supersession_deposit(conn, &path).is_err());
        conn.execute_batch(
            "DROP TRIGGER refuse_new_fact;
             CREATE TRIGGER refuse_status BEFORE UPDATE OF status ON curated_proposals
             BEGIN SELECT RAISE(ABORT, 'transient by test'); END;",
        )
        .unwrap();

        let retried = apply_supersession_deposit(conn, &path);
        assert!(retried.is_err(), "{retried:?}");
        assert_eq!(log_rows(conn).len(), 1, "only the first attempt's row");
        assert_eq!(target_link(conn), None);

        conn.execute_batch("DROP TRIGGER refuse_status").unwrap();
        apply_supersession_deposit(conn, &path).unwrap();
        assert!(target_link(conn).is_some());
    });
}

/// An attested deposit retires any real change, but restating the target's
/// body is a duplicate: no self-replacement, no log row (spec W2: an
/// identical pair is not a conflict). The proposal records the dedupe:
/// `rejected` for a duplicate, `approved` when the add lands.
#[test]
fn attested_identical_deposit_dedupes_instead_of_retiring() {
    use tauri_app_lib::db::contradiction::{report, ReportFilter};
    let spaced = OLD.replace(' ', "  ");
    // (deposit body, target expired, proposal status, facts afterwards)
    for (body, expired, status, facts) in [
        (OLD, false, "rejected", 1),
        (spaced.as_str(), false, "rejected", 1),
        // An expired target is no copy of the add, so it lands.
        (OLD, true, "approved", 2),
        // A genuine change still retires.
        (NEW, false, "approved", 2),
    ] {
        let case = format!("{body:?} expired={expired}");
        let v = vault();
        let path = deposit(&v, "s.md", &librarian_source_ref_token(TARGET), LATER, body);
        with_brain(&v, "librarian_inferred", |conn| {
            // The attestation covers the staged version, so stage first.
            stage(conn, &path);
            attest(conn, &path);
            if expired {
                conn.execute("UPDATE llm_wiki_entries SET valid_to = 1767225600001", [])
                    .unwrap();
            }
            // The second ingest must neither apply nor log anything more.
            for run in 1..=2 {
                ingest(conn, &path);
                let case = format!("{case} run {run}");
                let rows = report(conn, &ReportFilter::default()).unwrap();
                assert!(
                    rows.iter()
                        .all(|r| r.incoming_id.as_ref() != Some(&r.target_id)),
                    "{case}: {rows:?}"
                );
                let link = target_link(conn);
                assert_ne!(link.as_deref(), Some(TARGET), "{case}");
                let got = proposals(conn);
                assert_eq!(got.len(), 1, "{case}");
                assert_eq!(got[0].0, status, "{case}");
                assert_eq!(
                    count(conn, "SELECT COUNT(*) FROM llm_wiki_entries"),
                    facts,
                    "{case}"
                );
                if body == NEW {
                    assert_eq!(rows.len(), 1, "{case}: {rows:?}");
                    assert_eq!(rows[0].verdict, "retire", "{case}");
                    assert!(link.is_some(), "{case}");
                    assert_eq!(rows[0].incoming_id, link, "{case}");
                } else {
                    assert!(rows.is_empty(), "{case}: {rows:?}");
                    assert_eq!(link, None, "{case}");
                    assert!(got[0].1.starts_with("keep_both/"), "{case}: {got:?}");
                }
            }
        });
    }
}

/// Attested precedence belongs to the bytes the applier read. A deposit edited
/// since ingest is judged as unattested, even where the new bytes are attested.
#[test]
fn attested_precedence_needs_the_ingested_bytes() {
    use tauri_app_lib::librarian::supersession::apply_supersession_deposit;
    // Dated before the target: only an attested source retires it (P4 vs P6).
    const EARLIER: &str = "2025-06-01T00:00:00Z";
    let token = librarian_source_ref_token(TARGET);
    let human = ("retire", "human_correction");
    let agent = ("keep_both", "target_newer");
    // (edited after ingest, attest the edit too, expected row, expected tier)
    for (edited, reattest, row, tier) in [
        (false, false, human, "user_stated"),
        (true, false, agent, "librarian_inferred"),
        (true, true, agent, "librarian_inferred"),
    ] {
        let case = format!("edited={edited} reattest={reattest}");
        let v = vault();
        let path = deposit(&v, "s.md", &token, EARLIER, NEW);
        with_brain(&v, "librarian_inferred", |conn| {
            stage(conn, &path);
            attest(conn, &path);
            if edited {
                deposit(&v, "s.md", &token, EARLIER, "the deploy port is 7070");
                if reattest {
                    attest(conn, &path);
                }
            }
            apply_supersession_deposit(conn, &path).unwrap();
            assert_eq!(
                log_rows(conn),
                vec![(row.0.to_string(), row.1.to_string())],
                "{case}"
            );
            let committed: String = conn
                .query_row(
                    "SELECT source_type FROM llm_wiki_entries WHERE id != ?1",
                    [TARGET],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(committed, tier, "{case}");
        });
    }
}

#[test]
fn apply_runs_without_generation_model() {
    let v = vault();
    let path = deposit(&v, "s.md", &librarian_source_ref_token(TARGET), LATER, NEW);
    with_brain(&v, "librarian_inferred", |conn| {
        // `ingest` unwraps `generate_summary`: with no `generation` block, a
        // synthesis path would fail with "LLM provider not configured".
        ingest(conn, &path);
        assert!(Path::new(&path).exists());
        assert!(target_link(conn).is_some());
    });
}
