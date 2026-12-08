# Investigation — carry `stale_after_raw` / `okf_extra` through CT Rust row-rebuilding writers

Status: Investigating
Date: 2026-12-08
Lane: kanban card `t_5c3efdeb`, branch `lane/okf-v03-carry`, worktree `/mnt/kv-work/ct-okf-carry`
Trigger: CT PR #456 (expo-llm-wiki 9.23.0 adoption, merged `beed4d68`) spec §5 writer
disposition (Fable r1 m3, resolved RESEARCH_REQUEST 2). Owner priority note on the card:
land right after #456, ideally before the local dogfood binary upgrades to 3.34.x
(dogfood verified 3.33.1 at lane start, 2026-12-08 02:47 ET).

## Problem

The 9.23.0 engine's Entry/Task repository upserts populate `stale_after_raw` /
`okf_extra` and are reachable from CT via `wiki.ingestDocument`
(`src/lib/wiki.ts:364`). A document with an unparseable `stale_after` or
frontmatter keys the 9.23.0 parser does not map can populate them on ingest;
otherwise they stay NULL.

CT's Rust row-rebuilding paths use explicit column lists and neither read nor
carry the two columns — an engine-written value is silently DROPPED by a later
Rust rewrite of the same row. Because `llm_wiki_outbox` payloads are
self-contained row-snapshot JSON, Rust inserts that omit the columns also stage
outbox payloads WITHOUT them, so the silent drop propagates one hop further:
Postgres replication / cloud sync receives rows missing the two columns.

PR #456 accepted this absent (storage-only adoption; the guard-clean goal needs
presence, not carry-through), explicitly disclosed in its spec §5.

## Production insert/rebuild sites (drop engine-written values on rewrite)

Card site inventory (owner-directed, verified against lane head `b0456812`),
re-verified against main `e9247f43` on 2026-12-08 by the lane controller —
all 16 cited lines read as the stated statement type, none carries the two
columns:

- `src-tauri/src/db/commit.rs:1902`, `:2345` (entry supersede mirror), `:2544`
  (task insert) — the accept/supersede path. `:2175`/`:2270`/`:2430` are
  targeted field UPDATEs (carry-safe, not row rebuilds).
- `src-tauri/src/db/bundle_apply.rs:499` (entry import insert), `:624` (task
  import insert)
- `src-tauri/src/db/tasks.rs:100` (task insert); `:222`/`:321` targeted UPDATEs
  (carry-safe)
- `src-tauri/src/db/entities.rs:904`, `:914`, `:1467` (entry/task inserts)
- `src-tauri/src/db/restore_sync.rs:848`, `:855`, `:978`, `:1045`, `:1177` —
  restore-path rebuilds (verify production vs cfg(test) at implementation)

## Test fixtures (same shape, lower priority)

`wisdom_match.rs` (~15 sites), `bundle_io.rs:274`/`:280`, `bundle_apply.rs`
test inserts (`:1310`/`:1524`+), `entities.rs` `:1085`+, `wisdom_kind.rs`
`:328`/`:692`/`:941`, `prompt_drop.rs:634`, `embed_scheme.rs:699`,
`cloud_bridge/mod.rs:570`, `okf_migration.rs`.

## Outbox impact — owner question ANSWERED: YES, in scope

Outbox payloads are self-contained row-snapshot JSON (`outbox_format.rs`,
golden fixtures from core-llm-wiki@4.19.0 `entry_insert_payload`, verified at
`outbox_format.rs:106`). Rust inserts that omit the two columns stage outbox
payloads without them. The carry-through lane must cover outbox payload
shapes.

## Open decision (routed to owner before the paid spec run)

Golden fixtures (`outbox_format.rs`, 4.19.0-era) carry no v0.3 keys.
Decision needed: on the Postgres side, does a snapshot whose JSON lacks
`stale_after_raw`/`okf_extra` mean preserved-absent (never overwrite or
default an existing value; keys stay absent when absent at source)?

## REV 2 — OWNER RULING (2026-12-08, Kurt VanDusen, folded verbatim)

**Ruling: Approve `preserved-absent` for omitted JSON keys — with an explicit
distinction between "key absent" vs. "key present as `null`".**

Pin these two exact semantics in `investigation.md` before dispatching the
Gate-1 Opus spec run:

