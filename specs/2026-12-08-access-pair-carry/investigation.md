# Investigation — #459 access-pair fabricated-clear carry (verified inventory)

Every fact below was verified by the controller against the lane tree at
base commit `36c770f0` (origin/main, release 3.35.0) on 2026-12-08.
Line numbers are pinned to that commit; re-derive from symbol names if a
rebase moves them.

## The defect (issue #459)

`wiki_fact_outbox_payload` hard-codes two column literals:

- `src-tauri/src/db/commit.rs:1456` — `"last_accessed_at": null,`
- `src-tauri/src/db/commit.rs:1457` — `"access_count": 0,`

Under the OKF v0.3 sync ruling (PR #458 spec §3.1: key present with
explicit `null` = explicit clear on the Postgres side; key omitted =
preserved-absent), every fact snapshot emitted by this builder asserts
the row has no last-accessed data — whether or not the local row had
real values. A sync consumer honoring the ruling clears
`last_accessed_at` and resets `access_count` on every snapshot apply.

`kind_retag.rs` patches the two keys back post-hoc at its own call site
(see S6 below), which proves the hazard and shows the fix belongs in
the shared carry param, not a one-off override.

## Whole-builder audit result (owner ruling 1)

- `wiki_fact_outbox_payload` (commit.rs:1405-1462): the ONLY hard-coded
  column literals are the two above. Everything else is a parameter.
- `wiki_task_outbox_payload` (commit.rs:1465-1508): CLEAN — emits no
  `last_accessed_at` / `access_count` keys at all, and the wiki_tasks
  table has no such columns (no `access_count` anywhere in
  `src/db/tasks.rs`). No change needed in the task builder; the task
  payload legitimately omits the keys.
- Sibling scan by mechanism (hard-coded literal in a json! payload
  builder): the two literals above are the only sites in
  `src-tauri/src/db/`. No other outbox payload builder mints a column
  value it never read.

## Carry struct (existing, extended by this lane)

`OkfV03Cols` (commit.rs:1369-1402): PRIVATE fields, no `Default`; two
constructors only — `const fn absent_at_writer()` (fresh-id INSERT /
bundle profile that cannot carry the fields) and `from_row(r, first)`
(snapshot emitters; reads two appended SELECT columns at `first`,
`first+1`). Doc comment at 1364-1368 states the invariant this lane
extends: "a snapshot emitter must read the row (`from_row`) or be a
fresh-id writer (`absent_at_writer`) — never mint a NULL pair any other
way".

Design (owner ruling 1): extend the carry struct with
`last_accessed_at: Option<i64>` and `access_count: i64` so the SAME
no-Default discipline covers the access pair. The fresh-writer
constructor binds `{ stale_after_raw: None, okf_extra: None,
last_accessed_at: None, access_count: 0 }` (the owner's
"FRESH_AT_WRITER { None, 0 }" posture for the access pair; keep the
existing constructor name `absent_at_writer` — renaming churns 11+ call
sites for cosmetics; recorded as rejected alternative unless the owner
wants the name). `from_row(r, first)` reads FOUR appended columns at
`first..first+3`. Add a third constructor for the one legal mid-value
writer: bundle imports carry the pair the bundle profile parsed (owner
ruling 2), e.g. `from_profile(last_accessed_at, access_count)` binding
v0.3 fields to None — never legal at a snapshot emitter.

## Site inventory (all `wiki_fact_outbox_payload` call sites; 7 emitters + 2 writers)

