//! Quote-text re-anchoring for dead evidence hashes (`ct evidence re-anchor`).
//!
//! Root cause this repairs: `compute_chunk_hash` binds an anchor to chunk
//! text + doc path + enumeration position, so ANY edit that shifts chunk
//! boundaries orphans a previously-live hash even when the quoted text still
//! survives verbatim inside a current chunk. The nightly reconcile would then
//! soft-delete the entry — the correct last resort, but wasteful when the
//! quote is recoverable.
//!
//! For every dead `content_hash` in a live evidence row, this pass matches
//! the item's `quote` against the CURRENT chunks (spec §3, adjudicated
//! 2026-11-10 #2: NORMALIZED PREFIX matching, not verbatim — the librarian
//! quotes the ENTIRE old chunk, median ~1.2k chars, and after a re-split no
//! current chunk contains the full quote, so verbatim scores 0 BY
//! CONSTRUCTION; measured fallback: a normalized 60-char prefix matches 32/40
//! sampled doomed entries). Both sides are normalized (lowercase, whitespace/
//! punctuation runs collapsed to single spaces), then:
//!
//! - the quote's ≥60-char normalized PREFIX matches exactly ONE chunk →
//!   re-anchor: rewrite the item's `content_hash` (recomputed via
//!   [`compute_chunk_hash`] from the matched chunk — never trusted from the
//!   row), `chunk_id`, `start_line`, `end_line`;
//! - several chunks share the prefix → the quote's last-60-chars normalized
//!   SUFFIX narrows them (prefix+suffix agreement is the strong case); still
//!   several (or the suffix matches none of them) → ambiguous (left flagged;
//!   guessing would fabricate provenance);
//! - zero chunks → unresolved (left flagged; the reconcile owns it);
//! - matched chunk's stored hash ≠ recomputed hash → chunker drift; skip.
//!
//! When EVERY item of an entry resolves (its dead ones re-anchored, its live
//! ones still live), `evidence_has_live_chunk` — the same grounding contract
//! the commit gate and regrade use — agrees, and `unanchored` is cleared.
//!
//! Safety posture (modeled on `evidence_regrade`):
//! - soft-deleted entries are NEVER touched (the 90-day prune owns them);
//! - rows are only ever UPDATED, never deleted — there is no destructive
//!   phase, but it is still a brain write, so the CLI gates on `--yes` and
//!   runs a dry-run summary by default;
//! - apply runs in ONE IMMEDIATE transaction; each target row's
//!   `evidence_json` is re-read under the lock and must equal the snapshot
//!   the matching ran against — any concurrent mutation skips that entry
//!   (swap-race rule; re-run to converge);
//! - no breaker interaction: nothing is deleted, so the shared bulk-deletion
//!   budget is untouched;
//! - flag dispositions inside the transaction are the adjudication classes
//!   (PR #336 T3 Opus review M1/M2, superseding the CodeRabbit tier review):
//!   the `unanchored` flag stays TRUTHFUL (`unanchored == !grounded`, the
//!   invariant every other writer upholds — evidence_repair.rs,
//!   bundle_apply.rs). Adjudication state lives in the separate
//!   `adjudication_hold` column instead:
//!   - ungrounded rows with unresolved items ONLY: hold 0, flag 1 — the
//!     concrete hand-off to `ct evidence regrade`, which purges
//!     `unanchored = 1 AND hold = 0` rows;
//!   - ungrounded rows with ANY ambiguous/hash_mismatch dead item (mixed
//!     classes included — the recoverable item must survive): hold 1, flag 1.
//!     The hold is consulted by regrade's purge scans (step-1 AND the
//!     in-transaction recount) and by the reconcile's keep-rule
//!     (`source_ref_is_still_grounded`), so a held row takes NO destructive
//!     path until a better matcher or Kurt's adjudication disposes of it.
//!
//! Idempotent: a second pass on a converged brain re-examines every live
//! row, reports them as already anchored, and rewrites nothing.

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;

use crate::db::commit::evidence_has_live_chunk;
use crate::db::quote_match::{
    doc_scope_for, load_chunk_index, match_quote_prefix, MatchTier, QuoteMatch,
};

/// Outcome of one `re_anchor` pass.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ReanchorReport {
    /// ALL live evidence rows inspected (the scan is flag-agnostic — the
    /// doom condition is a hash that resolves to no chunk, whatever the
    /// writer-era `unanchored` flag says).
    pub entries_examined: usize,
    /// Live rows whose every hash is already live (grounded, whatever the
    /// writer-era flag said — the scan is flag-agnostic). Counts rows QUEUED
    /// as already-anchored at match time; a race-skip in the apply rolls the
    /// row back out of this counter (same contract as items_reanchored).
    pub entries_already_anchored: usize,
    /// Dead evidence items (hash misses AND no chunk_id fallback) inspected.
    pub items_dead: usize,
    /// Dead items re-anchored to a unique current chunk by quote match.
    pub items_reanchored: usize,
    /// Dead items whose quote matched 2+ distinct chunks — left flagged.
    pub items_ambiguous: usize,
    /// Dead items whose quote matched no current chunk — left flagged.
    pub items_unresolved: usize,
    /// Dead items whose unique match failed the recomputed-hash check.
    pub items_hash_mismatch: usize,
    /// Dead items re-anchored by the tier-2 prefix match: the quote straddles
    /// a chunk seam, and the anchor is the prefix chunk (#410 spec §3.3). A
    /// subset of `items_reanchored`, rolled back the same way on a race-skip.
    pub items_straddle_rescued: usize,
    /// The straddle rescues as `(entry_id, item_index)`.
    pub items_straddle_detail: Vec<(String, usize)>,
    /// Entries that went from ungrounded to grounded — flag cleared.
    pub entries_regrounded: usize,
    /// Entries that remain ungrounded after the pass.
    pub entries_still_unanchored: usize,
    /// Entries skipped because the row mutated between matching and apply.
    pub entries_race_skipped: usize,
    /// Rows the apply queued for `unanchored` 0→1 (the regrade hand-off).
    /// Match-time preview of the risky writes (PR #336 T3 m5); the dry run
    /// prints these without applying.
    pub flag_handoffs_planned: usize,
    /// Rows the apply queued for `unanchored` 1→0 (stale-flag clears).
    pub flag_clears_planned: usize,
    /// Rows the apply queued for `adjudication_hold` 0→1 (ambiguous /
    /// hash_mismatch classes — NO destructive path until adjudicated).
    pub hold_sets_planned: usize,
    /// Rows the apply queued for `adjudication_hold` 1→0 (grounded or
    /// resolved rows leaving the hold).
    pub hold_clears_planned: usize,
    /// Path of the pre-write `VACUUM INTO` snapshot taken on the apply path
    /// (spec §4: before the FIRST write, flag clears included). `None` on
    /// dry runs, in-memory tests, and converged brains (no write, no
    /// snapshot).
    pub backup_path: Option<String>,
    /// Items left flagged, as `(entry_id, kind, item_index)` where kind is
    /// `"ambiguous"`, `"unresolved"`, or `"hash_mismatch"` — printed by the
    /// CLI so an operator can name the adjudication queue (spec §5).
    pub items_flagged_detail: Vec<(String, &'static str, usize)>,
}

/// One entry queued from the match phase for the apply transaction.
struct Candidate {
    entry_id: String,
    /// Matching-time evidence_json; the apply re-reads the row under the lock
    /// and requires equality (swap-race rule).
    snapshot_json: String,
    new_json: String,
    would_ground: bool,
    /// The row already grounded BEFORE this pass (its counters roll back
    /// differently on a race-skip).
    grounded: bool,
    /// True when the pass saw any ambiguous/hash_mismatch dead item — the
    /// hold disposition the apply writes if the row stays ungrounded.
    has_hold: bool,
    /// The row's `adjudication_hold` column at queue time (hold-counter
    /// rollback on a race-skip keys on it).
    held: i64,
    /// The row's `unanchored` flag column at queue time (flag-counter
    /// rollback on a race-skip keys on it — T4 delta-3 m1, same fix shape
    /// as the hold column above: the preview counters must be undoable by
    /// the EXACT key they were counted into).
    unanchored_flag: i64,
    /// Items this pass rewrote — rolled back if the row is race-skipped, so
    /// `items_reanchored` counts only WRITTEN re-anchors.
    items_reanchored: usize,
    /// Straddle rescues this pass queued for the row — rolled back with
    /// `items_reanchored` on a race-skip.
    items_straddle: usize,
}

/// Count one row's predicted FLAG write (T4 delta-3 m1), keyed on the row's
/// `unanchored` column at queue time — `grounds == true` previews a 1→0
/// clear when the row was flagged; `grounds == false` previews a 0→1
/// regrade hand-off when the row was NOT yet flagged. The race-skip undo
/// (see [`undo_flag_prediction`]) decrements against the same key, so the
/// counter always reads like the WRITTEN flag flips.
fn count_flag_prediction(report: &mut ReanchorReport, grounds: bool, flag: i64) {
    if grounds {
        if flag != 0 {
            report.flag_clears_planned += 1;
        }
    } else if flag == 0 {
        report.flag_handoffs_planned += 1;
    }
}

