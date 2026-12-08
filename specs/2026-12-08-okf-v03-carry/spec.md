---
status: reviewed-rev-6 (rev 5 owner-approved; impl review r1 folded)
date: 2026-12-08
lane: t_5c3efdeb (okf-v03-carry)
authored-by: opus (effort high, Gate-1 authoring run, $4.00 cap)
controller-note: >
  Authored from investigation.md rev 2 (153523e2). Author corrected the
  site inventory pre-write: of the 16 cited sites only 6 are production
  INSERTs (entities.rs x3 and restore_sync.rs x5 are cfg(test) fixtures);
  controller verified this correction in the worktree before accepting.
---

# Spec: carry `stale_after_raw` / `okf_extra` through CT's Rust writers and outbox payloads

Status: Reviewed — rev 6 (rev 5 owner-approved 2026-12-08, verbatim record on PR #458; implementation landed GREEN `ffc7e321`; impl review r1 folded)
Rev 6 (2026-12-08): fold implementation review r1 (Opus doc-mode vs
landed tree, REQUEST CHANGES, $0.4040/9 turns, cap $0.60) — MAJOR:
the §3.2 gate total said "11 production hits" but the inline-at-both
form yields 17 hits at 11 sites (each bind = 2 constructor calls, one
per column); gate restated as 17 total with per-function counts,
verified against `ffc7e321`. MINOR: frontmatter status line
disagreed with the body Status line — frontmatter now `reviewed-rev-6`.
Rev 5 (2026-12-08): fold review r3 delta (Opus, REQUEST CHANGES,
$0.3731/1 turn, cap $0.60) — `commit_fact_update` REMOVED from the
§3.2 audit list (it is a snapshot emitter: it reads `from_row`, never
mints `absent_at_writer()`; the r2 rewrite had wrongly listed it, which
would have made the gate approve an explicit-clear at `:2190`);
Tasks 3/4 switched to the inline-at-both wording (the rev-4 edit for
them was lost to a controller tooling error — reviewer caught it);
audit cutoffs restated as "the `#[cfg(test)]` line at audit time".
Rev 4 (2026-12-08): fold review r2 delta (Opus, REQUEST CHANGES,
$0.3788/1 turn, cap $0.60) — audit form SETTLED: inline constructor at
BOTH the bind and the builder call, 11 hits (no `let` reuse; Tasks 1/3
amended); audit sites identified by file+function, not line numbers
(lines shift under the edit); step-5 filter replaced by per-file
`mod tests` line cutoffs (grep -v could never match); Task 2 queue
test renamed (it lives in queue.rs); §3.2 illustrative block collapsed
to one impl, consistent `pub(crate)`.
Rev 3 (2026-12-08): fold review r1 (Opus doc-mode, REQUEST CHANGES,
$1.235 / 28 turns, cap $2.00) — M1: `OkfV03Cols` fields made private,
`absent_at_writer()` / `from_row` are the only constructors, audit
invariant pinned to an exact 11-site list with test-hit filtering
(§3.2, §7.1 step 5); m1: RED tests renamed/given capturable names
(Tasks 2-3); m2: Task 5 pins `from_row(r, 25)`; m3: status/rev markers
aligned, residual "Q1 default" wording -> ruling; m4: Delete-payload
cites corrected to call-start lines.
Rev 2 (2026-12-08): owner rulings Q0/Q1 folded (§8 RESOLVED).
Rev 1 (2026-12-08): first authoring pass. Based on `investigation.md`
rev 2 (the owner ruling plus the controller's wire-contract
verification). Every file:line below was re-read in this worktree at
`153523e2`. **The investigation's site census did not hold up against the
code** (§2.1): only 6 of its INSERT cites are production code. The real
production surface is 6 INSERTs plus 14 outbox-payload emission sites.
This spec scopes to the code as it is and lists, in §8, the two owner
confirmations needed before it can move to `Reviewed`.
Owner: Kurt VanDusen / Hermes Agent (Tessera)
Date: 2026-12-08
Lane: kanban card `t_5c3efdeb`, branch `lane/okf-v03-carry`.
Parent: PR #456 (`beed4d68`), whose spec §5 writer disposition created
this lane (`specs/2026-12-07-expo-llm-wiki-9230-adoption/spec.md` §5).
Authority: INTENT rule 12 ("The Rust side follows the engine's words"),
rule 13 (live brain), CONTRIBUTING §Change process.

## 1. Summary

Engine 9.23.0 (adopted in #456, V34 storage columns) can write
`stale_after_raw` and `okf_extra` on `llm_wiki_entries` and `llm_wiki_tasks`
through `wiki.ingestDocument`. CT's Rust writers neither read nor carry
the two columns. As a result:

- **Wire (the real, live gap):** every outbox snapshot that Rust builds
  through `wiki_fact_outbox_payload` (`commit.rs:1364`) or
  `wiki_task_outbox_payload` (`commit.rs:1421`) leaves both keys out.
  There are 14 production calls to the builders (§2.3).
- **Local row (narrow):** no production Rust path rewrites an existing
  row in place without these columns. Targeted UPDATEs leave them alone.
  Every production INSERT either creates a new id or, in exactly one
  case, re-creates a row from a bundle whose format cannot carry the
  fields (§2.2). So the local "silent drop" happens only on a bundle
  `Replace` import. That residual is disclosed and belongs to the OKF
  v0.3 importer lane (§6).

This PR does three things:
1. Both payload builders always emit both keys: a value, or an explicit
   `null`.
2. Every snapshot emitter reads the two columns from the row it
   snapshots.
3. Every production INSERT names both columns, so the local row and the
   payload agree by construction.

No DDL change: the columns have existed since V34
(`connection.rs:1457` `OKF_V03_MIRROR_VERSION = 34`; DDL
`okf_ddl.rs:54-55`, `:123-124`; column table `connection.rs:1631-1634`).

## 2. Evidence (verified in this worktree at `153523e2`)

### 2.1 Census correction: investigation site list vs. code

The investigation's INSERT cites are 14 lines, not the stated 16; the
count does not reproduce from the cited lines. Each cite, checked
against the file's `#[cfg(test)] mod tests` boundary:

| Cite | Statement | Location | Production? |
|---|---|---|---|
| `commit.rs:1902` | `INSERT INTO llm_wiki_entries` (`commit_fact_add`) | before tests mod `:3894-3895` | **yes**, new id (`:1845`) |
| `commit.rs:2345` | `INSERT INTO llm_wiki_entries` (`supersede_with_new_row`) | before `:3894` | **yes**, new id (`:2336`) |
| `commit.rs:2544` | `INSERT INTO llm_wiki_tasks` (`commit_task_add`) | before `:3894` | **yes**, new id (`:2541`) |
| `bundle_apply.rs:499` | `INSERT INTO llm_wiki_entries` (import) | before tests mod `:1267-1268` | **yes** (see §2.2) |
| `bundle_apply.rs:624` | `INSERT INTO llm_wiki_tasks` (import) | before `:1267` | **yes** (see §2.2) |
| `tasks.rs:100` | `INSERT INTO llm_wiki_tasks` (`create_task`) | before tests mod `:357-358` | **yes**, new id (`:78`) |
| `entities.rs:904`, `:914`, `:1467` | INSERTs | **inside** `mod tests` (`:897-898`) | **no**, test seeds |
| `restore_sync.rs:848`, `:855`, `:978`, `:1045`, `:1177` | INSERTs | **inside** `mod tests` (`:841-842`) | **no**, test seeds |

`entities.rs` has no production INSERT into either table; its production
code only SELECTs them (`:518`, `:532`, `:555`, `:630`). The production
restore path in `restore_sync.rs` is `reassert_entries` (`:650`) and
`reassert_tasks` (`:754`). These rebuild **outbox payloads** from rows
(`:717`, `:809`), not rows. They are in scope as payload emitters (§2.3,
Task 5).

**Whole-crate sweep.** I grepped every
`INSERT [OR …] INTO llm_wiki_(entries|tasks)` in `src-tauri/src` (222
hits, 47 files) against each file's test-module boundary. The six sites
above are the only production INSERTs. Every other hit is inside a
`mod *tests*` block, including `two_stage.rs:377-378`
(`#[cfg(test)] mod two_stage_test_support`) and `lib.rs`'s `*_tests`
modules. The only table-rebuild idiom (`…_rebuild RENAME TO`,
`schema_guard.rs:474-476`) is inside `schema_guard.rs`'s tests mod
(`:330`). `tools/` has two bench/calibration bins that seed synthetic
DBs (`calibrate_wisdom_gate.rs:156`, `semantic_search_bench.rs:260`).
They are not brain writers and are out of scope.

### 2.2 The six production INSERTs: what each actually does to existing rows

- `commit_fact_add` (`:1902`), `commit_task_add` (`:2544`), and
  `create_task` (`tasks.rs:100`) mint a fresh id. No prior row exists,
  so nothing can be dropped. Carrying here means binding explicit NULL
  and emitting explicit `null`.
- `supersede_with_new_row` (`:2345`) inserts a **new** row under a fresh
  id. The old row is only touched by `link_superseded_at`'s targeted
  temporal UPDATE (`:2269-2280`), which leaves the two columns intact.
  The new row already inherits `okf_type`, `area`, and `tier` from the
  target (`NewRowContent`, `:2229-2238`; tier at `:2301-2322`). It does
  **not** inherit `stale_after`, `lifecycle_status`, or the other OKF
  v0.2 columns. Whether the new row inherits `stale_after_raw` / `okf_extra` was
  owner question **Q1** — RESOLVED: no inheritance (§8).
- Bundle import (`bundle_apply.rs:499`/`:624`):
  - Merge mode skips existing ids (`fact_exists`, `:184-186`, used at
    `:450`).
  - Clone mode mints new ids (`:430-436`).
  - **Replace** mode hard-deletes the entity's rows
    (`clear_entity_content` `:1200` → `DELETE FROM llm_wiki_entries`
    `:1249`, `llm_wiki_tasks` `:1252`, with `Delete` outbox pushes
    `:1217-1237`). It then re-inserts them from the bundle.

  Replace is the **only** production path where an engine-written value
  on an existing id is lost locally. It is lost because the bundle
  profiles (`llm-wiki/1|2`) cannot carry the fields (`ParsedFact`
  `okf/fact_file.rs:13`, `ParsedTask` `okf/task_file.rs:23`, `WikiFact`
  `okf/types.rs:101`, `WikiTask` `okf/types.rs:152` have no such
  fields). Carrying values through an export→import round trip is the
  OKF v0.3 exporter/importer lane (§6). It is not fixable in this lane
  without adopting that profile.

### 2.3 Outbox payload emitters (the real surface)

The builders (`commit.rs:1364-1418`, `:1421-1461`) are `serde_json::json!`
literals with a fixed key set. Every `Option` param already serializes as
**key-present-with-`null`**. The house precedent for that promise is
`area`, asserted by `wiki_fact_outbox_payload_carries_area`
(`commit.rs:4306-4330`: "whole-repo area serializes null; key presence is
the §8.3 promise"). Neither builder has a `stale_after_raw` or
`okf_extra` key.

Production calls to the builders, 14 in total, grep-verified. Test calls
are only `commit.rs:4312`/`:4320`.

**New-row emitters** (fresh id or bundle-authoritative; a NULL is the
true value): 5 sites.

| Site | Path |
|---|---|
| `commit.rs:1948` | `commit_fact_add` → fact builder |
| `commit.rs:2556` | `commit_task_add` → task builder |
| `tasks.rs:112` | `create_task` → task builder |
| `bundle_apply.rs:539` | import fact → fact builder |
| `bundle_apply.rs:657` | import task → task builder |

**Snapshot emitters** (re-serialize an EXISTING row; must read the
columns): 9 builder calls.

| Builder call | Row SELECT feeding it | Path |
|---|---|---|
| `commit.rs:2190` | `:2048-2054` (tuple type `WikiFactRow` `:2015-2030`) | `commit_fact_update`, body unchanged (targeted UPDATE `:2175`) |
| `drafts.rs:71` (in `fact_row_outbox_payload`, `:37`) | `:44-49` | shared row→payload helper (callers below) |
| `areas_rename.rs:262` | `:242-247` | `areas rename` (targeted UPDATE `:220`) |
| `kind_retag.rs:308` | `:287-293` | `ct wisdom kind set` (targeted UPDATE `:258`) |
| `wisdom.rs:507` | `:418-423` | `update_wisdom_in_tx` (targeted UPDATE `:487`) |
| `tasks.rs:231` | `:172-177` | `set_task_status` (targeted UPDATE `:222`) |
| `tasks.rs:330` | `:267-272` | `archive_task` (targeted UPDATE `:321`) |
| `restore_sync.rs:717` | `:652-657` | `reassert_entries` (restore re-push) |
| `restore_sync.rs:809` | `:756-760` | `reassert_tasks` (restore re-push) |

`fact_row_outbox_payload` callers (all snapshot):
- `drafts.rs:142` (`promote_draft`)
- `commit.rs:2385` (supersede: new-row `Insert` + old-row `Update`)
- `contradiction.rs:260`
- `queue.rs:875` (confirm)
- `queue.rs:1108` (undeny)

`Delete` payloads are minimal tombstones. They are not snapshots and are
out of scope: `commit.rs:637` (call start; r1-m4 corrected from :641),
`:2444`; `bundle_apply.rs:1217`, `:1231`; `wisdom.rs:583` (call start;
r1-m4 corrected from :588).

**Why the targeted UPDATEs are in scope for their payloads (deviation
from the authoring brief's framing).** The brief scopes targeted UPDATEs
out as "carry-safe, non-rebuild". That holds for their **SQL**: they
never touch the two columns, and this PR does not change them. It does
**not** hold for their **outbox payloads**. Every targeted UPDATE above
re-emits a full-row snapshot through a builder.

Today those snapshots leave the keys out. Under the owner ruling, an
omitted key means **preserved-absent**, which is safe. Once the builders
always emit the keys (§3), a snapshot caller that passed `None` instead
of the row's value would emit an explicit `null`, which means **explicit
clear**. That would wipe a synced engine-written value on Postgres: a
regression strictly worse than today. So every snapshot emitter must
read the columns, and this follows from the ruling plus the mandated
emission shape. The local SQL of the targeted UPDATEs remains
out of scope:
- `commit.rs:2175`, `:2270`, `:2430`
- `tasks.rs:222`, `:321`
- `areas_rename.rs:220`, `kind_retag.rs:258`, `wisdom.rs:487`
- `drafts.rs:129`, `queue.rs:1100`

### 2.4 Wire contract (verified; restated from investigation rev 2, re-checked here)

- **CT transport is schema-blind.** `outbox/mod.rs` `fetch_pending`
  (`:101`) selects `payload` (`:111-113`) and parses it as opaque
  `serde_json::Value` (`:137-139`). It has no key filter and no key-set
  validation.
- **CT's own Postgres sink is an event log, not a row apply.**
  `outbox/postgres.rs:49-61` inserts each event verbatim as JSONB into
  `wiki_outbox_events` (`ON CONFLICT (id) DO NOTHING`). Nothing in this
  repo applies a payload to Postgres columns, so the
  preserved-absent / explicit-null **apply** happens entirely downstream
  in the cloud consumer.
- **Golden fixtures pin tests, not the wire.**
  - `outbox_format.rs:106` `entry_insert_payload()` and `:216`
    `entry_insert_params()` feed `push_*_matches_golden_fixture`
    (`:362-404`) through `push_and_assert` (`:348-352`), a
    self-referential round trip.
  - These tests never call `wiki_fact_outbox_payload` or
    `wiki_task_outbox_payload` (grep: zero builder references in
    `outbox_format.rs`), so adding builder keys cannot affect them.
  - **No golden-fixture regeneration is needed or permitted in this
    PR.**
- **Engine side**: the engine outbox passes payloads through verbatim
  (investigation rev 2 evidence item 2, against the installed
  `core-llm-wiki@9.23.0` dist). I did not re-verify this here, and
  nothing in this spec depends on it.

**Contract this PR documents.** For CT-emitted snapshot payloads of
`entries` and `tasks` (`Insert` and `Update`), both keys are **always
present**:

- `"stale_after_raw": <string>` or `null`
- `"okf_extra": <string>` or `null`

A `null` means the column is NULL **in the row CT snapshotted** and is
an explicit clear for the downstream apply. CT never uses key omission
to encode NULL. Under the owner ruling, a payload that **lacks** the keys
is therefore, by construction, from a pre-carry CT build or another
older peer, and the cloud consumer must treat it as preserved-absent.
That makes the two cases decidable from the payload alone. The
Postgres-side apply is a companion cloud-consumer adoption outside this
repo (§6).

### 2.5 Observed pre-existing analog (disclosed, out of scope)

`wiki_fact_outbox_payload` hard-codes `"last_accessed_at": null` and
`"access_count": 0` (`commit.rs:1414-1415`), and `kind_retag` overrides
them at its call site (`kind_retag.rs:335-337`). Under the ruling's
semantics that hard-coded `null` is a fabricated clear of a column the
builder never read. This PR does not change it. It is flagged as a
follow-up candidate because it is the same hazard class this spec guards
against for the new keys.

## 3. Design

### 3.1 Emission shape (binding)

- **JSON payload.** Both builders emit `"stale_after_raw"` and
  `"okf_extra"` on every call. A non-NULL column serializes as a JSON
  **string**, verbatim from the TEXT column. `okf_extra` is **not**
  parsed into an object; it rides as a string, the same way
  `okf_sources` and `okf_verified` do (`commit.rs:1403-1404`). A NULL
  column serializes as **key-present `null`**. The builders never omit
  either key. This is the `area` precedent (§2.3).
- **Local SQL.** Every production INSERT names both columns explicitly
  and binds them from the **same** value the payload uses. Column and
  payload agree by construction, mirroring the `area` / `okf_type`
  parity comments at `commit.rs:1958-1960` and `:1974-1976`. A SQL NULL
  bind is the local form of "no value". Locally there is no
  omitted-vs-null distinction, because the INSERT names every column.

### 3.2 The carry value type: no fabricated nulls

Introduce a carry struct in `commit.rs` next to `FactTemporal`:

```rust
/// OKF v0.3 storage columns (engine migration v20, CT V34), carried
/// verbatim. Deliberately NO `Default` impl and PRIVATE fields: a
/// snapshot emitter must read the row (`from_row`), never default or
/// mint a NULL pair (struct-literal bypass killed; review r1-M1/r2).
pub(crate) struct OkfV03Cols {
    stale_after_raw: Option<String>,
    okf_extra: Option<String>,
}
impl OkfV03Cols {
    /// The ONLY constructors + accessors (all `pub(crate)`):
    /// `absent_at_writer()` — the writer is the authority for the row's
    /// full content and holds none: a fresh-id INSERT, or a bundle
    /// import whose profile cannot carry v0.3 fields. NEVER legal at a
    /// snapshot emitter (spec §2.3) — there it fabricates an explicit
    /// clear on the wire.
    pub(crate) const fn absent_at_writer() -> Self {
        Self { stale_after_raw: None, okf_extra: None }
    }
    pub(crate) fn from_row(r: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            stale_after_raw: r.get(first)?,
            okf_extra: r.get(first + 1)?,
        })
    }
    pub(crate) fn stale_after_raw(&self) -> Option<&str> { self.stale_after_raw.as_deref() }
    pub(crate) fn okf_extra(&self) -> Option<&str> { self.okf_extra.as_deref() }
}
```

- Both builders gain one trailing param, `okf_v03: &OkfV03Cols`. The
  `#[allow(clippy::too_many_arguments)]` already exists. The signature
  change is compile-atomic: the compiler enumerates every caller, so no
  emitter can be missed silently.
- **Audit invariant (review gate, r2 form — binding).** The call FORM
  is fixed by this spec: `OkfV03Cols::absent_at_writer()` is written
  INLINE at BOTH the INSERT bind and the builder call of each site —
  never via a shared `let` (a per-function `let` would halve the hits
  and gut the gate). The pre-edit line numbers below are for locating
  the site today; the GATE identifies each site by file + function
  because the lines shift as the edit adds binds above them:
  - `commit.rs` `commit_fact_add` — INSERT bind + builder call
    (pre-edit `:1902` / `:1948`)
  - `commit.rs` `supersede_with_new_row` — INSERT bind (pre-edit
    `:2345`; Q1 do-not-inherit, owner 2026-12-08)
  - `commit.rs` `commit_task_add` — INSERT bind + builder call
    (pre-edit `:2544` / `:2556`)
  - `tasks.rs` `create_task` — INSERT bind + builder call (pre-edit
    `:100` / `:112`)
  - `bundle_apply.rs` entry import — INSERT bind + builder call
    (pre-edit `:499` / `:539`)
  - `bundle_apply.rs` task import — INSERT bind + builder call
    (pre-edit `:624` / `:657`)
  Total: **17 production hits** at 11 sites — each INSERT bind
  carries TWO hits (the inline form writes the constructor once PER
  COLUMN: `.stale_after_raw()` and `.okf_extra()` are two separate
  `absent_at_writer()` calls on one bind) and each builder call ONE,
  so 6 binds × 2 + 5 builders × 1 = 17. Per-function expected counts:
  `commit.rs` `commit_fact_add` 3, `supersede_with_new_row` 2,
  `commit_task_add` 3, `tasks.rs` `create_task` 3, `bundle_apply.rs`
  entry import 3, task import 3 (verified against the landed
  implementation `ffc7e321`; impl review r1, 2026-12-08). Test hits do
  not count against the
  gate: the §7.1 step-5 procedure discards every hit at or below the
  file's `#[cfg(test)]` line **at audit time** (the pre-edit cutoffs —
  `commit.rs:3894`, `drafts.rs:156`, `queue.rs:1124`,
  `bundle_apply.rs:1267`, `tasks.rs:357`, `wisdom.rs:599`,
  `areas_rename.rs:336`, `kind_retag.rs:410`, `restore_sync.rs:841`,
  `entities.rs:897` — are locators only and move as the edit lands);
  every remaining hit must map to the function list above. Any other
  non-test hit is a review-blocking defect — and with private fields +
  only two constructors, a NULL pair can no longer be minted any other
  way.
- `from_row` reads with `r.get::<_, Option<String>>`. That is the same
  read posture as the existing `okf_sources` / `okf_verified` columns,
  so a non-UTF-8 value fails the transaction the same way those columns
  do today (§7).
- Snapshot SELECTs **append** `stale_after_raw, okf_extra` as the last
  two columns, so no existing column index renumbers. Tuple-typed reads
  grow by two (`commit.rs:2015-2030`, `wisdom.rs` tuple around
  `:415-469`, `tasks.rs:180-195`/`:275-293`, `restore_sync.rs:763-803`).
  Struct-typed reads gain a field (`restore_sync.rs:659-683`).

## 4. Tasks

**RED-first convention.** For each task:
1. Write the test first, against **current main**.
2. Run it and capture the failing assertion output in `LEDGER.md`
   (the RED receipt).
3. Then implement.

Every RED test below drives a **production entry point**, not the
builders directly, so it compiles on main and fails on a runtime
assertion (the key is absent), not on a compile error. Engine-written
values are simulated with a raw-SQL
`UPDATE … SET stale_after_raw = 'sometime next quarter', okf_extra = '{"x-custom":"v"}'`
on a scratch `open_in_memory()` DB. Payloads are read back from
`llm_wiki_outbox` by `record_id`, latest row. Assertions use
`payload.as_object().unwrap().contains_key(k)` for presence and compare
values exactly.

A test labelled **GUARD** passes on main. It pins local-row
preservation that must not regress, and it is not a RED receipt.

### Task 1: `commit.rs` builders + accept/supersede/update emitters

Changes:
- Add `OkfV03Cols` (§3.2). Add the `okf_v03` param and two `json!` keys
  to `wiki_fact_outbox_payload` (`:1364`) and `wiki_task_outbox_payload`
  (`:1421`).
- `commit_fact_add` (INSERT `:1902-1907`, builder call `:1948`): the
  column list gains `stale_after_raw, okf_extra`. VALUES gains `?16, ?17`,
  bound from `OkfV03Cols::absent_at_writer()` written INLINE, and the
  constructor written INLINE again at the builder call `:1948` (audit
  form: no shared `let`, §3.2).
- `commit_task_add` (INSERT `:2544-2547`, builder call `:2556`): same
  shape. VALUES `(… , NULL, NULL, ?6, ?7)` bound from
  `OkfV03Cols::absent_at_writer()` written INLINE, and the constructor
  written INLINE again at the builder call `:2556` (audit form, §3.2).
- `commit_fact_update`, body-unchanged arm (builder call `:2190`):
  append the two columns to the SELECT at `:2048-2052`, extend
  `WikiFactRow` (`:2015-2030`) and the destructure, and pass
  `&OkfV03Cols` read from the row. The targeted UPDATE at `:2175` is
  **unchanged**.
- `supersede_with_new_row` (INSERT `:2345-2350`): the column list gains
  the two columns. Bind `OkfV03Cols::absent_at_writer()` — **Q1 RESOLVED
  (do-not-inherit, owner 2026-12-08)**, matching the non-inheritance of
  `stale_after` (§2.2); the superseded old row preserves its values
  locally and its `Update` snapshot carries them.

  Both outbox rows go through `fact_row_outbox_payload` (`:2385`;
  Task 2).
- Update the test call sites `:4312`/`:4320` for the new param, and add
  `wiki_fact_outbox_payload_carries_okf_v03_keys` /
  `wiki_task_outbox_payload_carries_okf_v03_keys` (value → string;
  `absent_at_writer()` → key present + `null`). These are shape tests
  written with the implementation, not RED receipts.

RED tests, all in `commit.rs` `mod tests`:
- `fact_update_metadata_payload_carries_engine_written_okf_v03`: seed an
  entry, apply the engine-written UPDATE, run `commit_fact_update` with
  the body unchanged, and assert the `Update` payload carries both
  values. **RED on main** (keys absent). Add a **GUARD** in the same test
  that the local row still holds both values.
- `supersede_old_row_update_payload_carries_okf_v03`: run a
  body-changing `fact_update` on an engine-written target. Assert:
  - the old row's `Update` payload carries both values (RED);
  - the new row's `Insert` payload has both keys present, `null` under
    the Q1 ruling — do-not-inherit (RED: absent on main);
  - **GUARD**: the old row's local columns are intact.
- `fact_add_and_task_add_payloads_emit_okf_v03_keys_as_null`: assert key
  presence with `null` on both `Insert` payloads. **RED on main.**

### Task 2: `drafts.rs` shared row→payload helper (5 snapshot callers)

Changes:
- `fact_row_outbox_payload` (`drafts.rs:37`): append the two columns to
  the SELECT at `:44-49`.
- Build `OkfV03Cols::from_row(r, 20)` and pass it at `:71`.

No caller edits are needed (`drafts.rs:142`, `commit.rs:2385`,
`contradiction.rs:260`, `queue.rs:875`, `queue.rs:1108`); they inherit
the fix.

RED tests:
- `promote_draft_payload_carries_engine_written_okf_v03` (`drafts.rs`
  `mod tests`, `:156-157`): seed a draft entry plus engine values, run
  `promote_draft`, and assert the `Update` payload carries both values.
  **RED on main.**
- A dedicated test `queue_confirm_okf_v03_carries_keys`
  wrapping the one-line assertion on the queue confirm path (`queue.rs`
  `mod tests`, `:1124-1125`), so the helper's most-used caller is
  pinned end-to-end AND its RED receipt is capturable by the §7.1
  step-1 `okf_v03` name filter. **RED on main.**

### Task 3: `bundle_apply.rs` import INSERTs

Changes:
- Entry INSERT (`:499-507`): the column list gains
  `stale_after_raw, okf_extra`. VALUES grows to `?24, ?25`, bound from
  `OkfV03Cols::absent_at_writer()` written INLINE, and the constructor
  written INLINE again at the builder call `:539` (audit form: no
  shared `let`, §3.2).
- Task INSERT (`:624-630`): same. VALUES `?19, ?20`, bound INLINE, and
  the constructor written INLINE again at the builder call `:657`
  (audit form: no shared `let`, §3.2).
- Add a comment at both binds: the `llm-wiki/1|2` profiles cannot carry
  v0.3 fields. Carrying them is the OKF v0.3 importer lane (#456 spec
  §5), which will swap `absent_at_writer()` for parsed values.

Tests:
- RED: `import_payloads_emit_okf_v03_keys_as_null` (merge or clone of a
  new id): both keys present with `null` in the `Insert` payloads.
  **RED on main.**
- Characterization: `bundle_replace_import_okf_v03_explicit_null_is_intended`
  (renamed so the §7.1 step-1 `okf_v03` receipt filter captures it).
  Seed an engine-written row, run a Replace import of the same id, and
  assert three things:
  - the local columns are NULL;
  - the stream contains the `Delete` and then an `Insert` with explicit
    `null` keys;
  - local and replica therefore agree.

  This pins the §2.2 disclosed residual as **intended** behaviour. It is
  RED on main only for key presence; the local-NULL half is GUARD.

### Task 4: `tasks.rs` create / status / archive

Changes:
- `create_task` INSERT (`:100-103`): the column list gains the two
  columns. VALUES `(…, NULL, NULL, ?6, ?7)` bound from
  `OkfV03Cols::absent_at_writer()` written INLINE, and the constructor
  written INLINE again at the builder call `:112` (audit form: no
  shared `let`, §3.2).
- `set_task_status`: append the two columns to the SELECT at
  `:172-175`, grow the tuple (`:180-195`) and the destructure
  (`:199-214`), and pass them at `:231`. The UPDATE at `:222` is
  **unchanged**.
- `archive_task`: same shape at SELECT `:267-270`, tuple `:275-293`,
  destructure `:297-315`, builder `:330`. The UPDATE at `:321` is
  **unchanged**.

RED tests (`tasks.rs` `mod tests`, `:357-358`):
- `set_task_status_payload_carries_engine_written_okf_v03` (RED).
- `archive_task_payload_carries_engine_written_okf_v03` (RED).
- `create_task_payload_emits_okf_v03_keys_as_null` (RED).

### Task 5: `restore_sync.rs` restore re-push, plus the cfg(test) verification

Changes:
- `reassert_entries`: append the two columns to the SELECT at
  `:652-656`, add them to `struct Row` (`:659-683`), read them at
  `OkfV03Cols::from_row(r, 25)` (r1-m2: the SELECT ends
  `valid_from, superseded_by, superseded_at` with
  `FactTemporal::from_row(r, 22)` at `:687` reading 22-24, so the new
  pair starts at 25), and pass them at `:717`.
- `reassert_tasks`: SELECT `:756-760`, tuple `:763-805`, builder `:809`.

Verification result (recorded here; no code change): the five
investigation cites (`:848`, `:855`, `:978`, `:1045`, `:1177`) are
fixture seeds inside `#[cfg(test)] mod tests` (`:841-842`), not
production restore writes. This spec does not change them, except to
extend `seed()` (`:846-859`) if the RED test below needs engine-written
values in its fixture.

RED test:
- `reassert_payloads_carry_engine_written_okf_v03`: seed engine values
  on one entry and one task, run the reassert path (r1 review note:
  open the fixture DB through the same migration path `run_pending`
  uses — `reassert_*` already assumes a migrated DB for V30+ columns),
  and assert both re-pushed `Insert` payloads carry the values. A second row with NULLs
  must carry key-present `null`. **RED on main.**

### Task 6: remaining snapshot emitters (`areas_rename.rs`, `kind_retag.rs`, `wisdom.rs`)

Changes:
- `areas_rename.rs`: append to the SELECT at `:242-245` and pass
  `OkfV03Cols::from_row(r, 22)` at `:262`.
- `kind_retag.rs`: append **after** `last_accessed_at, access_count`
  (`:287-291`), so the Q5 override indices `22`/`23` (`:336-337`) stay
  valid. Pass `from_row(r, 24)` at `:308`.
- `wisdom.rs`: append to the SELECT at `:418-421`, grow the tuple and
  destructure (around `:430-469`), and pass at `:507`.

RED tests, one per module in its existing `mod tests`
(`areas_rename.rs:336`, `kind_retag.rs:410`, `wisdom.rs:599`). Each
seeds engine values, runs the verb, and asserts the `Update` payload
carries both values. **RED on main.**

### Task 7: `entities.rs`, verified no production change

All three investigation cites (`:904`, `:914`, `:1467`) are inside
`#[cfg(test)] mod tests` (`:897-898`). `entities.rs` has no production
write to either table (§2.1). No code change and no test.

### Out-of-scope test fixtures

The investigation's fixture list (`wisdom_match.rs`, `bundle_io.rs`
`:274`/`:280`, `bundle_apply.rs` `:1310`+, `entities.rs` `:1085`+,
`wisdom_kind.rs` `:328`/`:692`/`:941`, `prompt_drop.rs:634`,
`embed_scheme.rs:699`, `cloud_bridge/mod.rs:570`, `okf_migration.rs`)
is **not edited**. Those seeds insert partial column lists into tables
whose new columns are nullable, so they stay valid. They are touched
only where a task's RED test needs a seed, which is named in that task.

## 5. Delivery shape

One PR (draft until implemented) carrying `spec.md`, `plan.md`,
`LEDGER.md`, and the implementation.

- **Commit 1**, `feat(db): carry stale_after_raw/okf_extra through Rust
  writers and outbox snapshots`. Tasks 1–6 in a single commit, because
  the builder signature change is compile-atomic across all 14 callers.
  The RED receipts are captured in `LEDGER.md` from a tests-only working
  state on main before the implementation edits. Every commit is
  CI-green.
- **Cleanup commit** (same PR):
  - delete `plan.md` and `LEDGER.md`;
  - set the spec status to `Implemented`;
  - no `docs/ROADMAP.md` done mark (no roadmap step references this
    card; grep-verified).
- **Release note:** a `feat` commit cuts a minor version under
  `.releaserc.json`, as the draft release (#456 precedent).

## 6. Non-goals and deferred work

- **OKF v0.3 exporter/importer profile** (#456 spec §5): CT's bundle
  export does not write these fields, and the import cannot read them.
  Consequently an export→Replace-import round trip clears them (§2.2,
  pinned by Task 3's characterization test). That lane replaces
  `absent_at_writer()` at the bundle binds with parsed values.
- **Postgres-side apply** of preserved-absent / explicit-null: a
  companion cloud-consumer adoption outside this repo. CT's sink is an
  event log (§2.4). This PR documents the contract and does not
  implement the server apply.
- **Golden-fixture regeneration**: none. The fixtures do not touch the
  builders (§2.4). If a task appears to need a fixture edit, stop and
  escalate; it means the premise in §2.4 is wrong.
- **Targeted UPDATE SQL**: unchanged (§2.3). Only their payload inputs
  change.
- **Builder hard-coded `last_accessed_at: null` / `access_count: 0`**
  (§2.5): a follow-up candidate, not this PR.
- **Rust readers** surfacing the columns (UI, MCP, export): not in this
  lane. Carry only.

## 7. Test plan, risks, rollback

### 7.1 Test plan (CI-verbatim, on the PR head)

Guardrails before every cargo run:
- `pgrep -af cargo` is empty.
- Claim `~/.hermes/resource-coordination/heavy-build.owner`.
- `export CARGO_TARGET_DIR=/mnt/kv-work/ct-okf-carry/.cargo-shared-target`
  (absolute; AGENTS.md).
- `df -h /mnt/kv-work` shows ≥30G free.
- On `Bus error` or `ENOSPC`: STOP and report. Never delete caches.

Commands:
1. RED receipts: run the new tests on the tests-only state over main,
   filtering by name, e.g.
   `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server okf_v03 -- --test-threads=1`.
   Record each failing assertion in `LEDGER.md`. Every RED test must
   fail on key absence (GUARD halves pass).
2. `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings`
   (`ci.yml:102`).
3. Full suite, CI form (`ci.yml:112`):
   `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1`.
   src-tauri is a standalone crate (not a cargo workspace), hence
   `--manifest-path`.
4. Outbox gate (`ci.yml:152`):
   `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --lib outbox -- --test-threads=1`.
5. The audit procedure (§3.2): run
   `rg -n 'OkfV03Cols::absent_at_writer' src-tauri/src`, then for each
   file discard every hit AT OR BELOW that file's `#[cfg(test)]`
   line-number cutoff (a `grep -v ' mod tests'` can never match — the
   matching line never contains that string; this was review r2's
   finding). Every surviving hit must map to the 11-site file+function
   list in §3.2 at its per-function expected count (bind = 2 hits,
   builder = 1; **17 production hits total**); any other hit or count
   mismatch is a review-blocking defect.
6. Not required: `engine_source_ref_gate` (no engine bump), `tools/`
   (no shared code touched).

Known parallel-run flakes: `outbox::sync_batch_tests` (3 tests) and
`strict_embed_command_tests::search_vault_returns_exactly_the_refusal_constant`.
The serial `--test-threads=1` rerun is the canonical receipt.

All tests use `open_in_memory()` or temp dirs (INTENT rule 13). The live
`~/.brain/brain.db` (still 3.33.1 / V33) is never opened.

### 7.2 Risks

- **A missed snapshot emitter would emit a fabricated `null`, which is
  an explicit clear on the wire.**
  - Mitigation: the compile-atomic signature, the absence of a `Default`
    impl, the §3.2 audit grep, and a RED test per emitter family.
  - Residual: a future emitter that hand-builds JSON instead of calling
    a builder. None exists today (grep for `"stale_after"` finds only
    the two builders; §2.3).
- **SELECT index drift** when appending columns. Mitigation: append-only
  (§3.2), and the `kind_retag` index ordering is pinned in Task 6.
- **Non-UTF-8 TEXT** in either column fails the write transaction, the
  same as the existing `okf_sources` and `okf_verified` reads. The
  engine writes valid strings, so this is accepted at the same posture.
- **Downstream consumer not yet on the ruling.** A consumer doing
  full-row replace already loses values today when keys are omitted.
  This PR strictly improves that (values now ride the wire). The
  explicit-`null` emissions are true NULLs of the snapshotted row.

### 7.3 Rollback

- A single `git revert` of the feat commit is CI-green. There is no
  DDL, no migration, and no stamp: the columns are nullable and V34 is
  untouched.
- There is no binary-plane hazard (unlike #456 §7): the schema guard's
  column sets do not change.
- After a revert, CT payloads go back to omitting the keys, which is
  preserved-absent under the ruling and therefore safe for any consumer
  that implements it.
- Rows written while the carry was live keep their values; nothing needs
  migrating.

## 8. Owner questions — RESOLVED (rev 2, owner 2026-12-08)

Both questions were answered by the owner as recommended; recorded here
verbatim-in-substance and folded into the body (§2.2, §3.2, Task 1).

- **Q0 — scope reading of "all 16 writers": CONFIRMED.** Scope to the
  6 production INSERTs + all 14 outbox payload emitters (5 new-row
  emitters + 9 snapshot emitters), leaving the `#[cfg(test)]` seed
  INSERTs untouched. The census verification + the `OkfV03Cols`
  no-`Default` design with the `absent_at_writer()` rg audit invariant
  close the fabricated-clear hazard.
- **Q1 — supersede inheritance: CONFIRMED do-NOT-inherit.**
  `supersede_with_new_row` (`commit.rs:2345`) binds
  `OkfV03Cols::absent_at_writer()` on the newly minted replacement row,
  matching `stale_after` and the other OKF v0.2 columns; the superseded
  old row preserves its `stale_after_raw` / `okf_extra` values locally
  and in its `Update` outbox snapshot.