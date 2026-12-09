//! #346 W8: the contradiction log, its report, and reversal.

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::db::commit::{generate_llm_id, link_superseded, ms_now, push_entries_outbox};
use crate::db::outbox_format::OutboxOperation;

/// `reason` and `detector` of what a person did in the app.
const PERSON: &str = "person";

/// One row to append.
#[derive(Debug, Default)]
pub(crate) struct LogEntry<'a> {
    pub verdict: &'a str,
    pub reason: &'a str,
    pub detector: &'a str,
    pub target_id: &'a str,
    pub incoming_id: Option<&'a str>,
    pub proposal_id: Option<&'a str>,
    pub source_path: Option<&'a str>,
    pub reverses_id: Option<&'a str>,
}

/// The only writer of the log. Append-only.
pub(crate) fn append(conn: &Connection, e: &LogEntry<'_>) -> Result<()> {
    conn.execute(
        "INSERT INTO contradiction_log
            (id, created_at, verdict, reason, detector, target_id, incoming_id,
             proposal_id, source_path, reverses_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            generate_llm_id("clog_"),
            ms_now(),
            e.verdict,
            e.reason,
            e.detector,
            e.target_id,
            e.incoming_id,
            e.proposal_id,
            e.source_path,
            e.reverses_id,
        ],
    )?;
    Ok(())
}

#[derive(Debug, Default, Deserialize)]
pub struct ReportFilter {
    pub since_ms: Option<i64>,
    pub limit: Option<i64>,
    /// Cursor: the `created_at` and `id` of the last row of the page before.
    /// Without `before_id`, rows strictly older than `before_ms`.
    pub before_ms: Option<i64>,
    pub before_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReportRow {
    pub id: String,
    pub created_at: i64,
    pub verdict: String,
    pub reason: String,
    pub detector: String,
    pub target_id: String,
    pub target_title: Option<String>,
    pub incoming_id: Option<String>,
    pub incoming_title: Option<String>,
    pub proposal_id: Option<String>,
    /// The LIVE status of the row's proposal.
    pub proposal_status: Option<String>,
    pub source_path: Option<String>,
    pub reverses_id: Option<String>,
    pub can_reverse: bool,
    pub can_retire_older: bool,
}

/// The code of a stored reason, without the remainders (see
/// [`stored_reason`]): they are body text and stay in the log.
fn reason_code(stored: &str) -> &str {
    stored.split_once(' ').map_or(stored, |(code, _)| code)
}

/// The `reason` column of a judge verdict: the code, then — for a near-verbatim
/// whole conflict — the two normalized remainders as JSON (owner guardrail 1
/// puts them in the log; the table has no column of their own).
pub(crate) fn stored_reason(code: &str, target_rem: &str, incoming_rem: &str) -> String {
    if target_rem.is_empty() && incoming_rem.is_empty() {
        return code.to_string();
    }
    let remainders = serde_json::json!({ "target": target_rem, "incoming": incoming_rem });
    format!("{code} {remainders}")
}

/// A scheduled (not yet in effect) succession that a correction overwrote:
/// what reversal needs to reinstate it. Kept in the row's reason JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacedSchedule {
    pub superseded_by: String,
    pub superseded_at: i64,
    /// The fact's `prior_valid_to` before the overwrite.
    pub prior_valid_to: Option<i64>,
}

/// `reason` with `schedule` added to its JSON.
pub(crate) fn with_schedule(reason: &str, schedule: &ReplacedSchedule) -> String {
    let mut json: serde_json::Map<String, serde_json::Value> = reason
        .split_once(' ')
        .and_then(|(_, json)| serde_json::from_str(json).ok())
        .unwrap_or_default();
    json.insert("scheduled".into(), serde_json::json!(schedule));
    let json = serde_json::Value::Object(json);
    format!("{} {json}", reason_code(reason))
}

fn schedule_of(reason: &str) -> Result<Option<ReplacedSchedule>> {
    let Some((_, json)) = reason.split_once(' ') else {
        return Ok(None);
    };
    let mut json: serde_json::Value =
        serde_json::from_str(json).context("unreadable reason on this row")?;
    serde_json::from_value(json["scheduled"].take()).context("unreadable schedule on this row")
}

/// A fact a supersession may still act on: neither archived nor replaced.
fn is_live(alias: &str) -> String {
    format!(
        "({alias}.id IS NOT NULL AND {alias}.deleted_at IS NULL \
         AND {alias}.superseded_by IS NULL)"
    )
}

