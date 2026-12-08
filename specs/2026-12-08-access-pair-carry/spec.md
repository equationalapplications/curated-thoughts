---
status: reviewed-rev-5
date: 2026-12-08
lane: issue #459 (access-pair-carry), branch `lane/459-fabricated-clear`
---

# Spec: carry the stored `last_accessed_at` / `access_count` pair through fact outbox snapshots

Status: Reviewed (owner approval on design 2026-12-08, Discord msgs
1579886204705308942 + 1579886211403616338; rev-2 folds landed first)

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
  §3.2 carries the owner's Q1 ruling (new `from_task_row`).
- **C2 — no bundle struct default.** `bundle_apply.rs:1353-1354` is a
  test fixture (the file's test module starts at `:1277`). The parsed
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
| `from_task_row(r, first)` (new, owner Q1 ruling) | reads 2 v0.3 columns, binds access `{None, 0}` | the three task emitters only (`tasks.rs:205`, `tasks.rs:306`, `restore_sync.rs:807`) |
| `from_bundle_profile(last_accessed_at, access_count)` (new) | v0.3 `None`, the parsed pair | bundle fact import only |

`from_row` reads the columns in this fixed order: `stale_after_raw`,
`okf_extra`, `last_accessed_at`, `access_count`. The name
`from_bundle_profile` names the one legal source of the pair. A bare
`from_profile` could be misread as the OKF profile string itself.
`from_bundle_profile` must never appear at a snapshot emitter.
`from_task_row` must never appear at a fact emitter, and `from_row`
must never appear at a task emitter (owner Q1 ruling 2026-12-08).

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

Task emitters (owner Q1 ruling, 2026-12-08, msg 1579886204705308942 —
approved): the three task emitters switch to a fourth constructor
`from_task_row(r, first)`. It reads the two v0.3 columns and binds the
access pair `{None, 0}`. The task builder never reads the pair, so no
access key reaches the wire and `wiki_task_outbox_payload` stays
untouched. The audit must find `from_task_row` only at `tasks.rs:205`,
`tasks.rs:306`, and `restore_sync.rs:807`.

### 3.3 Writers

- S1 `commit_fact_add` (`commit.rs:1998`, bind `:1972-1973`, payload
  `:2031`), S2 `supersede_with_new_row` (bind `:2425-2426`), and
  `commit_task_add` (`:2615-2616`, `:2646`) keep `absent_at_writer()`.
  The fresh access pair `{None, 0}` reaches the payload only. The INSERT
  SQL keeps its literal `NULL, 0` (for example `commit.rs:2406`). The
  implementer must add NO new INSERT binds; the `absent_at_writer` count
  stays at 14.
- S2's UPDATE payload for the old row goes through the S3 helper
  (`commit.rs:2445`). The old row keeps its stored pair on the wire.
- S8 bundle fact import (`bundle_apply.rs:544`): the binds at `:535-536`
  and the payload argument at `:572` must use
  `from_bundle_profile(fact.last_accessed_at, fact.access_count)`. This
  keeps the #458 inline-at-both form. The bundle task import (`:657-658`,
  `:685`) keeps `absent_at_writer()`.
- `wiki_fact_outbox_payload` keeps its parameter list. The
  `#[allow(clippy::too_many_arguments)]` at `commit.rs:1404` must stay.

Constructor count audit after the change (production code only; owner
rev-2 direction, msg 1579886211403616338): the four counts are **14
`absent_at_writer`, 3 `from_bundle_profile`, 6 `from_row`, 3
`from_task_row` — 26 total, conserving #458's 17 + 9 = 26**. The
mechanical check is `rg -n 'OkfV03Cols::' src-tauri/src` with every
`#[cfg(test)] mod` block excluded. Do NOT approximate the exclusion as
"below the first `#[cfg(test)]` line". Two traps make the naive rule
wrong. `bundle_apply.rs` gates a helper with `#[cfg(test)]` at `:21`,
but its test module starts at `:1277`. `commit.rs` has two test
modules: `mod tests` `:3964-10596` and `mod source_ref_grounded_tests`
`:10604` to end of file. A naive rule silently drops genuine production
refs or misses the second module. The implementer must verify each
surviving hit against the §3.2/§3.3 site tables. Any
`from_bundle_profile` hit outside the bundle fact import is a
review-blocking defect. Any `from_task_row` hit outside the three task
emitters is a review-blocking defect.

## 4. Files touched

Production code, plus the `mod tests` block in the same file:

- `src-tauri/src/db/commit.rs` — `OkfV03Cols`, the builder, S4.
- `src-tauri/src/db/drafts.rs` — S3.
- `src-tauri/src/db/wisdom.rs` — S5.
- `src-tauri/src/db/kind_retag.rs` — S6 and the override deletion.
- `src-tauri/src/db/areas_rename.rs` — S7 and the flipped test.
- `src-tauri/src/db/restore_sync.rs` — S9 and `reassert_tasks`.
- `src-tauri/src/db/bundle_apply.rs` — S8.
- `src-tauri/src/db/tasks.rs` — the two task `from_row` callers (§3.2,
  `from_task_row` per the Q1 ruling).

