---
status: draft-rev-1
date: 2026-12-08
lane: issue #459 (access-pair-carry), branch `lane/459-fabricated-clear`
---

# Spec: carry the stored `last_accessed_at` / `access_count` pair through fact outbox snapshots

Status: Draft

Owner: Kurt VanDusen. Lane: issue #459. Base: `36c770f0` (release 3.35.0).
Source: `specs/2026-12-08-access-pair-carry/investigation.md` (the
controller-verified site inventory S1-S9). Authority: INTENT rule 5
(machines share one set of facts), rule 12, rule 13;
CONTRIBUTING §Change process.

## 1. Problem

`wiki_fact_outbox_payload` hard-codes two column values:

- `src-tauri/src/db/commit.rs:1456` — `"last_accessed_at": null,`
- `src-tauri/src/db/commit.rs:1457` — `"access_count": 0,`

The OKF v0.3 sync ruling (PR #458 spec §3.1) defines the wire semantics.
A key present with an explicit `null` is an explicit clear. An omitted key
is preserved-absent. So every fact snapshot from this builder claims the
row has no access data. A consumer that honors the ruling clears
`last_accessed_at` and resets `access_count` on each snapshot apply. This
breaks INTENT rule 5: the machines no longer converge on one set of facts.

## 2. Evidence

The author re-read every cite below in this worktree at `bdb008e8`.

- `kind_retag.rs:338-339` overwrites the two keys from the stored row
  after the builder call. This one-off patch proves the hazard.
- `src-tauri/src/db/areas_rename.rs:514` pins the defect on purpose.
  Its doc comment (`:508-512`) asks that a later fix be "a conscious
  choice". This spec is that choice.
- Whole-builder audit (owner ruling 1): the two literals are the only
  hard-coded column values in `wiki_fact_outbox_payload`. The task
  builder `wiki_task_outbox_payload` (`commit.rs:1465`) emits no access
  keys. The `llm_wiki_tasks` table has no access columns.

Two corrections to the investigation:

- **C1 — task emitters share the carry struct.** `OkfV03Cols::from_row`
  has three task callers: `tasks.rs:205`, `tasks.rs:306`, and
  `restore_sync.rs:807` (`reassert_tasks`). A four-column `from_row`
  cannot serve them, because the task table has no access columns.
  §3.2 and §9 Q1 handle this.
- **C2 — no bundle struct default.** `bundle_apply.rs:1353-1354` is a
  test fixture (the file's `#[cfg(test)]` starts at `:1277`). The parsed
  pair lives on `WikiFact` at `src-tauri/src/okf/types.rs:113-114`. The
  bundle parser fills that pair. This spec does not change the parser.

The drafts helper (S3) also serves five callers outside the inventory
table: `commit.rs:2445`, `contradiction.rs:260`, `queue.rs:875`,
`queue.rs:1108`, `drafts.rs:144`. The S3 fix covers all of them.

## 3. Design

All design points below are owner-ruled (§8). The implementer must not
reopen them.

### 3.1 Carry struct

`OkfV03Cols` (`commit.rs:1369-1402`) gains two private fields:
`last_accessed_at: Option<i64>` and `access_count: i64`. The struct keeps
no `Default` impl. The builder emits the two keys from the struct
getters. The implementer must delete the literals at
`commit.rs:1456-1457`.

Constructors:

| Constructor | Binds | Legal at |
|---|---|---|
| `absent_at_writer()` (name kept) | v0.3 `None`, access `{None, 0}` | fresh-id INSERTs only |
| `from_row(r, first)` | reads 4 columns, `first..first+3` | fact snapshot emitters |
| `from_bundle_profile(last_accessed_at, access_count)` (new) | v0.3 `None`, the parsed pair | bundle fact import only |

`from_row` reads the columns in this fixed order: `stale_after_raw`,
`okf_extra`, `last_accessed_at`, `access_count`. The name
`from_bundle_profile` names the one legal source of the pair. A bare
`from_profile` could be misread as the OKF profile string itself.
`from_bundle_profile` must never appear at a snapshot emitter.

### 3.2 Snapshot emitters (`from_row`)

Each SELECT appends `last_accessed_at, access_count` after `okf_extra`.
This order keeps every existing `first` index except S6. The implementer
must re-count the index at each SELECT.

| # | Site | SELECT | `from_row` index |
|---|---|---|---|
| S3 | `drafts.rs:72` | `:44-49` | 20 (unchanged) |
| S4 | `commit.rs:2245` (`commit_fact_update`) | `:2101-2105` | 14 at `:2128` (unchanged) |
| S5 | `wisdom.rs:509` | `:418-421` | 16 at `:448` (unchanged) |
| S6 | `kind_retag.rs:309` | `:287-291` | 24 → 22 (see below) |
| S7 | `areas_rename.rs:264` | `:242-246` | 22 at `:263` (unchanged) |
| S9 | `restore_sync.rs:719` (`reassert_entries`) | `:652-656` | 25 at `:689` (unchanged) |

S6: the SELECT at `kind_retag.rs:291` lists the access pair before
`stale_after_raw`. The implementer must move the pair after `okf_extra`
and change `from_row(r, 24)` to `from_row(r, 22)`. The implementer must
delete the override at `kind_retag.rs:337-339` (comment and two
assignments).
`let mut payload` becomes `let payload`. The comments at `:279-284` and
the module doc at `:10-11` must describe the new carry.

Task emitters: see §9 Q1. Until the owner answers, the recommended
shape is a fourth constructor `from_task_row(r, first)`. It reads two
columns and binds the access pair `{None, 0}`. The task builder never
reads the pair, so no access key reaches the wire.

### 3.3 Writers

- S1 `commit_fact_add` (`commit.rs:1998`, bind `:1972-1973`, payload
  `:2031`), S2 `supersede_with_new_row` (bind `:2425-2426`), and
  `commit_task_add` (`:2615-2616`, `:2646`) keep `absent_at_writer()`.
  The extended constructor binds the fresh access pair `{None, 0}`.
- S2's UPDATE payload for the old row goes through the S3 helper
  (`commit.rs:2445`). The old row keeps its stored pair on the wire.
- S8 bundle fact import (`bundle_apply.rs:544`): the binds at `:535-536`
  and the payload argument at `:572` must use
  `from_bundle_profile(fact.last_accessed_at, fact.access_count)`. This
  keeps the #458 inline-at-both form. The bundle task import (`:657-658`,
  `:685`) keeps `absent_at_writer()`.
- `wiki_fact_outbox_payload` keeps its parameter list. The
  `#[allow(clippy::too_many_arguments)]` at `commit.rs:1404` must stay.

Audit count after the change (production code, above each file's
`#[cfg(test)]` line): `absent_at_writer` drops from 17 to 14 hits.
`from_bundle_profile` has 3 hits, all in the bundle fact import.

## 4. Files touched

Production code, plus the `mod tests` block in the same file:

- `src-tauri/src/db/commit.rs` — `OkfV03Cols`, the builder, S4.
- `src-tauri/src/db/drafts.rs` — S3.
- `src-tauri/src/db/wisdom.rs` — S5.
- `src-tauri/src/db/kind_retag.rs` — S6 and the override deletion.
- `src-tauri/src/db/areas_rename.rs` — S7 and the flipped test.
- `src-tauri/src/db/restore_sync.rs` — S9 and `reassert_tasks`.
- `src-tauri/src/db/bundle_apply.rs` — S8.
- `src-tauri/src/db/tasks.rs` — the two task `from_row` callers (§9 Q1).

No other file changes. One PR carries this spec, `plan.md`, `LEDGER.md`,
and the implementation. The cleanup commit deletes `plan.md` and
`LEDGER.md` and sets the status line to `Implemented`.

## 5. Test plan

The implementer must follow the #458 RED→GREEN pattern. Write the tests
first. Run them on the tests-only state. Record each failing assertion
in `LEDGER.md`. Then apply the fix.

RED tests (each must fail today on the hard-coded `null`/`0`):

1. Flip `rename_payload_keeps_builder_usage_fields_null_and_zero`
   (`areas_rename.rs:514`). Rename it to
   `rename_payload_carries_stored_usage_fields`. Assert `555` and `7`.
   Rewrite its doc comment to state the new contract.
2. New test in the `drafts.rs` `mod tests` block. Seed a fact with
   `last_accessed_at = 555` and `access_count = 7`. Call
   `fact_row_outbox_payload`. Assert the payload carries both values.
   This covers supersede, body-unchanged, and the other S3 callers.
3. New test in the `restore_sync.rs` `mod tests` block. Seed the same
   pair. Run the restore re-push. Assert the `reassert_entries` payload
   carries both values.
4. New test in the `bundle_apply.rs` `mod tests` block. Import a fact
   whose `WikiFact` carries `last_accessed_at = Some(555)` and
   `access_count = 7`. Assert the outbox payload carries both values.

GUARD tests (pass before and after):

- `outbox_payload_carries_stored_usage_fields`
  (`src-tauri/tests/kind_retag.rs:187`). It proves the override deletion
  keeps the S6 payload unchanged.
- A `commit_fact_add` payload still emits `"last_accessed_at": null`
  and `"access_count": 0`. A fresh row has no access data, so the
  explicit values are true.

Gates (CI form, serial). Before each cargo run, the implementer must
export an absolute `CARGO_TARGET_DIR` and check free disk (AGENTS.md):

1. `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings`.
   CI runs clippy remotely. Run it locally before push. PR #458 lost its
   `#[allow(clippy::too_many_arguments)]` and failed this gate.
2. `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1`.
3. The audit: `rg -n 'OkfV03Cols::' src-tauri/src`. Discard hits at or
   below each file's `#[cfg(test)]` line. The survivors must match §3.3
   counts. Any `from_bundle_profile` hit outside the bundle fact import
   is a review-blocking defect.

All tests use `open_in_memory()` or temp dirs. The live
`~/.brain/brain.db` stays closed (INTENT rule 13).

Benchmark gates: none is triggered. This change alters no recall,
injection, ingest, reconcile, or `ct wisdom brief` path (G1-G3). It
adds no networked path (G5). G4 applies only when a benchmark runs.

## 6. Out of scope

- `postgres.rs:51-61`: the downstream consumer reads
  `wiki_outbox_events` JSONB as-is. No change.
- Bundle profile parsing (`llm-wiki/1|2` into `WikiFact`). No change.
- DB schema: the columns already exist on `llm_wiki_entries`. No
  migration.
- The task payload and the `llm_wiki_tasks` table: no access columns,
  no access keys (audit result, owner ruling 1).
- Local INSERT of imported facts (`bundle_apply.rs:505-506`,
  `:529-530`): it already writes the parsed pair. Only the payload was
  wrong.
- The stray `#[allow(clippy::too_many_arguments)]` above the struct doc
  at `commit.rs:1363`: leave it.

## 7. Rejected alternatives

- **Rename `absent_at_writer` to `fresh_at_writer`.** We rejected the
  rename because it churns 14+ call sites for a cosmetic gain. The owner
  may still ask for the name.
- **Keep the call-site override and copy it to each emitter.** We
  rejected this because owner ruling 1 folds the override into the
  shared carry struct.
- **Omit the two keys from the builder.** We rejected this because the
  stored values must reach the consumer. Omission keeps stale values in
  Postgres.
- **A separate access-pair struct as a new builder argument.** We
  rejected this because owner ruling 1 asks for one uniform carry struct.

## 8. Owner rulings (binding, 2026-12-08)

Kurt, 2026-12-08, Discord msgs 1579882476241690665 + 1579882476241690665 follow-up (verbatim):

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

Rulings 1 and 2 are verbatim quotes. Ruling 3 is the controller's record
as written in `investigation.md`; it carries no quote marks there.

## 9. Owner questions

The spec must not move to `Reviewed` until the owner answers Q1.

- **Q1 — task snapshot emitters (correction C1).** Ruling 1 asks for
  `from_row` on all snapshot emitters. Three task emitters call
  `from_row` on a table with no access columns. Recommendation: add
  `from_task_row(r, first)`, which reads the two v0.3 columns and binds
  the access pair `{None, 0}`. The task builder never reads the pair, so
  the wire is unchanged. The audit must find `from_task_row` only at
  `tasks.rs:205`, `tasks.rs:306`, and `restore_sync.rs:807`.

## 10. Errata

None.
