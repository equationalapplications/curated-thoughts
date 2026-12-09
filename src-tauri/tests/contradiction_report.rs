//! #346 W8: the contradiction log, the report, and reversal, driven through the
//! real ingest-side entry point `librarian::generate_summary`.

use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use tauri_app_lib::chunker::{Chunk, ChunkStrategyTag};
use tauri_app_lib::db::commit::{librarian_source_ref_token, link_superseded_at};
use tauri_app_lib::db::connection::open_app_db;
use tauri_app_lib::db::contradiction::{
    report, retire_older, reverse, reverse_at, ReportFilter, ReportRow,
};
use tauri_app_lib::db::events::{list_events, TimelineFilter};
use tauri_app_lib::db::queries::{insert_chunk, upsert_document};

const EARLIER: &str = "2025-01-01T00:00:00Z";
const LATER: &str = "2026-06-01T00:00:00Z";

/// A scratch vault + brain. Targets are dated 2026-01-01.
fn with_brain(f: impl FnOnce(&mut Connection, &Path)) {
    let vault = tempfile::TempDir::new().unwrap();
    let root = vault.path().canonicalize().unwrap();
    std::fs::create_dir_all(root.join("immutable-source-files/agents/supersessions")).unwrap();
    let brain = tempfile::TempDir::new().unwrap();
    let brain_dir = brain.path().to_string_lossy().into_owned();
    std::fs::write(
        brain.path().join("config.json"),
        serde_json::json!({ "vault_path": root }).to_string(),
    )
    .unwrap();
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
            f(&mut conn, &root);
        },
    );
}

fn target(conn: &Connection, id: &str, source_type: &str) {
    conn.execute(
        "INSERT INTO llm_wiki_entries
            (id, entity_id, title, body, tags, confidence, source_type, source_ref,
             created_at, updated_at)
         VALUES (?1, 'ent', ?1, 'old body of ' || ?1, '[]', 'inferred', ?2, ?3,
                 1767225600000, 1767225600000)",
        params![id, source_type, librarian_source_ref_token(id)],
    )
    .unwrap();
}

/// Write a supersession deposit against `target_id` and ingest it.
fn deposit(
    conn: &mut Connection,
    root: &Path,
    name: &str,
    target_id: &str,
    stamp: &str,
) -> PathBuf {
    let path = root
        .join("immutable-source-files/agents/supersessions")
        .join(format!("{name}.md"));
    let content = format!(
        "# Supersession: {name}\n\n- supersedes: `{}`\n- deposited_at: {stamp}\n\
         - reason: moved\n\n# {name}\n\nreplacement body {name}\n",
        librarian_source_ref_token(target_id)
    );
    std::fs::write(&path, &content).unwrap();
    let key = path.to_string_lossy().into_owned();
    let doc_id = upsert_document(conn, &key, name).unwrap();
    let chunk = Chunk {
        text: content,
        start_line: 1,
        end_line: 10,
        symbol_name: None,
        defined_symbol: None,
        strategy: ChunkStrategyTag::Prose,
    };
    insert_chunk(conn, doc_id, &chunk, 0, "user_doc", "").unwrap();
    tauri_app_lib::librarian::generate_summary(conn, &key, "no-model", false).unwrap();
    path
}

fn rows(conn: &Connection) -> Vec<ReportRow> {
    report(conn, &ReportFilter::default()).unwrap()
}

fn row(conn: &Connection, verdict: &str) -> ReportRow {
    rows(conn)
        .into_iter()
        .find(|r| r.verdict == verdict)
        .unwrap_or_else(|| panic!("no {verdict} row"))
}

type Link = (Option<String>, Option<i64>, Option<i64>, Option<i64>);

/// (superseded_by, superseded_at, valid_to, deleted_at)
fn link(conn: &Connection, id: &str) -> Link {
    conn.query_row(
        "SELECT superseded_by, superseded_at, valid_to, deleted_at
           FROM llm_wiki_entries WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )
    .unwrap()
}

fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

/// Older rows stay reachable, including those sharing a timestamp.
#[test]
fn report_pages_through_older_rows() {
    with_brain(|conn, _| {
        for (id, at) in [("c1", 1), ("c2", 2), ("c3", 2), ("c4", 3)] {
            conn.execute(
                "INSERT INTO contradiction_log
                    (id, created_at, verdict, reason, detector, target_id)
                 VALUES (?1, ?2, 'no_target', 'target_gone', 'synthesis', 'fact_x')",
                params![id, at],
            )
            .unwrap();
        }
        let mut filter = ReportFilter {
            limit: Some(2),
            ..Default::default()
        };
        let mut seen = Vec::new();
        loop {
            let page = report(conn, &filter).unwrap();
            let Some(last) = page.last() else { break };
            filter.before_ms = Some(last.created_at);
            filter.before_id = Some(last.id.clone());
            seen.extend(page.into_iter().map(|r| r.id));
        }
        assert_eq!(seen, ["c4", "c3", "c2", "c1"]);
    });
}

#[test]
fn report_lists_every_verdict() {
    with_brain(|conn, root| {
        target(conn, "fact_a", "librarian_inferred");
        target(conn, "fact_b", "librarian_inferred");
        target(conn, "fact_h", "user_confirmed");
        deposit(conn, root, "retire", "fact_a", LATER);
        deposit(conn, root, "older", "fact_b", EARLIER);
        deposit(conn, root, "human", "fact_h", LATER);
        deposit(conn, root, "gone", "fact_missing", LATER);
        deposit(conn, root, "again", "fact_a", LATER);

        let got = rows(conn);
        let mut verdicts: Vec<&str> = got.iter().map(|r| r.verdict.as_str()).collect();
        verdicts.sort_unstable();
        assert_eq!(
            verdicts,
            [
                "already_replaced",
                "keep_both",
                "no_target",
                "retire",
                "route"
            ]
        );
        assert!(got.windows(2).all(|w| w[0].created_at >= w[1].created_at));
        assert_eq!(got[0].verdict, "already_replaced", "newest first");

        let retire = row(conn, "retire");
        assert_eq!(retire.target_title.as_deref(), Some("fact_a"));
        // A replacement fact is titled from its body (W2).
        assert_eq!(
            retire.incoming_title.as_deref(),
            Some("replacement body retire")
        );
        assert_eq!(retire.incoming_id, link(conn, "fact_a").0);
        assert_eq!(retire.detector, "supersession_deposit");
        assert!(retire.can_reverse && !retire.can_retire_older);

        let kept = row(conn, "keep_both");
        assert_eq!(kept.reason, "target_newer");
        assert!(kept.incoming_id.is_some() && kept.can_retire_older);

        let routed = row(conn, "route");
        assert_eq!(routed.proposal_status.as_deref(), Some("pending"));
        assert_eq!(routed.incoming_id, None);
        // The routed row shows the proposal's LIVE state.
        conn.execute(
            "UPDATE curated_proposals SET status = 'rejected' WHERE id = ?1",
            [routed.proposal_id.as_deref().unwrap()],
        )
        .unwrap();
        assert_eq!(
            row(conn, "route").proposal_status.as_deref(),
            Some("rejected")
        );
    });
}

