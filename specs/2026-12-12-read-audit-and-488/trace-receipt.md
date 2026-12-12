# #488 Part 1 — Concurrent-undeny LWW race: focused peer-apply trace

Repo: /mnt/kv-work/ct-bundle1 (curated-thoughts worktree at origin/main 97e81325). Read-only trace, no files modified except this finding.

## Verdict up front

**RACE IMPOSSIBLE in this tree — but only vacuously: no peer row-level apply with LWW on `updated_at` exists anywhere in `src-tauri/`.** A repo-wide grep for `last-writer`/`LWW` finds exactly one hit, the spec comment itself (`src-tauri/src/db/tier_switch_clear.rs:661`). The two candidate "apply" paths are:

1. **Outbox push → Postgres event log** — append-only, no row state, no LWW.
2. **OKF v0.3 bundle apply** (`apply_import`, Merge mode) — skip-if-exists, no LWW.

The race is therefore **latent, not live**: the spec §10 E3 premise ("IF the peer apply is last-writer-wins on `updated_at`") is unimplemented. However, the trace surfaced a genuine latent defect on the undeny side that would guarantee the loss under ANY future LWW apply — `undeny_fact_at` resurrects a tombstone WITHOUT bumping `updated_at`, so its payload carries the stale pre-clear token and loses to the switch-clear's strictly-fresher token regardless of wall-clock order.

## (1) Call chains (verified file:line in this tree)

### Writer side — switch-clear (the tombstone-carrying Update)
- `clear_tier_typed_data` — `src-tauri/src/db/tier_switch_clear.rs:60` — `BEGIN IMMEDIATE`, per-row clear.
- `update_okf_null` — `tier_switch_clear.rs:168-178` — `SET okf_type = NULL, updated_at = MAX(?1, updated_at + 1)` (per-row skew-safe bump, i64-saturated at `tier_switch_clear.rs:171-174`). NO `deleted_at` filter in the select (`select_typed_ids`, `tier_switch_clear.rs:137-147`) — tombstoned rows are in scope (Q5 parity, `tier_switch_clear.rs:656-674`).
- `push_entry_updates` — `tier_switch_clear.rs:181+` — re-selects the full row via `ENTRY_PAYLOAD_COLUMNS` (`src-tauri/src/db/entry_outbox_payload.rs:37-39`, includes `updated_at`, `deleted_at`) and pushes one `OutboxOperation::Update` per row. Payload `updated_at` is read back AFTER the bump, so payload token == row token (comment at `tier_switch_clear.rs:176-178`). Tombstone payload carries `deleted_at` (test `switch_clear_payload_carries_deleted_at_for_tombstones`, `tier_switch_clear.rs:667-674`).

### Undeny side — the competing resurrection Update
- `undeny_fact_at` — `src-tauri/src/db/queue.rs:1056-1092`:
  1. `stated_ledger::remove_denial` (`queue.rs:1063`; ledger fn at `src-tauri/src/db/stated_ledger.rs:175`).
  2. `DELETE FROM queue_denials` (`queue.rs:1071`).
  3. For every archived row whose `fact_text_hash` matches: `UPDATE llm_wiki_entries SET deleted_at = NULL WHERE id = ?1` (`queue.rs:1078-1081`) — **`updated_at` is NOT bumped** (contrast the drafts.rs discipline cited at `queue.rs:817`, which this path does not follow).
  4. `push_entries_outbox(... fact_row_outbox_payload ...)` Update per restored row (`queue.rs:1082-1089`); payload builder `src-tauri/src/db/drafts.rs:37-50` reads the row's STORED `updated_at` and `deleted_at` — i.e. the resurrection payload carries the OLD (pre-undeny) `updated_at` token and `deleted_at: null`.

### Sync intake / apply side — what actually consumes these events
- Outbox worker: `OutboxWorker::do_sync` — `src-tauri/src/outbox/mod.rs:251-322` — fetch pending rows ordered by `created_at ASC`, push each to a `Sink` (`insert_event`, `outbox/mod.rs:70-75`), ack. Push-only; there is no receive/apply leg.
- The only concrete Sink: `PgSink::insert_event` — `src-tauri/src/outbox/postgres.rs:52-66` — `INSERT INTO wiki_outbox_events ... ON CONFLICT (id) DO NOTHING`. The server table is an **append-only event log keyed by event id** — it stores `(payload JSON, created_at)` and never materializes row state, never compares `updated_at`, never writes `llm_wiki_entries`. (DDL at `postgres.rs:28-45`: id/entity/table/record/operation/payload/created_at only.)
- Inbound remote writes in this tree are **bundle imports only**: `apply_import` — `src-tauri/src/db/bundle_apply.rs:387-...`. In Merge/Replace mode, an existing fact id is SKIPPED, not LWW-merged: `if mode != ImportMode::Clone && fact_exists(&tx, &fact_id)? { result.facts_skipped += 1; continue; }` (`bundle_apply.rs:447-452`; pinned by test `merge_skip_preserves_a_local_retag`, `bundle_apply.rs:1653`). The OKF v0.3 column contract on insert (explicit-null clears vs omitted-key preserve-absent, `bundle_apply.rs:1419`, `tier_switch_clear.rs:27-29`) governs NEW-row inserts only.
- Other inbound-ish paths: `restore_sync.rs` captures/pushes the LOCAL outbox into a restored vault file (no peer row apply); `cloud_bridge/mod.rs` (`handle_incoming`, `mod.rs:138`) dispatches remote TOOL calls, not row sync. `okf/write.rs` enforces an If-Match token comparison on the vault FILE's `updated_at` frontmatter (`okf/write.rs:369-399`, `write.rs:10` — "File mtimes are NEVER consulted") — that is a file-write staleness guard for the local vault, not a peer DB row apply.

