//! `ct wisdom kind set` — the commit path (Lane 5 T3, spec
//! specs/2026-12-06-lane5-kind-tagging §B/§D/§E Q5/Q8).
//!
//! One `BEGIN IMMEDIATE` transaction (the [`crate::db::areas_rename`]
//! posture): classify INSIDE the transaction (the dry-run classification is
//! advisory — TOCTOU guard, step 1), then per changed row: skew-safe
//! `updated_at` bump (Q5, step 5), one IN-list UPDATE of `okf_type` +
//! `updated_at` with a changed-count check (step 4), one full-row outbox
//! `Update` per changed row whose payload `okf_type` EQUALS the column
//! (Lane 2 parity; the payload copies the row's STORED `last_accessed_at` /
//! `access_count` over the shared builder's hard-coded null/0 — the override
//! sits HERE, the shared builder is untouched, step 6), and ONE
//! `curated_agent_log` audit row with `target` None and a
//! `{by, to, rows, from}` summary (Q4/D, step 7). All-or-nothing (Q8): any
//! refused id refuses the whole run; unchanged rows are skipped — no bump,
//! no outbox, no audit. `source_type` and every other provenance column are
//! never touched (Q4).
//!
//! NO schema change, no migration; `fact_update`'s preserve rule
//! (commit.rs `fact_update_preserves_existing_okf_type`) is untouched.

use std::collections::HashMap;

use anyhow::{bail, Context, Result};
use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::db::commit::{
    log_agent_access_checked_with_summary, push_entries_outbox, wiki_fact_outbox_payload,
    FactTemporal,
};
use crate::db::outbox_format::OutboxOperation;
use crate::db::proposals_review::os_account;
use crate::wisdom_kind::{
    batch_too_large, classify, validate_target, Classification, KindTarget, Outcome, RefusalReason,
    KIND_MAX_BATCH_IDS,
};

const AUDIT_CLIENT: &str = "ct-cli";
const AUDIT_TOOL: &str = "wisdom_kind_set";

/// What one kind-set run did (or would do, on a dry run).
#[derive(Debug, Clone)]
pub struct KindRetagReport {
    /// `false` on a dry run (nothing written); `true` when committed (a
    /// committed all-unchanged run is still `executed` — it wrote nothing).
    pub executed: bool,
    /// Per-id classification, in SQL row order (ids not present in the
    /// table are appended last by `classify` — NOT the caller's id order).
    pub classifications: Vec<Classification>,
    /// Ids the run wrote (or would write, dry run).
    pub written: Vec<String>,
    /// Ids already holding the target (skipped — no bump/outbox/audit).
    pub unchanged: Vec<String>,
    /// `(id, reason)` pairs for refused ids.
    pub refused: Vec<(String, String)>,
}

/// Why an execute run wrote nothing: at least one id was refused by the
/// IN-TRANSACTION classification (F5, Fable T4 whole-PR review). The CLI
/// downcasts to THIS type and renders `report` — never a second
/// `classify` after rollback, which a concurrent writer could make differ
/// from the facts the refusal was decided on. The Display text keeps the
/// literal "all-or-nothing" for grep-compat with existing callers/tests.
#[derive(Debug)]
pub struct KindSetAllRefused {
    /// The in-transaction classification that produced the refusal
    /// (`executed: false` — the transaction rolled back, nothing wrote).
    pub report: KindRetagReport,
}

impl std::fmt::Display for KindSetAllRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let detail = self
            .report
            .refused
            .iter()
            .map(|(id, reason)| format!("{id}: {reason}"))
            .collect::<Vec<_>>()
            .join(", ");
        write!(
            f,
            "kind set refused: {} of {} id(s) are refused — all-or-nothing run \
             wrote nothing ({})",
            self.report.refused.len(),
            self.report.classifications.len(),
            detail
        )
    }
}

impl std::error::Error for KindSetAllRefused {}