/// Undo one row's predicted FLAG counting on a race-skip — a skipped row
/// writes nothing, so its previewed flag flips roll back out.
fn undo_flag_prediction(report: &mut ReanchorReport, grounds: bool, flag: i64) {
    if grounds {
        if flag != 0 {
            report.flag_clears_planned = report.flag_clears_planned.saturating_sub(1);
        }
    } else if flag == 0 {
        report.flag_handoffs_planned = report.flag_handoffs_planned.saturating_sub(1);
    }
}

/// Count one row's hold disposition by the governing grounding verdict
/// (T4 delta-2 m2): grounded rows leave any hold (`1→0`); ungrounded rows
/// with an ambiguous/hash_mismatch item enter the hold (`0→1`); ungrounded
/// rows without one leave it (`1→0`). Shared by the queue-time prediction
/// and the under-lock reconciliation.
fn count_hold_disposition(report: &mut ReanchorReport, grounds: bool, has_hold: bool, held: i64) {
    if grounds {
        if held != 0 {
            report.hold_clears_planned += 1;
        }
    } else if has_hold {
        if held == 0 {
            report.hold_sets_planned += 1;
        }
    } else if held != 0 {
        report.hold_clears_planned += 1;
    }
}

/// Undo one row's PREDICTED hold counting on a race-skip — a skipped row
/// writes nothing (T4 delta-2 m2). Byte-for-byte the inverse of
/// [`count_hold_disposition`], saturating so a double-undo can never wrap.
fn undo_hold_prediction(report: &mut ReanchorReport, grounds: bool, has_hold: bool, held: i64) {
    if grounds {
        if held != 0 {
            report.hold_clears_planned = report.hold_clears_planned.saturating_sub(1);
        }
    } else if has_hold {
        if held == 0 {
            report.hold_sets_planned = report.hold_sets_planned.saturating_sub(1);
        }
    } else if held != 0 {
        report.hold_clears_planned = report.hold_clears_planned.saturating_sub(1);
    }
}

