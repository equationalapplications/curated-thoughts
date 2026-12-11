//! Shared entry-row outbox payload builder (#487, follow-up from the #451
//! lane's T3 review of PR #485).
//!
//! `kind_retag.rs` (Lane 5 retag) and `tier_switch_clear.rs` (#451 switch
//! clear) both push one full-row outbox `Update` per changed
//! `llm_wiki_entries` row. Until #487 each writer carried its own ~60-line
//! copy of the 26-column SELECT plus the positional
//! [`wiki_fact_outbox_payload`] call; when an entries column is added, a
//! missed column silently drops it from one writer's payloads. The column
//! list and the row→payload mapping now live here, exactly once.
//!
//! Pinned invariant: the payload's `okf_type` EQUALS the row's column. Both
//! writers update the column BEFORE building the payload (kind_retag to the
//! retagged value; tier_switch_clear to NULL), so reading the row is the
//! single source of truth — column-payload parity by construction, same
//! shape as the commit.rs parity emitters. The OKF v0.3 apply contract
//! needs the key present-and-null for a clear, which the full-row snapshot
//! emits.
//!
//! Deliberately NOT shared: the tags JSON parse. The writers diverge on
//! purpose (kind_retag: `unwrap_or_default` — an id-capped batch;
//! tier_switch_clear: fail-closed — a tier-wide sweep, T4 m3 fold), so the
//! already-parsed tags are a parameter.

use anyhow::Result;
use rusqlite::Row;

use crate::db::commit::{wiki_fact_outbox_payload, FactTemporal, OkfV03Cols};

/// The `llm_wiki_entries` column list every outbox payload writer must
/// select — the single source of truth for the payload shape (#487).
/// Column offsets are positional: 0 `id`, 1 `entity_id`, 4 `tags`,
/// 9 `okf_type`, 22+ the v0.3 mirror pair read by [`OkfV03Cols::from_row`].
pub(crate) const ENTRY_PAYLOAD_COLUMNS: &str =
    "id, entity_id, title, body, tags, confidence, source_type, source_hash,
                    source_ref, okf_type, okf_sources, okf_verified, okf_usage_window,
                    created_at, updated_at, deleted_at, lifecycle_status, stale_after,
                    generated_by, last_verified_at, last_verified_by, area,
                    stale_after_raw, okf_extra, last_accessed_at, access_count";

/// Build one full-row entries outbox payload from a row selected with
/// [`ENTRY_PAYLOAD_COLUMNS`]. `tags` is passed in (not parsed here) because
/// the two writers deliberately diverge on malformed-tags policy.
/// Re-derives [`OkfV03Cols::from_row`] at offset 22 (the v0.3 mirror
/// columns) and reads the row's `okf_type` — column-payload parity by
/// construction.
pub(crate) fn entry_row_outbox_payload(
    r: &Row<'_>,
    tags: &[String],
    temporal: &FactTemporal,
) -> Result<serde_json::Value> {
    let id: String = r.get(0)?;
    let entity_id: String = r.get(1)?;
    let okf_v03 = OkfV03Cols::from_row(r, 22)?;
    Ok(wiki_fact_outbox_payload(
        &id,
        &entity_id,
        &r.get::<_, String>(2)?,
        &r.get::<_, String>(3)?,
        tags,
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
        temporal,
        &okf_v03,
    ))
}

#[cfg(test)]
mod tests {
    use super::ENTRY_PAYLOAD_COLUMNS;

    /// #487: the payload shape is positional — exactly 26 columns, with the
    /// names at the load-bearing offsets pinned (0 `id`, 1 `entity_id`,
    /// 4 `tags`, 9 `okf_type`, 22 `stale_after_raw`). The count pin catches
    /// drift between `ENTRY_PAYLOAD_COLUMNS` and
    /// [`super::entry_row_outbox_payload`]; the name asserts catch a swap
    /// the count alone would miss (Opus cycle-3 MINOR 3).
    #[test]
    fn entry_payload_columns_count_is_26() {
        let cols: Vec<&str> = ENTRY_PAYLOAD_COLUMNS.split(',').map(str::trim).collect();
        assert_eq!(cols.len(), 26);
        assert_eq!(cols[0], "id");
        assert_eq!(cols[1], "entity_id");
        assert_eq!(cols[4], "tags");
        assert_eq!(cols[9], "okf_type");
        assert_eq!(cols[22], "stale_after_raw");
    }
}
