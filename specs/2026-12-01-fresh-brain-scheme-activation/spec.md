# Spec — #414: activate the `instr1` read scheme on read-write brain open (Direction D)

**Date:** 2026-12-01
**Status:** Implemented (2026-12-03) — PR #432 green: full CI-recipe gate
2516/0 + clippy clean locally; CI all checks SUCCESS on `f5404d51`
(rust-ubuntu/rust-macos red resolved by the fallout-addendum commit).
Previously: Reviewed (r6) — Tier-4 gate CLOSED (delta APPROVE WITH NITS, 2026-12-01)

**Revision history** (newest first)
- r6 (2026-12-01): T4 DELTA VERDICT: APPROVE WITH NITS ($1.49/10t, receipt
  `spec-fable-t4-delta.json`) — all r4 folds confirmed resolved line-by-line;
  4 nits folded controller-side with pre-specified fixes: m1 8b §8 row split
  (message `--two-stage` delivers via cell-1 v1 fallback 0.63, `:1827-1830`;
  activity stays uncalibrated); m2 I1(c) entry point pinned
  (`two_stage_pre_embed_check` + `QueryKind::Activity`, cell 2 +
  `TwoStageEmbedPlan::None`, `temp_env`-scoped stub); m3 Err-row notice
  qualified to "only if step 3 ran"; m4 §11 waiver wording updated. RR2/RR3
  cites verified (doctor exports, `ct_write_cmds.rs`, `raw` asserts).
  TIER-4 GATE CLOSED. Status flipped Draft → Reviewed (T4 = final
  spec-approval gate). Next: plan authoring.