1. **Postgres apply semantics (`absent key` vs `explicit null`):**
   - **Key omitted from snapshot JSON (`!(payload ? 'stale_after_raw')` / key
     absent):** **Preserved-absent** — leave the existing Postgres column
     value untouched so older `V33` peers or pre-schema-bump snapshots never
     wipe populated `OKF v0.3` data.
   - **Key present with explicit `null` (`{"stale_after_raw": null}`):**
     **Explicit clear** — set the Postgres column to `NULL` (never conflate
     omitted key with explicit `null`, otherwise fixing a bad `stale_after`
     date or removing extra frontmatter keys could never clear a previously
     synced value).
2. **Verify whether the `4.19.0` outbox wire contract actually forbids
   emitting the two keys today, or only pins golden test fixtures:**
   - All **16 local SQLite Rust row-rebuilding writers** must carry
     `stale_after_raw` and `okf_extra` end-to-end in this PR so local
     `brain.db` never drops them (closing the gap before we upgrade our
     dogfood binary from `3.33.1` to `3.34.x`).
   - For **outbox serialization**: check whether the `4.19.0` wire contract
     strictly rejects/pins exact JSON keys (making wire-omission +
     `preserved-absent` necessary until the sync contract bumps, with the
     non-null→`NULL` sync limitation explicitly documented), OR whether
     optional fields are valid on the wire and carry-through can emit them
     cleanly right now. Make sure the spec states the verified wire-contract
     constraint explicitly rather than assuming.

Keep live `~/.brain/brain.db` untouched (still on `3.33.1` / `V33`).

## REV 2 — CONTROLLER WIRE-CONTRACT VERIFICATION (2026-12-08, pre-dispatch)

Ruling item 2 verified against the worktree @ `8a36c7e4` + installed engine
`@equationalapplications/core-llm-wiki@9.23.0` dist. **Result: the wire
contract does NOT forbid emitting the two keys — carry-through can emit them
cleanly right now.** Evidence:

1. **CT outbox transport is schema-blind** (`src-tauri/src/outbox/mod.rs`):
   `fetch_pending` (line ~112) selects `payload` and parses it as opaque
   `serde_json::Value` — no key filtering, no key-set validation; only
   malformed-JSON and unexpected-null guards exist. `sync_batch` feeds
   `OutboxEvent`s verbatim to the `Sink` trait.
2. **Engine outbox passes payloads through verbatim** (dist `index.js`):
   `outbox.push` stages the payload JSON as-is into the outbox table;
   `fetchPending` is `SELECT *`. No key-set validation anywhere in the
   push/fetch path.
3. **The 4.19.0 golden fixtures pin TESTS ONLY, not the wire**
   (`outbox_format.rs:90` comment "captured from core-llm-wiki@4.19.0
   repository outbox pushes"; the `push_*_matches_golden_fixture` tests at
   `:362-404` are self-referential round-trips — `entry_insert_params()`
   uses `entry_insert_payload()` itself as the payload and asserts the
   staged row reads back identically). No assertion anywhere rejects extra
   keys on the wire.
4. **CT's Rust payload builders are the only pin point**: `wiki_fact_outbox_payload`
   (`commit.rs:1364`) carries a fixed key set — it already emits 20+
   optional keys including computed `stale_after` (epoch i64) but NOT
   `stale_after_raw` (raw string) nor `okf_extra`; `wiki_task_outbox_payload`
   (`commit.rs:1421`) likewise. Adding keys here is the same class of change
   as the existing optional keys (e.g. `area`, carried since V30).

Consequence for the spec (state explicitly): CT-side emission is unblocked
and IN SCOPE for this PR (all 16 writers + both payload builders end-to-end,
per the ruling). The Postgres-side apply implementation of the
preserved-absent / explicit-null ruling is the companion cloud-consumer
adoption — OUT of this repo, tracked for the cloud side; this PR documents
the contract, it does not implement the server apply.

Scope note per the ruling: "all 16 writers" = the 16 verified production
row-rebuilding sites listed above (the carry-safe targeted UPDATEs are not
row rebuilds and already leave the columns untouched).

## Constraints / guardrails (inherited from #456, still binding)

- Never touch live `~/.brain/brain.db` during verification; temp/fixture DBs only.
- Check `pgrep -af cargo` before EVERY cargo invocation; claim
  `~/.hermes/resource-coordination/heavy-build.owner` before cargo-heavy phases.
- CI-exact gate: `cargo test --features test-utils,mcp-server -- --test-threads=1`
  (src-tauri standalone crate, `--manifest-path`; not a cargo workspace).
- Known parallel-run flakes: `outbox::sync_batch_tests` (3) +
  `strict_embed_command_tests::search_vault_returns_exactly_the_refusal_constant`
  — serial rerun is the canonical receipt.
- Out of scope (separate lane per #456 spec §5): OKF v0.3 exporter/importer
  profile adoption for CT's bundle read/write.
