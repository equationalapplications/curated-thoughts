//! The Librarian applies supersession deposits (spec
//! 2026-12-03-contradiction-precedence, W3; issue #328).
//!
//! This is a detector: it parses the deposit, names the target, and acts on
//! whatever [`judge`] decides. It needs no generation model, and it runs only
//! inside the ingest pipeline of the machine that ingests the file.
//!
//! An application that writes anything leaves a `curated_proposals` row with
//! `model = PRECEDENCE_MODEL` sourced to the deposit document; that row is
//! what makes a re-ingest a no-op and what `wisdom_deposit_status` reads.
//! `no_target` and `already_replaced` write no proposal; their contradiction
//! log row (W8) is what keeps a re-ingest from judging them again.

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension};

use super::precedence::{
    judge, load_target_snapshot, source_date_ms, Candidate, Detector, Judgment, Reason, Verdict,
};
use super::synthesis::auto_approve_proposal;
use crate::db::commit::{
    generate_llm_id, ms_now, normalize_fact_body, version_attested, CommitResult, CommittedRef,
    SourceVanished, TargetAlreadyReplaced,
};
use crate::db::contradiction::{self, LogEntry};
use crate::db::proposals::{
    insert_proposal, NewProposal, NewProposalItem, NewProposalSource, ProposalKind,
    ProposalSourceRole, StoredEvidenceChunk,
};
use crate::db::queries::get_document_by_path;

/// `curated_proposals.model` of every proposal the fixed rules write.
pub(crate) const PRECEDENCE_MODEL: &str = "precedence-rules";

/// What one application did.
#[derive(Debug, Clone)]
pub struct AppliedSupersession {
    pub judgment: Judgment,
    /// `None` when the verdict writes nothing.
    pub proposal_id: Option<String>,
}

/// The recorded application of a deposit, as `wisdom_deposit_status` reads it.
pub(crate) struct RecordedOutcome {
    /// The proposal still waits (for a person, or for a retried approval).
    pub(crate) pending: bool,
    pub(crate) verdict: String,
    pub(crate) reason: String,
}

/// The fields of a file written by `render_supersession_file`.
struct SupersessionFile {
    target_token: String,
    reason: String,
    title: String,
    body: String,
}

fn parse_supersession_file(content: &str) -> Option<SupersessionFile> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let (_, text) = crate::okf::frontmatter::parse_frontmatter(content);
    let mut lines = text.lines().skip_while(|l| l.trim().is_empty());
    lines.next()?.strip_prefix("# Supersession:")?;

    let (mut target_token, mut reason) = (None, String::new());
    let title = loop {
        let line = lines.next()?;
        if let Some(title) = line.strip_prefix("# ") {
            break title.trim().to_string();
        }
        if let Some(v) = line.strip_prefix("- supersedes:") {
            target_token = Some(v.trim().trim_matches('`').to_string());
        } else if let Some(v) = line.strip_prefix("- reason:") {
            reason = v.trim().to_string();
        }
    };
    let body = lines.collect::<Vec<_>>().join("\n").trim().to_string();
    let target_token =
        target_token.filter(|t| crate::db::commit::is_librarian_source_ref_token(t))?;
    (!body.is_empty()).then_some(SupersessionFile {
        target_token,
        reason,
        title,
        body,
    })
}