## (2) The LWW rule the peer apply actually implements

**None.** Column / comparison / tombstone handling:
- PgSink: no row apply at all — events land in `wiki_outbox_events` verbatim; dedupe is by event `id` (`ON CONFLICT (id) DO NOTHING`, `postgres.rs:59`). No `updated_at` comparison anywhere; no tombstone handling (no row state).
- Bundle apply Merge: skip-if-exists on row id (`bundle_apply.rs:447-452`); existing rows are never overwritten, so neither `updated_at` LWW nor any tombstone reconciliation occurs. A bundle carrying a tombstoned row cannot re-tombstone a locally resurrected row — the row is skipped.
- Consequence: there is no column, no comparison, and no tombstone rule to characterize, because the consumer side of the switch-clear payload does not exist yet in this tree.

## (3) Verdict

**RACE IMPOSSIBLE (vacuously) — the hypothesized LWW apply is not implemented; there is no code that compares `updated_at` tokens between the switch-clear payload and the undeny payload.**

But record the **latent defect** that makes the race a certainty the moment any LWW-on-`updated_at` apply is written, regardless of which machine acted later:

Interleaving (hypothetical LWW apply):
1. Machine A (switch-clear): row has `updated_at = T0, deleted_at = 900`. Clear bumps `updated_at = MAX(wallA, T0+1) = T1`, payload `{deleted_at: 900, updated_at: T1}` enqueued.
2. Machine B (undeny on the same row, ~same time): sets `deleted_at = NULL` WITHOUT bumping (`queue.rs:1078-1081`), payload `{deleted_at: null, updated_at: T0}` enqueued. Note `T0 < T1` **by construction** (switch-clear bumps to at least stored+1 of the shared pre-state, `tier_switch_clear.rs:168-176`), even if B ran later in wall-clock time.
3. Peer applies LWW on `updated_at` → the switch-clear payload always wins → resurrected row re-tombstoned, undeny silently lost.

The undrain-order alternative doesn't save it either: the outbox drains `created_at ASC` (`outbox/mod.rs:253-255`), so a naive apply that just replays events in arrival order actually converges correctly for THIS pair — but that same ordering guarantees nothing once events from A and B are interleaved server-side, and any token-based LWW loses the undeny deterministically. The root cause is undeny's missing bump, not the switch-clear's fresher token.

## (4) Minimal ordering-protection proposal (for when the peer apply is built)

Two small, independent fixes; do both:
1. **Bump `updated_at` in `undeny_fact_at`** (`queue.rs:1078`): `SET deleted_at = NULL, updated_at = MAX(?now, updated_at + 1)` — same per-row skew-safe shape as `tier_switch_clear.rs:168-176` / `kind_retag.rs:246`. This makes the resurrection payload carry a token ≥ wall-clock-later, so any future LWW picks the undeny, and it aligns the path with the drafts.rs/confirm discipline already cited in-tree. (Also fixes it symmetrically: an undeny racing a *later* switch-clear still loses on the bump — but that is the intended Q5 semantic, since the clear's tombstone payload carries `deleted_at` explicitly.)
2. **When writing the peer apply, key LWW on the payload `updated_at` AND honor the carried `deleted_at`** (the switch-clear already transports it, `tier_switch_clear.rs:667-674`): `apply if payload.updated_at > row.updated_at`, treating an explicit `deleted_at` as part of the winning state rather than a signal to resurrect. Alternative that sidesteps tokens entirely: apply in outbox `created_at` drain order per record id and reject out-of-order token regressions.

## (5) PR #491 overlap flags

PR #491 (in flight, NOT in this tree) touches `stated_ledger.rs`, `ontology_set.rs`, `okf/write.rs`. Overlap of my traced sites:

| Traced site | In #491 territory? |
|---|---|
| `src-tauri/src/db/queue.rs:1056-1092` (`undeny_fact_at` — the missing bump, fix target of proposal 1) | **No** — not in #491's diff list |
| `src-tauri/src/db/stated_ledger.rs:175` (`remove_denial`, called by undeny leg 1) | **YES — flag for re-verification** |
| `src-tauri/src/db/ontology_set.rs` | **YES — but NOT part of my chain**: grep shows `ontology_set.rs` contains no switch-clear / `clear_tier_typed_data` reference; the clear lives in `tier_switch_clear.rs` (not in #491's list). #491's ontology_set.rs changes are unlikely to touch this finding, but confirm post-merge |
| `src-tauri/src/okf/write.rs:369-399` (If-Match on file `updated_at`) | **YES — flag for re-verification**; traced only to rule it out as a peer row-apply (it is a vault-file staleness guard, not LWW row sync). If #491 changes the If-Match contract, re-check, though the verdict does not rest on it |
| `src-tauri/src/db/tier_switch_clear.rs` (writer) | No |
| `src-tauri/src/db/bundle_apply.rs:447-452` (skip-if-exists) | No |
| `src-tauri/src/outbox/mod.rs`, `outbox/postgres.rs` | No |

Post-merge re-verification checklist: re-grep `src-tauri/` for LWW-on-`updated_at` row apply (verdict rests on its absence); re-read `remove_denial` and `okf/write.rs` staleness enforcement.