/// Human-readable refusal reason (`foreign-type(slug)` carries the slug).
pub fn refusal_reason_text(r: &RefusalReason) -> String {
    match r {
        RefusalReason::NotFound => "not-found".into(),
        RefusalReason::TaskId => "task-id".into(),
        RefusalReason::Deleted => "deleted".into(),
        RefusalReason::Superseded => "superseded".into(),
        RefusalReason::Expired => "expired".into(),
        RefusalReason::Forgotten => "forgotten".into(),
        RefusalReason::ForeignType(slug) => format!("foreign-type({slug})"),
        RefusalReason::Container => "container".into(),
    }
}

/// Split one classification run into (written, unchanged, refused).
fn partition(out: &[Classification]) -> (Vec<String>, Vec<String>, Vec<(String, String)>) {
    let mut written = Vec::new();
    let mut unchanged = Vec::new();
    let mut refused = Vec::new();
    for c in out {
        match &c.outcome {
            Outcome::Eligible { .. } => written.push(c.id.clone()),
            Outcome::Unchanged => unchanged.push(c.id.clone()),
            Outcome::Refused(r) => {
                refused.push((c.id.clone(), refusal_reason_text(r)));
            }
        }
    }
    (written, unchanged, refused)
}

/// Set / retype / clear `okf_type` on the given fact ids. With
/// `execute = false` this is a DRY RUN (spec §A default): the classification
/// is returned and NOTHING is written. With `execute = true` the whole run
/// is one `BEGIN IMMEDIATE` transaction and all-or-nothing (Q8).
pub fn kind_retag(
    conn: &Connection,
    ids: &[String],
    target: &KindTarget,
    execute: bool,
) -> Result<KindRetagReport> {
    // Door checks BEFORE the transaction (and before any DB read): the cap
    // runs on the DEDUPED id list (controller reading of spec §A "the rows
    // to tag": a repeated `--id` names the same row, duplicates are not a
    // validation failure), target validation is case-sensitive KIND_VOCAB.
    // F2 (ladder c2): an empty id list refuses here too — the clap layer
    // already makes `--id` required, but the library guard keeps direct
    // callers (and any future non-CLI caller) from committing a silent
    // zero-row no-op that reads like success.
    if ids.is_empty() {
        bail!("kind set refused: at least 1 id per run; got 0 (--id is required)");
    }
    let deduped = dedupe_preserving_order(ids);
    if batch_too_large(&deduped) {
        bail!(
            "kind set refused: at most {KIND_MAX_BATCH_IDS} ids per run; got {}",
            deduped.len()
        );
    }
    validate_target(target)?;

    if !execute {
        let classifications = classify(conn, &deduped, target, now_ms())?;
        let (written, unchanged, refused) = partition(&classifications);
        return Ok(KindRetagReport {
            executed: false,
            classifications,
            written,
            unchanged,
            refused,
        });
    }

    // Execute path: BEGIN IMMEDIATE — the write lock is held from BEGIN,
    // BEFORE any read, so the classify → UPDATE → outbox → audit sequence
    // serializes against concurrent writers (areas_rename posture).
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let db: &Connection = &tx;

    // Step 1 (TOCTOU guard): re-classify INSIDE the transaction on fresh
    // facts and re-apply the all-or-nothing rule.
    let classifications = classify(db, &deduped, target, now_ms())?;
    let (written, unchanged, refused) = partition(&classifications);
    if !refused.is_empty() {
        // F5 (Fable T4): carry the IN-TRANSACTION classification out on the
        // error — the CLI renders this payload, not a post-rollback
        // re-classify (which a concurrent writer could make differ).
        return Err(anyhow::Error::new(KindSetAllRefused {
            report: KindRetagReport {
                executed: false,
                classifications,
                written,
                unchanged,
                refused,
            },
        }));
    }
    if written.is_empty() {
        // Q8 no-op: every id already holds the target. Commit (nothing was
        // written inside the tx) and report success.
        tx.commit()?;
        return Ok(KindRetagReport {
            executed: true,
            classifications,
            written,
            unchanged,
            refused,
        });
    }

    // Capture the OLD okf_type per eligible id (the audit from-map, §D).
    let mut from_map = HashMap::new();
    {
        let sql = format!(
            "SELECT id, okf_type FROM llm_wiki_entries WHERE id IN ({})",
            in_placeholders(&written)
        );
        let mut stmt = tx.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(written.iter()))?;
        while let Some(r) = rows.next()? {
            // F6 (Fable T4): read the cell as a `Value` — a non-TEXT cell
            // can never reach this SELECT (classify refuses it upstream),
            // so mirror `okf_type_text` rather than aborting on a raw
            // rusqlite type error.
            from_map.insert(
                r.get::<_, String>(0)?,
                crate::wisdom_match::okf_type_text(r.get::<_, Option<rusqlite::types::Value>>(1)?),
            );
        }
    }

    // Step 5 (Q5): skew-safe bump — max(local clock, max stored + 1) over
    // the AFFECTED rows, so a skewed-back clock never lowers the ordering
    // token.
    // CodeRabbit ready-review major (PR #450): the outbox enqueue timestamp
    // stays on WALL-CLOCK, separate from the skew-safe `updated_at` bump.
    // The drain orders on created_at ASC (outbox/mod.rs:113); reusing the
    // bump here would let a far-future change token invert the ordering of
    // a later wall-clock forget-Delete (commit.rs:636-643), breaking the
    // deletion-order requirement (restore_sync.rs:472-476). The bump is the
    // ROW-version token only — the UPDATE below; the wall clock (read once,
    // `wall_now`) feeds both the bump's max and the outbox push.
    let wall_now = now_ms();
    let bump_ms = {
        let max_stored: i64 = tx.query_row(
            &format!(
                "SELECT COALESCE(MAX(updated_at), 0) FROM llm_wiki_entries
                  WHERE id IN ({})",
                in_placeholders(&written)
            ),
            rusqlite::params_from_iter(written.iter()),
            |r| r.get(0),
        )?;
        std::cmp::max(wall_now, max_stored.saturating_add(1))
    };

    // Step 4: ONE IN-list UPDATE bound to the classified eligible ids; a
    // changed-row count differing from the captured eligible count ABORTS
    // and rolls back (areas_rename count-check posture).
    let new_okf: Option<&str> = match target {
        KindTarget::Set(slug) => Some(slug.as_str()),
        KindTarget::Clear => None,
    };
    let changed: usize = {
        let sql = format!(
            "UPDATE llm_wiki_entries
                SET okf_type = ?1, updated_at = ?2
              WHERE id IN ({})",
            in_placeholders(&written)
        );
        let mut stmt = tx.prepare(&sql)?;
        let mut params: Vec<Box<dyn rusqlite::ToSql>> =
            vec![Box::new(new_okf.map(str::to_string)), Box::new(bump_ms)];
        params.extend(written.iter().cloned().map(|id| Box::new(id) as _));
        stmt.execute(rusqlite::params_from_iter(
            params.iter().map(|b| b.as_ref()),
        ))?
    };
    if changed != written.len() {
        bail!(
            "kind set refused: UPDATE matched {changed} of {} classified eligible \
             row(s) — refusing a partial retag; transaction rolled back",
            written.len()
        );
    }

    // Step 6 (Q5): re-select the changed rows and push one full-row outbox
    // `Update` per row. The payload's `okf_type` is the NEW value (parity
    // with the column), and the row's STORED `last_accessed_at` /
    // `access_count` override the shared builder's hard-coded null/0 — the
    // override sits at THIS call site; `wiki_fact_outbox_payload` itself is
    // untouched, so `areas rename` keeps its current payload.
    {
        let sql = format!(
            "SELECT id, entity_id, title, body, tags, confidence, source_type, source_hash,
                    source_ref, okf_type, okf_sources, okf_verified, okf_usage_window,
                    created_at, updated_at, deleted_at, lifecycle_status, stale_after,
                    generated_by, last_verified_at, last_verified_by, area,
                    last_accessed_at, access_count, stale_after_raw, okf_extra
               FROM llm_wiki_entries
              WHERE id IN ({})",
            in_placeholders(&written)
        );
        let mut stmt = tx.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(written.iter()))?;
        let temporals = FactTemporal::load_many(&tx, &written)?;
        let mut pushed_rows: usize = 0;
        while let Some(r) = rows.next()? {
            pushed_rows += 1;
            let id: String = r.get(0)?;
            let entity_id: String = r.get(1)?;
            let tags_raw: String = r.get(4)?;
            let okf_v03 = crate::db::commit::OkfV03Cols::from_row(r, 24)?;
            // The column was JUST updated, so re-read okf_type for the
            // payload — column and payload carry the same value by
            // construction (commit.rs:1891-1917 parity shape).
            let mut payload = wiki_fact_outbox_payload(
                &id,
                &entity_id,
                &r.get::<_, String>(2)?,
                &r.get::<_, String>(3)?,
                &serde_json::from_str::<Vec<String>>(&tags_raw).unwrap_or_default(),
                &r.get::<_, String>(5)?,
                &r.get::<_, String>(6)?,
                r.get::<_, Option<String>>(7)?.as_deref(),
                &r.get::<_, Option<String>>(8)?.unwrap_or_default(),
                r.get::<_, Option<String>>(9)?.as_deref(),
                r.get::<_, Option<String>>(10)?.as_deref(),
                r.get::<_, Option<String>>(11)?.as_deref(),
                r.get::<_, Option<String>>(12)?.as_deref(),
                r.get::<_, i64>(13)?,
                r.get::<_, i64>(14)?,
                r.get::<_, Option<i64>>(15)?,
                r.get::<_, Option<String>>(16)?.as_deref(),
                r.get::<_, Option<i64>>(17)?,
                r.get::<_, Option<String>>(18)?.as_deref(),
                r.get::<_, Option<i64>>(19)?,
                r.get::<_, Option<String>>(20)?.as_deref(),
                r.get::<_, Option<String>>(21)?.as_deref(),
                temporals
                    .get(&id)
                    .ok_or(rusqlite::Error::QueryReturnedNoRows)?,
                &okf_v03,
            );
            // Q5 override: stored usage fields, NEVER the builder's null/0.
            payload["last_accessed_at"] = serde_json::json!(r.get::<_, Option<i64>>(22)?);
            payload["access_count"] = serde_json::json!(r.get::<_, i64>(23)?);
            push_entries_outbox(
                &tx,
                &entity_id,
                &id,
                OutboxOperation::Update,
                payload,
                wall_now,
            )?;
        }
        // F7 (ladder c2): the loop must push exactly one outbox row per
        // eligible id (the count-checked UPDATE above already guarantees the
        // SELECT matches, so this is a cheap invariant, not a control flow).
        debug_assert_eq!(
            pushed_rows,
            written.len(),
            "outbox rows must equal written ids"
        );
    }

    // Step 7 (Q4/D): ONE audit row, SAME transaction, target None (a run can
    // span several entities), summary `{by, to, rows, from}` holding ids and
    // slugs only — never fact text. Fail-closed: a failed insert rolls the
    // whole retag back.
    let summary = serde_json::json!({
        "by": os_account(),
        "to": new_okf,
        "rows": written.len(),
        "from": from_map,
    })
    .to_string();
    log_agent_access_checked_with_summary(
        &tx,
        AUDIT_CLIENT,
        AUDIT_TOOL,
        None,
        "write",
        Some(&summary),
    )
    .context("kind set audit insert")?;

    tx.commit()?;
    Ok(KindRetagReport {
        executed: true,
        classifications,
        written,
        unchanged,
        refused,
    })
}