/// Apply the supersession deposit at `source_path` (the `documents.path`
/// key). `None` means nothing was judged: the file is not a supersession, or
/// it was already applied.
pub fn apply_supersession_deposit(
    conn: &mut Connection,
    source_path: &str,
) -> Result<Option<AppliedSupersession>> {
    let content = match std::fs::read_to_string(source_path) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).context("read supersession deposit"),
    };
    let Some(file) = parse_supersession_file(&content) else {
        tracing::warn!(source_path, "not a readable supersession file; not applied");
        return Ok(None);
    };
    let Some(doc) = get_document_by_path(conn, source_path)? else {
        return Ok(None);
    };

    // One token names one fact; a live row wins over an archived one.
    let target: Option<(String, String)> = conn
        .query_row(
            "SELECT id, entity_id FROM llm_wiki_entries
              WHERE source_ref = ?1
              ORDER BY deleted_at IS NOT NULL
              LIMIT 1",
            [&file.target_token],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    // An unresolved target keeps the token as its only name.
    let target_id = target
        .as_ref()
        .map_or_else(|| file.target_token.clone(), |(id, _)| id.clone());
    // Idempotency (W3.5): at most one TERMINAL row per deposit. The row of a
    // failed attempt (a writing verdict with no incoming fact) blocks nothing.
    // (stored reason, is terminal), a terminal row first.
    let logged: Option<(String, bool)> = conn
        .query_row(
            "SELECT reason, incoming_id IS NOT NULL
                    OR verdict IN ('no_target', 'already_replaced', 'route') AS terminal
               FROM contradiction_log
              WHERE source_path = ?1 AND detector = ?2 AND verdict <> 'reversed'
              ORDER BY terminal DESC, rowid DESC
              LIMIT 1",
            rusqlite::params![source_path, detector_name(Detector::SupersessionDeposit)],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let terminal = logged.as_ref().is_some_and(|(_, terminal)| *terminal);

    let snapshot = match &target {
        Some((id, _)) => load_target_snapshot(conn, id)?,
        None => None,
    };
    // An identical normalized body is no conflict (spec W2).
    let restated = snapshot
        .as_ref()
        .is_some_and(|t| normalize_fact_body(&t.body) == normalize_fact_body(&file.body));

    // Idempotency: one application per deposit document.
    let existing: Option<(String, String, Option<String>)> = conn
        .query_row(
            "SELECT p.id, p.status, p.reasoning
               FROM curated_proposals p
               JOIN curated_proposal_sources s ON s.proposal_id = p.id
              WHERE s.doc_id = ?1 AND p.model = ?2
              LIMIT 1",
            rusqlite::params![doc.id, PRECEDENCE_MODEL],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    if let Some((proposal_id, status, reasoning)) = existing {
        // An earlier automatic approval that failed is finished, not redone.
        let (verdict, reason) = split_reasoning(reasoning.as_deref().unwrap_or(""));
        // A terminal row ends the retries.
        let mut refused = false;
        let committed =
            if status == "pending" && verdict != Verdict::Route.as_str() && !terminal {
                match approve_by_rule(conn, &proposal_id) {
                    Ok(committed) => committed,
                    // CR-6: the target was replaced meanwhile. Unlike a first
                    // application, which returns its failure once, this retry
                    // only warns, so the catch-up row below is still written.
                    // Any other error fails the ingest and is retried.
                    Err(error) if error.downcast_ref::<TargetAlreadyReplaced>().is_some() => {
                        tracing::warn!(
                            source_path,
                            %proposal_id,
                            error = format!("{error:#}"),
                            "retried approval refused; the proposal stays pending"
                        );
                        refused = true;
                        None
                    }
                    Err(error) => return Err(error),
                }
            } else {
                None
            };
        // The application stopped before its log row, or a retry succeeded
        // or was refused after a failed one: write the row now.
        let fact = committed.as_ref().and_then(sole_fact);
        // A restatement taken as an add has no row to catch up on.
        let no_row = restated && verdict == Verdict::KeepBoth.as_str();
        if !no_row && !terminal && (refused || fact.is_some() || logged.is_none()) {
            // A failed row's reason holds the judgment's remainders.
            let reason = logged.as_ref().map_or(reason, |(stored, _)| stored);
            let reason = reason_with_schedule(reason, fact);
            // A refusal is a fresh judgment, shaped like the other rows of
            // its verdict.
            let (verdict, reason, proposal) = if refused {
                (
                    Verdict::AlreadyReplaced.as_str(),
                    Reason::TargetReplaced.as_str(),
                    None,
                )
            } else {
                (verdict, reason.as_str(), Some(proposal_id.as_str()))
            };
            contradiction::append(
                conn,
                &LogEntry {
                    verdict,
                    reason,
                    detector: detector_name(Detector::SupersessionDeposit),
                    target_id: &target_id,
                    incoming_id: fact.map(|c| c.record_id.as_str()),
                    proposal_id: proposal,
                    source_path: Some(source_path),
                    reverses_id: None,
                },
            )?;
        }
        return Ok(None);
    }
    if terminal {
        return Ok(None);
    }

    let source_date = source_date_ms(&content);
    // Attestation belongs to the bytes just read: if they are no longer the
    // ingested version (the one the evidence chunks hold), none applies.
    let read_hash = crate::hasher::hash_bytes(content.as_bytes());
    let read_is_ingested = read_hash == doc.hash;
    let candidate = Candidate {
        detector: Detector::SupersessionDeposit,
        target_id,
        incoming_title: file.title.clone(),
        incoming_body: file.body.clone(),
        incoming_date_ms: source_date.unwrap_or_else(ms_now),
        incoming_human: read_is_ingested && version_attested(conn, doc.id, &doc.hash)?,
        declared_whole: true,
        source_path: source_path.to_string(),
    };
    let mut judgment = judge(&candidate, snapshot.as_ref());
    // Even where the source alone would retire, a restatement goes to the
    // dedupe as an add: a retirement would name the target as its own
    // replacement. It is recorded as a non-attested restatement already is,
    // and gets no contradiction-log row.
    let dedupe_only = restated && judgment.verdict == Verdict::Retire;
    if dedupe_only {
        judgment = Judgment {
            verdict: Verdict::KeepBoth,
            reason: Reason::PartialConflict,
            conflict: None,
        };
    }

    let (item_type, target_id) = match judgment.verdict {
        Verdict::NoTarget | Verdict::AlreadyReplaced => {
            log_judgment(conn, &candidate, &judgment, None, None)?;
            return Ok(Some(AppliedSupersession {
                judgment,
                proposal_id: None,
            }));
        }
        Verdict::Retire | Verdict::Route => ("fact_update", Some(candidate.target_id.clone())),
        Verdict::KeepBoth => ("fact_add", None),
    };
    // Every verdict that writes was reached from a snapshot of `target`.
    let (_, entity_id) = target.context("judged a target that did not resolve")?;
    let entity_id = crate::db::entities::resolve_entity_id(conn, &entity_id)?;

    let evidence = deposit_evidence(conn, doc.id)?;
    if evidence.is_empty() {
        tracing::warn!(source_path, "supersession deposit has no chunks; not applied");
        return Ok(None);
    }
    // A deposit file carries no tags, so the replacement keeps the target's.
    let tags: Option<String> = conn.query_row(
        "SELECT tags FROM llm_wiki_entries WHERE id = ?1",
        [&candidate.target_id],
        |r| r.get(0),
    )?;
    let tags: Vec<String> = tags
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let mut payload = serde_json::json!({
        "body": candidate.incoming_body,
        "tags": tags,
        "confidence": "inferred",
        // The version whose bytes were actually read (D2 suppression); when
        // the read matches the ingested version this equals doc.hash.
        "source_docs": [{ "doc_id": doc.id, "doc_hash": read_hash }],
    });
    // Commit attests this version (Path B); unrecorded earns nothing.
    if read_is_ingested {
        payload["read_sources"] = serde_json::json!([{ "doc_id": doc.id, "doc_hash": doc.hash }]);
    }
    if let Some(date) = source_date {
        payload["valid_from"] = serde_json::json!(date);
    }
    let proposal_id = generate_llm_id("prop_");
    insert_proposal(
        conn,
        &NewProposal {
            id: proposal_id.clone(),
            kind: ProposalKind::UpdateEntity,
            entity_id: Some(entity_id),
            proposed_name: None,
            proposed_type: None,
            reasoning: Some(format!(
                "{}/{}: {}",
                judgment.verdict.as_str(),
                judgment.reason.as_str(),
                file.reason
            )),
            model: PRECEDENCE_MODEL.to_string(),
        },
        &[NewProposalItem {
            id: generate_llm_id("item_"),
            item_type: item_type.to_string(),
            target_id,
            payload,
            evidence,
        }],
        &[NewProposalSource {
            doc_id: doc.id,
            role: ProposalSourceRole::Trigger,
        }],
    )?;
    // A routed proposal waits for a person; the rest apply at once.
    let approval = if judgment.verdict != Verdict::Route {
        approve_by_rule(conn, &proposal_id)
    } else {
        Ok(None)
    };
    // The verdict is logged even when its approval failed.
    if !dedupe_only {
        log_judgment(
            conn,
            &candidate,
            &judgment,
            approval
                .as_ref()
                .ok()
                .and_then(Option::as_ref)
                .and_then(sole_fact),
            Some(&proposal_id),
        )?;
    }
    approval?;
    Ok(Some(AppliedSupersession {
        judgment,
        proposal_id: Some(proposal_id),
    }))
}

fn detector_name(detector: Detector) -> &'static str {
    match detector {
        Detector::SupersessionDeposit => "supersession_deposit",
        Detector::Synthesis => "synthesis",
    }
}

/// The fact a one-item application created, if any.
fn sole_fact(result: &CommitResult) -> Option<&CommittedRef> {
    result.committed.iter().find(|c| c.table == "entries")
}

/// `reason`, plus the schedule the committed fact's write overwrote.
fn reason_with_schedule(reason: &str, committed: Option<&CommittedRef>) -> String {
    match committed.and_then(|c| c.replaced_schedule.as_ref()) {
        Some(schedule) => contradiction::with_schedule(reason, schedule),
        None => reason.to_string(),
    }
}

/// Owner guardrail 1: every judgment is logged with the two normalized
/// remainders, and appends its contradiction-log row (W8).
pub(super) fn log_judgment(
    conn: &Connection,
    candidate: &Candidate,
    judgment: &Judgment,
    committed: Option<&CommittedRef>,
    proposal_id: Option<&str>,
) -> Result<()> {
    let (target_remainder, incoming_remainder) = judgment
        .conflict
        .as_ref()
        .map(|c| (c.target_remainder.as_str(), c.incoming_remainder.as_str()))
        .unwrap_or_default();
    let whole = judgment.conflict.as_ref().is_some_and(|c| c.whole);
    let code = judgment.reason.as_str();
    let reason = if whole {
        contradiction::stored_reason(code, target_remainder, incoming_remainder)
    } else {
        code.to_string()
    };
    let reason = reason_with_schedule(&reason, committed);
    // No body text in the process log: the remainders live in `reason` only.
    tracing::info!(
        detector = ?candidate.detector,
        verdict = judgment.verdict.as_str(),
        reason = code,
        target_id = %candidate.target_id,
        "precedence judgment"
    );
    contradiction::append(
        conn,
        &LogEntry {
            verdict: judgment.verdict.as_str(),
            reason: &reason,
            detector: detector_name(candidate.detector),
            target_id: &candidate.target_id,
            incoming_id: committed.map(|c| c.record_id.as_str()),
            proposal_id,
            source_path: Some(&candidate.source_path),
            reverses_id: None,
        },
    )
}

fn approve_by_rule(conn: &mut Connection, proposal_id: &str) -> Result<Option<CommitResult>> {
    match auto_approve_proposal(conn, proposal_id) {
        // D1: the deposit vanished mid-apply; the proposal stays pending.
        Err(e) if e.downcast_ref::<SourceVanished>().is_some() => Ok(None),
        other => other.map(Some),
    }
}

fn deposit_evidence(conn: &Connection, doc_id: i64) -> Result<Vec<StoredEvidenceChunk>> {
    let mut stmt = conn.prepare(
        "SELECT id, content_hash, chunk_text, start_line, end_line
           FROM chunks WHERE doc_id = ?1 ORDER BY position",
    )?;
    let rows = stmt.query_map([doc_id], |r| {
        Ok(StoredEvidenceChunk {
            chunk_id: Some(r.get(0)?),
            content_hash: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            quote: r.get(2)?,
            start_line: r.get(3)?,
            end_line: r.get(4)?,
            source_kind: None,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Split `"<verdict>/<reason>: <deposit reason>"`.
fn split_reasoning(reasoning: &str) -> (&str, &str) {
    let head = reasoning.split(':').next().unwrap_or("");
    head.split_once('/').unwrap_or((head, ""))
}

/// The recorded application of the deposit stored under any of `doc_paths`.
pub(crate) fn recorded_outcome(
    conn: &Connection,
    doc_paths: &[String],
) -> Result<Option<RecordedOutcome>> {
    for path in doc_paths {
        let row: Option<(String, Option<String>)> = conn
            .query_row(
                "SELECT p.status, p.reasoning
                   FROM curated_proposals p
                   JOIN curated_proposal_sources s ON s.proposal_id = p.id
                   JOIN documents d ON d.id = s.doc_id
                  WHERE d.path = ?1 AND p.model = ?2
                  LIMIT 1",
                rusqlite::params![path, PRECEDENCE_MODEL],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        // A refused retry leaves its proposal pending; its log row says the
        // application is over.
        let refused: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM contradiction_log
              WHERE source_path = ?1 AND detector = ?2 AND verdict = ?3)",
            rusqlite::params![
                path,
                detector_name(Detector::SupersessionDeposit),
                Verdict::AlreadyReplaced.as_str()
            ],
            |r| r.get(0),
        )?;
        let row = row.filter(|(status, _)| !(refused && status == "pending"));
        if let Some((status, reasoning)) = row {
            let (verdict, reason) = split_reasoning(reasoning.as_deref().unwrap_or(""));
            return Ok(Some(RecordedOutcome {
                pending: status == "pending",
                verdict: verdict.to_string(),
                reason: reason.to_string(),
            }));
        }
        // `no_target` and `already_replaced` write no proposal: their log row
        // is the record.
        let logged: Option<(String, String)> = conn
            .query_row(
                "SELECT verdict, reason FROM contradiction_log
                  WHERE source_path = ?1 AND detector = ?2
                  ORDER BY created_at DESC, rowid DESC
                  LIMIT 1",
                rusqlite::params![path, detector_name(Detector::SupersessionDeposit)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((verdict, reason)) = logged {
            // The stored reason may carry the remainders after its code.
            let code = reason.split(' ').next().unwrap_or_default().to_string();
            return Ok(Some(RecordedOutcome {
                pending: false,
                verdict,
                reason: code,
            }));
        }
    }
    Ok(None)
}