| # | Site | Base posture | Change |
|---|------|--------------|--------|
| S1 | commit.rs:1998 `fact_add` (fresh-id INSERT) | `&OkfV03Cols::absent_at_writer()` | unchanged call; constructor now binds access `{None, 0}` |
| S2 | commit.rs:2345 `supersede_with_new_row` — new-row INSERT binds `absent_at_writer()` at :2425-2426; its UPDATE payload flows through the drafts helper (S3) | fresh bind | unchanged bind (fresh `{None,0}` on the access pair per owner ruling 2); old row's stored values ride S3's from_row read |
| S3 | drafts.rs:72 `fact_row_outbox_payload` helper (SELECT at drafts.rs:44-50; v0.3 read `from_row(r, 20)` at :71) | from_row | append `last_accessed_at, access_count` to the SELECT (after `okf_extra` → indices 22, 23), `from_row(r, 20)` stays valid only if access columns go AFTER; recompute index per final column order |
| S4 | commit.rs:2128 inside `commit_fact_update` (fn at :2046; SELECT at :2101; v0.3 read `from_row(r, 14)`) | from_row | append the pair to its SELECT, extend index |
| S5 | wisdom.rs:509 wisdom-synthesis UPDATE emitter (SELECT at :418; v0.3 read `from_row(r, 16)` at :448) | from_row | append the pair to its SELECT, extend index |
| S6 | kind_retag.rs:309 + post-hoc override at :338-339 (SELECT at :281-291; v0.3 `from_row(r, 24)` at :305) | from_row + override | DELETE the override lines 338-339; the carry param now carries the stored pair read by `from_row` — payload keys come from the row like every other emitter |
| S7 | areas_rename.rs:264 (SELECT at :240-247; `from_row(r, 22)` at :263) | from_row | append the pair to the SELECT, extend index |
| S8 | bundle_apply.rs:544 import emitter (parses `fact.last_accessed_at` / `fact.access_count` at :529-530; struct default `{None, 0}` at :1353-1354 when the profile lacks them) | parsed-or-default | pass `from_profile(parsed pair)` per owner ruling 2 — carries what `llm-wiki/1|2` parses, `{None, 0}` when absent |
| S9 | restore_sync.rs:719 `reassert_entries` (full-row reassert) | from_row | append the pair to its SELECT, extend index |

Tasks-side: no sites. `wiki_task_outbox_payload` does not emit the keys
and the tasks table has no access columns — out of scope by audit, not
by omission.

## Out-of-scope guards

- `bundle_apply.rs:505-506, 529-530` INSERT of the imported fact row
  already carries the parsed values into the DB — the DB write path is
  correct today; only the outbox payload emission was hard-coded.
- `postgres.rs:51-61` reads `wiki_outbox_events` JSONB verbatim —
  downstream consumer, unchanged here.
- No schema migration: `last_accessed_at` / `access_count` already
  exist on `llm_wiki_entries` (see SELECTs above). This is a
  payload-emission fix only.

## Owner rulings (verbatim anchors)

Kurt, 2026-12-08, Discord msgs 1579882476241690665 (pinned rulings) +
1579886204705308942 (Q1 ruling):

1. "Whole-builder audit: Check both `wiki_fact_outbox_payload` AND
   `wiki_task_outbox_payload` for any remaining hard-coded column
   literals (and fold `kind_retag.rs`'s one-off post-hoc override back
   into the shared carry param so every snapshot emitter goes through
   one uniform no-`Default` carry struct: `FRESH_AT_WRITER` `{ None, 0
   }` on fresh-id INSERTs vs. `from_row` on all snapshot emitters)."
2. "Supersede & bundle-import semantics (pre-answered): Matching
   #458's rulings, `supersede_with_new_row` binds fresh `{ None, 0 }`
   on the newly minted replacement row while preserving the old row's
   values in its `Update` snapshot; bundle imports carry whatever the
   bundle profile parses (or `{ None, 0 }` if absent in
   `llm-wiki/1|2`)."
3. Cold-build & disk discipline: claim `heavy-build.owner` before the
   cold Cargo rebuild; live `~/.brain/brain.db` untouched (dogfood
   3.33.1); monitor `/mnt/kv-work` free space against the 30 GB floor.
   Plus the standing rule: never delete the warm cargo cache during
   cleanup without a stated reason.

## Test plan facts

- Existing v0.3 carry tests (RED→GREEN pattern from #458) live in
  commit.rs / tasks.rs / bundle_apply.rs / restore_sync.rs / wisdom.rs /
  areas_rename.rs / kind_retag.rs `mod tests` blocks; the #458 audit
  gate counted 17 `absent_at_writer` production refs (6 binds × 2 + 5
  builder calls) — same enumeration shape applies to the new pair.
- RED-first: a test that seeds a row with real `last_accessed_at` /
  `access_count` values, emits a snapshot through a from_row emitter
  (the drafts helper covers supersede + body-unchanged; kind_retag
  covers its own path), and asserts the payload carries the stored
  values — fails today (payload hard-codes null/0), passes after the
  fix.
- CI-exact suite (serial, features test-utils,mcp-server) is the gate;
  clippy `-D warnings` is a REMOTE gate — run it locally before push
  (lesson from #458's dropped-attribute failure). Signature edit of
  `wiki_fact_outbox_payload` must NOT drop the
  `#[allow(clippy::too_many_arguments)]` at commit.rs:1404.
- Benchmark gates: not triggered — no recall/injection/ingest behavior
  change (G1-G3 untouched); G5 strict no-egress unaffected.