#[test]
fn reverse_restores_target_and_relinks() {
    with_brain(|conn, root| {
        target(conn, "fact_a", "librarian_inferred");
        // A scheduled end the supersession overwrites; reversal restores it.
        conn.execute(
            "UPDATE llm_wiki_entries SET valid_to = 4000000000000 WHERE id = 'fact_a'",
            [],
        )
        .unwrap();
        deposit(conn, root, "retire", "fact_a", LATER);
        let retire = row(conn, "retire");
        let incoming = retire.incoming_id.clone().unwrap();
        let facts = count(conn, "llm_wiki_entries");
        let outbox = count(conn, "llm_wiki_outbox");

        reverse(conn, &retire.id).unwrap();

        assert_eq!(
            link(conn, "fact_a"),
            (None, None, Some(4000000000000), None)
        );
        let (by, at, _, deleted) = link(conn, &incoming);
        assert_eq!(by.as_deref(), Some("fact_a"));
        assert!(at.is_some() && deleted.is_none());
        assert_eq!(count(conn, "llm_wiki_entries"), facts, "nothing deleted");
        assert_eq!(count(conn, "llm_wiki_outbox"), outbox + 2, "both rows sync");
        assert_eq!(count(conn, "contradiction_log"), 2);
        let reversed = row(conn, "reversed");
        assert_eq!(reversed.reverses_id.as_deref(), Some(retire.id.as_str()));
        assert!(!row(conn, "retire").can_reverse);
    });
}