/// Match (and optionally apply) quote-text re-anchors for the live unanchored
/// stock. `apply = false` is the dry-run: identical matching, zero writes.
///
/// See the module docs for the full contract. Idempotent.
pub fn re_anchor(
    conn: &Connection,
    apply: bool,
    db_path: Option<&std::path::Path>,
) -> Result<ReanchorReport> {
    let mut report = ReanchorReport::default();

    // 1. ALL live evidence rows — the doom condition is a hash that resolves
    //    to no chunk, not the writer-era `unanchored` flag (the live brain's
    //    flag stock was empty; gating the SCAN on it would repair nothing).
    //    The flag value travels along only to decide whether a grounded row
    //    needs its stale flag cleared (sonnet delta review: pushing every
    //    grounded row into the write set made `--yes` snapshot and no-op-write
    //    on every run, and the snapshots were never pruned).
    let mut stmt = conn.prepare(
        "SELECT le.entry_id, le.evidence_json, le.unanchored,
                COALESCE(le.adjudication_hold, 0)
           FROM librarian_evidence le
           JOIN llm_wiki_entries e ON e.id = le.entry_id
          WHERE e.deleted_at IS NULL",
    )?;
    let live_rows: Vec<(String, String, i64, i64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    report.entries_examined = live_rows.len();

    // 2. Match phase (read-only): per dead item, quote-match current chunks.
    //    Each candidate carries its matching-time snapshot json so the apply
    //    transaction can re-verify the row under the lock (swap-race rule).
    //    The normalized-text chunk index is built once for the whole pass.
    let chunk_index = load_chunk_index(conn)?;
    let mut candidates: Vec<Candidate> = Vec::new();
    // Adjudication writes inside the apply transaction, as `(entry_id,
    // snapshot_json, desired_flag, desired_hold, held, flag_at_queue,
    // counted_already_anchored)` where `held` and `flag_at_queue` snapshot
    // the row's CURRENT columns at queue time. Only rows whose CURRENT state
    // differs from the desired state are queued (sonnet delta review: no-op
    // writes make every converged `--yes` run snapshot). The transaction
    // recomputes grounding under the lock before writing:
    //
    // - the FLAG stays TRUTHFUL: `unanchored == !grounded` — the invariant
    //   every other writer upholds (evidence_repair.rs, bundle_apply.rs;
    //   PR #336 T3 Opus review M1). Grounded rows: desired 0. Ungrounded
    //   rows: desired 1, whatever the adjudication class — including the
    //   ambiguous classes, whose protection must NOT come from lying in the
    //   flag (that exposed them on pre-V20 brains and broke the invariant).
    // - the HOLD carries the adjudication disposition instead (T3 M1/M2):
    //   any ambiguous/hash_mismatch dead item → hold 1 (mixed unresolved +
    //   ambiguous rows HOLD — the recoverable item must survive); unresolved
    //   only → hold 0, the concrete regrade hand-off. regrade's purge scans
    //   and the reconcile's keep-rule both consult the hold, so a held row takes
    //   NO destructive path until adjudicated.
    let mut adjudication_writes: Vec<(String, String, i64, i64, i64, i64, bool)> = Vec::new();
    for (entry_id, evidence_json, unanchored_flag, held) in live_rows {
        let Ok(mut value) = serde_json::from_str::<Value>(&evidence_json) else {
            continue;
        };
        // #410 spec §3.2/§3.4 (owner ruling 2026-12-12): the hash EXISTS
        // probes stay global; only the quote match below is confined to the
        // row's own document set for linked rows (Global keeps today's
        // unconfined match for unlinked blobs).
        let scope = doc_scope_for(conn, &value)?;
        let Some(evidence) = value.get_mut("evidence").and_then(|v| v.as_array_mut()) else {
            continue;
        };
        // The shared grounding contract only needs ONE live item — so a
        // grounded entry can still carry dead items whose quote survives.
        // Those are repaired TOO (spec §3: recovery is per ITEM; a live
        // sibling must not orphan recoverable provenance), and only a fully
        // resolved entry has its `unanchored` flag semantics touched.
        let grounded = evidence_has_live_chunk(conn, &evidence_json)?;

        let mut changed = false;
        let mut items_reanchored = 0usize;
        let mut items_straddle = 0usize;
        // True when at least one DEAD item is ambiguous or hash_mismatch —
        // the recoverable-later / adjudication classes. Takes PRECEDENCE for
        // the row's disposition: a mixed row (unresolved + ambiguous) HOLDS,
        // because the ambiguous item must survive until adjudication even
        // though its unresolved sibling is genuinely gone (T3 Opus M2).
        // (Unresolved-only rows have has_hold == false: hold 0, the regrade
        // hand-off.)
        let mut has_hold = false;
        for (item_idx, item) in evidence.iter_mut().enumerate() {
            let hash = item
                .get("content_hash")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let chunk_id = item.get("chunk_id").and_then(|v| v.as_i64());
            // Item is live if hash resolves, or (hash-less) chunk_id resolves.
            if let Some(h) = hash {
                let live: bool = conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM chunks WHERE content_hash = ?1)",
                    [h],
                    |r| r.get(0),
                )?;
                if live {
                    continue;
                }
            } else if let Some(cid) = chunk_id {
                let live: bool = conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM chunks WHERE id = ?1)",
                    [cid],
                    |r| r.get(0),
                )?;
                if live {
                    continue;
                }
            } else {
                // No anchor of either kind: unresolvable item.
                report.items_unresolved += 1;
                report
                    .items_flagged_detail
                    .push((entry_id.clone(), "unresolved", item_idx));
                continue;
            }

            report.items_dead += 1;
            let quote = item
                .get("quote")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if quote.is_empty() {
                report.items_unresolved += 1;
                report
                    .items_flagged_detail
                    .push((entry_id.clone(), "unresolved", item_idx));
                continue;
            }
            match match_quote_prefix(conn, &chunk_index, quote, &scope)? {
                QuoteMatch::None => {
                    report.items_unresolved += 1;
                    report
                        .items_flagged_detail
                        .push((entry_id.clone(), "unresolved", item_idx));
                }
                QuoteMatch::Ambiguous => {
                    report.items_ambiguous += 1;
                    has_hold = true;
                    report
                        .items_flagged_detail
                        .push((entry_id.clone(), "ambiguous", item_idx));
                }
                QuoteMatch::HashMismatch => {
                    report.items_hash_mismatch += 1;
                    has_hold = true;
                    // Drift is the case a person most needs to look at — name
                    // it in the adjudication queue too (Opus tier review).
                    report
                        .items_flagged_detail
                        .push((entry_id.clone(), "hash_mismatch", item_idx));
                }
                QuoteMatch::One(chunk) => {
                    item["chunk_id"] = Value::from(chunk.chunk_id);
                    item["content_hash"] = Value::from(chunk.content_hash.clone());
                    item["start_line"] = Value::from(chunk.start_line);
                    item["end_line"] = Value::from(chunk.end_line);
                    report.items_reanchored += 1;
                    items_reanchored += 1;
                    changed = true;
                    if chunk.tier == MatchTier::Prefix {
                        report.items_straddle_rescued += 1;
                        report
                            .items_straddle_detail
                            .push((entry_id.clone(), item_idx));
                        items_straddle += 1;
                    }
                }
            }
        }

        // Preserve the other top-level keys (proposal_id etc.). Grounding is
        // re-evaluated against the REWRITTEN json via the shared contract.
        let new_json = serde_json::to_string(&value)?;
        let would_ground = if changed {
            evidence_has_live_chunk(conn, &new_json)?
        } else {
            grounded
        };
        if !changed {
            if grounded {
                report.entries_already_anchored += 1;
                // Queue a write ONLY when state actually differs — a grounded
                // row at flag 0 / hold 0 must stay out of the write set, or
                // every converged `--yes` run would snapshot a no-op pass.
                if unanchored_flag != 0 {
                    report.flag_clears_planned += 1;
                }
                if held != 0 {
                    report.hold_clears_planned += 1;
                }
                if unanchored_flag != 0 || held != 0 {
                    adjudication_writes.push((
                        entry_id,
                        evidence_json,
                        0,
                        0,
                        held,
                        unanchored_flag,
                        true,
                    ));
                }
            } else {
                // Ungrounded: flag 1 (truthful — the invariant writers), and
                // hold per the adjudication class: any ambiguous/hash_mismatch
                // dead item holds the row (no destructive path until
                // adjudicated); unresolved-only rows stay hold 0 — the
                // concrete regrade hand-off (regrade purges
                // `unanchored = 1 AND hold = 0`).
                report.entries_still_unanchored += 1;
                let desired_hold: i64 = if has_hold { 1 } else { 0 };
                if unanchored_flag == 0 {
                    report.flag_handoffs_planned += 1;
                }
                if desired_hold == 1 && held == 0 {
                    report.hold_sets_planned += 1;
                }
                // T4 delta m4: a HELD row that came back unresolved-only
                // (hold clears, flag hand-off) was counted into NEITHER hold
                // counter at the old queue site — the dry run undercounted
                // the clear. Count it explicitly.
                if desired_hold == 0 && held != 0 {
                    report.hold_clears_planned += 1;
                }
                if unanchored_flag != 1 || held != desired_hold {
                    adjudication_writes.push((
                        entry_id,
                        evidence_json,
                        1,
                        desired_hold,
                        held,
                        unanchored_flag,
                        false,
                    ));
                }
            }
            continue;
        }
        if grounded {
            // Already grounded; this pass only improved item provenance.
            report.entries_already_anchored += 1;
        } else if would_ground {
            report.entries_regrounded += 1;
        } else {
            report.entries_still_unanchored += 1;
        }
        // T4 delta-2 m2: candidates write the hold column too — count the
        // PREDICTED hold disposition now, on the same grounds prediction the
        // apply reconciles against (see the grounds_now block below).
        // T4 delta-3 m1: the FLAG counters get the same treatment — the
        // candidate carries its flag column, so queue-time counting and every
        // race-skip/reconciliation undo key on the identical column values.
        count_hold_disposition(&mut report, would_ground, has_hold, held);
        count_flag_prediction(&mut report, would_ground, unanchored_flag);
        candidates.push(Candidate {
            entry_id,
            snapshot_json: evidence_json,
            new_json,
            would_ground,
            grounded,
            has_hold,
            held,
            unanchored_flag,
            items_reanchored,
            items_straddle,
        });
    }

    if !apply {
        return Ok(report);
    }
    let has_writes = !candidates.is_empty() || !adjudication_writes.is_empty();
    if !has_writes {
        // Converged brain: nothing to write, nothing to snapshot.
        return Ok(report);
    }

    // 3. Apply phase: §4 hard gate FIRST — the crash-consistent snapshot
    //    lands before the FIRST write, flag writes included; a backup
    //    failure aborts with zero rows touched.
    if let Some(p) = db_path {
        report.backup_path = Some(backup_before_apply(conn, p)?.to_string_lossy().into_owned());
    }
    //    ONE IMMEDIATE transaction; each target row is re-read under the lock
    //    and must equal the matching-time snapshot (swap-race rule).
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    // Adjudication dispositions: the FLAG is recomputed under the lock (a
    // row that became grounded since the match always lands at 0 — truthful
    // flag, T3 M1); the HOLD follows the same grounding: a grounded row never
    // stays held (nothing left to adjudicate). A race-skip rolls the row out
    // of the match-time counter it was counted into (T3 m3 — the flag-writes
    // loop previously left it counted).
    for (
        entry_id,
        snapshot_json,
        desired_flag,
        desired_hold,
        held,
        flag_at_queue,
        counted_already,
    ) in &adjudication_writes
    {
        let current: Option<String> = tx
            .query_row(
                "SELECT evidence_json FROM librarian_evidence WHERE entry_id = ?1",
                [entry_id],
                |r| r.get(0),
            )
            .optional()?;
        if current.as_deref() == Some(snapshot_json.as_str()) {
            let grounds = evidence_has_live_chunk(&tx, snapshot_json)?;
            let flag: i64 = if grounds { 0 } else { *desired_flag };
            let hold: i64 = if grounds { 0 } else { *desired_hold };
            tx.execute(
                "UPDATE librarian_evidence
                    SET unanchored = ?2, adjudication_hold = ?3
                  WHERE entry_id = ?1",
                rusqlite::params![entry_id, flag, hold],
            )?;
        } else {
            report.entries_race_skipped += 1;
            // Roll this row out of EXACTLY the counters it was counted into
            // at queue time (T4 M2: the queue-time increments key on the
            // row's flag column for the flag counters and on `held` for the
            // hold counters — mirror both, or saturating_sub silently hides
            // a wrong-key decrement and corrupts the aggregate).
            if *counted_already {
                report.entries_already_anchored = report.entries_already_anchored.saturating_sub(1);
                if *flag_at_queue != 0 {
                    report.flag_clears_planned = report.flag_clears_planned.saturating_sub(1);
                }
                if *held != 0 {
                    report.hold_clears_planned = report.hold_clears_planned.saturating_sub(1);
                }
            } else {
                report.entries_still_unanchored = report.entries_still_unanchored.saturating_sub(1);
                if *flag_at_queue == 0 {
                    report.flag_handoffs_planned = report.flag_handoffs_planned.saturating_sub(1);
                }
                if *desired_hold == 1 && *held == 0 {
                    report.hold_sets_planned = report.hold_sets_planned.saturating_sub(1);
                }
                if *desired_hold == 0 && *held != 0 {
                    report.hold_clears_planned = report.hold_clears_planned.saturating_sub(1);
                }
            }
        }
    }
    for cand in &candidates {
        let entry_id = &cand.entry_id;
        let snapshot_json = &cand.snapshot_json;
        let new_json = &cand.new_json;
        let would_ground = &cand.would_ground;
        let grounded = &cand.grounded;
        let current: Option<String> = tx
            .query_row(
                "SELECT evidence_json FROM librarian_evidence WHERE entry_id = ?1",
                [entry_id],
                |r| r.get(0),
            )
            .optional()?;
        match current {
            Some(cur) if &cur == snapshot_json => {
                // In-transaction chunk re-check (sonnet delta): a re-ingest
                // between matching and apply must not leave a REWRITTEN
                // anchor pointed at a chunk that no longer exists. Only
                // hashes this pass CHANGED are verified — unresolved items
                // legitimately keep their (dead) hashes.
                let Ok(old_value) = serde_json::from_str::<Value>(snapshot_json) else {
                    report.entries_race_skipped += 1;
                    continue;
                };
                let Ok(live_value) = serde_json::from_str::<Value>(new_json) else {
                    report.entries_race_skipped += 1;
                    continue;
                };
                let mut chunk_gone = false;
                if let (Some(old_items), Some(new_items)) = (
                    old_value.get("evidence").and_then(|v| v.as_array()),
                    live_value.get("evidence").and_then(|v| v.as_array()),
                ) {
                    for (old_i, new_i) in old_items.iter().zip(new_items.iter()) {
                        let old_h = old_i.get("content_hash").and_then(|v| v.as_str());
                        let new_h = new_i.get("content_hash").and_then(|v| v.as_str());
                        if old_h == new_h {
                            continue;
                        }
                        if let Some(h) = new_h.filter(|s| !s.is_empty()) {
                            let live: bool = tx.query_row(
                                "SELECT EXISTS(SELECT 1 FROM chunks WHERE content_hash = ?1)",
                                [h],
                                |r| r.get(0),
                            )?;
                            if !live {
                                chunk_gone = true;
                                break;
                            }
                        }
                    }
                }
                if chunk_gone {
                    report.entries_race_skipped += 1;
                    // items_reanchored counted at match time — roll back this
                    // row's rewrites so the counter says WRITTEN (Fable tier).
                    report.items_reanchored = report
                        .items_reanchored
                        .saturating_sub(cand.items_reanchored);
                    report.items_straddle_rescued = report
                        .items_straddle_rescued
                        .saturating_sub(cand.items_straddle);
                    report
                        .items_straddle_detail
                        .retain(|(id, _)| id != &cand.entry_id);
                    // Undo the PREDICTED hold + flag counting queued for
                    // this row (T4 delta-2 m2 / delta-3 m1): a race-skip
                    // writes nothing.
                    undo_hold_prediction(&mut report, *would_ground, cand.has_hold, cand.held);
                    undo_flag_prediction(&mut report, *would_ground, cand.unanchored_flag);
                    if !grounded && *would_ground {
                        report.entries_regrounded = report.entries_regrounded.saturating_sub(1);
                        report.entries_still_unanchored += 1;
                    }
                    continue;
                }
                // T3 m2: the flag is recomputed from the LIVE chunk state
                // under the lock — the match-time `would_ground` can be stale
                // if a re-ingest between matching and apply killed the
                // originally-live item that grounded the row. (The chunk_gone
                // scan above still guards the rewritten anchors specifically;
                // this call additionally catches a killed ORIGINAL anchor.)
                let grounds_now = evidence_has_live_chunk(&tx, new_json)?;
                let unanchored = if grounds_now { 0 } else { 1 };
                let hold: i64 = if grounds_now {
                    0
                } else {
                    if cand.has_hold {
                        1
                    } else {
                        0
                    }
                };
                // Reconcile the counters when the under-lock verdict differs
                // from the match-time preview (m2): the pass is re-counted by
                // its WRITTEN outcome, not its predicted one.
                if grounds_now != *would_ground {
                    if *grounded && !grounds_now {
                        report.entries_already_anchored =
                            report.entries_already_anchored.saturating_sub(1);
                        report.entries_still_unanchored += 1;
                    } else if !*grounded && grounds_now {
                        report.entries_regrounded += 1;
                        report.entries_still_unanchored =
                            report.entries_still_unanchored.saturating_sub(1);
                    } else {
                        // !grounded && would_ground, now !grounds_now
                        report.entries_regrounded = report.entries_regrounded.saturating_sub(1);
                        report.entries_still_unanchored += 1;
                    }
                    // Hold + flag counter reconciliation (T4 delta-2 m2 /
                    // delta-3 m1): undo the would_ground-based counting and
                    // recount by the ACTUAL under-lock grounding — the pass
                    // is re-counted by its WRITTEN outcome, not its
                    // predicted one.
                    undo_hold_prediction(&mut report, *would_ground, cand.has_hold, cand.held);
                    undo_flag_prediction(&mut report, *would_ground, cand.unanchored_flag);
                    count_hold_disposition(&mut report, grounds_now, cand.has_hold, cand.held);
                    count_flag_prediction(&mut report, grounds_now, cand.unanchored_flag);
                }
                tx.execute(
                    "UPDATE librarian_evidence
                        SET evidence_json = ?2, unanchored = ?3, adjudication_hold = ?4
                      WHERE entry_id = ?1",
                    rusqlite::params![entry_id, new_json, unanchored, hold],
                )?;
            }
            _ => {
                report.entries_race_skipped += 1;
                // items_reanchored counted at match time — roll back this
                // row's rewrites so the counter says WRITTEN (Fable tier).
                report.items_reanchored = report
                    .items_reanchored
                    .saturating_sub(cand.items_reanchored);
                report.items_straddle_rescued = report
                    .items_straddle_rescued
                    .saturating_sub(cand.items_straddle);
                report
                    .items_straddle_detail
                    .retain(|(id, _)| id != &cand.entry_id);
                // Undo the PREDICTED hold + flag counting (T4 delta-2 m2 /
                // delta-3 m1) — a race-skip writes nothing.
                undo_hold_prediction(&mut report, *would_ground, cand.has_hold, cand.held);
                undo_flag_prediction(&mut report, *would_ground, cand.unanchored_flag);
                // Grounded rows stay factually grounded on a race-skip — only
                // the was-ungrounded-now-grounded counters roll back.
                if !grounded && *would_ground {
                    report.entries_regrounded = report.entries_regrounded.saturating_sub(1);
                    report.entries_still_unanchored += 1;
                }
            }
        }
    }
    tx.commit()?;
    Ok(report)
}