- r5 (2026-12-01): Tier-4 Fable gate fold (REQUEST CHANGES, 0 BLOCKER / 2
  MAJOR / 6 MINOR, $2.91/31t; receipt `spec-fable-t4.json`, scratch copy
  `~/.hermes/cache/scratch/ct414-spec-review/`). The reviewer confirmed the
  mechanism; the fold is spec text and test plan only. M1 (the activity gate
  still abstains after the flip — §8, Problem, Out of scope, I1, acceptance),
  M2 (test fallout is deterministic, not only parallel — Files touched), and
  m1-m6 folded, tagged `(r5-…)`. RR1 (#265 mechanism-4 text verified, §3.1),
  RR2 (`lib.rs:4707` app-startup open added to H1) and RR3 (I9 accepts both
  failure paths) answered in place.
- r4 (2026-12-01): benchmark waiver GRANTED by the owner (in-thread msg
  `1577429400364777525`), rationale recorded verbatim in §"Open questions"
  item 2; the ruling's precondition assumption verified against the §1 probe
  predicate. No owner open questions remain. Spec goes to the Tier-4 gate.
- r3 (2026-12-01): cycle-3 delta re-review fold (APPROVE WITH NITS, $0.68/19t;
  receipt `spec-opus-r2-delta.json`). m1 `AppDb::open` routed through
  `open_with_config_without_activation` (no callers today; keeps a future
  maintenance bin off the hook); m2 helper logs via unconditional
  `eprintln!` (the `tracing` subscriber exists only under the non-default
  `mcp-server` feature); m3 `SkippedSchemeUnreadable` logs a once-per-process
  warning; n1 implementer audit list replaces the test-module count; n2 I9
  wording pinned to the production `SQLITE_OPEN_READ_WRITE` path. 3-3 cycle
  COMPLETE — verdict stable at APPROVE WITH NITS across cycles 2 and 3.
- r2 (2026-12-01): cycle-2 Opus review fold (APPROVE WITH NITS, $1.92/41t;
  `.hermes/spec1/` receipt `spec-opus-r1.json`, scratch copy
  `~/.hermes/cache/scratch/ct414-spec-review/`). m1-m7 and n1-n3 folded,
  tagged inline `(r2-mN)` / `(r2-nN)`. The RESEARCH_REQUEST is answered with
  the #265 mechanism-4 cite (§3). The review confirmed two points against the
  code: (a) the constraint-1 no-marker reasoning holds (the step-2 skip plus
  no write on refusal means a marker could only affect the downgrade case);
  (b) the §1 safety order (unlocked probe, then the locked recount inside
  `activate_instr1`) is correct.
- r1 (2026-12-01): initial Draft.
**Branch:** lane-414-fresh-brain-scheme
**Priority:** P1. Every fresh brain on a calibrated external profile recalls
nothing on its semantic surfaces until an operator runs a manual command. A
documented workaround exists (the E7 operator contract), so this is not P0.

**Issue:** equationalapplications/curated-thoughts#414
**Investigation:** `specs/2026-12-01-fresh-brain-scheme-activation/investigation.md` (r5)
**Owner ruling:** Q1 = Direction D with three pinned constraints (investigation
§"Owner ruling — Q1", verbatim). This spec implements that ruling. It does not
re-open it.

### Terms used in this spec

- **Read scheme** — the value of `llm_wiki_meta.wisdom_active_scheme`. Readers
  filter candidate rows by it.
- **Unstamped row** — a live row (`deleted_at IS NULL`) with a non-null
  `embedding_blob` whose `embed_scheme` is not `instr1`. This is exactly the
  row set that `count_unstamped_entries` counts (`embed_sweep.rs:279-287`).
- **Calibrated profile** — an embed profile whose `instr1` gate key
  (`gate_model_key_for_scheme(profile, stub, Scheme::Instr1)`,
  `wisdom_match.rs:265-271`) has a row in `WISDOM_GATE_FLOORS`
  (`wisdom_match.rs:88-137`).
- **Flip-eligible brain** — a brain whose read scheme is `raw`, whose profile
  is calibrated, and which holds zero unstamped rows.
- **Open-time activation** — the new step this spec adds (Direction D). It
  runs the existing `activate_instr1` check when a read-write host opens a
  brain.
- **Hook point** — one production call site that runs open-time activation.

## Problem

A brain that reads `raw` while all its entries carry the `instr1` stamp
returns nothing on its semantic read surfaces. The readers filter candidates
by the read scheme, and no `raw` rows exist.

Live repro (investigation §Reproduction, ct-3.22.0, scratch brain, external
profile `qwen/qwen3-embedding-4b`; transcript at
`/mnt/kv-work/scratch/tmp/ct414-repro/repro-table.txt`):

| Probe | read scheme `raw` (fresh) | after manual `activate instr1` |
|---|---|---|
| `ct wisdom scheme status` | `raw`; raw: 0, instr1: 5 | `instr1`; raw: 0, instr1: 5 |
| `ct wisdom match` on the deposited fact's own wording | gate `raw closed 0` | gate `instr1 open 2` (0.8374 / 0.7230, floor 0.64) |
| `ct recall --json` | wiki 5, chunks 3 | wiki 5, chunks 3 (no scheme filter on this path) |

The librarian wrote 5 `instr1` rows into a brain that reads `raw`. The gate
found zero candidates. The same query scores 0.84 after a manual flip.

Affected surfaces (investigation §Affected surfaces, verified):

- `ct wisdom match`, the **message** gate (the #265 v1 surface). This is CTI
  live message delivery (r5-M1).
- The **activity** gate (`ct wisdom match --path|--command|--pattern`, CTI
  activity delivery, issue #282) is silent too. This spec does NOT make it
  deliver. After the flip it moves from `raw closed 0` to
  `gate_uncalibrated`, because `WISDOM_GATE_FLOORS` has no
  `:activity:instr1` rows (`wisdom_match.rs:88-137`; §8) (r5-M1).
- MCP `wiki_search` / `wiki_context` — the sidecar recall surface for agents
  (`tool_dispatch.rs:224-226`, `:258-270` → `wiki_graph.rs:417-431`).
- Not affected: the `ct recall` wiki leg (text match, no scheme), chunk
  search, `ct wiki list`, `ct wiki get`.

Affected brain classes:

- **Fresh brains on a calibrated external profile** (4b since V27; 8b since
  #417). The message gate and MCP `wiki_search` are silent until a manual
  activation (r5-M1).
- **Brains emptied by the clear-branch vault switch.** The switch deletes all
  entries and keeps the `raw` read scheme (`db/queries.rs:212-232`; the
  meta-keep test at `db/queries.rs:1019-1035`). The next librarian write
  stamps `instr1`, and the brain goes silent again.
- **Brains restored from a pre-fix `.bak`.** A restore installs the whole file
  (`lib.rs:2298-2361`), so it brings back the `raw` read scheme with `instr1`
  rows.
- **Literal default installs** (`local:nomic-embed-code`). MCP `wiki_search`
  is silent. The gate abstains (`gate_uncalibrated`) before and after any
  flip, because no floor row exists for that profile under either scheme.

INTENT rule 10 states that every live fact is recallable on demand. INTENT
rule 3 states that an ingested fact is live and recallable. A silent brain
breaks both rules for facts that the librarian already ingested.

## Root cause

The mismatch is a property of the V27 cutover shape. It is not a regression.
The chain (investigation §Code-level root cause, verified on `bb46486f`):

1. **V27 seeds the read scheme `raw` once, at column-add time.** V27 adds
   `embed_scheme` with default `'raw'`, backfills `raw`, and seeds
   `wisdom_active_scheme = 'raw'` with `INSERT OR IGNORE`
   (`connection.rs:1083-1120`). The seed runs only in the call that adds the
   column. A missing key also reads as `raw` (`embed_scheme.rs:118-130`).
2. **Every runtime writer stamps `instr1`. No `raw` write path exists.**
   `WRITE_SCHEME = "instr1"` (`embed_scheme.rs:33`). The NULL sweep stamps it
   (`embed_sweep.rs:99-104`), the scheme sweep stamps it
   (`embed_sweep.rs:257-268`), and the fact and wisdom writers stamp it
   (`db/commit.rs:1751`, `db/wisdom.rs:490`).
3. **Readers filter by the read scheme.** `scheme_filter_sql` emits
   ` AND embed_scheme = '<scheme>'` (`embed_scheme.rs:212-217`). Each reader
   resolves the scheme once per request (`embed_scheme.rs:179-198`). On a
   never-activated brain the filter is `raw` against an all-`instr1` table.
   The result is zero candidates.
4. **The only flip is manual.** `activate_instr1` (`embed_scheme.rs:240-264`)
   accepts only `instr1`. It takes `BEGIN IMMEDIATE`, counts unstamped rows,
   and flips the meta key only when the count is zero
   (`activate_instr1_locked`, `embed_scheme.rs:267-281`). Nothing calls it
   except the operator command `ct wisdom scheme activate`
   (`tools/src/queries.rs:1782-1805`).
5. **The doctor cannot show the state.** The doctor resolves the floor of the
   current read scheme (`doctor/mod.rs:163-179` →
   `wisdom_match.rs:292-313`). On an 8b brain the `raw` key has a floor row,
   so the warning is quiet while recall is empty. The E7 ruling declined new
   warning code for this.

An empty table with a `raw` seed is not self-consistent. The first runtime
write makes it a silent brain. A fresh install reaches this state, and so
does any brain that loses its rows while it keeps the seed.

## Proposed change

Direction D, as the owner ruled. A read-write host that opens a brain runs
the existing fail-closed `activate_instr1` check when the read scheme is
still `raw`. The check flips the read scheme to `instr1` only on a
flip-eligible brain. On every other brain it writes nothing.

### 1. The open-time activation function

Add one public function to `src-tauri/src/embed_scheme.rs`, next to
`activate_instr1`:

```rust
pub enum OpenActivation {
    Activated { gate_key: String },              // flip executed (r2-n1)
    SkippedReadOnly,                             // constraint 2
    SkippedPreV27,                               // no embed_scheme column
    SkippedSchemeUnreadable,                     // unknown stored value
    SkippedAlreadyInstr1,                        // steady state
    SkippedProfileUnavailable,                   // config load failed
    SkippedProfileUncalibrated { gate_key: String }, // constraint 3
    SkippedUnstampedRows,                        // constraint 3, unlocked probe
    AlreadyActive,                               // race: another host flipped
    Refused { outstanding: usize },              // race: a row landed
}

pub fn activate_instr1_on_open(
    conn: &Connection,
    load_profile: impl FnOnce() -> anyhow::Result<EmbedProfile>,
    stub: Option<&str>,
) -> anyhow::Result<OpenActivation>
```

The function must run these steps in this order. Each step that returns
must return before the next step starts.

1. If `conn.is_readonly(DatabaseName::Main)?` is true, return
   `SkippedReadOnly`.
2. Resolve the read scheme in three sub-steps, so that a bad stored value
   and an I/O failure stay distinct (r5-m2). `resolve_reader_scheme`
   (`embed_scheme.rs:179-198`) can return `Err` for both, so the function
   must not call it as one unit and map every `Err` the same way.
   - 2a. Read the columns of `llm_wiki_entries`
     (`ddl_compat::existing_columns`). An error propagates as `Err`. No
     `embed_scheme` column returns `SkippedPreV27`.
   - 2b. Read the stored `wisdom_active_scheme` value as `Option<String>`,
     with the same query as `read_scheme` (`embed_scheme.rs:119-125`). An
     error propagates as `Err`. A missing key means `raw`.
   - 2c. Parse the value with `Scheme::parse`. A parse failure returns
     `SkippedSchemeUnreadable`. `Scheme::Instr1` returns
     `SkippedAlreadyInstr1`. `Scheme::Raw` continues.

   Only 2c produces `SkippedSchemeUnreadable`. Errors from 2a and 2b follow
   the error rule of §10: logged once at that open, the open continues.
3. Call `load_profile()`. An error returns `SkippedProfileUnavailable`.
4. Compute `gate_model_key_for_scheme(&profile, stub, Scheme::Instr1)`. If
   `gate_floor(&key)` is `None`, return `SkippedProfileUncalibrated { gate_key:
   key }`.
5. Run the unlocked probe `embed_sweep::has_unstamped_entries(conn)` (new,
   §1.1). If it is true, return `SkippedUnstampedRows`.
6. Call `activate_instr1(conn, WRITE_SCHEME)` (`embed_scheme.rs:240-264`).
   Map `Activated` to `Activated { gate_key }`, where `gate_key` is the key
   from step 4 (r2-n1). Map `AlreadyActive` to `AlreadyActive`, and
   `Refused { outstanding }` to `Refused { outstanding }`.

Steps 1-5 take no write lock. Only step 6 takes `BEGIN IMMEDIATE`. The caller
must call the function in autocommit mode (no open transaction).

**Decision: reuse the public `activate_instr1`; keep `activate_instr1_locked`
private.** The investigation framed D as a step inside `migrate()` that would
need the private body. This spec runs D after `migrate()` returns, outside
any migration transaction (§2). The public wrapper already owns the
`BEGIN IMMEDIATE` → count → flip → `COMMIT` sequence and the rollback on
error (`embed_scheme.rs:253-263`). A second copy of the check could drift
from the manual command. Exposing the private body would let a caller run it
without the write lock. Neither is needed, so the private function stays
private and unchanged.

#### 1.1 The unlocked probe

Add `pub fn has_unstamped_entries(conn: &Connection) -> Result<bool>` to
`src-tauri/src/embed_sweep.rs`, beside `count_unstamped_entries`. It must
run this one statement:

```sql
SELECT EXISTS(SELECT 1 FROM llm_wiki_entries
               WHERE deleted_at IS NULL AND embedding_blob IS NOT NULL
                 AND embed_scheme != ?1)
```

with `?1 = WRITE_SCHEME`. The `WHERE` predicate must be the same predicate
as `count_unstamped_entries` (`embed_sweep.rs:281-283`). A unit test pins the
agreement (Test plan U15). `EXISTS` stops at the first matching row, so a
brain full of `raw` rows answers after one row. The statement names
`embed_scheme`, so the reader inventory test (`embed_scheme.rs:663`) stays
green.

The probe is a fast path, not the authority. Step 6 counts again under the
write lock. A row that lands between step 5 and step 6 makes step 6 return
`Refused`, and nothing is written.

### 2. Hook points

Add two shared helpers to `src-tauri/src/db/connection.rs` (r2-m6, r2-n1):

```rust
/// Injectable core. Tests call this with an explicit profile loader and stub.
pub fn activate_scheme_on_open_with(
    conn: &Connection,
    load_profile: impl FnOnce() -> anyhow::Result<EmbedProfile>,
    stub: Option<&str>,
) -> anyhow::Result<OpenActivation>

/// Production wrapper used at H1, H2 and H3.
pub fn activate_scheme_on_open(conn: &Connection, config_path: &Path) -> OpenActivationReport
```

`activate_scheme_on_open_with` calls
`embed_scheme::activate_instr1_on_open(conn, load_profile, stub)`, writes the
log line for its outcome (§10), and returns the outcome. It reads no process
state. `activate_scheme_on_open` is the only place that reads the process
globals: it passes `|| retrieval::load_embed_profile(config_path)` and
`embedder::active_embed_stub().as_deref()`. It returns the outcome or the
error as a value (`OpenActivationReport`, an alias for
`anyhow::Result<OpenActivation>`), so tests assert on the returned value, not
on log output. The callers at H1, H2 and H3 ignore the returned value. The
helper never fails the open (§10). The helper runs at exactly these hook
points:

- **H1 — `AppDb::open_with_config`** (`connection.rs:3034-3074`). Split the
  current body into `AppDb::open_with_config_without_activation` (r2-m1). The
  new function holds today's body unchanged. `open_with_config` calls it, then
  calls the helper before it returns. This keeps the order that the test
  `open_with_config_runs_migrate_then_ensure_then_okf_migration_in_order`
  pins. H1 covers app startup (`lib.rs:4707`, the desktop startup open that
  runs after the `reconcile_interrupted_install` fail-closed gate; activation
  is intended there, r5-RR2), the vault-switch reopen on both branches
  (`switch_reopen_paths`, `lib.rs:2157-2159`, called at `lib.rs:2389`), the
  failed-switch recovery reopen (`lib.rs:2070-2076`), `ct ingest`
  (`tools/src/cmds.rs:99`), `ct librarian run` (`tools/src/cmds.rs:1245`),
  and `ct proposals review` (`tools/src/cmds.rs:2383`).
- **H2 — sidecar startup and the `wisdom_ctx` commands** (`ct wisdom`
  deposit, deposit status, supersession and pending,
  `tools/src/bin/ct.rs:692-768`). Add
  `pub fn migrate_and_activate_brain_db(db_path: &Path, config_path: &Path)`
  to `connection.rs`. It runs the body of `migrate_brain_db`
  (`connection.rs:3111-3138`). When `migrate_open_db` returns `Ok`, it calls
  the helper on the same read-write connection. `migrate_brain_db` keeps its
  signature and its behavior. Two callers switch to the new function:
  `mcp_server::migrate_brain_for_mcp` (`mcp_server.rs:350-352`, called at
  `:377`; it takes `p.config_path` as a new argument) and `wisdom_ctx`
  (`tools/src/bin/ct.rs:636`). `wisdom_ctx` mirrors the sidecar open sequence
  (`ct.rs:620-622`), so both must run the same steps. Both callers already
  hold the profile: `async_run` loads it at `mcp_server.rs:357`, and
  `wisdom_ctx` loads it at `ct.rs:645` (r5-m6). The implementer MAY pass the
  loaded profile to `activate_scheme_on_open_with` instead of reloading the
  config: the loader closure then returns a clone of the loaded profile.
  The behavior is identical either way. In `wisdom_ctx` this needs the
  profile load moved above the migrate call at `ct.rs:636`.
- **H3 — `ct watch` startup.** After the probe migration succeeds
  (`tools/src/cmds.rs:1960-1962`), call the helper on the probe connection
  with `brain.config_path` (`tools/src/paths.rs:21-23`). `ct watch` is the
  headless ingest host. It can be the first host to open a fresh brain. The
  probe connection comes from `write::open_rw`, which sets a 5-second busy
  timeout (`tools/src/write.rs:69-71`) before the helper runs (r2-n3).

`open_with_config` has callers that are not hosts (r2-m1). Each one must call
`AppDb::open_with_config_without_activation` instead, so it runs no
activation:

- **The global-lock stub swap.** `release_global_db_lock` opens an empty
  temporary stub database (`lib.rs:975-976`) on every vault switch and every
  restore. With the real config, that stub is flip-eligible on a calibrated
  install. It is not a brain, and it must stay unchanged and silent.
- **The historical single-arg wrapper.** `AppDb::open`
  (`connection.rs:3025-3028`) calls `open_with_config`, so after the split it
  would inherit activation (r3-m1). It has no callers in `src-tauri` or
  `tools/src` today. Route it through
  `open_with_config_without_activation` so a future maintenance bin that
  picks the historical API cannot flip a brain by accident.
- **The bench and maintenance bins.** `semantic_search_bench`
  (`tools/src/bin/semantic_search_bench.rs:187`, `:353`, the `--build` and
  `--measure` paths), `semantic_search_profile`
  (`tools/src/bin/semantic_search_profile.rs:40`) and `bulk_reindex`
  (`tools/src/bin/bulk_reindex.rs:91`). These belong to the same class as the
  calibration helpers. They must not change the meta of the brain they are
  pointed at.

The remaining `open_with_config` callers are tests. They keep
`open_with_config` (see the fallout note under "Files touched").

These openers must NOT run the helper:

- Every read-only opener: `open_brain_readonly`
  (`retrieval/mod.rs:156-165`), the CLI `open_ro` paths (`ct wisdom match`,
  `tools/src/queries.rs:1159`; `ct wisdom brief`, `:1489`; `ct recall`; `ct
  wiki list|get`), the doctor (`doctor/mod.rs:173-174`), and the dry-run
  branch of `ct wisdom areas rename` (`tools/src/cmds.rs:2615-2627`).
- `ct wisdom scheme status|activate|sweep` (`scheme_admin_brain`,
  `tools/src/queries.rs:1725-1729`). These are the operator cutover tools.
  They must show and act on the brain as it is. If `status` flipped the brain
  first, the operator could not see the state they asked about.
- The other `migrate_open_db` callers in the CLI (heal, ontology set,
  librarian set, merge duplicates, evidence regrade and re-anchor, wiki
  sweep, and the execute branch of areas rename). These are targeted admin
  commands, not host start-up.
- `open_in_memory` and `open_app_db` (`connection.rs:3088-3105`). These are
  test and calibration helpers. `calibrate_wisdom_gate` builds scratch `raw`
  brains through `open_app_db` (`tools/src/bin/calibrate_wisdom_gate.rs:152`)
  and must keep its `raw` seed.

**Why these hook points are enough.** A brain receives `instr1` rows only
through a host that writes: the app pipeline, `ct ingest`, `ct librarian
run`, `ct watch`, or the `wisdom_ctx` commands. Each of these hosts passes H1, H2
or H3 when it starts. An empty brain is flip-eligible, so the first hooked
open flips it before its first row exists. The sidecar resolves the read
scheme once per request (`tool_dispatch.rs:224-226`, `:258-270`; r2-n2), not
once per process.
So a sidecar that started before the app flipped the brain reads `instr1` on
its next request.

### 3. Owner constraint 1 — marker vs. vault-switch semantics

**Decision: no marker.** Open-time activation writes no meta key of its own.
The only row it ever writes is `wisdom_active_scheme = 'instr1'`, through
`activate_instr1`.

Reasoning, in the order the ruling asks:

1. Step 2 skips whenever the read scheme is `instr1`. A marker adds nothing
   for an activated brain.
2. On a refusal, nothing is written (constraint 3). A marker could only be
   written on `Activated`. At that point the read scheme is already `instr1`,
   so the marker would repeat what step 2 already reads.
3. A marker would change behavior in one case only: an operator sets the
   read scheme back to `raw` on a brain with zero unstamped rows. That brain
   reads `raw` with no `raw` rows to read. It is the silent state this spec
   removes. Re-flipping it is correct. A real rollback re-embeds rows under
   `raw` (§3.1). After the first such row exists, step 5 skips, and the brain
   stays `raw`.
4. With no marker, the clear branch has nothing to reset. A `.bak` restore
   has nothing to carry. V22 gating and rootless opens have nothing to defer
   (`connection.rs:845-850`). The vault-switch class re-fires because the
   condition is the brain state, read on every hooked open.

Consequences:

- `clear_vault_tables` (`db/queries.rs:212-232`) does not change. Its
  meta-keep test (`db/queries.rs:1019-1035`, four surviving meta rows) does
  not change. After a clear, the H1 reopen flips the emptied brain for a
  calibrated profile.
- The manual rollback order changes. §3.1 states the new order.
  `docs/config-reference.md` must state it (§10).

#### 3.1 Interaction with the #265 rollback procedure (r2-m4)

The rollback procedure is mechanism 4 of
`docs/superpowers/specs/2026-10-07-issue265-wisdom-instruction-prefix-design.md`
(`:127-149`). Its order is: set the READ meta to `raw`, flip the WRITE
scheme to `raw`, then sweep under `raw` (a full re-embed). `WRITE_SCHEME` is
a compile-time constant (`embed_scheme.rs:33`). So the WRITE flip needs a code
change and a rebuild between the meta flip and the re-embed. The #265 spec
records this as a mechanism gap.

Open-time activation affects that order in one window. After the READ meta is
`raw` and before the first `raw` re-embed lands, the brain is flip-eligible.
Any hooked open by a current (`instr1`) build in that window flips it back.
The amended order is therefore:

1. Install the rollback build (WRITE scheme `raw`). The rollback code change
   must also remove the hook calls (H1, H2, H3) from that build.
2. Run the `raw` sweep, so live rows carry `raw` stamps with real `raw`
   vectors.
3. Set the READ meta to `raw`.

This is a deliberate reordering of #265's stated order (READ meta → WRITE →
sweep), not a reinterpretation (r3-RR): #265's WRITE flip cannot be actuated
at runtime (`WRITE_SCHEME` is compile-time, its recorded mechanism gap), so
the WRITE flip moves to build time and necessarily precedes everything. The
sweep then precedes the READ meta flip so that no hooked open of the interim
window can re-flip the brain: with hooks removed from the rollback build the
window has no host that could flip, and the live unstamped rows block
re-activation everywhere else. Fidelity and the degraded window are exactly
as #265 states them.

**Verified (r5-RR1).** The controller verified the #265 mechanism-4 text at
`docs/superpowers/specs/2026-10-07-issue265-wisdom-instruction-prefix-design.md:127-149`
against the tree. It says that rollback means "flip meta back to `raw`" and
that it "costs a FULL re-embed back to raw". Its WRITE side says: "flip READ
meta to `raw`, flip WRITE to `raw`, then sweep raw". It records the
compile-time `WRITE_SCHEME` mechanism gap. The amended order above (a
rollback build without hooks, then the sweep, then the READ meta flip)
satisfies the WRITE-side rule: no re-embed runs under a stale `instr1` WRITE
scheme. It also closes the D re-flip window. This note stands verified.

Hand SQL that only rewrites `embed_scheme` to `raw` is forbidden. It would
label an `instr1` vector as `raw`.

After step 2, every live row is unstamped from the view of an `instr1` build.
So a stray current build skips with `SkippedUnstampedRows` and cannot re-flip
the brain. A brain flipped by open-time activation therefore stays protected
against an accidental re-fire during any genuine rollback.

Tests: U13 (downgrade re-fire and downgrade hold), I2 (clear-branch re-fire),
and U3, U5, I4, I6 (the meta row set is unchanged on every non-`Activated`
outcome).

Fail-closed behavior: every non-`Activated` outcome writes nothing. The
next hooked open evaluates the brain again.

### 4. Owner constraint 2 — read-only openers stay pure

Two mechanisms enforce the constraint:

1. **Structure.** Open-time activation runs only at H1, H2 and H3. No
   read-only opener calls the helper (§2 list).
2. **The guard (r2-m2).** Step 1 returns `SkippedReadOnly` when
   `conn.is_readonly(DatabaseName::Main)` is true. This holds before any
   read of the scheme. The guard is the only protection for one real
   production case. `migrate_brain_db` opens with `SQLITE_OPEN_READ_WRITE`
   alone (`connection.rs:3117-3118`). On a write-protected file, SQLite then
   opens the connection read-only instead of failing. On a V27+ brain the
   migration is a lock-free no-op and returns `Ok`. So H2 reaches the helper
   with a read-only connection, and the guard must stop it.

The early return in `migrate_brain_db` (`connection.rs:3119-3129`) covers
only a file that SQLite cannot open at all. It does not cover a
write-protected file.

Tests: U10 (the guard, for both open modes), I9 (H2 on a write-protected
file), I5 (`ct wisdom match`, `ct wisdom brief`, the doctor and `ct wisdom
scheme status` leave a flip-eligible brain at `raw`).

Fail-closed behavior: a read-only connection performs no write attempt and
takes no lock.

### 5. Owner constraint 3 — profile safety

`activate_instr1` checks only the row count (`embed_scheme.rs:267-281`). It
does not check the profile. Open-time activation adds the profile check in
front of it (steps 3-4). The function refuses in each of these cases:

- **Live `raw` rows exist.** Step 5 returns `SkippedUnstampedRows` without a
  lock. Under the lock, step 6 returns `Refused` for a row that landed late.
- **The profile has no calibrated `instr1` floor.** Step 4 returns
  `SkippedProfileUncalibrated`. This covers the literal default
  (`local:nomic-embed-code`, `embedder/mod.rs:173-178`), every `cloud:*`
  profile (Voyage included, per E9), and every external model without an
  `:instr1` row.
- **The profile cannot be read.** Step 3 returns
  `SkippedProfileUnavailable`. An absent `embed_profile` key resolves to the
  default profile (`vault/config.rs:105-115`), which is uncalibrated.

Each refusal leaves the brain untouched. No marker exists, so no marker is
written. Tests assert that the `llm_wiki_meta` row set is identical before
and after every refusal.

The gate key uses the same stub rule as the gate (`tools/src/queries.rs:1177`)
and the doctor (`doctor/mod.rs:159`, `:179`). When `CURATED_EMBED_STUB` is
set, the stub key decides. Production never sets the stub. This keeps E9: an
uncalibrated profile is never flipped into a state that the gate would
report as deliverable.

The manual `ct wisdom scheme activate instr1` keeps its current behavior. It
has no profile check. Constraint 3 binds the automatic path only. See "Out of
scope".

**What the precondition does not check (r5-m1).** The flip precondition
verifies the scheme stamp only. Rows carry no model stamp: no `embed_model`
column exists in the schema. So the check cannot prove that the stored
`instr1` vectors came from the profile that is configured now. This spec
relies on the existing invariant that a profile switch re-embeds the brain.
The gate has a backstop for a broken invariant: it skips any row whose blob
length does not match the query dimension (`wisdom_match.rs:1248`). This
limit does not weaken the benchmark waiver (open question 2). The waiver
concerns the scheme state, and the stamp check proves that state. The T4
review agrees.

#### 5.1 Version skew (r2-m3)

Open-time activation assumes that every writer of the brain is a V27+ build.
`activate_instr1` names the hazard (`embed_scheme.rs:236-238`). V27 adds the
column with `DEFAULT 'raw'` (`connection.rs:1095`). A pre-V27 binary, for
example a stale sidecar with the same name, inserts rows without a stamp.
Those rows get `raw` and stay invisible to `instr1` readers until a sweep.

Under the manual contract, the operator chose the moment of the flip. Under
open-time activation, the first upgraded host chooses it. The check still
fails closed for rows that exist at flip time: the locked recount refuses.
Rows that a stale binary writes after the flip are the residual risk.

After such a row lands, the brain reads `instr1` and holds unstamped rows.
`ct wisdom scheme status` then shows a non-zero `raw` count, so the state
describes itself. `ct wisdom scheme sweep` re-embeds those rows under
`instr1`. `docs/config-reference.md` must tell the operator: "If facts go
missing after an upgrade, run `ct wisdom scheme status`, then `ct wisdom
scheme sweep`" (§10). On a brain that is still `raw`, such rows make every
later hooked open skip with `SkippedUnstampedRows`, and the same two commands
apply.

### 6. Outcome per brain class (investigation Q2)

| Brain class | Read scheme | Profile | Unstamped rows | Outcome | Write lock |
|---|---|---|---|---|---|
| Post-fix fresh (empty) | `raw` | calibrated | 0 | `Activated` | once |
| Pre-fix empty | `raw` | calibrated | 0 | `Activated` | once |
| Pre-fix populated (`instr1` rows, any NULL-blob rows) | `raw` | calibrated | 0 | `Activated` | once |
| Emptied by the clear-branch switch | `raw` | calibrated | 0 | `Activated` at the H1 reopen | once |
| Restored from a pre-fix `.bak` | `raw` | calibrated | 0 | `Activated` at the H1 reopen | once |
| Deliberately `raw`, or mid-cutover | `raw` | calibrated | ≥ 1 | `SkippedUnstampedRows` | never |
| Any class on an uncalibrated profile | `raw` | uncalibrated | any | `SkippedProfileUncalibrated` | never |
| Already activated | `instr1` | any | any | `SkippedAlreadyInstr1` | never |
| Unknown stored scheme | other | any | any | `SkippedSchemeUnreadable` | never |
| Pre-V27 shape (migration failed) | none | any | any | `SkippedPreV27` | never |
| Race: another host flipped first | `instr1` under lock | calibrated | 0 | `AlreadyActive` | once, no write |
| Race: a `raw` row landed after the probe | `raw` | calibrated | ≥ 1 under lock | `Refused` | once, no write |

The ordering detail of `activate_instr1_locked` (count before the
`AlreadyActive` check, `embed_scheme.rs:268-274`) matters only in the race
rows. An `instr1` brain never reaches step 6, because step 2 skips it.

**Identity with manual activation.** Open-time activation writes the same
single meta row through the same function as `ct wisdom scheme activate`. No
other state records which path flipped the brain. The scheme sweep keys only
on row stamps (`embed_sweep.rs:203-220`, `:279-287`), not on the read
scheme. The read scheme is read in seven files: `wisdom_match.rs`,
`embed_scheme.rs`, `db/connection.rs`, `tool_dispatch.rs`, `wiki_graph.rs`,
`tools/src/queries.rs` (the gate and `scheme status`) and
`tools/src/bin/calibrate_two_stage.rs`. No reader records which path flipped
the brain (r2-m7). The database heal pass (`db/heal.rs`)
and the ontology drift and heal code (`db/heal_ontology.rs`) do not read
`embed_scheme` or the read scheme. So a brain flipped at open and a brain
flipped by hand are the same brain. Test U14 pins this.

### 7. `raw` stays a supported read scheme (investigation Q3)

This spec does not remove `raw`. `Scheme::Raw`, the `raw` floor rows, the
pre-V27 degrade rule (`embed_scheme.rs:179-198`) and the calibration `raw`
cells do not change. No code path writes `raw` to the read scheme:
`activate_instr1` rejects every target except `instr1`
(`embed_scheme.rs:244-250`).

The invariant this spec enforces:

> For a calibrated profile, after a hooked open completes, the read scheme is
> `raw` only if the brain holds at least one unstamped row.

For an uncalibrated profile, the spec does not enforce the invariant.
Constraint 3 takes priority. §8 states the effect.

The doctor rule does not change. The doctor opens read-only, resolves the
current read scheme, and reports that scheme's floor state
(`doctor/mod.rs:168-196`). It never reports `Calibrated` for an unreadable
scheme (`wisdom_match.rs:303-306`). After an 8b brain flips, the doctor
resolves `external:qwen/qwen3-embedding-8b:instr1` (floor 0.63) and stays
quiet, and recall works. The quiet doctor is then correct. The doctor does
not run open-time activation, so a doctor run before the first hooked open
still shows the old state.

### 8. Floor coverage after the flip (investigation Q5)

Per-surface result for the profiles that flip (r5-M1). `WISDOM_GATE_FLOORS`
(`wisdom_match.rs:88-137`) has no `:activity:instr1` rows and no
`:instr1:two-stage:*` composites. The only activity row is the `raw`
composite `external:qwen/qwen3-embedding-4b:activity:two-stage:restricted-cosine`
= 0.72 (`:133-136`).

| Profile | Surface | Before the flip (`raw`, `instr1` rows) | After the flip |
|---|---|---|---|
| `external:qwen/qwen3-embedding-4b` | message v1 gate | `raw closed 0` | delivers, floor 0.64 (`wisdom_match.rs:101`) |
| `external:qwen/qwen3-embedding-4b` | message `--two-stage` | `raw closed 0` | §4 cell 1, v1 fallback at 0.64 (`wisdom_match.rs:1827-1830`); no `:instr1:two-stage:*` row, so the 0.65 chunk-hop composite does not apply |
| `external:qwen/qwen3-embedding-4b` | activity gate (#282) | `raw closed 0` | `gate_uncalibrated` (§4 cell 2, `wisdom_match.rs:1824-1826`); no `:activity:instr1` floor; delivers nothing |
| `external:qwen/qwen3-embedding-4b` | MCP `wiki_search` | silent | returns rows |
| `external:qwen/qwen3-embedding-8b` | message v1 gate | `raw closed 0` | delivers, floor 0.63 (`wisdom_match.rs:106`) |
| `external:qwen/qwen3-embedding-8b` | message `--two-stage` | `raw closed 0` (raw composite absent; v1 floor present) | delivers via the cell-1 v1 fallback at 0.63 (§4 cell 1, `wisdom_match.rs:1827-1830`; r6-m1) |
| `external:qwen/qwen3-embedding-8b` | activity gate (#282) | `gate_uncalibrated` (no rows) | `gate_uncalibrated` (no rows under either scheme) |
| `external:qwen/qwen3-embedding-8b` | MCP `wiki_search` | silent | returns rows |
| `stub:constant8` (tests only) | message v1 gate | `raw closed 0` | delivers, floor 0.5 (`wisdom_match.rs:94`) |

Profiles that do not flip:

| Profile | `instr1` gate key floor | Open-time activation | Gate after | MCP `wiki_search` after |
|---|---|---|---|---|
| `local:nomic-embed-code` (literal default) | none | skips | `gate_uncalibrated` (no change) | silent (no change) |
| Any `cloud:*` profile | none | skips | `gate_uncalibrated` (no change) | silent if rows are `instr1` (no change) |
| Any other external model | none | skips | `gate_uncalibrated` (no change) | silent if rows are `instr1` (no change) |

Only the two external Qwen3 profiles become deliverable, and only on the
**message** gate surface and MCP `wiki_search` (r5-M1). On the message gate
the fix moves no brain from "empty" to "abstains", because it flips only
where the message `instr1` key has a floor.

On the **activity** surface the flip does move a 4b brain from "silent" to
"abstains" (`gate_uncalibrated`). This is fail-safe under E9: an
uncalibrated key is reported as uncalibrated, never as deliverable. It is
not a regression: the activity gate delivered nothing before the flip,
because its filter found zero `raw` rows. The CTI activity path therefore
stays non-delivering until `:activity:instr1` floor rows exist (see "Out of
scope").

The literal default install does not change. Its MCP `wiki_search` stays
silent until one of two events. The operator runs the manual activation
(the E7 contract), or #415 lands a `local:nomic-embed-code:instr1` floor row.
After #415 lands that row, open-time activation flips those brains at their
next hooked open with no further code change. Refusals write nothing, so the
check fires again on every hooked open.

### 9. Emptiness, re-fire, and the restore and clear shapes (investigation Q4)

**Emptiness.** "Empty" means zero unstamped rows. It does not mean
`COUNT(*) = 0`. Three facts support this definition:

1. It is the precondition of the manual command, so one rule and one count
   apply to both paths.
2. The NULL sweep stamps `instr1` when it fills a NULL blob
   (`embed_sweep.rs:99-104`). A NULL-blob row already belongs to `instr1`.
3. Every reader skips soft-deleted rows.

The Fable m2 case: a soft-deleted `raw` row that becomes live again after a
flip is invisible to recall and makes the manual command refuse. The same
state arises today on a brain flipped by hand. The existing remedy applies:
`ct wisdom scheme sweep` re-embeds the row under `instr1`.

**Re-fire.** Open-time activation is not one-shot. Every hooked open
evaluates the brain again. Steps 1-5 make the re-evaluation cheap (§9.1).

Re-fire happens only at a hooked open (r5-m5). A long-lived host (the app,
the sidecar, `ct watch`) evaluates nothing again while it runs. If the
operator changes the profile to a calibrated one, or a `ct wisdom scheme
sweep` empties the unstamped rows, the brain stays `raw` until the next
hooked open. To trigger it, restart the host or run any hooked `ct` command,
for example `ct wisdom pending`.

**`.bak` restore.** The restore branch installs the whole `brain.db.bak` as
`brain.db` (`lib.rs:2298-2361`) and reopens through H1 (`lib.rs:2389`). A
pre-fix backup carries the `raw` read scheme and `instr1` rows. H1 flips it
for a calibrated profile. Crash recovery after an interrupted install reopens
through `AppDb::open_with_config` at the next start, which is H1. Open-time
activation never opens, reads or writes `brain.db.bak`. INTENT rule 11 holds.

**Clear branch.** `clear_vault_tables` deletes the entries and keeps the read
scheme (`lib.rs:2369-2370`). The H1 reopen then flips the empty brain for a
calibrated profile. Before this spec, the next librarian write made that
brain silent.

#### 9.1 Steady-state cost

The V24 and V27 rule says that a steady-state open must not take the write
lock (`connection.rs:1084-1085`). Open-time activation keeps the rule:

| Brain state | Work at each hooked open |
|---|---|
| Read scheme `instr1` | one `PRAGMA table_info` and one meta `SELECT`; no config read; no lock |
| `raw`, uncalibrated profile | the above, plus one config load; no lock |
| `raw`, calibrated, unstamped rows | the above, plus one `EXISTS` probe; no lock |
| Flip-eligible | the above, plus one `BEGIN IMMEDIATE` flip, once |

After a flip, the brain is in the first row for every later open. Tests U7
and U11 pin the no-config and no-lock rows.

### 10. Logging, errors, and release framing (investigation Q6)

**Logging.** The helper writes one line to stderr on `Activated`:
`[curated-thoughts] embed scheme: activated instr1 read scheme on open (zero unstamped rows; issue #414)`.
The helper uses `eprintln!` UNCONDITIONALLY (r3-m2): the `tracing`
subscriber is installed only under the non-default `mcp-server` feature
(`src-tauri/Cargo.toml:82`, subscriber at `mcp_server.rs:331-332`), so a
feature-conditional `tracing::info!` would drop the line in hosts built
without it. Stderr is safe everywhere: the sidecar's stdout carries JSON-RPC
frames, and CLI hosts print to the terminal. On `Err`, the helper writes
one warning line in the same way, and the open continues. The helper writes
nothing for any other outcome — except `SkippedSchemeUnreadable`, which
writes one warning line, once per process (r3-m3): an unknown stored scheme
value (a `Scheme::parse` failure only, step 2c; I/O and `PRAGMA` errors are
`Err`, not this outcome — r5-m2) is a corrupt or skewed brain, not a steady
state, and staying silent
about it would repeat the defect class this spec removes. An automatic state
change must leave a trace. Skips are the steady state and must not print on
every open.

One existing line can appear (r2-m5). Step 3 calls `load_embed_profile`. On
a config with no `embed_profile` key, `get_embed_profile` prints the standard
notice `[embed] no embed_profile configured; defaulting …` to stderr once per
process (`vault/config.rs:107-116`). So a default install on a `raw` brain
prints this notice at the first hooked open in each process. This now
includes hosts that did not load the profile at open before, for example
`ct librarian run` and `ct proposals review`. We accept this notice. A quiet
second profile loader would duplicate the config resolution.

| Outcome | Output from the helper | Other output |
|---|---|---|
| `Activated { .. }` | one stderr line | the fallback notice, if no `embed_profile` key |
| `Err` | one warning line | the fallback notice, ONLY if step 3 ran (r6-m3): errors from steps 1, 2a and 2b happen before the profile load, so no notice prints |
| `SkippedSchemeUnreadable` | one warning line, once per process (r3-m3) | none (step 3 does not run) |
| `SkippedProfileUncalibrated`, `SkippedUnstampedRows`, `SkippedProfileUnavailable`, `AlreadyActive`, `Refused` | none | the fallback notice, if no `embed_profile` key |
| `SkippedReadOnly`, `SkippedPreV27`, `SkippedAlreadyInstr1` | none | none (step 3 does not run) |

**Errors.** An error at any step (for example `SQLITE_BUSY` after the
5-second busy timeout) leaves the brain unchanged. `activate_instr1` rolls
back its own transaction (`embed_scheme.rs:256-262`). The helper logs the
error and returns. The open succeeds. The next hooked open tries again.

**UI stall at the vault-switch reopen (r2-n3).** At H1 inside the vault
switch, the reopen runs while the `db_state` mutex is held
(`lib.rs:2388-2389`). If the sidecar holds the write lock, the flip's
`BEGIN IMMEDIATE` waits up to the 5-second busy timeout. The UI can stall for
up to 5 seconds. This happens at most once per brain, because only a
flip-eligible brain takes the lock (§9.1). We accept this.

**Changelog.** `CHANGELOG.md` is generated by semantic-release from commit
messages. The implementation commit must use the type `fix(scheme):`, so the
release notes carry the change. Do not edit `CHANGELOG.md` by hand.

**`docs/config-reference.md`.** Rewrite the section "Wisdom gate floors and
`activate_instr1`" (`docs/config-reference.md:120-130`) to state these
facts:

1. A brain on a calibrated profile (the two external Qwen3 models) with
   zero unstamped rows activates `instr1` automatically. This happens at the
   first read-write open by the app, the sidecar, `ct watch`, `ct ingest`,
   `ct librarian run`, `ct proposals review`, or a `ct wisdom` deposit,
   status, supersession or pending command.
2. A brain with unstamped rows keeps the E7 operator contract: run `ct
   wisdom scheme sweep`, then `ct wisdom scheme activate instr1`.
3. A brain on an uncalibrated profile, the default included, keeps the E7
   operator contract. Manual activation makes MCP `wiki_search` return rows.
   The gate still abstains.
4. The rollback follows #265 mechanism 4 with the amended order of §3.1:
   install the rollback build, sweep under `raw`, then set the read scheme to
   `raw`. Hand SQL that only rewrites stamps is forbidden (r2-m4).
5. If facts go missing after an upgrade, run `ct wisdom scheme status`, then
   `ct wisdom scheme sweep` (§5.1, r2-m3).
6. Activation is evaluated only when a host opens the brain. After a profile
   change or a completed sweep, restart the host or run any `ct wisdom`
   write command (deposit, supersession) or `ct wisdom pending` (§9, r5-m5).
7. The flip makes the message gate deliver. The activity gate (`--path`,
   `--command`, `--pattern`) still abstains with `gate_uncalibrated` until
   `:activity:instr1` floors exist (§8, r5-M1).

The E7 sentence "recall still returns nothing … until … activated" stays true
for uncalibrated profiles, for brains with unstamped rows, for any brain
that no fixed build has opened read-write yet, and for the activity gate on
every profile until `:activity:instr1` floors exist (r5-M1). A pre-fix populated brain on a
calibrated profile is fixed at its first hooked open after the upgrade. The
operator does nothing.

### 11. INTENT trace

- **Rule 10** (every live fact is recallable) and **rule 3** (an ingested
  fact is live): the flip makes ingested `instr1` facts visible to the
  message gate and MCP `wiki_search`. The activity gate stays abstaining
  until its `instr1` floors exist (r5-M1).
- **Rule 7** (recall says "I don't know"; no answer without a calibrated
  cutoff): constraint 3 flips only where the `instr1` key has a calibrated
  floor. The gate SQL and the floors do not change.
- **Rule 11** (the `.bak` is never rewritten): open-time activation never
  touches `brain.db.bak`.
- **How changes are made, item 4** (benchmarks gate behavior changes): the
  matcher SQL stays byte-identical. Only the stored read scheme changes.
  Waiver GRANTED (r4; see "Open questions" item 2 for the verbatim record).
- **How changes are made, item 5** (never touch the live brain outside the
  app): open-time activation runs only inside CT's own hosts. Tests use
  scratch brains.

## Files touched

| File | Change | Why |
|---|---|---|
| `src-tauri/src/embed_scheme.rs` | Add `OpenActivation` and `activate_instr1_on_open` (§1). Add unit tests U1-U14, U16. | The one owner of the scheme vocabulary and the cutover check. `activate_instr1_locked` stays private and unchanged. |
| `src-tauri/src/embed_sweep.rs` | Add `has_unstamped_entries` (§1.1) and test U15. | The unlocked probe lives beside the count it must agree with. |
| `src-tauri/src/db/connection.rs` | Add `activate_scheme_on_open_with`, `activate_scheme_on_open` and `migrate_and_activate_brain_db` (§2). Split `AppDb::open_with_config` into `open_with_config_without_activation` plus the helper call (r2-m1, r2-m6). | H1 and H2. `migrate()`, V27, `migrate_open_db`, `migrate_brain_db`, `open_in_memory` and `open_app_db` do not change. |
| `src-tauri/src/lib.rs` (`release_global_db_lock`) | The stub swap at `:975` calls `open_with_config_without_activation` (r2-m1). | The temporary stub is not a brain. |
| `tools/src/bin/semantic_search_bench.rs`, `semantic_search_profile.rs`, `bulk_reindex.rs` | Call `open_with_config_without_activation` (r2-m1). | Bench and maintenance bins must not change brain meta. |
| `src-tauri/src/mcp_server.rs` | `migrate_brain_for_mcp` takes the config path and calls `migrate_and_activate_brain_db`. | H2, sidecar startup. |
| `tools/src/bin/ct.rs` | `wisdom_ctx` calls `migrate_and_activate_brain_db`. | H2, parity with the sidecar open sequence. |
| `tools/src/cmds.rs` | `ct watch` startup calls `activate_scheme_on_open` after the probe migration. | H3. |
| `src-tauri/tests/scheme_open_activation.rs` (new) | Integration tests I1, I4, I6, I7, I8, I9 (r5-m3). | Brain-file and config-file level coverage of H1 and H2. |
| `src-tauri/src/lib.rs` (tests module) | Tests I2, I3 and I10 ONLY here (r5-m3). | `switch_reopen_paths` is `pub(crate)` (`lib.rs:2157`), so I2 and I3 do not compile from `src-tauri/tests/`. I10 drives the stub swap. |
| `tools/tests/ct_wisdom_scheme.rs` | Test I5. The doctor leg calls `tauri_app_lib::doctor::run_doctor` (`src-tauri/src/lib.rs:7` `pub mod doctor`; `doctor/mod.rs:17` `pub fn run_doctor`), which the tools tests can reach (r5-m3). | The CLI read-only and admin paths must leave a flip-eligible brain at `raw`. |
| `tools/tests/ct_wisdom_match.rs` and the other audited `tools/tests/**` files | Fixture fixes from the M2 audit below (r5-M2). | Their fixtures open empty brains through hooked hosts with the stub set. |
| `src-tauri/tests/mcp_integration.rs` | `seed_wiki_fixture` stamps its seeded wiki rows `embed_scheme = 'instr1'` (fallout addendum, 2026-12-03, CI run 46922763435). | Primary deterministic fallout mode in a file the M2 audit missed: the test opens a fresh brain with the stub set through a hooked host (`AppDb::open_with_config`), but self-skips without `CURATED_MCP_INTEGRATION_TESTS=1` + `--features mcp-server`, so the audit (scoped to `tools/tests/**`) never saw it execute. Stub is scheme-independent (`stub:constant8:instr1` floor = `stub:constant8` floor), so cosine scores are unchanged by the stamp. |
| `docs/config-reference.md` | Rewrite the section at `:120-130` (§10). | Operator contract after the fix. |

Files that must NOT change: `db/queries.rs` (`clear_vault_tables` and its
meta-keep test), the V27 body in `connection.rs`, `WISDOM_GATE_FLOORS`, the
doctor, every reader SQL statement, and `CHANGELOG.md`.

**Known test fallout (r2-m6, rewritten r5-M2).** There are two failure
modes.

**Primary: deterministic.** `stub:constant8:instr1` has a production floor
(`wisdom_match.rs:94`). So any test that sets `CURATED_EMBED_STUB=constant8`
and opens an empty brain through a hooked host sees the flip at fixture
time. "Hooked host" means an in-process call (`AppDb::open_with_config`,
`migrate_and_activate_brain_db`) or a spawned `ct` child process that reaches
H1, H2 or H3. After the flip, seeded `raw` rows are invisible, and asserts
that expect `raw` fail on every run, serial runs included. Confirmed case:
`tools/tests/ct_wisdom_match.rs:452-459` sets the stub and opens a fresh
brain through `AppDb::open_with_config`. Its asserts at `:67-68` and `:87-88`
expect the gate line's scheme field to be `"raw"`. The shared fixtures in
`tools/tests/common/mod.rs:27` and `:68` use the same opener. Spawned `ct`
children with the stub set (for example `ct_status.rs:111`,
`ct_watch_e2e.rs`, `ct_write_cmds.rs`) reach the hooks with no
`open_with_config(` text in the test file.

**Secondary: parallel leakage.** H1 reads the process-global
`CURATED_EMBED_STUB` in every `open_with_config` call.
`temp_env::with_vars` serializes only other `temp_env` users. So a test that
does not set the stub can still see its empty brain flip while another test
has the stub set.

The audit must cover (r3-n1, extended r5-M2):

1. `grep -rn 'open_with_config(' src-tauri tools` — the `src-tauri` crate,
   `tools/src`, and `tools/tests/**` including `tools/tests/common/`.
2. Every test that spawns a hooked `ct` command (`ingest`, `watch`,
   `librarian run`, `proposals review`, `wisdom deposit`, `wisdom pending`,
   and the other `wisdom_ctx` commands) with the stub set.
3. Named files: `tools/tests/ct_wisdom_match.rs` (confirmed);
   `tools/tests/cli_wisdom_two_stage.rs`, `tools/tests/ct_status.rs`,
   `tools/tests/activity_helper_parity.rs`, `tools/tests/ct_watch_e2e.rs`
   (probable). The implementer produces the full list at plan time and does
   not rely on this spec's list.

Expected resolution per test class:

- A test that checks `raw`-scheme behavior seeds the scheme (or stamps its
  fixture rows) explicitly AFTER the open, or opens its fixture with
  `open_with_config_without_activation`.
- A test that only needs a working brain asserts the `instr1` outcome that
  production now gives.
- A test of open-time activation itself calls `activate_scheme_on_open_with`
  with an explicit loader and stub. It never depends on the environment.

Forbidden reflex: weakening or bypassing open-time activation in production
code to make a test pass. A clean serial run is not sufficient evidence that
the audit is complete. The implementer runs the full `src-tauri` and `tools`
suites serially (AGENTS.md cargo rules) after the audit.

**Fallout addendum (2026-12-03, CI run 46922763435): audit gap —
env-gated test files.** The M2 audit's named-file list scoped to
`tools/tests/**` and missed `src-tauri/tests/mcp_integration.rs`, even though
the audit recipe's own grep (`grep -rn 'open_with_config(' src-tauri tools`)
covered the `src-tauri` crate. The miss was possible because the file
**silently self-skips** without `CURATED_MCP_INTEGRATION_TESTS=1` and
`--features mcp-server`: the local gates ran `--features test-utils` only,
so the red never appeared locally and the audit had no runtime evidence to
reason from. The CI failure (`mcp_lists_wiki_tools_and_returns_json`,
`assertion failed: search_hits.iter().any(|h| h.id == "seed-a")` at
`mcp_integration.rs:283`, exit 101, deterministic on rust-ubuntu and
rust-macos) was the primary deterministic fallout mode exactly as written
above: fresh brain + `CURATED_EMBED_STUB=constant8` through a hooked host →
flip to `instr1` → fixture rows seeded with the V27 column default `'raw'`
become invisible to `wiki_search` → the seed-a assert fails. Fix class is
the sanctioned "a test that only needs a working brain asserts the `instr1`
outcome that production now gives": the fixture stamps the rows (see the
Files-touched row). The onto/traverse legs after that assert had never
executed in CI (search panicked first); the full serial gate with the CI
recipe (`CURATED_MCP_INTEGRATION_TESTS=1 cargo test --features
test-utils,mcp-server -- --test-threads=1`, 2026-12-03) covers the whole
body green. Audit-recipe amendment for future work: env-gated test files
must be enumerated and either executed with their gates on or statically
audited — a grep hit alone does not close the audit when the file never
runs locally.

## Rejected alternatives

Coverage matrix (investigation §Proposed fix directions, with D resolved by
this spec):

| Direction | Post-fix fresh | Pre-fix empty | Pre-fix populated | Deliberately `raw` | Emptied by clear-branch switch |
|---|---|---|---|---|---|
| A (new state-conditioned migration) | fixed | fixed | stays broken | untouched | stays broken unless it re-evaluates every open |
| A′ (edit the V27 seed) | fixed | stays broken | stays broken | untouched | stays broken |
| B (activate after each deposit) | fixed | fixed | fixed on next deposit | hazard | fixed on next deposit |
| C (missing key resolves `instr1`) | — | — | — | flips silently | — |
| **D (this spec)** | **fixed** | **fixed** | **fixed** | **untouched** | **fixed at the reopen** |

D cells apply to calibrated profiles. On an uncalibrated profile, D leaves
every class unchanged (§8).

### A — a new migration that seeds `instr1` when the table is empty

We rejected A because it does not fix pre-fix populated brains or restored
pre-fix backups. Those brains already hold `instr1` rows, so "table is empty"
is false. A covers the clear-branch class only if it re-evaluates on every
open, and then it is D without the count check.

### A′ — edit the V27 seed to `instr1` when the table is empty

We rejected A′ because it covers post-fix fresh installs only. The seed runs
only when the column is added, and `INSERT OR IGNORE` never overrides an
existing key (`connection.rs:1087-1120`). It also rewrites the recorded
behavior of a shipped migration.

### B — activate after each successful deposit

We rejected B because a brain that is only read, never deposited to again,
stays broken. B also adds a hidden state change to every deposit, which
works against the fail-closed cutover design.

### C — resolve a missing or unset key as `instr1`

We rejected C because it flips established `raw` brains silently. V27 seeds
the key, so a missing key exists only on the pre-V27 shape, where `raw` must
stay.

## Test plan

Every test uses scratch brains (INTENT, How changes are made, item 5). Unit
and integration tests use the stub or fake blobs. Open-time activation
embeds nothing, so a test that checks only the flip needs no embedder.

"Meta unchanged" below means: the full `llm_wiki_meta` row set (key and
value) is identical before and after the call. "`Activated`" below means
`Activated { gate_key }`, and the test asserts the expected key (r2-n1).

### Unit tests — `embed_scheme.rs` and `embed_sweep.rs`

Fixtures use `open_in_memory` and the existing `seed_with_blob` helper
(`embed_scheme.rs:912-924`). "Calibrated" uses the external 4b profile with
`stub = None`. "Uncalibrated" uses `local:nomic-embed-code` with
`stub = None`.

- **U1** Empty `raw` brain, calibrated profile → `Activated`. The read scheme
  is `instr1`. `conn.is_autocommit()` is true.
- **U2** `instr1` rows plus one live NULL-blob row stamped `raw`, calibrated
  → `Activated`.
- **U3** One live `raw` row with a blob, calibrated → `SkippedUnstampedRows`.
  Meta unchanged.
- **U4** One soft-deleted `raw` row with a blob and nothing else, calibrated →
  `Activated` (the emptiness definition, §9).
- **U5** Flip-eligible brain, uncalibrated → `SkippedProfileUncalibrated {
  gate_key: "local:nomic-embed-code:instr1" }`. Meta unchanged. Repeat with a
  `cloud` Voyage profile; it must give the same outcome with its own key.
- **U6** `load_profile` returns `Err` → `SkippedProfileUnavailable`. Meta
  unchanged.
- **U7** Read scheme `instr1` → `SkippedAlreadyInstr1`. The `load_profile`
  closure must not be called (the closure sets a flag; assert the flag is
  false).
- **U8** Stored scheme `some_future_scheme` → `SkippedSchemeUnreadable`. Meta
  unchanged.
- **U9** Bare pre-V27 table (no `embed_scheme` column) → `SkippedPreV27`.
- **U10** Flip-eligible brain file opened with `SQLITE_OPEN_READ_ONLY` →
  `SkippedReadOnly`. Second case (r2-m2): set the file mode to 0444 and open
  it with `SQLITE_OPEN_READ_WRITE` only, the production path of
  `migrate_brain_db`. Assert `conn.is_readonly(Main)` is true and the outcome
  is `SkippedReadOnly`. In both cases, restore write access, reopen, and
  assert meta unchanged.
- **U11** Steady state takes no write lock. Use an on-disk brain. A second
  connection holds `BEGIN IMMEDIATE`. The caller sets `busy_timeout(0)`.
  For an `instr1` brain, an uncalibrated brain, and a brain with a live `raw`
  row, the call must return `Ok(Skipped…)`, not a busy error. For a
  flip-eligible brain the call must return `Err` (it needs the lock), meta
  must be unchanged, and `conn.is_autocommit()` must be true. This follows the
  pattern of `activate_holds_the_write_lock_from_count_through_flip`
  (`embed_scheme.rs:993-1019`).
- **U12** The existing `activate_*` tests (`embed_scheme.rs:935-1034`) stay
  green and unchanged. They cover the locked body that step 6 calls.
- **U13** Downgrade. Activate a brain, then set the read scheme to `raw` by
  hand. With zero unstamped rows → `Activated` again. With one live `raw` row
  added first → `SkippedUnstampedRows`, and the read scheme stays `raw`.
- **U14** Identity. Flip one brain with `activate_instr1_on_open` and a twin
  with `activate_instr1`. The two `llm_wiki_meta` tables must be identical.
- **U15** Probe agreement (`embed_sweep.rs`). For each fixture — empty,
  `instr1` only, NULL-blob `raw`, soft-deleted `raw`, live `raw`, live
  `some_future_scheme` — `has_unstamped_entries` must equal
  `count_unstamped_entries > 0`.
- **U16** Stub rule. External 4b profile with `stub = Some("constant8")` →
  `Activated { gate_key: "stub:constant8:instr1" }` (r2-n1). Local nomic with
  `stub = Some("constant8")` → `Activated { gate_key:
  "stub:constant8:instr1" }`. Twin: local nomic with `stub = None` →
  `SkippedProfileUncalibrated { gate_key: "local:nomic-embed-code:instr1" }`. This matches
  `wisdom_floor_state` (`wisdom_match.rs:292-313`).

### Integration tests

Integration tests write a temporary `config.json` and open the brain through
the real hook points.

- **I1 — a fresh external-profile brain recalls after its first librarian
  write.** Config: external `qwen/qwen3-embedding-4b`;
  `CURATED_EMBED_STUB=constant8`. (a) Open a new brain through
  `AppDb::open_with_config`. Assert the read scheme is `instr1`. Write one
  fact through the production fact writer that the librarian commit stage
  uses (`db/commit.rs`, the statement at `:1737-1751`). Run the gate through
  the `ct wisdom match` path. Assert that the gate opens and delivers the
  fact. (b) Pre-fix populated variant: build the brain with `open_app_db` (no
  hook), write the fact, assert the gate closes, then open through
  `AppDb::open_with_config`. Assert the read scheme is `instr1` and the gate
  delivers. (c) Activity leg (r5-M1): on the flipped brain from (a), with
  the external 4b profile (so the gate keys come from the profile, not the
  stub), run an activity-kind probe. Entry point (r6-m2):
  `two_stage_pre_embed_check` (`wisdom_match.rs:1802`) with
  `QueryKind::Activity`, asserting projected cell 2 and
  `TwoStageEmbedPlan::None` — the probe is guaranteed to abstain BEFORE any
  query embed, so the test stays offline. Scope the stub with `temp_env` per
  leg (do not flip the process global mid-test; see the fallout rules).
  Assert the gate reports `gate_uncalibrated` and delivers no entries. This
  pins that the flip does not make the activity surface deliver without an
  `:activity:instr1` floor.
- **I2 — the clear-branch vault switch fires again.** Build a brain with
  live `raw` rows and a calibrated profile. Open through H1; assert the read
  scheme stays `raw`. Run `clear_vault_tables`. Reopen through
  `switch_reopen_paths`. Assert the read scheme is `instr1` and the meta row
  count is the same four rows as before (no new key).
- **I3 — `.bak` restore of a pre-fix populated brain.** Build a `raw`-seeded
  brain with `instr1` rows through `open_app_db` and save it as
  `brain.db.bak`. Install it with the `restore_sync` stage and commit
  helpers, as the restore branch does (`lib.rs:2303-2330`). Reopen through
  `switch_reopen_paths`. Assert the read scheme is `instr1` and the gate
  delivers. Assert the bytes of `brain.db.bak` did not change.
- **I4 — a deliberately `raw` brain is untouched, with no marker.** Live `raw`
  rows, calibrated profile. Open through H1 and through
  `migrate_and_activate_brain_db`. Assert meta unchanged after each open.
- **I5 — read-only openers run no write check** (`tools/tests/ct_wisdom_scheme.rs`).
  Flip-eligible brain, calibrated config. Run `ct wisdom match`, `ct wisdom
  brief`, `ct wisdom scheme status`, and the doctor through `run_doctor` (the
  entry that `src-tauri/tests/cli_doctor.rs` uses). After each one, assert
  the read scheme is still `raw`. Then run `ct wisdom pending`
  (`wisdom_pending_cmd`, `tools/src/bin/ct.rs:766`, H2 through `wisdom_ctx`).
  Assert the read scheme is `instr1`.
- **I6 — a brain on an uncalibrated profile is untouched, with no marker.**
  Config with no `embed_profile` key (default nomic) and no stub. Flip-eligible
  in every other way. Open through H1 and H2. Assert meta unchanged and the
  rows unchanged.
- **I7 — steady-state opens take no write lock.** U11 covers the function.
  Add one helper-level case: an activated brain, a second connection holding
  `BEGIN IMMEDIATE`, then `activate_scheme_on_open_with` with
  `busy_timeout(0)`. Assert that the returned value is
  `Ok(SkippedAlreadyInstr1)` and that the second connection's transaction
  still commits (r2-n1: assert on the return value, not on log output). The full `open_with_config` path is not used here, because
  other migration steps are outside this spec.
- **I8 — sidecar parity.** On a flip-eligible brain,
  `migrate_and_activate_brain_db` flips it. On a twin, plain
  `migrate_brain_db` does not.
- **I9 — H2 on a write-protected brain (r2-m2).** A V27+ flip-eligible brain
  file with mode 0444. Call `migrate_and_activate_brain_db`, whose migrate
  step opens with `SQLITE_OPEN_READ_WRITE` alone (`connection.rs:3117-3118`)
  — SQLite's documented behavior then falls back to a read-only connection
  instead of failing, which is exactly the path under test (r3-n2). Two paths
  are valid, and the test must accept both (r5-RR3). Either `migrate()`
  returns `Ok` and the step-1 guard returns `SkippedReadOnly`, or `migrate()`
  returns `Err` first, because other migration steps attempt writes (the
  `cmds.rs:2616` comment states that `migrate_brain_db` writes), and the
  helper never runs. The test asserts only this: no panic, no flip, and,
  after restoring write access, meta unchanged. U10's second case stays the
  primary coverage of the guard. Skip this test when the process runs as root
  (root ignores the mode; CI containers often do).
- **I10 — the stub swap writes nothing (r2-m1).** Calibrated config. Run the
  stub-swap open that `release_global_db_lock` uses
  (`open_with_config_without_activation` on an empty temporary database).
  Assert the stub's read scheme is still `raw` and its meta is unchanged.
  Also assert, by a source-level check in the style of the inventory tests,
  that `release_global_db_lock` and the three bench and maintenance bins call
  `open_with_config_without_activation`, not `open_with_config`.

### Suites that must stay green

`scheme_sweep_tests.rs`, `tools/tests/ct_wisdom_scheme.rs` (existing cases),
the `clear_vault_tables` test in `db/queries.rs`, the `restore_sync` tests,
the `wisdom_floor_state` tests, the writer and reader inventory tests
(`embed_scheme.rs:621`, `:663`), and the INTENT item-4 suites that the
2026-11-27 waiver ruling keeps: no superseded fact injected, exactly-once,
and byte-identical cached output.

After the M2 audit fixes, these suites must also pass (r5-M2):
`tools/tests/ct_wisdom_match.rs`, `tools/tests/cli_wisdom_two_stage.rs`,
`tools/tests/ct_status.rs`, `tools/tests/activity_helper_parity.rs`,
`tools/tests/ct_watch_e2e.rs`, `tools/tests/ct_write_cmds.rs`, every suite
that uses `tools/tests/common/mod.rs`, and every other file the audit names.

### Acceptance check (manual, real embeddings)

Re-run the investigation repro with a build of this branch. Use a scratch
brain under `/mnt/kv-work/scratch/`, the external 4b profile, and
`privacy.mode = "ephemeral"`. Never use the live brain. After the first app
or sidecar open, `ct wisdom scheme status` must show `instr1`. `ct wisdom
match` must deliver the deposited fact on its own wording with no manual
command. Add one activity probe (r5-M1): `ct wisdom match --path <a vault
path>` must report `gate_uncalibrated` and deliver nothing. Record the
transcript in the PR body.

Transcript checklist:

- [ ] `ct wisdom scheme status` before the first hooked open (`raw`).
- [ ] `ct wisdom scheme status` after the first hooked open (`instr1`).
- [ ] Message gate on the deposited fact's wording: open, delivers.
- [ ] Activity gate (`--path`): `gate_uncalibrated`, no entries.
- [ ] The one stderr activation line from the hooked host.

## Out of scope / open questions

Out of scope:

- A profile check on the manual `ct wisdom scheme activate instr1`. The
  manual command keeps its current behavior.
- New floor rows, including `local:nomic-embed-code:instr1` (#415).
- `:activity:instr1` and `:instr1:two-stage:*` floor rows (r5-M1). Without
  them, the activity gate abstains and message `--two-stage` falls back to
  v1 on flipped brains (§8). A follow-up issue for these calibrations is
  filed with the PR, and the PR body links it.
- New doctor or status warning text (the E7 ruling declined it).
- Any change to V27, to `clear_vault_tables`, or to the reader SQL.
- Rollback tooling. Rollback stays a manual owner procedure.

Open questions for the owner:

1. **RESOLVED BY THE RULING — default installs stay silent on MCP
   `wiki_search` until #415.** Constraint 3 states the activation check stays
   fail-closed when the active embedder profile lacks calibrated `instr1`
   support. `local:nomic-embed-code` has no `:instr1` floor row, so a literal
   default install keeps an empty `wiki_search` until the operator activates
   by hand or #415 lands the `:instr1` floor row (§8). This silence is the
   ruling's own consequence, not an open decision; recorded here so the PR
   and release notes state it plainly.
2. **RESOLVED — benchmark waiver GRANTED (Kurt, in-thread msg
   `1577429400364777525`, 2026-12-01). VERBATIM rationale for the record:**
   "Waiver granted for #414 — you may skip the LongMemEval, abstention-rate,
   and paraphrase runs. Rationale for the spec record: matcher SQL and the
   #417-calibrated floors (0.64 / 4b, 0.63 / 8b) are unchanged, and flipping
   the stored read-scheme to `instr1` brings affected brains into the exact
   `instr1` state #417 already measured (assuming the flip precondition
   strictly verifies existing vectors were written under `instr1`). Proceed
   through the Tier-4 gate with the 14-case test plan and live repro."
   The ruling's stated assumption HOLDS by construction: the flip
   precondition is zero unstamped rows (§1), where an unstamped row is a live
   row with a non-null `embedding_blob` whose `embed_scheme` is not `instr1`
   — the same predicate as `count_unstamped_entries`
   (`embed_sweep.rs:279-287`, independently confirmed by both review
   cycles). A brain flips only when every live embedded vector is verified
   as `instr1`-stamped; NULL-blob rows carry no vector and are stamped when
   their embed lands. The PR body must record the waiver next to the test
   plan.

   Scope note (r5-m4): the ruling text says "the 14-case test plan". The
   current plan has 26 cases (U1-U16, I1-I10). It is a SUPERSET of the
   scope the waiver names: review cycles since r1 only added cases (I9, I10,
   and new legs such as I1(c)) and removed none. The PR record must state this, so the
   waiver and the plan do not look mismatched. The precondition limit in §5
   (stamp only, no model stamp; r5-m1) does not affect the waiver.

## Author notes to reviewer

These notes record where the verified code differs from the investigation,
or where this spec departs from the investigation's framing of D.

1. **D does not run inside `migrate()`.** The investigation calls D a
   "migration". `migrate()` receives only the connection, the vault roots and
   the database directory (`connection.rs:220`). It has no config and no embed
   profile, so it cannot evaluate constraint 3. This spec runs D after
   `migrate()` returns, at three hook points (§2).
2. **No marker.** The investigation describes D as "marker-guarded".
   Constraint 1 asks whether a marker is needed. The analysis in §3 finds that
   it is not. The ruling allows this outcome. Please test the reasoning in
   §3 directly.
3. **No visibility change to `activate_instr1_locked`.** The investigation
   says D needs the private body exposed or copied. Because D runs outside
   any migration transaction, it calls the public `activate_instr1`
   (`embed_scheme.rs:240-264`), which already holds the write lock from count
   through flip.
4. **`activate_instr1` has no profile check.** Constraint 3 says the "reused
   activation check remains fail-closed" when the profile lacks a calibrated
   `instr1` floor. The verified check counts rows only
   (`embed_scheme.rs:267-281`). This spec adds the profile check in front of
   it (§5); it is new code, not reused code.
5. **`ct wisdom match` never migrates.** It opens read-only
   (`tools/src/queries.rs:1159`). So the CTI hot path never runs D and pays
   no D cost. This agrees with the investigation's Fable m4 scope note.
6. **Constraint 3 leaves default installs unfixed.** The investigation lists
   default installs as an affected class. Under constraint 3, D does not
   change them. Settled: owner question 1 (resolved by the ruling).
7. **Resolved in r2 (cycle-2 Opus review).** The review confirmed items 1-5.
   It found four r1 claims that the code does not support. r2 corrects them:
   H1 had non-host callers (r2-m1, §2); a write-protected file does reach H2,
   so the step-1 guard carries the load (r2-m2, §4); the rollback hand SQL
   would write a false stamp, so §3.1 now cites the #265 mechanism-4 order
   (r2-m4); default installs print the existing profile fallback notice
   (r2-m5, §10).
8. **Tier-4 Fable gate (r5).** The reviewer confirmed the mechanism, items
   1-5, the no-marker reasoning, and the hook-point set. It found two
   overclaims and six gaps in the text, now corrected: the activity gate
   still abstains after the flip (r5-M1, §8); the test fallout is
   deterministic, not only a parallel-run effect (r5-M2, Files touched); the
   precondition checks the scheme stamp, not the model (r5-m1, §5); step 2
   separates a parse failure from I/O errors (r5-m2, §1); I2 and I3 compile
   only inside `lib.rs` (r5-m3); the waiver scope note (r5-m4); re-fire only
   at a hooked open (r5-m5, §9); the profile may be passed in at H2 (r5-m6).
   RR1 (#265 text verified, §3.1), RR2 (`lib.rs:4707` in H1) and RR3 (I9
   accepts both paths) are answered in place. Item 6 is settled: owner
   question 1 records it as the ruling's own consequence.