No other file changes. One PR carries this spec, `investigation.md`,
`plan.md`, `LEDGER.md`, and the implementation. `plan.md` and
`LEDGER.md` stay archived in-tree
with the PR. The post-merge follow-through commit flips the spec and
plan status lines to `Implemented` on main, mirroring `63e69bb5`
(PR #458). No pre-merge
cleanup commit deletes them. This is a single-PR waiver of the
AGENTS.md lifecycle line ("plan.md and LEDGER.md are transient
scaffolding deleted in the same-PR cleanup commit"), directed by the
owner (msg 1579886211403616338) and recorded in Errata and the PR body.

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
   This covers the supersede `Update` payload and the other S3 callers
   (`commit.rs:2445`, `contradiction.rs:260`, `queue.rs:875`,
   `queue.rs:1108`, `drafts.rs:144`). `commit_fact_update`'s
   body-unchanged arm is NOT one of them — it has its own `SELECT`
   (RED test 5 below).
3. New test in the `restore_sync.rs` `mod tests` block. Seed the same
   pair. Run the restore re-push. Assert the `reassert_entries` payload
   carries both values.
4. New test in the `bundle_apply.rs` `mod tests` block. Import a fact
   whose `WikiFact` carries `last_accessed_at = Some(555)` and
   `access_count = 7`. Assert the outbox payload carries both values.
5. New test for S4 (`commit_fact_update`, body-unchanged arm). Seed a
   fact with `last_accessed_at = 555` and `access_count = 7`. Re-commit
   the fact with its body unchanged. Assert the `Update` payload
   carries `555` and `7`.
6. New test for S5 (`wisdom.rs`, synthesis emitter). Seed the wisdom
   path's fact row with `last_accessed_at = 555` and
   `access_count = 7`. Run the synthesis `Update`. Assert the payload
   carries `555` and `7`.
7. New end-to-end test for ruling 2. Drive `supersede_with_new_row` on
   a fact row seeded with `last_accessed_at = 555` and
   `access_count = 7`. Assert the newly minted row's `Insert` payload
   carries `"last_accessed_at": null` and `"access_count": 0`. Assert
   the old row's `Update` payload carries `555` and `7`.

The distinct values `555` and `7` are mandatory in every RED test. Both
columns are SQLite integers, so a reversed `SELECT` order would swap
them silently whenever `last_accessed_at` is non-null. Two distinct
non-zero values catch the swap. Together, RED tests 1-7 plus the
kind_retag guard pin all six `from_row` `SELECT` statements (S3, S4,
S5, S6, S7, S9).

GUARD tests (pass before and after):

- `outbox_payload_carries_stored_usage_fields`
  (`src-tauri/tests/kind_retag.rs:187`). It proves the override deletion
  keeps the S6 payload unchanged.
- A `commit_fact_add` payload still emits `"last_accessed_at": null`
  and `"access_count": 0`. A fresh row has no access data, so the
  explicit values are true.
- `set_task_status_okf_v03_snapshot_carries_engine_written`
  (`tasks.rs:439`) and its sibling at `tasks.rs:419`. They pin the
  `from_task_row` switch at `tasks.rs:205`.
- A task payload assertion: a `wiki_task_outbox_payload` output carries
  NO `last_accessed_at` key and NO `access_count` key.
- A `reassert_tasks` payload assertion (`restore_sync.rs:807`): the
  v0.3 keys still arrive, the access keys still do not.

Gates (CI form, serial). Before each cargo run, the implementer must
export an absolute `CARGO_TARGET_DIR` and check free disk (AGENTS.md).
Ruling 3 (§8) makes the resource discipline binding: claim
`heavy-build.owner` before any cold rebuild, keep the live
`~/.brain/brain.db` closed, hold `/mnt/kv-work` above 30 GB free, and
preserve the warm cargo cache.

1. `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings`.
   CI runs clippy remotely. Run it locally before push. PR #458 lost its
   `#[allow(clippy::too_many_arguments)]` and failed this gate.
2. `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1`.
3. The audit: `rg -n 'OkfV03Cols::' src-tauri/src` with every
   `#[cfg(test)] mod` block excluded (the recipe and its two traps are
   pinned in §3.3). The survivors must match the §3.3 counts —
   14 / 3 / 6 / 3 = 26 — and the site tables. Any `from_bundle_profile`
   hit outside the bundle fact import is a review-blocking defect. Any
   `from_task_row` hit outside the three task emitters is one too.
4. Remote-only gate: the "Outbox Postgres integration tests" CI step
   (`ci.yml:152`, `--lib outbox`, which sets `OUTBOX_TEST_DATABASE_URL`
   and needs a Postgres service). It is the only CI job that exercises
   the Postgres side of the changed payload content. It runs remotely;
   it is not part of the local chain.

All tests use `open_in_memory()` or temp dirs. The live
`~/.brain/brain.db` stays closed (INTENT rule 13).

Benchmark gates: none is triggered. This change alters no recall,
injection, ingest, reconcile, or `ct wisdom brief` path (G1-G3). It
adds or alters no networked path; only the payload content changes
(G5). G4 applies only when a benchmark runs.

## 6. Out of scope

- `src-tauri/src/outbox/postgres.rs:51-61`: the downstream consumer
  reads `wiki_outbox_events` JSONB as-is. No change.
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
  rename because it churns 14 call sites for a cosmetic gain. The owner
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

Kurt, 2026-12-08, Discord msg 1579882476241690665 (verbatim):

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

None open. Q1 (task snapshot emitters) was answered 2026-12-08, Discord
msg 1579886204705308942, verbatim:

> **Q1 Ruling: Approved — add `from_task_row(r, first)`** (reads the 2
> OKF v0.3 columns, binds `{ None, 0 }` internally while
> `wiki_task_outbox_payload` stays untouched on the wire, pinned by
> audit to `tasks.rs:205`, `tasks.rs:306`, and `restore_sync.rs:807`).
> Keeping `absent_at_writer` un-renamed and flipping
> `areas_rename.rs:514` as an explicit contract choice are both
> approved too.

The ruling is folded into §3.1, §3.2, and §3.3.

## 10. Errata

Rev 5 (2026-12-08, delta-review folds; round 1 VERDICT: APPROVE WITH
MINORS 0 MAJOR at \$0.78/9 turns, round 2 VERDICT: REQUEST CHANGES on
one authority-attribution defect at \$0.38/5 turns — receipts in the
controller's lane workspace `.superpowers/sdd/access-pair-carry/` in
the lane worktree, untracked scratch): §4 adds `investigation.md` to
the artifacts the PR carries (it was committed from the start; the
omission was a list error). The build-location divergence is recorded
HERE as a **controller adjudication (plan Step 0.1, OQ1)**: this lane
builds at `/mnt/kv-work/build/cargo/curated-thoughts` instead of
`<repo-root>/.cargo-shared-target/`. The adjudication extends ruling
3's venue discipline (kv-work is the ruled build-and-monitor drive; the
warm-cache seat survives across lanes, and the owner's 2026-12-08
warm-cache-preservation message refers to this seat) but does NOT claim
owner authority for the location itself: AGENTS.md's canonical location
still stands, and this waiver needs owner sign-off before merge. The
post-merge follow-through commit flips BOTH the spec and the plan
status lines to `Implemented`.

Rev 4 (2026-12-08, plan review r1 folds; review VERDICT: APPROVE, no
MAJOR, 6 minors, findings at
`.superpowers/sdd/access-pair-carry/plan-review-r1-findings.md`): the
§5 guard wording corrected — `tasks.rs:439` (`set_task_status`) pins
the `from_task_row` switch at `tasks.rs:205`, while its `:419` sibling
(`create_task`) pins the task fresh-INSERT posture at
`tasks.rs:111-149`, not `:205`; gate 4's env-var wording fixed
(`OUTBOX_TEST_DATABASE_URL`, set by the CI step). Frontmatter status
advanced to `reviewed-rev-4` (it had trailed at rev 3 after the rev-4
body folds; this entry corrects both).

Rev 3 (2026-12-08, spec review r1 folds; review VERDICT: APPROVE, no
MAJOR, findings at `.superpowers/sdd/access-pair-carry/spec-review-r1-findings.md`):
§3.3 writer wording fixed (INSERT SQL keeps its literal `NULL, 0`; no
new INSERT binds); the count-audit label renamed to "owner rev-2
direction"; the commit.rs trap corrected (two test modules:
`mod tests` `:3964-10596`, `mod source_ref_grounded_tests` `:10604` to
end of file); §2 C2 wording fixed; §5 gained RED test 7 (end-to-end
supersede for ruling 2), named task-emitter guards plus a no-access-key
assertion, the ruling-3 resource preamble, the remote-only Postgres
gate (`ci.yml:152`), and the corrected G5 wording; §6 `postgres.rs`
path corrected to `src-tauri/src/outbox/postgres.rs:51-61`.

**Single-PR waiver:** §4's closeout (plan.md and LEDGER.md archived
in-tree, post-merge `Implemented` flip) waives the AGENTS.md lifecycle
line "transient scaffolding deleted in the same-PR cleanup commit" for
this PR only, per owner direction (msg 1579886211403616338). The waiver
is also recorded in the PR body. A separate issue tracks an AGENTS.md
amendment so the incumbent practice becomes written procedure.

Rev 2 (2026-12-08, owner-directed folds, msgs 1579886204705308942 +
1579886211403616338): Q1 ruled and folded (§3.1/§3.2/§3.3); §4 closeout
aligned with the #456/#458 incumbent; §5 corrected the S3 coverage
claim and added RED tests 5 (S4) and 6 (S5) with mandatory distinct
values so all six `from_row` SELECTs are pinned; the constructor-count
audit states all four counts (14/3/6/3 = 26) and the two exclusion
traps. Rev 2 carries the owner's design approval; status line is
`Reviewed`.