/// Log rows, newest first, with titles and the proposal's live state. Reads
/// only — in particular it writes no `llm_wiki_events` row, which would revive
/// a forgotten fact.
pub fn report(conn: &Connection, filter: &ReportFilter) -> Result<Vec<ReportRow>> {
    let live_target = is_live("t");
    let live_incoming = is_live("i");
    // An archived or forgotten fact, target or incoming, lends no title.
    let target_forgotten_arm = crate::wisdom_match::entry_not_forgotten_arm_for(conn, "t")?;
    let incoming_forgotten_arm = crate::wisdom_match::entry_not_forgotten_arm_for(conn, "i")?;
    let sql = format!(
        "SELECT c.id, c.created_at, c.verdict, c.reason, c.detector, c.target_id,
                CASE WHEN t.deleted_at IS NULL{target_forgotten_arm} THEN t.title END,
                c.incoming_id,
                CASE WHEN i.deleted_at IS NULL{incoming_forgotten_arm} THEN i.title END,
                c.proposal_id, p.status, c.source_path, c.reverses_id,
                c.verdict = 'retire' AND {live_incoming} AND t.superseded_by IS c.incoming_id
                  AND t.deleted_at IS NULL
                  AND NOT EXISTS (SELECT 1 FROM contradiction_log r
                                   WHERE r.reverses_id = c.id),
                c.verdict = 'keep_both' AND {live_target} AND {live_incoming}
           FROM contradiction_log c
           LEFT JOIN llm_wiki_entries t ON t.id = c.target_id
           LEFT JOIN llm_wiki_entries i ON i.id = c.incoming_id
           LEFT JOIN curated_proposals p ON p.id = c.proposal_id
          WHERE (?1 IS NULL OR c.created_at >= ?1)
            AND (?3 IS NULL OR c.created_at < ?3
                 OR (c.created_at = ?3 AND c.rowid <
                     (SELECT rowid FROM contradiction_log WHERE id = ?4)))
          ORDER BY c.created_at DESC, c.rowid DESC
          LIMIT ?2"
    );
    // clamp, not min (T4 delta r2 m1): `limit` is i64, and SQLite reads a
    // negative LIMIT as UNBOUNDED. The agent path validates `limit >= 1`
    // first, but `ReportFilter` is shared with the app's timeline command,
    // which deserializes and calls `report` directly — a negative value must
    // clamp to the empty read (the app's existing `limit: 0` behavior), not
    // lift the cap. The clamp is pinned by
    // `report_clamps_a_negative_limit_to_the_empty_read`
    // (contradiction_read.rs tests — the `seeded()` fixture lives there).
    let limit = filter.limit.unwrap_or(200).clamp(0, 1000);
    let mut stmt = conn.prepare(&sql)?;
    let binds = params![filter.since_ms, limit, filter.before_ms, filter.before_id];
    let rows = stmt.query_map(binds, |r| {
        Ok(ReportRow {
            id: r.get(0)?,
            created_at: r.get(1)?,
            verdict: r.get(2)?,
            reason: reason_code(&r.get::<_, String>(3)?).to_string(),
            detector: r.get(4)?,
            target_id: r.get(5)?,
            target_title: r.get(6)?,
            incoming_id: r.get(7)?,
            incoming_title: r.get(8)?,
            proposal_id: r.get(9)?,
            proposal_status: r.get(10)?,
            source_path: r.get(11)?,
            reverses_id: r.get(12)?,
            can_reverse: r.get::<_, Option<bool>>(13)?.unwrap_or(false),
            can_retire_older: r.get::<_, Option<bool>>(14)?.unwrap_or(false),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

struct Logged {
    verdict: String,
    target_id: String,
    incoming_id: String,
    source_path: Option<String>,
    /// The stored `reason` column.
    reason: String,
}

fn load_row(conn: &Connection, log_id: &str) -> Result<Logged> {
    let (verdict, target_id, incoming_id, source_path, reason): (
        String,
        String,
        Option<String>,
        Option<String>,
        String,
    ) = conn
        .query_row(
            "SELECT verdict, target_id, incoming_id, source_path, reason
               FROM contradiction_log WHERE id = ?1",
            [log_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?
        .context("report row not found")?;
    Ok(Logged {
        verdict,
        target_id,
        incoming_id: incoming_id.context("this row has no incoming fact")?,
        source_path,
        reason,
    })
}

struct FactState {
    entity_id: String,
    superseded_by: Option<String>,
    deleted: bool,
    /// `COALESCE(valid_from, created_at)` (W5).
    statement_date: i64,
}

fn fact_state(conn: &Connection, id: &str) -> Result<FactState> {
    conn.query_row(
        "SELECT entity_id, superseded_by, deleted_at IS NOT NULL,
                CASE WHEN typeof(valid_from) = 'integer' THEN valid_from ELSE created_at END
           FROM llm_wiki_entries WHERE id = ?1",
        [id],
        |r| {
            Ok(FactState {
                entity_id: r.get(0)?,
                superseded_by: r.get(1)?,
                deleted: r.get(2)?,
                statement_date: r.get(3)?,
            })
        },
    )
    .optional()?
    .with_context(|| format!("fact no longer exists: {id}"))
}

fn push_update(conn: &Connection, entity_id: &str, id: &str, now_ms: i64) -> Result<()> {
    let payload = crate::db::drafts::fact_row_outbox_payload(conn, id, entity_id)?;
    push_entries_outbox(
        conn,
        entity_id,
        id,
        OutboxOperation::Update,
        payload,
        now_ms,
    )?;
    Ok(())
}

/// Undo a `retire` row (W8.3): the target is live again and the incoming fact
/// is retired in its favour. App-only (INTENT rule 1). Nothing is deleted.
pub fn reverse(conn: &mut Connection, log_id: &str) -> Result<()> {
    reverse_at(conn, log_id, ms_now())
}

/// [`reverse`] with the clock supplied, so tests can pin the ordering token.
#[doc(hidden)]
pub fn reverse_at(conn: &mut Connection, log_id: &str, now: i64) -> Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let row = load_row(&tx, log_id)?;
    if row.verdict != "retire" {
        bail!("only a retirement can be reversed");
    }
    let reversed: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM contradiction_log WHERE reverses_id = ?1)",
        [log_id],
        |r| r.get(0),
    )?;
    if reversed {
        bail!("this retirement was already reversed");
    }
    let incoming = fact_state(&tx, &row.incoming_id)?;
    if incoming.deleted || incoming.superseded_by.is_some() {
        bail!("the replacement is no longer live: {}", row.incoming_id);
    }
    let target = fact_state(&tx, &row.target_id)?;
    // Never clear a link this row did not make.
    if target.deleted || target.superseded_by.as_deref() != Some(row.incoming_id.as_str()) {
        bail!("the replaced fact changed since: {}", row.target_id);
    }

    let schedule = schedule_of(&row.reason)?;
    let schedule = schedule.as_ref();
    // The engine's `reopen` rule: restore `prior_valid_to` only when it is an
    // integer later than the fact's statement date, else open-ended. An
    // overwritten schedule is instead reinstated as it was.
    tx.execute(
        "UPDATE llm_wiki_entries
            SET valid_to = CASE WHEN ?4 IS NOT NULL THEN prior_valid_to
                                WHEN typeof(prior_valid_to) = 'integer'
                                 AND prior_valid_to > ?2 THEN prior_valid_to END,
                superseded_by = ?4, superseded_at = ?5, prior_valid_to = ?6,
                updated_at = CASE WHEN typeof(updated_at) = 'integer'
                                   AND updated_at >= ?3 THEN updated_at + 1 ELSE ?3 END
          WHERE id = ?1",
        params![
            row.target_id,
            target.statement_date,
            now,
            schedule.map(|s| &s.superseded_by),
            schedule.map(|s| s.superseded_at),
            schedule.and_then(|s| s.prior_valid_to),
        ],
    )?;
    link_superseded(
        &tx,
        &target.entity_id,
        &row.incoming_id,
        &row.target_id,
        now,
    )?;
    for id in [&row.target_id, &row.incoming_id] {
        push_update(&tx, &target.entity_id, id, now)?;
    }
    append(
        &tx,
        &LogEntry {
            verdict: "reversed",
            reason: PERSON,
            detector: PERSON,
            target_id: &row.target_id,
            incoming_id: Some(&row.incoming_id),
            source_path: row.source_path.as_deref(),
            reverses_id: Some(log_id),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(())
}

/// "Retire the older fact" of a `keep_both` row (W8.3): the person's own
/// decision, so a human-tier fact may be the one retired. The older statement
/// is linked to the newer one; a tie keeps the later arrival.
pub fn retire_older(conn: &mut Connection, log_id: &str) -> Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let row = load_row(&tx, log_id)?;
    if row.verdict != "keep_both" {
        bail!("only an open conflict has an older fact to retire");
    }
    let target = fact_state(&tx, &row.target_id)?;
    let incoming = fact_state(&tx, &row.incoming_id)?;
    for (id, fact) in [(&row.target_id, &target), (&row.incoming_id, &incoming)] {
        if fact.deleted || fact.superseded_by.is_some() {
            bail!("the fact is no longer live: {id}");
        }
    }
    // As in W2, the retired row joins its replacement's entity.
    let (older, newer, entity_id) = if incoming.statement_date < target.statement_date {
        (&row.incoming_id, &row.target_id, &target.entity_id)
    } else {
        (&row.target_id, &row.incoming_id, &incoming.entity_id)
    };

    let now = ms_now();
    link_superseded(&tx, entity_id, older, newer, now)?;
    for id in [older, newer] {
        push_update(&tx, entity_id, id, now)?;
    }
    append(
        &tx,
        &LogEntry {
            verdict: "retire",
            reason: PERSON,
            detector: PERSON,
            target_id: older,
            incoming_id: Some(newer),
            source_path: row.source_path.as_deref(),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(())
}