/// Dedupe `ids` preserving first-occurrence order (the cap check runs on
/// the deduped list — disclosed policy, spec Errata at T6).
fn dedupe_preserving_order(ids: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if seen.insert(id.as_str()) {
            out.push(id.clone());
        }
    }
    out
}

fn in_placeholders(ids: &[String]) -> String {
    vec!["?"; ids.len()].join(",")
}

/// Milliseconds since the epoch — the bump input (§B step 5).
fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test-plan item 16 (Q10): the verb makes no provider call. Structural
    /// pin — the verb's two modules must not reference any model/provider
    /// surface at all (`llm_wiki_*` table names are excluded; they are the
    /// storage, not the model). Green-by-construction disclosure: the verb
    /// never had a model path, so this cannot fail first — it stays worth
    /// having because any future provider import here is a Q10 violation
    /// that this turns into a red test.
    #[test]
    fn verb_modules_reference_no_provider_surface() {
        // Cut the module's own #[cfg(test)] block: the token list below
        // would otherwise match itself.
        let cut = |src: &str| src.split("#[cfg(test)]").next().unwrap().to_string();
        let verb = cut(include_str!("kind_retag.rs"));
        let classify = cut(include_str!("../wisdom_kind.rs"));
        // F4 (ladder cycle 4): ALLOW-LIST over a banned-token list. Every
        // `crate::` path in the cut source must resolve inside the verb's
        // own dependency set (db::commit / outbox_format / proposals_review,
        // the doc-link db::areas_rename, wisdom_kind, wisdom_match) — any
        // other path, including the in-repo model layer (librarian::,
        // embedder::, embed_scheme, embed_sweep), fails. The provider-token
        // bans below stay as defense in depth.
        let allowed = [
            "crate::db::commit",
            "crate::db::outbox_format",
            "crate::db::proposals_review",
            "crate::db::areas_rename", // doc link only
            "crate::wisdom_kind",
            "crate::wisdom_match",
        ];
        let crate_paths = |src: &str| -> Vec<String> {
            let bytes = src.as_bytes();
            let mut out = Vec::new();
            let mut i = 0;
            while let Some(pos) = src[i..].find("crate::") {
                let start = i + pos;
                let mut end = start + "crate::".len();
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric()
                        || bytes[end] == b'_'
                        || bytes[end] == b':')
                {
                    end += 1;
                }
                out.push(src[start..end].trim_end_matches(':').to_string());
                i = end;
            }
            out
        };
        for (name, src) in [("kind_retag.rs", &verb), ("wisdom_kind.rs", &classify)] {
            for path in crate_paths(src) {
                assert!(
                    allowed.iter().any(|a| path.starts_with(a)),
                    "Q10: verb module {name} references non-allow-listed crate path `{path}`"
                );
            }
        }
        let banned = [
            "reqwest",
            "provider::",
            "api_key",
            "openai",
            "anthropic",
            "chat_completion",
            "ModelClient",
            "gate_model_key",
            "embed_client",
            // F4 minimum extension: the in-repo model layer, bare-path form
            // (crate::-prefixed forms are already caught by the allow-list).
            "librarian::",
            "embedder::",
            "embed_scheme",
            "embed_sweep",
        ];
        for token in banned {
            for (name, src) in [("kind_retag.rs", &verb), ("wisdom_kind.rs", &classify)] {
                assert!(
                    !src.contains(token),
                    "Q10: verb module {name} references provider surface `{token}`"
                );
            }
        }
    }

    #[test]
    fn dedupe_preserves_first_occurrence_order() {
        let ids: Vec<String> = ["b", "a", "b", "c", "a"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(dedupe_preserving_order(&ids), vec!["b", "a", "c"]);
    }

    #[test]
    fn cap_refusal_counts_distinct_ids_only() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        let sixty: Vec<String> = (0..60).map(|_| "same-id".to_string()).collect();
        // 60 flags / 1 distinct id: dedupe precedes the cap, so this must
        // NOT be a cap refusal (it's a classify NotFound instead — the
        // schema-less connection answers after the door checks).
        let err = kind_retag(&conn, &sixty, &KindTarget::Set("rule".into()), false)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(
            !err.contains("at most"),
            "deduped 1 distinct id must not trip the cap: {err}"
        );
        let fifty_one: Vec<String> = (0..51).map(|i| format!("id{i}")).collect();
        let err = kind_retag(&conn, &fifty_one, &KindTarget::Set("rule".into()), false)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("at most 50"),
            "51 distinct ids trip the cap: {err}"
        );
    }

    /// Task 6 RED (spec §4 Task 6): the kind-retag snapshot emitter must
    /// carry the rows' engine-written okf v0.3 values. RED on main.
    #[test]
    fn kind_retag_okf_v03_snapshot_carries_engine_written() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embedding,
                stale_after_raw, okf_extra
             ) VALUES ('kept', 'ent-1', 'kept', 'kept', '[]', 'inferred',
                       'librarian_inferred', NULL, NULL, 100, 100, NULL, 0,
                       NULL, NULL, NULL, '2027-06-01', '{\"k\":4}')",
            [],
        )
        .unwrap();
        let report = kind_retag(
            &conn,
            &["kept".to_string()],
            &KindTarget::Set("rule".into()),
            true,
        )
        .unwrap();
        assert_eq!(
            report.written,
            vec!["kept".to_string()],
            "the retagged row emits an Update"
        );
        let raw: String = conn
            .query_row(
                "SELECT payload FROM llm_wiki_outbox
                 WHERE table_name = 'entries' AND record_id = 'kept'
                   AND operation = 'UPDATE'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let payload: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            payload["stale_after_raw"],
            serde_json::json!("2027-06-01"),
            "retag snapshot must carry engine-written stale_after_raw: {payload}"
        );
        assert_eq!(
            payload["okf_extra"],
            serde_json::json!(r#"{"k":4}"#),
            "retag snapshot must carry engine-written okf_extra: {payload}"
        );
    }

    /// F2 (ladder c2): an empty id list is an explicit refusal — never a
    /// silent zero-row "success". Both the dry-run and execute arms go
    /// through the same door check before any DB read.
    #[test]
    fn empty_id_list_refused() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        for execute in [false, true] {
            let err = kind_retag(&conn, &[], &KindTarget::Set("rule".into()), execute)
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("at least 1 id"),
                "empty list refuses (execute={execute}): {err}"
            );
        }
    }

    /// F5 (Fable T4): the all-or-nothing refusal is a TYPED error carrying
    /// the IN-TRANSACTION classification — a downcast yields the exact
    /// captured per-id facts, not a post-rollback re-classify (which a
    /// concurrent writer could make differ). Minimum simulation: the
    /// payload's refused list names the refused id with its reason even
    /// though a second classify at render time could in principle say
    /// something else.
    #[test]
    fn all_or_nothing_refusal_downcast_carries_in_tx_classification() {
        let conn = crate::db::connection::open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embedding
             ) VALUES ('kept', 'ent-1', 'kept', 'kept', '[]', 'inferred',
                       'librarian_inferred', NULL, NULL, 100, 100, NULL, 0,
                       NULL, NULL, NULL)",
            [],
        )
        .unwrap();
        let err = kind_retag(
            &conn,
            &["kept".to_string(), "absent-id".to_string()],
            &KindTarget::Set("rule".into()),
            true,
        )
        .unwrap_err();
        // Grep-compat: the error TEXT still carries "all-or-nothing".
        let text = format!("{err:#}");
        assert!(text.contains("all-or-nothing"), "grep-compat text: {text}");
        let refusal = err
            .downcast_ref::<KindSetAllRefused>()
            .expect("refusal must downcast to KindSetAllRefused");
        assert!(!refusal.report.executed, "nothing written");
        assert_eq!(
            refusal.report.refused,
            vec![("absent-id".to_string(), "not-found".to_string())],
            "payload carries the exact IN-TX refusal facts"
        );
        assert_eq!(refusal.report.written, vec!["kept".to_string()]);
    }
}