/// Crash-consistent pre-write snapshot (spec §4, adjudicated 2026-11-10:
/// backup KEPT even though the pass is UPDATE-only — a mass brain write takes
/// a `VACUUM INTO` snapshot first). Called on the apply path only, BEFORE the
/// first UPDATE; a failure here aborts the apply with zero rows touched.
/// Returns the backup path.
pub fn backup_before_apply(
    conn: &Connection,
    db_path: &std::path::Path,
) -> Result<std::path::PathBuf> {
    let dir = db_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let stem = db_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("brain.db");
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis();
    let backup = dir.join(format!("{stem}.bak-pre-reanchor-{ts}"));
    conn.execute("VACUUM INTO ?1", [backup.to_string_lossy().as_ref()])?;
    Ok(backup)
}

// ---------------------------------------------------------------------------
// Tests — in-memory SQLite ONLY (never ~/.brain/brain.db or the live vault).
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::chunk_hash::compute_chunk_hash;
    use crate::db::connection::open_in_memory;
    use crate::db::quote_match::normalize_for_match;
    use rusqlite::params;

    const DOC_PATH: &str = "/v/notes.md";

    /// Seed one document + one chunk whose content_hash is computed with the
    /// REAL `compute_chunk_hash` (text || path || position), matching the
    /// stored corpus contract.
    fn seed_chunk(conn: &Connection, text: &str, position: usize, stored_hash: &str) -> i64 {
        // documents.path is UNIQUE — reuse the doc across chunks.
        conn.execute(
            "INSERT OR IGNORE INTO documents (path, hash, tier, status)
             VALUES (?1, 'h', 'user_doc', 'indexed')",
            [DOC_PATH],
        )
        .unwrap();
        let doc_id: i64 = conn
            .query_row(
                "SELECT id FROM documents WHERE path = ?1",
                [DOC_PATH],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line,
                                 entity_id, content_hash)
             VALUES (?1, ?2, ?3, 1, 99, 'ent', ?4)",
            params![doc_id, text, position as i64, stored_hash],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    /// Seed one live librarian fact + evidence row with the given evidence
    /// json (its `proposal_id` key must be present).
    fn seed_row(
        conn: &Connection,
        entry_id: &str,
        evidence_json: &str,
        deleted_at: Option<i64>,
        unanchored: i64,
    ) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence,
                 source_type, source_ref, created_at, updated_at, deleted_at)
             VALUES (?1, 'ent', 't', 'b', '[]', 'inferred', 'librarian_inferred',
                     NULL, 1, 1, ?2)",
            params![entry_id, deleted_at],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO librarian_evidence (entry_id, proposal_id, evidence_json,
                 unanchored, created_at)
             VALUES (?1, 'prop_x', ?2, ?3, 1)",
            params![entry_id, evidence_json, unanchored],
        )
        .unwrap();
    }

    /// Convenience wrapper: flagged row (writer-era `unanchored = 1`).
    fn seed_flagged(
        conn: &Connection,
        entry_id: &str,
        evidence_json: &str,
        deleted_at: Option<i64>,
    ) {
        seed_row(conn, entry_id, evidence_json, deleted_at, 1);
    }

    fn dead_item(dead_hash: &str, quote: &str) -> String {
        format!(
            r#"{{"chunk_id":999,"content_hash":"{dead_hash}","start_line":10,"end_line":20,"quote":"{quote}"}}"#
        )
    }

    fn stored_json(conn: &Connection, entry_id: &str) -> String {
        conn.query_row(
            "SELECT evidence_json FROM librarian_evidence WHERE entry_id = ?1",
            [entry_id],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn stored_unanchored(conn: &Connection, entry_id: &str) -> i64 {
        conn.query_row(
            "SELECT unanchored FROM librarian_evidence WHERE entry_id = ?1",
            [entry_id],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn stored_hold(conn: &Connection, entry_id: &str) -> i64 {
        conn.query_row(
            "SELECT COALESCE(adjudication_hold, 0) FROM librarian_evidence WHERE entry_id = ?1",
            [entry_id],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn reanchors_dead_hash_to_unique_quote_match_and_clears_flag() {
        let conn = open_in_memory().unwrap();
        let new_text = "intro line\nthe decisive quote here\ntrailing text";
        let pos = 2usize;
        let live_hash = compute_chunk_hash(new_text, DOC_PATH, pos);
        let chunk_id = seed_chunk(&conn, new_text, pos, &live_hash);
        seed_flagged(
            &conn,
            "fact_recoverable",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_a"}}"#,
                dead_item(
                    "dead0000000000000000000000000000000000000000000000000000000000",
                    "the decisive quote here"
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.entries_examined, 1);
        assert_eq!(report.items_dead, 1);
        assert_eq!(report.items_reanchored, 1);
        assert_eq!(report.entries_regrounded, 1);
        assert_eq!(report.entries_still_unanchored, 0);

        // The row now carries the LIVE hash + chunk_id + chunk line bounds.
        let json = stored_json(&conn, "fact_recoverable");
        let v: Value = serde_json::from_str(&json).unwrap();
        let item = &v["evidence"][0];
        assert_eq!(item["content_hash"], Value::from(live_hash.as_str()));
        assert_eq!(item["chunk_id"], Value::from(chunk_id));
        assert_eq!(item["start_line"], Value::from(1));
        assert_eq!(item["end_line"], Value::from(99));
        // proposal_id survived the rewrite.
        assert_eq!(item["quote"], Value::from("the decisive quote here"));
        assert_eq!(v["proposal_id"], Value::from("prop_a"));
        assert_eq!(stored_unanchored(&conn, "fact_recoverable"), 0);
        // The shared grounding contract agrees.
        assert!(evidence_has_live_chunk(&conn, &json).unwrap());

        // Idempotent: a converged brain is a no-op (the row is re-examined —
        // the scan covers ALL live rows — but grounds, so nothing is rewritten).
        let second = re_anchor(&conn, true, None).unwrap();
        assert_eq!(second.entries_examined, 1);
        assert_eq!(second.entries_already_anchored, 1);
        assert_eq!(second.items_reanchored, 0);
    }

    #[test]
    fn unflagged_row_with_dead_hash_is_still_reanchored() {
        // The live brain's stock: `unanchored = 0` everywhere, doom carried
        // purely by dead hashes. The scan must NOT gate on the flag.
        let conn = open_in_memory().unwrap();
        let new_text = "plain body holds the target quote inside";
        let live_hash = compute_chunk_hash(new_text, DOC_PATH, 0);
        seed_chunk(&conn, new_text, 0, &live_hash);
        seed_row(
            &conn,
            "fact_unflagged",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_i"}}"#,
                dead_item(
                    "dead8888888888888888888888888888888888888888888888888888888888",
                    "holds the target quote"
                )
            ),
            None,
            0, // NOT flagged — the live-brain condition
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.entries_examined, 1);
        assert_eq!(report.items_dead, 1);
        assert_eq!(report.items_reanchored, 1);
        assert_eq!(report.entries_regrounded, 1);
        let json = stored_json(&conn, "fact_unflagged");
        assert!(json.contains(&live_hash));
        assert!(evidence_has_live_chunk(&conn, &json).unwrap());
    }

    #[test]
    fn dry_run_matches_but_writes_nothing() {
        let conn = open_in_memory().unwrap();
        let new_text = "body with the sought quote inside";
        let live_hash = compute_chunk_hash(new_text, DOC_PATH, 0);
        seed_chunk(&conn, new_text, 0, &live_hash);
        seed_flagged(
            &conn,
            "fact_dry",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_dry"}}"#,
                dead_item(
                    "dead1111111111111111111111111111111111111111111111111111111111",
                    "the sought quote"
                )
            ),
            None,
        );

        let report = re_anchor(&conn, false, None).unwrap();
        assert_eq!(report.items_reanchored, 1);
        assert_eq!(report.entries_regrounded, 1);

        // NOTHING changed on disk: json byte-identical, flag still set.
        let json = stored_json(&conn, "fact_dry");
        assert!(json.contains("dead1111111111111111111111111111111111111111111111111111111111"));
        assert_eq!(stored_unanchored(&conn, "fact_dry"), 1);
    }

    #[test]
    fn ambiguous_quote_is_never_guessed() {
        let conn = open_in_memory().unwrap();
        let text = "shared phrasing appears";
        let h1 = compute_chunk_hash(text, DOC_PATH, 0);
        let h2 = compute_chunk_hash(text, DOC_PATH, 1); // distinct chunk, same text
        seed_chunk(&conn, text, 0, &h1);
        seed_chunk(&conn, text, 1, &h2);
        seed_flagged(
            &conn,
            "fact_amb",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_b"}}"#,
                dead_item(
                    "dead2222222222222222222222222222222222222222222222222222222222",
                    "shared phrasing"
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_ambiguous, 1);
        assert_eq!(report.items_reanchored, 0);
        assert_eq!(report.entries_still_unanchored, 1);
        // Truthful flag + adjudication hold (T3 M1): the flag stays 1 (the
        // unanchored == !grounded invariant) and the HOLD is what keeps the
        // row out of regrade's purge scan and the reconcile's soft-delete.
        assert_eq!(stored_unanchored(&conn, "fact_amb"), 1);
        assert_eq!(stored_hold(&conn, "fact_amb"), 1);
        assert!(stored_json(&conn, "fact_amb")
            .contains("dead2222222222222222222222222222222222222222222222222222222222"));
    }

    #[test]
    fn chunker_drift_chunk_is_never_used_as_anchor() {
        let conn = open_in_memory().unwrap();
        // Chunk's STORED hash disagrees with the recomputed hash — drift.
        seed_chunk(
            &conn,
            "drifted body has the quote",
            0,
            "f".repeat(64).as_str(),
        );
        seed_flagged(
            &conn,
            "fact_drift",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_c"}}"#,
                dead_item(
                    "dead3333333333333333333333333333333333333333333333333333333333",
                    "has the quote"
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_hash_mismatch, 1);
        assert_eq!(report.items_reanchored, 0);
        // Truthful flag + hold: drift-only rows are held out of every
        // destructive path (T3 M1), the flag stays truthful.
        assert_eq!(stored_unanchored(&conn, "fact_drift"), 1);
        assert_eq!(stored_hold(&conn, "fact_drift"), 1);
    }

    #[test]
    fn unresolved_quote_and_soft_deleted_stock_are_untouched() {
        let conn = open_in_memory().unwrap();
        seed_chunk(
            &conn,
            "unrelated chunk",
            0,
            &compute_chunk_hash("unrelated chunk", DOC_PATH, 0),
        );
        seed_flagged(
            &conn,
            "fact_lost",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_d"}}"#,
                dead_item(
                    "dead4444444444444444444444444444444444444444444444444444444444",
                    "quote that no longer exists anywhere"
                )
            ),
            None,
        );
        seed_flagged(
            &conn,
            "fact_soft",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_e"}}"#,
                dead_item(
                    "dead5555555555555555555555555555555555555555555555555555555555",
                    "unrelated chunk"
                )
            ),
            Some(90), // soft-deleted: prune's business, never re-anchored
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.entries_examined, 1); // soft-deleted row skipped
        assert_eq!(report.items_unresolved, 1);
        assert_eq!(report.items_reanchored, 0);
        // The soft-deleted row's quote DID match, but must be untouched.
        assert_eq!(stored_unanchored(&conn, "fact_soft"), 1);
        assert!(stored_json(&conn, "fact_soft")
            .contains("dead5555555555555555555555555555555555555555555555555555555555"));
    }

    #[test]
    fn partially_reanchored_row_that_still_does_not_ground_stays_flagged() {
        let conn = open_in_memory().unwrap();
        let live_hash = compute_chunk_hash("recovered chunk text", DOC_PATH, 0);
        seed_chunk(&conn, "recovered chunk text", 0, &live_hash);
        // Item 0 recoverable, item 1 hopeless → row grounds on neither's
        // original anchors; after rewrite item 0 is live → contract satisfied.
        seed_flagged(
            &conn,
            "fact_mixed",
            &format!(
                r#"{{"evidence":[{},{}],"proposal_id":"prop_f"}}"#,
                dead_item(
                    "dead6666666666666666666666666666666666666666666666666666666666",
                    "recovered chunk text"
                ),
                dead_item(
                    "dead7777777777777777777777777777777777777777777777777777777777",
                    "nowhere to be found"
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_reanchored, 1);
        assert_eq!(report.items_unresolved, 1);
        // Contract satisfied via the re-anchored item → flag cleared.
        assert_eq!(report.entries_regrounded, 1);
        assert_eq!(stored_unanchored(&conn, "fact_mixed"), 0);
        assert!(stored_json(&conn, "fact_mixed").contains(&live_hash));
    }

    #[test]
    fn stale_flag_on_already_grounded_row_is_cleared() {
        let conn = open_in_memory().unwrap();
        let live_hash = compute_chunk_hash("still alive", DOC_PATH, 0);
        seed_chunk(&conn, "still alive", 0, &live_hash);
        seed_flagged(
            &conn,
            "fact_stale",
            &format!(
                r#"{{"evidence":[{{"chunk_id":1,"content_hash":"{live_hash}","start_line":1,"end_line":2,"quote":"still alive"}}],"proposal_id":"prop_g"}}"#
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.entries_already_anchored, 1);
        assert_eq!(report.items_dead, 0);
        assert_eq!(stored_unanchored(&conn, "fact_stale"), 0);
    }

    #[test]
    fn hashless_item_with_live_chunk_id_is_left_alone() {
        let conn = open_in_memory().unwrap();
        let chunk_id = seed_chunk(
            &conn,
            "id fallback chunk",
            0,
            &compute_chunk_hash("id fallback chunk", DOC_PATH, 0),
        );
        seed_flagged(
            &conn,
            "fact_hashless",
            r#"{"evidence":[{"chunk_id":PLACEHOLDER,"content_hash":"","start_line":1,"end_line":2,"quote":"id fallback chunk"}],"proposal_id":"prop_h"}"#
                .replace("PLACEHOLDER", &chunk_id.to_string())
                .as_str(),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_dead, 0);
        assert_eq!(report.entries_already_anchored, 1);
        assert_eq!(stored_unanchored(&conn, "fact_hashless"), 0);
    }

    /// Spec §4 (adjudicated: backup KEPT): the apply path snapshots FIRST.
    /// A file-backed db + mutation-after-snapshot proves the backup carries
    /// the pre-write state, not just "a file appeared".
    #[test]
    fn backup_before_apply_snapshots_pre_state() {
        let dir = tempfile::TempDir::new().unwrap();
        let db_path = dir.path().join("brain.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute("CREATE TABLE t(x INTEGER)", []).unwrap();
        conn.execute("INSERT INTO t VALUES (7)", []).unwrap();

        let backup = backup_before_apply(&conn, &db_path).unwrap();
        assert!(backup.exists(), "backup file must exist");
        assert!(backup.starts_with(dir.path()), "backup lands beside the db");
        assert!(
            backup
                .file_name()
                .unwrap()
                .to_string_lossy()
                .contains("bak-pre-reanchor"),
            "backup name follows brain.db.bak-pre-reanchor-<ts>"
        );

        // Mutate AFTER the snapshot; the backup must hold the pre-state.
        conn.execute("INSERT INTO t VALUES (8)", []).unwrap();
        let snap = Connection::open_with_flags(&backup, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
        let n: i64 = snap
            .query_row("SELECT count(*) FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1, "backup must carry the pre-mutation state");
    }

    /// The live failure (handoff 2026-11-10): the librarian quotes the ENTIRE
    /// OLD chunk (median ~1.2k chars); after a re-split no current chunk
    /// contains the full quote, so a verbatim matcher scores 0 BY
    /// CONSTRUCTION. The normalized 60-char prefix still matches.
    #[test]
    fn reanchors_long_quote_via_normalized_prefix_after_resplit() {
        let conn = open_in_memory().unwrap();
        let mut quote = String::new();
        for i in 0..40 {
            quote.push_str(&format!(
                "Word number {} in the long, decisive quote text. ",
                i
            ));
        }
        // Current chunk: same words, different case/punctuation/line
        // wrapping, truncated well before the quote's end — verbatim cannot
        // match by construction.
        let mut chunk_text = String::new();
        for i in 0..12 {
            chunk_text.push_str(&format!(
                "WORD  NUMBER {} IN THE long decisive\nquote text,\n",
                i
            ));
        }
        let live_hash = compute_chunk_hash(&chunk_text, DOC_PATH, 3usize);
        seed_chunk(&conn, &chunk_text, 3, &live_hash);
        seed_flagged(
            &conn,
            "fact_resplit",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_resplit"}}"#,
                dead_item(
                    "dead0000000000000000000000000000000000000000000000000000000000",
                    &quote
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_dead, 1);
        assert_eq!(
            report.items_reanchored, 1,
            "normalized prefix must recover the resplit quote"
        );
        assert_eq!(report.entries_regrounded, 1);
        assert_eq!(report.items_unresolved, 0);
        // Anchored to the LIVE chunk hash (recomputed), never the dead one.
        assert!(stored_json(&conn, "fact_resplit").contains(&live_hash));
    }

    /// Tier-2 fixture (Opus M1: the original fixtures were short enough for
    /// tier 1 to answer first, so the prefix tier was never exercised).
    /// Returns the normalized base, its first/last 60 chars, and a quote
    /// `head60 + NOVEL MIDDLE + rest-of-base` — the full quote fits NO chunk
    /// (tier 1 answers nothing), the prefix lives in the shared head, and the
    /// quote's tail is the base's own tail.
    fn tier2_parts() -> (String, String, String) {
        let base = "alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima \
                    mike november oscar papa quebec romeo sierra tango uniform victor whiskey";
        let base_n = normalize_for_match(base);
        let head: String = base_n.chars().take(60).collect();
        let rest: String = base_n.chars().skip(60).collect();
        let quote = format!(
            "{} novel middle words never chunked anywhere {}",
            head, rest
        );
        (base_n, head, quote)
    }

    /// Tier 2, narrowing works: the shared-head prefix matches two chunks
    /// (a = full base; b = head + divergent tail); the quote's base tail
    /// suffix matches chunk a only → anchor a.
    #[test]
    fn prefix_tier_suffix_narrows_to_one_chunk() {
        let conn = open_in_memory().unwrap();
        let (base_n, head, quote) = tier2_parts();
        let h_a = compute_chunk_hash(&base_n, DOC_PATH, 1usize);
        seed_chunk(&conn, &base_n, 1, &h_a);
        let b = format!("{} beta gamma delta epsilon zeta eta theta", head);
        let h_b = compute_chunk_hash(&b, DOC_PATH, 2usize);
        seed_chunk(&conn, &b, 2, &h_b);
        seed_flagged(
            &conn,
            "fact_tier2_narrow",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_t2a"}}"#,
                dead_item(
                    "dead3000000000000000000000000000000000000000000000000000000000",
                    &quote
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(
            report.items_reanchored, 1,
            "prefix tier + suffix narrowing must reach the anchor"
        );
        assert!(stored_json(&conn, "fact_tier2_narrow").contains(&h_a));
    }

    /// Tier 2, tie: BOTH chunks match the prefix AND the quote's suffix —
    /// nothing separates them → refuse, never guess.
    #[test]
    fn prefix_tie_with_matching_suffix_stays_ambiguous() {
        let conn = open_in_memory().unwrap();
        let (base_n, _, quote) = tier2_parts();
        let h1 = compute_chunk_hash(&base_n, DOC_PATH, 1usize);
        let h2 = compute_chunk_hash(&base_n, DOC_PATH, 2usize);
        seed_chunk(&conn, &base_n, 1, &h1);
        seed_chunk(&conn, &base_n, 2, &h2);
        seed_flagged(
            &conn,
            "fact_tier2_tie",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_t2b"}}"#,
                dead_item(
                    "dead3100000000000000000000000000000000000000000000000000000000",
                    &quote
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(
            report.items_ambiguous, 1,
            "prefix+suffix tie across 2 chunks must refuse"
        );
        assert_eq!(report.items_reanchored, 0);
        // Truthful flag + hold (T3 M1): ambiguous rows are HELD — flag stays
        // 1, the hold is what regrade/reconcile consult.
        assert_eq!(stored_unanchored(&conn, "fact_tier2_tie"), 1);
        assert_eq!(stored_hold(&conn, "fact_tier2_tie"), 1);
    }

    /// Tier 2, suffix matches NEITHER candidate (novel tail) → narrowed to
    /// zero → ambiguous, never a prefix-only guess.
    #[test]
    fn prefix_tie_with_unmatched_suffix_stays_ambiguous() {
        let conn = open_in_memory().unwrap();
        let (base_n, head, _) = tier2_parts();
        let quote = format!(
            "{} novel middle words zzz tail text no chunk contains at all anywhere in the corpus today",
            head
        );
        let h1 = compute_chunk_hash(&base_n, DOC_PATH, 1usize);
        seed_chunk(&conn, &base_n, 1, &h1);
        let b = format!("{} beta gamma delta epsilon zeta eta theta", head);
        let h_b = compute_chunk_hash(&b, DOC_PATH, 2usize);
        seed_chunk(&conn, &b, 2, &h_b);
        seed_flagged(
            &conn,
            "fact_tier2_zero",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_t2c"}}"#,
                dead_item(
                    "dead3200000000000000000000000000000000000000000000000000000000",
                    &quote
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_ambiguous, 1);
        assert_eq!(report.items_reanchored, 0);
        // Truthful flag + hold (T3 M1).
        assert_eq!(stored_unanchored(&conn, "fact_tier2_zero"), 1);
        assert_eq!(stored_hold(&conn, "fact_tier2_zero"), 1);
    }

    /// Tier 2 survivor drift: the suffix narrows the tie to ONE chunk whose
    /// stored hash is stale — the drift gate must reject it (HashMismatch),
    /// proving the gate runs on the tier-2 survivor (Opus M1).
    #[test]
    fn drifted_survivor_in_prefix_tier_reports_mismatch() {
        let conn = open_in_memory().unwrap();
        let (base_n, head, quote) = tier2_parts();
        // Chunk a: the suffix's only home — but its stored hash is drifted.
        seed_chunk(
            &conn,
            &base_n,
            1,
            "beef0000000000000000000000000000000000000000000000000000000000",
        );
        let b = format!("{} beta gamma delta epsilon zeta eta theta", head);
        let h_b = compute_chunk_hash(&b, DOC_PATH, 2usize);
        seed_chunk(&conn, &b, 2, &h_b);
        seed_flagged(
            &conn,
            "fact_tier2_drift",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_t2d"}}"#,
                dead_item(
                    "dead3300000000000000000000000000000000000000000000000000000000",
                    &quote
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(
            report.items_hash_mismatch, 1,
            "the narrowed survivor must still pass the drift gate"
        );
        assert_eq!(report.items_reanchored, 0);
        // Truthful flag + hold (T3 M1).
        assert_eq!(stored_unanchored(&conn, "fact_tier2_drift"), 1);
        assert_eq!(stored_hold(&conn, "fact_tier2_drift"), 1);
    }

    /// Word-boundary guard (Opus M2): a short quote that occurs only
    /// mid-word ("art" inside "starts") matches no chunk — substring
    /// matching is padded on both sides.
    #[test]
    fn mid_word_quote_match_is_refused() {
        let conn = open_in_memory().unwrap();
        let live_text = "the story starts abruptly here";
        let live_hash = compute_chunk_hash(live_text, DOC_PATH, 1usize);
        seed_chunk(&conn, live_text, 1, &live_hash);
        seed_flagged(
            &conn,
            "fact_midword",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_mw"}}"#,
                dead_item(
                    "dead3400000000000000000000000000000000000000000000000000000000",
                    "art"
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_unresolved, 1);
        assert_eq!(report.items_reanchored, 0);
        assert_eq!(stored_unanchored(&conn, "fact_midword"), 1);
    }

    /// The regrade hand-off is CONCRETE (CodeRabbit tier review, retained
    /// under the T3 hold redesign): an unflagged row whose only dead items
    /// are unresolved gets FLAGGED `unanchored = 1` with hold = 0, so
    /// `ct evidence regrade` (which purges `unanchored = 1 AND hold = 0`)
    /// actually sees the adjudication queue.
    #[test]
    fn unresolved_only_unflagged_row_is_flagged_for_regrade() {
        let conn = open_in_memory().unwrap();
        let live_text = "unrelated live chunk text";
        let live_hash = compute_chunk_hash(live_text, DOC_PATH, 1usize);
        seed_chunk(&conn, live_text, 1, &live_hash);
        seed_row(
            &conn,
            "fact_handoff",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_ho"}}"#,
                dead_item(
                    "dead3500000000000000000000000000000000000000000000000000000000",
                    "words that exist nowhere in any chunk"
                )
            ),
            None,
            0, // NOT flagged — exactly the live-brain condition
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_unresolved, 1);
        assert_eq!(report.items_reanchored, 0);
        assert_eq!(report.entries_still_unanchored, 1);
        // The concrete hand-off: regrade's scan now finds this row — flagged,
        // and NOT held (no ambiguous/hash_mismatch item to protect).
        assert_eq!(stored_unanchored(&conn, "fact_handoff"), 1);
        assert_eq!(stored_hold(&conn, "fact_handoff"), 0);
    }

    /// T3 Opus M2: a MIXED row (one unresolved item + one ambiguous item)
    /// HOLDS — hold takes precedence over the unresolved hand-off, because
    /// the ambiguous item is recoverable-later and must not ride into
    /// regrade's purge inside a flagged entry.
    #[test]
    fn mixed_unresolved_and_ambiguous_row_is_held() {
        let conn = open_in_memory().unwrap();
        // Item 0: the tier-2 prefix tie across two identical-text chunks
        // (≥60-char quote) → Ambiguous. Item 1: a quote matching nothing →
        // unresolved. Mixed row.
        let (base_n, _, quote) = tier2_parts();
        let h1 = compute_chunk_hash(&base_n, DOC_PATH, 1usize);
        let h2 = compute_chunk_hash(&base_n, DOC_PATH, 2usize);
        seed_chunk(&conn, &base_n, 1, &h1);
        seed_chunk(&conn, &base_n, 2, &h2);
        seed_row(
            &conn,
            "fact_mixed_class",
            &format!(
                r#"{{"evidence":[{},{}],"proposal_id":"prop_mx"}}"#,
                dead_item(
                    "dead3600000000000000000000000000000000000000000000000000000000",
                    &quote
                ),
                dead_item(
                    "dead3700000000000000000000000000000000000000000000000000000000",
                    "words that exist nowhere in any chunk"
                )
            ),
            None,
            1, // flagged
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_ambiguous, 1);
        assert_eq!(report.items_unresolved, 1);
        assert_eq!(report.entries_still_unanchored, 1);
        // HOLD wins over the hand-off: the recoverable item survives.
        assert_eq!(stored_unanchored(&conn, "fact_mixed_class"), 1);
        assert_eq!(stored_hold(&conn, "fact_mixed_class"), 1);
        assert!(stored_json(&conn, "fact_mixed_class")
            .contains("dead3700000000000000000000000000000000000000000000000000000000"));
    }

    /// T3 Opus M1 (companion to the hold writes): a HELD row is invisible to
    /// regrade's purge scan even though it is flagged and ungrounded —
    /// `ct evidence regrade` must neither export nor delete it.
    #[test]
    fn held_row_is_invisible_to_regrade_purge() {
        let conn = open_in_memory().unwrap();
        seed_flagged(
            &conn,
            "fact_held",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_hd"}}"#,
                dead_item(
                    "dead3800000000000000000000000000000000000000000000000000000000",
                    "shared phrasing appears"
                )
            ),
            None,
        );
        conn.execute(
            "UPDATE librarian_evidence SET adjudication_hold = 1 WHERE entry_id = 'fact_held'",
            [],
        )
        .unwrap();

        // Unbacked regrade: the destructive phase skips, but the scan still
        // runs. A held row must not enter the doomed set at all — visible in
        // the report as NEITHER re-anchored NOR exported.
        let report = crate::db::evidence_regrade::regrade_unanchored(&conn, None, 1_000).unwrap();
        assert_eq!(report.regraded_anchored, 0);
        assert_eq!(report.exported, 0);
        assert!(!report.skipped_destructive, "held row must not be doomed");
        // The row survives, still flagged, still held.
        assert_eq!(stored_unanchored(&conn, "fact_held"), 1);
        assert_eq!(stored_hold(&conn, "fact_held"), 1);
    }

    /// T4 delta-3 MAJOR: the four planned-write counters had ZERO test
    /// assertions (all mentions were implementation lines). A dry run over
    /// two rows — a HELD row whose dead item is regroundable (candidate
    /// path: hold clears, flag clears) and an UNHELD UNFLAGGED row whose
    /// dead item is ambiguous (adjudication path: hold sets, flag
    /// hand-off) — must preview exactly the writes the apply would make,
    /// and write NOTHING.
    #[test]
    fn dry_run_counters_preview_held_regroundable_and_ambiguous_rows() {
        let conn = open_in_memory().unwrap();
        // Row A — held but regroundable: unique quote match.
        let new_text = "intro line\nthe decisive quote here\ntrailing text";
        let pos = 2usize;
        let live_hash = compute_chunk_hash(new_text, DOC_PATH, pos);
        seed_chunk(&conn, new_text, pos, &live_hash);
        seed_flagged(
            &conn,
            "fact_held_regroundable",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_hr"}}"#,
                dead_item(
                    "dead5000000000000000000000000000000000000000000000000000000000",
                    "the decisive quote here"
                )
            ),
            None,
        );
        conn.execute(
            "UPDATE librarian_evidence SET adjudication_hold = 1
              WHERE entry_id = 'fact_held_regroundable'",
            [],
        )
        .unwrap();

        // Row B — unheld, unflagged, ambiguous: tier-2 prefix tie across
        // two identical-text chunks.
        let (base_n, _, quote) = tier2_parts();
        let h1 = compute_chunk_hash(&base_n, DOC_PATH, 1usize);
        let h2 = compute_chunk_hash(&base_n, DOC_PATH, 2usize);
        seed_chunk(&conn, &base_n, 1, &h1);
        seed_chunk(&conn, &base_n, 2, &h2);
        seed_row(
            &conn,
            "fact_unheld_ambiguous",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_ua"}}"#,
                dead_item(
                    "dead5100000000000000000000000000000000000000000000000000000000",
                    &quote
                )
            ),
            None,
            0, // NOT flagged — its 0→1 hand-off is previewable
        );

        // DRY RUN: identical matching, zero writes, exact counters.
        let report = re_anchor(&conn, false, None).unwrap();
        // Row A (candidate path, T4 delta-3 m1): grounds → hold 1→0 AND
        // flag 1→0 clear previewed.
        assert_eq!(report.hold_clears_planned, 1);
        assert_eq!(report.flag_clears_planned, 1);
        // Row B (adjudication path): hold 0→1 AND flag 0→1 hand-off.
        assert_eq!(report.hold_sets_planned, 1);
        assert_eq!(report.flag_handoffs_planned, 1);
        assert_eq!(report.entries_race_skipped, 0);
        // Preview semantics: nothing was written.
        assert_eq!(stored_hold(&conn, "fact_held_regroundable"), 1);
        assert_eq!(stored_hold(&conn, "fact_unheld_ambiguous"), 0);
        assert_eq!(stored_unanchored(&conn, "fact_unheld_ambiguous"), 0);

        // The apply then lands EXACTLY the previewed writes — the counters
        // are a contract, not decoration.
        let applied = re_anchor(&conn, true, None).unwrap();
        assert_eq!(applied.hold_clears_planned, 1);
        assert_eq!(applied.flag_clears_planned, 1);
        assert_eq!(applied.hold_sets_planned, 1);
        assert_eq!(applied.flag_handoffs_planned, 1);
        assert_eq!(applied.entries_race_skipped, 0);
        assert_eq!(stored_hold(&conn, "fact_held_regroundable"), 0);
        assert_eq!(stored_unanchored(&conn, "fact_held_regroundable"), 0);
        assert_eq!(stored_hold(&conn, "fact_unheld_ambiguous"), 1);
        assert_eq!(stored_unanchored(&conn, "fact_unheld_ambiguous"), 1);
    }

    /// A grounded entry can still carry a dead sibling item (the grounding
    /// contract needs ONE live item). The dead item is repaired too — a live
    /// sibling must not orphan recoverable provenance (review haiku/medium).
    #[test]
    fn grounded_entry_dead_sibling_item_is_still_repaired() {
        let conn = open_in_memory().unwrap();
        let live_text = "intro line\nthe live sibling quote\ntrailing";
        let live_hash = compute_chunk_hash(live_text, DOC_PATH, 1usize);
        seed_chunk(&conn, live_text, 1, &live_hash);
        let rec_text = "recovery line\nthe recoverable sibling quote\nmore";
        let rec_hash = compute_chunk_hash(rec_text, DOC_PATH, 2usize);
        seed_chunk(&conn, rec_text, 2, &rec_hash);
        // item0: LIVE hash (grounds the entry); item1: dead but recoverable.
        seed_row(
            &conn,
            "fact_grounded_sibling",
            &format!(
                r#"{{"evidence":[{},{}],"proposal_id":"prop_gs"}}"#,
                dead_item(&live_hash, "the live sibling quote"),
                dead_item(
                    "dead4000000000000000000000000000000000000000000000000000000000",
                    "the recoverable sibling quote"
                )
            ),
            None,
            0,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_dead, 1);
        assert_eq!(
            report.items_reanchored, 1,
            "dead sibling of a live item is repaired"
        );
        assert_eq!(report.entries_already_anchored, 1);
        assert!(stored_json(&conn, "fact_grounded_sibling").contains(&rec_hash));
    }

    /// §4/§6: the APPLY path snapshots before the first write (file-backed db
    /// proves the file lands next to the db); the dry-run path writes none.
    #[test]
    fn apply_snapshots_but_dry_run_writes_no_backup() {
        let dir = tempfile::TempDir::new().unwrap();
        let db_path = dir.path().join("brain.db");
        let conn = Connection::open(&db_path).unwrap();
        crate::db::connection::migrate_open_db(&conn, Some(dir.path())).unwrap();

        let live_text = "intro line\nthe recoverable quote here\ntrailing";
        let live_hash = compute_chunk_hash(live_text, DOC_PATH, 1usize);
        seed_chunk(&conn, live_text, 1, &live_hash);
        seed_flagged(
            &conn,
            "fact_backup",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_bk"}}"#,
                dead_item(
                    "dead5000000000000000000000000000000000000000000000000000000000",
                    "the recoverable quote here"
                )
            ),
            None,
        );

        let backups = || -> Vec<_> {
            std::fs::read_dir(dir.path())
                .unwrap()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_name().to_string_lossy().contains("bak-pre-reanchor"))
                .map(|e| e.file_name())
                .collect::<Vec<_>>()
        };
        assert!(backups().is_empty(), "no backup before any pass");

        let dry = re_anchor(&conn, false, Some(&db_path)).unwrap();
        assert_eq!(dry.items_reanchored, 1);
        assert!(dry.backup_path.is_none(), "dry-run takes no backup");
        assert!(backups().is_empty(), "dry-run must not write a backup");

        let apply = re_anchor(&conn, true, Some(&db_path)).unwrap();
        assert_eq!(apply.items_reanchored, 1);
        let b = apply.backup_path.expect("apply must snapshot first");
        assert!(dir.path().join(&b).exists(), "snapshot lands beside the db");
        assert_eq!(backups().len(), 1, "exactly one snapshot");

        // Converged re-apply: the row now grounds with unanchored = 0, so it
        // must stay OUT of the write set — no second snapshot, no backup
        // growth, no race-skips (sonnet delta review).
        let again = re_anchor(&conn, true, Some(&db_path)).unwrap();
        assert_eq!(again.items_reanchored, 0);
        assert!(
            again.backup_path.is_none(),
            "converged apply takes no snapshot"
        );
        assert!(again.entries_race_skipped == 0);
        assert_eq!(backups().len(), 1, "no backup growth on a converged apply");
    }

    /// #410 doc scope (spec §3.4; RED before Task 2): a linked row whose
    /// quote survives only in ANOTHER document must not re-anchor there.
    #[test]
    fn linked_row_does_not_reanchor_into_another_document() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('/v/source.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        let source_doc = conn.last_insert_rowid();
        // seed_chunk writes into DOC_PATH — a document outside the proposal.
        let text = "the decisive quote here";
        let other_hash = compute_chunk_hash(text, DOC_PATH, 0usize);
        seed_chunk(&conn, text, 0, &other_hash);
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, model, created_at)
             VALUES ('prop_scoped', 'new_entity', 'test-model', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES ('prop_scoped', ?1, 'trigger')",
            [source_doc],
        )
        .unwrap();
        seed_flagged(
            &conn,
            "fact_scoped",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_scoped"}}"#,
                dead_item(
                    "dead0000000000000000000000000000000000000000000000000000000000",
                    "the decisive quote here"
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(
            report.items_reanchored, 0,
            "the rescue must stay inside the proposal's documents"
        );
        assert_eq!(report.items_unresolved, 1);
        assert!(!stored_json(&conn, "fact_scoped").contains(&other_hash));
    }

    /// #410 spec §6 test 1, re-anchor half (pin): a linked row re-anchors
    /// inside its own document with the RECOMPUTED hash and the chunk's
    /// line bounds.
    #[test]
    fn linked_row_reanchors_in_own_document_with_recomputed_hash() {
        let conn = open_in_memory().unwrap();
        let mut quote = String::new();
        for i in 0..40 {
            quote.push_str(&format!(
                "Word number {} in the long, decisive quote text. ",
                i
            ));
        }
        let mut chunk_text = String::new();
        for i in 0..12 {
            chunk_text.push_str(&format!(
                "WORD  NUMBER {} IN THE long decisive\nquote text,\n",
                i
            ));
        }
        let live_hash = compute_chunk_hash(&chunk_text, DOC_PATH, 3usize);
        let chunk_id = seed_chunk(&conn, &chunk_text, 3, &live_hash);
        let doc_id: i64 = conn
            .query_row(
                "SELECT id FROM documents WHERE path = ?1",
                [DOC_PATH],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO curated_proposals (id, kind, model, created_at)
             VALUES ('prop_own', 'new_entity', 'test-model', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO curated_proposal_sources (proposal_id, doc_id, role)
             VALUES ('prop_own', ?1, 'trigger')",
            [doc_id],
        )
        .unwrap();
        seed_flagged(
            &conn,
            "fact_own",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_own"}}"#,
                dead_item(
                    "dead0000000000000000000000000000000000000000000000000000000000",
                    &quote
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_reanchored, 1);
        let v: Value = serde_json::from_str(&stored_json(&conn, "fact_own")).unwrap();
        let item = &v["evidence"][0];
        assert_eq!(item["chunk_id"], Value::from(chunk_id));
        assert_eq!(item["content_hash"], Value::from(live_hash.as_str()));
        assert_eq!(item["start_line"], Value::from(1));
        assert_eq!(item["end_line"], Value::from(99));
        assert_eq!(stored_unanchored(&conn, "fact_own"), 0);
    }

    /// #410 spec §3.3 (RED before Task 4): a tier-2 rescue is a straddle
    /// rescue — anchored to the prefix chunk and named in the report.
    #[test]
    fn tier2_rescue_is_reported_as_straddle() {
        let conn = open_in_memory().unwrap();
        let mut quote = String::new();
        for i in 0..40 {
            quote.push_str(&format!(
                "Word number {} in the long, decisive quote text. ",
                i
            ));
        }
        let mut chunk_text = String::new();
        for i in 0..12 {
            chunk_text.push_str(&format!(
                "WORD  NUMBER {} IN THE long decisive\nquote text,\n",
                i
            ));
        }
        let live_hash = compute_chunk_hash(&chunk_text, DOC_PATH, 3usize);
        seed_chunk(&conn, &chunk_text, 3, &live_hash);
        seed_flagged(
            &conn,
            "fact_straddle",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_straddle"}}"#,
                dead_item(
                    "dead0000000000000000000000000000000000000000000000000000000000",
                    &quote
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_reanchored, 1);
        assert_eq!(report.items_straddle_rescued, 1);
        assert_eq!(
            report.items_straddle_detail,
            vec![("fact_straddle".to_string(), 0usize)]
        );
        assert!(stored_json(&conn, "fact_straddle").contains(&live_hash));
    }

    /// #410 spec §6 test 4 (RED before Task 4): a unique full-quote match
    /// wins at tier 1 and anchors to the containing chunk's own span, even
    /// when another chunk shares the quote's 60-char prefix.
    #[test]
    fn tier1_full_quote_anchors_containing_chunk_span() {
        let conn = open_in_memory().unwrap();
        let quote = "alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima mike november";
        let a_text = format!("{quote} oscar papa");
        let b_text = "alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo different ending words";
        let h_a = compute_chunk_hash(&a_text, DOC_PATH, 0usize);
        let h_b = compute_chunk_hash(b_text, DOC_PATH, 1usize);
        let id_a = seed_chunk(&conn, &a_text, 0, &h_a);
        seed_chunk(&conn, b_text, 1, &h_b);
        seed_flagged(
            &conn,
            "fact_tier1",
            &format!(
                r#"{{"evidence":[{}],"proposal_id":"prop_tier1"}}"#,
                dead_item(
                    "dead0000000000000000000000000000000000000000000000000000000000",
                    quote
                )
            ),
            None,
        );

        let report = re_anchor(&conn, true, None).unwrap();
        assert_eq!(report.items_reanchored, 1);
        assert_eq!(report.items_ambiguous, 0);
        assert_eq!(
            report.items_straddle_rescued, 0,
            "a tier-1 match is not a straddle rescue"
        );
        let v: Value = serde_json::from_str(&stored_json(&conn, "fact_tier1")).unwrap();
        let item = &v["evidence"][0];
        assert_eq!(item["chunk_id"], Value::from(id_a));
        assert_eq!(item["content_hash"], Value::from(h_a.as_str()));
        assert_eq!(item["start_line"], Value::from(1));
        assert_eq!(item["end_line"], Value::from(99));
    }
}