/// D3: a correction over a SCHEDULED succession records the schedule on its
/// log row, and reversal reinstates it.
#[test]
fn reverse_reinstates_an_overwritten_schedule() {
    const WHEN: i64 = 4_102_444_800_000;
    with_brain(|conn, root| {
        target(conn, "fact_a", "librarian_inferred");
        conn.execute(
            "UPDATE llm_wiki_entries
                SET superseded_by = 'fact_later', superseded_at = ?1, valid_to = ?1
              WHERE id = 'fact_a'",
            [WHEN],
        )
        .unwrap();
        deposit(conn, root, "retire", "fact_a", LATER);
        let retire = row(conn, "retire");
        let (stored, prior_end): (String, Option<i64>) = conn
            .query_row(
                "SELECT c.reason, e.prior_valid_to
                   FROM contradiction_log c JOIN llm_wiki_entries e ON e.id = c.target_id
                  WHERE c.id = ?1",
                [&retire.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let json = stored.split_once(' ').expect("code then JSON").1;
        let json: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(json["scheduled"]["superseded_by"], "fact_later");
        assert_eq!(json["scheduled"]["superseded_at"], WHEN);
        assert_eq!(prior_end, Some(WHEN));
        assert!(!retire.reason.contains(' '), "{}", retire.reason);

        reverse(conn, &retire.id).unwrap();

        assert_eq!(
            link(conn, "fact_a"),
            (Some("fact_later".to_string()), Some(WHEN), Some(WHEN), None)
        );
    });
}

/// `updated_at` is the remote ordering token: a reversal only moves it forward.
#[test]
fn reverse_never_moves_updated_at_backwards() {
    const AHEAD: i64 = 4_000_000_000_000;
    with_brain(|conn, root| {
        target(conn, "fact_a", "librarian_inferred");
        deposit(conn, root, "retire", "fact_a", LATER);
        let retire = row(conn, "retire");
        conn.execute(
            "UPDATE llm_wiki_entries SET updated_at = ?1 WHERE id = 'fact_a'",
            [AHEAD],
        )
        .unwrap();

        reverse(conn, &retire.id).unwrap();

        let updated_at: i64 = conn
            .query_row(
                "SELECT updated_at FROM llm_wiki_entries WHERE id = 'fact_a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(updated_at > AHEAD, "{updated_at}");
    });
}

/// An equal token still advances, or the remote drops the reversal as stale.
#[test]
fn reverse_advances_an_equal_updated_at() {
    const NOW: i64 = 4_000_000_000_000;
    with_brain(|conn, root| {
        target(conn, "fact_a", "librarian_inferred");
        deposit(conn, root, "retire", "fact_a", LATER);
        let retire = row(conn, "retire");
        conn.execute(
            "UPDATE llm_wiki_entries SET updated_at = ?1 WHERE id = 'fact_a'",
            [NOW],
        )
        .unwrap();

        reverse_at(conn, &retire.id, NOW).unwrap();

        let updated_at: i64 = conn
            .query_row(
                "SELECT updated_at FROM llm_wiki_entries WHERE id = 'fact_a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(updated_at, NOW + 1);
    });
}

/// The retirement path (`link_superseded`) is the twin of the reversal fix:
/// an equal token must advance there too, or the remote drops the
/// `superseded_by`/`valid_to` change as stale.
#[test]
fn retire_advances_an_equal_updated_at() {
    const NOW: i64 = 4_000_000_000_000;
    with_brain(|conn, _root| {
        target(conn, "fact_a", "librarian_inferred");
        target(conn, "fact_b", "librarian_inferred");
        conn.execute(
            "UPDATE llm_wiki_entries SET updated_at = ?1 WHERE id = 'fact_a'",
            [NOW],
        )
        .unwrap();

        link_superseded_at(conn, "ent", "fact_a", "fact_b", NOW).unwrap();

        let updated_at: i64 = conn
            .query_row(
                "SELECT updated_at FROM llm_wiki_entries WHERE id = 'fact_a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(updated_at, NOW + 1);
        let superseded_by: String = conn
            .query_row(
                "SELECT superseded_by FROM llm_wiki_entries WHERE id = 'fact_a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(superseded_by, "fact_b");
    });
}

#[test]
fn reverse_twice_refuses() {
    with_brain(|conn, root| {
        target(conn, "fact_a", "librarian_inferred");
        target(conn, "fact_b", "librarian_inferred");
        deposit(conn, root, "retire", "fact_a", LATER);
        let first = row(conn, "retire");
        reverse(conn, &first.id).unwrap();
        let err = reverse(conn, &first.id).unwrap_err().to_string();
        assert!(err.contains("already reversed"), "{err}");

        // The incoming fact is no longer live.
        deposit(conn, root, "second", "fact_b", LATER);
        let second = rows(conn)
            .into_iter()
            .find(|r| r.verdict == "retire" && r.target_id == "fact_b")
            .unwrap();
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at = 1 WHERE id = ?1",
            [second.incoming_id.as_deref().unwrap()],
        )
        .unwrap();
        let err = reverse(conn, &second.id).unwrap_err().to_string();
        assert!(err.contains("no longer live"), "{err}");
        assert!(link(conn, "fact_b").0.is_some(), "nothing changed");
        assert_eq!(count(conn, "contradiction_log"), 3);
    });
}

#[test]
fn retire_older_from_keep_both() {
    with_brain(|conn, root| {
        // A human-tier older statement may be retired: the person is acting.
        target(conn, "fact_b", "librarian_inferred");
        deposit(conn, root, "older", "fact_b", EARLIER);
        let kept = row(conn, "keep_both");
        let incoming = kept.incoming_id.clone().unwrap();

        retire_older(conn, &kept.id).unwrap();

        // The deposit is older than its target, so IT is the one retired.
        assert_eq!(link(conn, &incoming).0.as_deref(), Some("fact_b"));
        assert_eq!(link(conn, "fact_b").0, None);
        let retired = row(conn, "retire");
        assert_eq!(retired.reason, "person");
        assert_eq!(retired.target_id, incoming);
        assert_eq!(retired.incoming_id.as_deref(), Some("fact_b"));
        assert!(!row(conn, "keep_both").can_retire_older);
        assert!(retire_older(conn, &kept.id).is_err());
    });
}

#[test]
fn report_writes_no_wiki_events() {
    with_brain(|conn, root| {
        target(conn, "fact_a", "librarian_inferred");
        target(conn, "fact_b", "librarian_inferred");
        deposit(conn, root, "retire", "fact_a", LATER);
        deposit(conn, root, "older", "fact_b", EARLIER);
        let events = count(conn, "llm_wiki_events");
        let retire = row(conn, "retire");
        reverse(conn, &retire.id).unwrap();
        let kept = row(conn, "keep_both");
        retire_older(conn, &kept.id).unwrap();
        rows(conn);
        assert_eq!(count(conn, "llm_wiki_events"), events);
    });
}

/// An archived or forgotten target lends its title to neither the report nor
/// the timeline.
#[test]
fn gone_targets_lend_no_title() {
    with_brain(|conn, root| {
        target(conn, "fact_arch", "librarian_inferred");
        target(conn, "fact_forg", "librarian_inferred");
        deposit(conn, root, "one", "fact_arch", LATER);
        deposit(conn, root, "two", "fact_forg", LATER);
        conn.execute(
            "UPDATE llm_wiki_entries SET title = 'SECRET ' || id
              WHERE id IN ('fact_arch', 'fact_forg')",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at = 1 WHERE id = 'fact_arch'",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_events
                (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
             VALUES ('ev_forg', 'ent', 'synthesized', 's', 'fact_forg', 1, 2)",
            [],
        )
        .unwrap();

        let titles: Vec<Option<String>> = rows(conn).into_iter().map(|r| r.target_title).collect();
        assert_eq!(titles, [None, None]);

        let timeline = list_events(conn, &TimelineFilter::default()).unwrap();
        let summaries: Vec<&str> = timeline
            .iter()
            .filter(|e| e.raw_type == "contradiction")
            .map(|e| e.summary.as_str())
            .collect();
        assert_eq!(summaries.len(), 2);
        assert!(
            summaries.iter().all(|s| !s.contains("SECRET")),
            "{summaries:?}"
        );
    });
}

/// The incoming title is guarded like the target's.
#[test]
fn gone_incoming_facts_lend_no_title() {
    with_brain(|conn, root| {
        target(conn, "fact_a", "librarian_inferred");
        target(conn, "fact_b", "librarian_inferred");
        deposit(conn, root, "one", "fact_a", LATER);
        deposit(conn, root, "two", "fact_b", LATER);
        let archived = link(conn, "fact_a").0.unwrap();
        let forgotten = link(conn, "fact_b").0.unwrap();
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at = 1 WHERE id = ?1",
            [&archived],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_events
                (id, entity_id, event_type, summary, related_entry_id, created_at, forgotten_at)
             VALUES ('ev_forg', 'ent', 'synthesized', 's', ?1, 1, 2)",
            [&forgotten],
        )
        .unwrap();

        let titles: Vec<Option<String>> =
            rows(conn).into_iter().map(|r| r.incoming_title).collect();
        assert_eq!(titles, [None, None]);
    });
}

/// The remainders are body text: they stay in the log, not in the API reply.
#[test]
fn report_payload_carries_no_remainders() {
    with_brain(|conn, _| {
        conn.execute(
            "INSERT INTO contradiction_log
                (id, created_at, verdict, reason, detector, target_id)
             VALUES ('c1', 1, 'no_target', ?1, 'synthesis', 'fact_x')",
            [r#"target_gone {"target":"8080","incoming":"9090"}"#],
        )
        .unwrap();
        let got = rows(conn);
        assert_eq!(got[0].reason, "target_gone");
        let reply = serde_json::to_string(&got).unwrap();
        assert!(!reply.contains("8080"), "{reply}");
    });
}

#[test]
fn log_has_no_update_or_delete_writer() {
    fn scan(dir: &Path, needles: &[String], hits: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                scan(&path, needles, hits);
            } else if matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("rs" | "sql")
            ) {
                let text = std::fs::read_to_string(&path).unwrap().to_lowercase();
                if needles.iter().any(|n| text.contains(n)) {
                    hits.push(path);
                }
            }
        }
    }
    // Assembled so this file does not match its own search.
    let table = "contradiction_log";
    let needles = [format!("update {table}"), format!("delete from {table}")];
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut hits = Vec::new();
    for dir in ["src", "tests", "../tools/src", "../tools/tests"] {
        scan(&manifest.join(dir), &needles, &mut hits);
    }
    assert!(hits.is_empty(), "the log is append-only: {hits:?}");
}
