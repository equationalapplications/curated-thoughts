# Investigation — #414: fresh brains read `raw` while every writer stamps `instr1`

**Date:** 2026-12-01
**Status:** Investigation — Step 0 CONVERGED (live repro + Opus r1 + Fable c1 REQUEST CHANGES folded + Fable c2 APPROVE; 3 residual one-line minors N1-N4 folded in r4). Superseded by `spec.md` (Implemented; PR #432)
**Lane:** `lane-414-fresh-brain-scheme` (worktree `/mnt/kv-work/ct-414-scheme`, base `bb46486f`)
**Issue:** equationalapplications/curated-thoughts#414 (OD-4 referral, parent spec `specs/2026-11-28-embedder-calibration-floors`)

**Revision history**
- r5 (2026-12-01): **Q1 owner ruling received** (Kurt, in-thread msg `1577412675116470415`) — see "Owner ruling — Q1" below. Spec authored under Direction D.
- r4 (2026-12-01): Fable c2 delta re-review ($4.91 / 8 turns, resumed session, `.hermes/step0/investigation-fable-c2.json`) — **VERDICT: APPROVE**; all 9 cycle-1 findings confirmed resolved, changed cites independently spot-checked, version-skew claim reproduced by the reviewer. Three residual one-line minors + nit folded here: N1 D pre-check contradiction fixed (drop "non-empty table" — the activation check itself flips an empty table, `activate_is_idempotent` `embed_scheme.rs:979-991`); N2 reachability sentence corrected (external-4b fresh brains have been able to hit this since V27 — the repro itself is a 4b brain on ct-3.22.0, pre-#417; #417 widened it to 8b and quieted the doctor there); N3 transcript evidence gap fixed (in-session status lines were captured truncated; full-status post-session snapshot appended to the transcript); N4 spec cite fixed to `spec.md:70-72`.
- r3 (2026-12-01): Fable r1 ($4.21 / 55 turns, `.hermes/step0/investigation-fable-r1.json`, verdict REQUEST CHANGES, 0 BLOCKER / 2 MAJOR / 7 minor) — all findings verified against the live tree and folded: M1 A′ matrix cell corrected (V27's seed fires only at column-add, so A′ does NOT cover pre-fix empty brains — Opus r1's M2 reasoning was itself wrong there); M2 incoherence is NOT fresh-install-specific (clear-branch vault switch regenerates it — new matrix column + rewritten Q4 + candidate hooks); m1 Problem statement scoped per surface/profile (default profile is uncalibrated Local nomic); m2/m3 D-mechanics pinned (private fn, meta-key marker, steady-state pre-check); m4 migration claim scoped; m5 B-cell annotated; m6 cites fixed; m7 version skew resolved (scheme-path files identical v3.22.0→bb46486f). RESEARCH_REQUEST answered with receipts (inlined).
- r2 (2026-12-01): Opus r1 ($0.67 / 17 turns) — M1 V27-backfill claim corrected (V27 stamps `raw`); M2 coverage mislabel fixed + A′ added (A′ reasoning since corrected by Fable M1); M3 B-hazard corrected + Direction D added; m1/m3/m4 cites and floor keys fixed; m5 RESEARCH_REQUEST answered.
- r1 (2026-12-01): initial investigation with live repro.

## Problem

On a brain that reads `raw` while its entries are all runtime-stamped
`instr1`, the SEMANTIC read surfaces return nothing: the gate filters
candidates by the read scheme and no raw rows exist. Which installs hit this,
and on which surface, depends on the embed profile (r1 m1 correction — scoped):

- **External-profile brains** (e.g. the EA vault's `external:qwen/qwen3-embedding-4b`):
  BOTH scheme-filtered semantic surfaces are affected — the wisdom gate
  (`ct wisdom match`) and the sidecar's MCP `wiki_search`/`wiki_context`. A
  fresh external brain recalls nothing until the operator manually runs the
  `activate_instr1` cutover. The repro below demonstrates the gate surface
  live.
- **Literal default installs** (`EmbedProfile::Local { model:
  "nomic-embed-code" }`, `embedder/mod.rs:173-178`): that profile has NO floor
  row under either scheme (`wisdom_match.rs:88-137`), so `ct wisdom match`
  returns `gate_uncalibrated` before AND after activation — the gate surface
  is not the visible symptom there; the affected surface is MCP
  `wiki_search`/`wiki_context` (mechanics code-verified at
  `tool_dispatch.rs:1245-1259` + `wiki_graph.rs:417-431` by the Fable
  reviewer; no floor probe on that path).

The E7 owner ruling (2026-11-30, option 1) accepted the *documented operator
contract* for this; that contract text landed in PR #417
(`docs/config-reference.md`, "Wisdom gate floors and `activate_instr1`").
This investigation covers the still-un-adjudicated *auto-activation direction*
the issue referred to OD-4.

## Reproduction (Step 0a) — REPRODUCED LIVE 2026-12-01 (ct-3.22.0, fresh scratch brain)

Environment: installed release binary `ct-3.22.0`; isolated scratch brain +
vault + cloned config under `/mnt/kv-work/scratch/tmp/ct414-repro/`
(`CURATED_BRAIN_DIR` / `CURATED_BRAIN_CONFIG` / `CURATED_VAULT_ROOT`); config
cloned from the production config via jq with only `vault_path` repointed and
`privacy.mode = "ephemeral"` — i.e. the repro exercises the EXTERNAL profile
(qwen3-embedding-4b), not the literal default (see Problem for the default
profile's distinct behavior). The privacy pin: a fresh config ships `strict`,
which fail-closed cuts external generation for librarian synthesis — INTENT
rule 11, verified at `librarian/synthesis.rs:285-341` (`build_llm_completer`:
`Unconfigured` → `Ok(None)`, External gated on `effective_mode` /
`allows_external_generation`); production brains that run synthesis have
networking allowed). Production sidecar brain untouched. Full transcript:
`/mnt/kv-work/scratch/tmp/ct414-repro/repro-table.txt` (exists on disk;
supplied in the cycle-2 review context). Evidence note (Fable c2 N3): the
in-session `scheme status` lines were captured truncated (active + raw only);
the `instr1: 5` count was observed live during the repro session, and a FULL
status snapshot from the same scratch brain is appended to the transcript
post-session (post-activation, after one additional later synthesis →
`instr1: 6`) — same class, count moves with librarian passes.

**Version skew (Fable m7, resolved):** the repro ran on ct-3.22.0 while the
code cites are against `bb46486f` (v3.24.1). `git diff --stat
v3.22.0..bb46486f` over the scheme-path files shows `embed_scheme.rs`,
`wiki_graph.rs`, `embed_sweep.rs`, and `db/queries.rs` UNCHANGED, and
`wisdom_match.rs` / `tools/src/queries.rs` grown only by floor-row + tooling
additions (+247 lines, zero deletions in the filter paths) — the repro's
mechanics carry over unchanged.

Repro table (fresh brain → ingest 2 docs → deposit 1 fact → re-ingest →
librarian run 2/2 ok):

| Probe | read scheme `raw` (fresh) | after `activate instr1` |
|---|---|---|
| `ct wisdom scheme status` | active `raw`; **raw: 0, instr1: 5** | active `instr1`; raw: 0, instr1: 5 |
| `ct wisdom match -- "when does the zanzibar quicksand fox walk"` | `wisdom_gate_decision … raw closed 0` — **gate CLOSES on the fact's own wording** | `instr1 open 2` — delivers 0.8374 / 0.7230 (above the 4b `:instr1` floor, 0.64) |
| `ct recall --json` (`wiki` / `results`) | wiki: 5, chunks: 3 | wiki: 5, chunks: 3 (unchanged — see surfaces below) |

Reading: the librarian synthesized 5 `instr1`-stamped entries into a brain
whose read filter is `embed_scheme = 'raw'`; the semantic gate therefore finds
zero candidates and closes, on a query that scores 0.84 against the deposited
fact once the scheme matches. Recall is silent until manual activation —
reproduced exactly as filed.

### Affected surfaces (verified, not assumed)

The scheme filter applies to the SEMANTIC read surfaces only:

- **`ct wisdom match`** — the filter is applied at runtime from the ONE scheme
  resolution in `entry_eligibility_where` (`wisdom_match.rs:829-835`
  interpolates `scheme_filter_sql(t.scheme)`; resolution happens in
  `temporal_columns`, `wisdom_match.rs:561-571` → `resolve_reader_scheme`).
  LIVE-REPRODUCED (table above). Consumer: CTI live delivery
  (issues #265/#282) — an external-profile fresh brain delivers no wisdom
  facts.
- **MCP `wiki_search` / `wiki_context`** (the sidecar's semantic reads — the
  production recall surface for agents) — verified at
  `tool_dispatch.rs:224-226` (`dispatch_wiki_search` →
  `wiki_graph::wiki_search_in_scheme(conn, …, scheme)`, comment: "`scheme` is
  the request's ONE read-scheme resolution — the same value the query text was
  prefixed under") and `tool_dispatch.rs:258-270` (`dispatch_wiki_context` →
  `wiki_context_in_scheme(…, scheme)`); the SELECTs interpolate the filter at
  `wiki_graph.rs:417-431` (reader-inventory test pins the token,
  `embed_scheme.rs:698`; the Fable reviewer independently confirmed the
  call-path at `tool_dispatch.rs:1245-1259`). Code-verified; not separately
  live-run over JSON-RPC (identical filter mechanics already reproduced live
  via the gate).
- **NOT affected:** CLI `ct recall`'s wiki leg — `rank_wiki_entries_at`
  (`tools/src/queries.rs:181-220`) is a LIKE-based text match with no
  embedding and no scheme dimension (hence unchanged across activation), and
  the chunk search leg has no scheme column on chunks. Also NOT affected:
  `ct wiki list` / `ct wiki get` (direct row reads).

## Code-level root cause (verified on main `bb46486f`, 2026-12-01)

The mismatch is a designed-in property of the V27 cutover shape, not a
regression. Chain, with file:line (r1's wrong cites corrected per Opus M1/m1;
the "fresh-install-specific" framing corrected per Fable M2 — revision
history):

1. **V27 seeds the read scheme `raw`, and its backfill stamps `raw` too —
   coherent at cutover time.**
   `src-tauri/src/db/connection.rs` ~1093-1119: V27 adds
   `llm_wiki_entries.embed_scheme TEXT NOT NULL DEFAULT 'raw'`, backfills
   `UPDATE … SET embed_scheme = 'raw' WHERE embed_scheme IS NULL` (:1106-1108,
   the explicit spec-pinned backfill — it stamps **`raw`**, matching the
   `raw` read seed, not `WRITE_SCHEME`), and seeds
   `llm_wiki_meta.wisdom_active_scheme = 'raw'` (:1115-1118, `INSERT OR
   IGNORE`). The seed can only ever fire ONCE per brain, at the moment the
   column is ADDED: it sits inside the column-add branch and `INSERT OR
   IGNORE` would never override an existing key (`connection.rs:1087-1120`);
   the V24-style column-add ladder re-runs ungated on every open but is
   PRAGMA-guarded so the branch is skipped once the column exists
   (`connection.rs:840-851`, `apply_v27_embed_scheme`). A *missing* key also
   reads as `raw` (`src-tauri/src/embed_scheme.rs:118-131`, `read_scheme`;
   test `read_scheme_defaults_to_raw_when_meta_key_missing`, :764).
2. **Every runtime write stamps `instr1`; no raw write path exists.**
   `WRITE_SCHEME = "instr1"` (`embed_scheme.rs:33`); the sweep stamps it on
   every embed (`src-tauri/src/embed_sweep.rs:103`, resumable workset :215).
   The `graph_reanchor` migration bin shares the same writer via
   `apply_embeddings` (`embed_sweep.rs:458-461` test doc comment — the "stamps
   WRITE_SCHEME" note lives there, NOT in V27). On an EXISTING brain, V27's
   raw backfill + raw read seed are self-consistent until the operator runs
   the cutover sweep + activation. An EMPTY TABLE WITH A RAW SEED is NOT
   self-consistent: the first runtime write stamps `instr1` and recall goes
   silent — and that state is reachable not only on fresh installs but on ANY
   brain whose entries are deleted while the meta seed survives (the
   clear-branch vault-switch path; Fable M2, see Fix directions).
3. **Readers filter candidates by the read scheme.**
   `scheme_filter_sql` (`embed_scheme.rs` ~212-217) emits
   ` AND embed_scheme = '<scheme>'`; each reader resolves ONCE per request via
   `reader_scheme`/`resolve_reader_scheme` (:169-200) — V27+ shape always
   yields `Some(read_scheme)` — and interpolates the filter into its candidate
   SELECT (gate: `wisdom_match.rs:561-571` + `:829-835`; MCP wiki reads:
   `tool_dispatch.rs:224-226/258-270` → `wiki_graph.rs:417-431`). So on a
   never-activated V27+ brain the filter is `embed_scheme = 'raw'` against an
   all-`instr1` table: structurally zero candidates.
4. **The only sanctioned flip is manual and fail-closed.**
   `activate_instr1` (`embed_scheme.rs:240-281`) accepts only `instr1`
   (fail-closed, "rollback is a manual owner procedure"). Ordering detail
   (r1 m3): `activate_instr1_locked` — a PRIVATE fn (:267) — counts unstamped
   rows BEFORE the AlreadyActive check (:268-274); the count covers only LIVE
   rows with a non-null blob (`count_unstamped_entries`,
   `embed_sweep.rs:275-287`: "NULL-blob rows are scheme-agnostic and do not
   block"). An `instr1`-seeded brain holding a live raw-blob row gets
   `Refused { outstanding }`, not a no-op. On a fresh brain activation
   succeeds immediately — the operator just has to know to run it.
5. **Visibility, post-E7.** The doctor resolves the read scheme's floor state
   (`doctor/mod.rs:179` → `wisdom_match::wisdom_floor_state(&profile, …,
   &conn)`); on a brain whose read scheme now has a calibrated floor row (the
   8b raw row landed via #417), the warning goes quiet while recall stays
   empty — the exact never-activated-vs-deliberate ambiguity Kurt's E7 ruling
   (option 1, operator contract) declined to disambiguate with new warning
   code.

## Why this bites now (not at cutover time)

At the #265 cutover, every live brain was an *existing* brain: an operator ran
the sweep + activation as part of the migration, and V27's raw backfill + raw
read seed were self-consistent until then. An empty-table-with-raw-seed brain
has no operator in the loop and no raw rows to be consistent WITH — and the
shape has been reachable for external-profile fresh brains since V27 itself
(the repro below is a 4b brain on ct-3.22.0, which predates #417 — Fable c2
N2; 4b has carried both floor keys since 2026-10-07). What #417 changed is
scope: it widened the calibrated-profile set (8b pair) and quieted the doctor
on 8b raw-reading brains, making the silent state more likely to go unnoticed.
The #415 default-profile campaign that would complete the default-install
picture is DEFERRED and blocked on the macbook-01 LaunchAgent bounce (parent
spec `spec.md:5,758` — r1 m1 correction); the floor row it would eventually
add, `local:nomic-embed-code:instr1` as primary deliverable
(`spec.md:70-72`), is what would make a fixed default install actually
deliver. The class also regenerates on EXISTING brains via the clear-branch
vault switch (Fable M2), so "new installs only" is not a bounded population.

## Owner ruling — Q1 (Kurt, 2026-12-01, in-thread msg `1577412675116470415` — VERBATIM)

Go with **D** — run the existing fail-closed `activate_instr1` check on read-write brain open when the read scheme is still `raw`.

Pin three constraints for the Opus spec authoring pass so we don't pay for an avoidable revision cycle:

1. **Marker vs. vault-switch semantics:** Note that if you don't write the marker on refusal AND already skip whenever `read_scheme == "instr1"`, check whether a separate meta marker is only needed to honor an explicit operator downgrade back to `raw` — and if a marker is kept, ensure whatever vault-switch / brain-reset path resets `read_scheme` to `raw` also clears that marker so the vault-switch class genuinely re-fires as promised.
2. **Read-only DB openers stay pure:** Never run D's write check on `SQLITE_OPEN_READ_ONLY` connections (e.g., `ct proposals harvest` in PR #418 or read-only CLI readers) — gate it strictly to the normal read-write DB open/init path.
3. **Profile safety:** Confirm the reused activation check remains fail-closed if live `raw` rows exist OR if the active embedder profile lacks calibrated `instr1` support (consistent with E9), leaving the brain untouched with no marker written on refusal.

Proceed with the Opus spec run on #414 under D.

(E9 reference: the #417 embedder-floors voyage ruling — uncalibrated profile keys stay pinned out of the gate; an uncalibrated profile must never be reported as deliverable. See `specs/2026-11-28-embedder-calibration-floors/spec.md` §E9 and this doc's open question 5.)

## Proposed fix directions (no decision made here — spec's job)

Coverage matrix (brain classes × directions; "pre-fix populated" = brains
created on current releases that already hold `instr1` rows and still read
`raw` — the repro case; the last column is Fable M2's class):

| Direction | post-fix fresh | pre-fix empty | pre-fix populated | deliberately raw | emptied by clear-branch switch (raw seed kept) |
|---|---|---|---|---|---|
| A (new state-conditioned migration) | fixed | fixed | **stays broken** | untouched | **stays broken** unless the condition re-evaluates every open |
| A′ (edit V27 seed) | fixed | **stays broken** (becomes pre-fix populated on first deposit) | **stays broken** | untouched | **stays broken** |
| B (onboarding-time auto-activation) | fixed | fixed | fixed **on next successful deposit** | hazard — see below | fixed **on next successful deposit** |
| D (meta-marker-guarded migration running the activation check) | fixed | fixed | fixed | refuses (live raw-blob rows → outstanding > 0) | fixed if re-fires; depends on marker semantics on `Refused` |

- **A. New migration seeding `wisdom_active_scheme = 'instr1'` when the
  entries table is empty.** r2's claim that a V27 seed edit covers the same
  brains is WITHDRAWN per Fable M1: the seed can only fire at column-add — a
  pre-fix brain already has the column, and `INSERT OR IGNORE` would not
  override the key anyway (`connection.rs:1087-1120`). Only a NEW migration
  evaluates its condition on existing brains, and only if it re-evaluates on
  every open (not one-shot) does it also cover the clear-branch class.
- **A′. Edit V27's seed itself** to `instr1`-when-table-empty. Post-fix
  fresh installs only — strictly narrower than A; its sole advantage is not
  adding a migration step, weighed against rewriting a shipped migration's
  recorded behavior. r2's "A and A′ differ only on the pre-fix empty class;
  self-heal under either" was WRONG and is withdrawn (Fable M1).
- **B. Onboarding-time auto-activation.** After a successful deposit on a
  brain whose read scheme is `raw`, auto-run the activation (Fable m5: a
  brain that is only READ, never re-deposited, stays broken — annotated in
  the matrix). r2's corrected hazards stand: a flip-eligible brain has zero
  live raw-blob rows, so nothing visible is hidden; reader mixing is already
  prevented by the declared-scheme rule (`:173-175`). Remaining real cost: a
  hidden per-deposit state mutation fighting the fail-closed cutover design.
- **C. Change the default resolution** (missing/unset → `instr1` on V27+).
  Rejected early: it flips established raw-reading brains silently, and V27
  seeds the key so "missing" only exists pre-V27 — the shape where `raw` must
  stay.
- **D. One-time marker-guarded migration running the activation check**
  (added per Opus M3, mechanics pinned per Fable m3):
  - `activate_instr1_locked` is PRIVATE (`embed_scheme.rs:267`) — the
    migration needs it exposed (pub + `#[doc(hidden)]`) or a re-implementation
    of the same check; the spec must choose.
  - The marker MUST be an `llm_wiki_meta` key, not a version stamp: stamps
    are V22-gated and deferred on rootless opens (`connection.rs:845-850`;
    `embed_scheme.rs:785-791` shows a fresh in-memory brain capping at 21).
  - An unconditional `BEGIN IMMEDIATE` + count on EVERY open breaks the
    steady-state rule V24/V27 follow (`connection.rs:1084-1085`; the
    unindexed-scan warning at :1103-1105) — D needs an unlocked pre-check
    (read scheme `raw` + no marker; deliberately NOT "non-empty table" —
    Fable c2 N1: the activation check flips an empty table without issue,
    `activate_is_idempotent` `embed_scheme.rs:979-991`, and gating on a
    non-empty table would leave fresh brains silent until the NEXT migrating
    open after their first deposit) before taking the write lock.
  - **Marker semantics on `Refused` are UNSPECIFIED and matter** (Fable M2):
    if the marker is written even when the flip is refused, the clear-branch
    class is never rescued; if it is not written, D re-fires harmlessly every
    open until conditions allow the flip (cheap with the pre-check).
  - Covers pre-fix populated brains AND (with re-fire semantics) the
    clear-branch class and post-fix `.bak` restores: a pre-fix backup carries
    raw seed + `instr1` rows and no marker, so a restore is a NEW "pre-fix
    populated" brain — a class that does NOT drain over time under A/A′.

The mechanism choice is an owner question with a real trade: seed-level
simplicity (A/A′ — new installs only, everything else stays on the E7
operator contract) vs one-shot-flip rescue (D — covers populated pre-fix
brains, clear-branch switch states, and restored backups, at the cost of a
new migration-time write path and marker bookkeeping). Decision belongs to
the spec + owner.

## Open questions (must be settled by the spec)

1. **Which mechanism** — A/A′ (seed/migration-level, coverage-limited) vs D
   (one-time flip with re-fire semantics) vs B (per-deposit trigger; weakest
   design fit). Coverage matrix above. (Issue design question 1.)
2. **Interaction with `activate_instr1` and cutover tooling** — ordering
   detail from r1 m3: an `instr1`-seeded brain holding a live raw-blob row
   returns `Refused`, NOT `AlreadyActive` (count precedes the check,
   `embed_scheme.rs:268-274`); the spec must state which outcome each brain
   class gets and verify the scheme sweep + `drift`/`heal` treat seeded
   brains identically to activated ones. (Question 2.)
3. **Does `raw` stay a supported read scheme?** Spec §1.2 constraints say the
   pre-V27/rollback shapes keep `raw`. The invariant to preserve (Fable M2's
   restatement): **the read scheme may be `raw` only while live raw-embedded
   rows exist.** The doctor's read-scheme resolution rule (never report
   calibrated on a scheme-less brain) must keep holding. (Question 3.)
4. **Emptiness, one-shot semantics, and the clear/restore shapes** (rewritten
   per Fable M2 — r1/r2's "deliberately-raw brain that is later emptied"
   premise was INVERTED: with no raw write path, an emptied raw brain can
   only receive `instr1` rows or be replaced by a restore that brings its own
   meta, so one-shot "protection" would only protect the broken state):
   - "Empty" = `COUNT(*)` or live rows (`deleted_at IS NULL`)? Concrete case
     (Fable m2): a raw-seeded brain whose raw rows are all NULL-blob or
     soft-deleted flips today under `count_unstamped_entries` semantics; a
     later un-deleted raw row becomes invisible to recall and makes manual
     activation refuse.
   - Candidate hooks for the clear-branch class (spec to choose): reset the
     seed inside `clear_vault_tables`' transaction (the table is provably
     empty there — `db/queries.rs:213-232` deletes entries, and the meta-keep
     test `db/queries.rs:1022-1035` pins the seed's survival as a DELIBERATE
     keep, so changing it is a policy change), or a state-based re-evaluated
     condition (A every-open / D re-fire) instead of one-shot.
   - Restore shapes: the restore branch swaps the whole `brain.db` from
     `brain.db.bak` (`lib.rs:2298-2330`) so meta travels with rows; the
     clear branch deletes rows and reopens via `switch_reopen_paths` →
     `open_with_config` → `migrate()` (`lib.rs:2369-2390`,
     `connection.rs:3034-3048`). Any marker must traverse these correctly
     (#380/#382 family).
   - Migration-order scope (Fable m4): `migrate()` runs on open, before any
     write, for APP and SIDECAR opens; CLI read paths open read-only WITHOUT
     migrating (`tools/src/queries.rs:203-204`) and `migrate_brain_db` is
     best-effort (`connection.rs:3111-3125`) — the spec must not assume
     migration runs in every process that reads.
5. **Floor coverage after the flip** (r1 m4 + Fable m1/m6): calibrated keys —
   4b `raw` 0.70 (`wisdom_match.rs:97`), 4b `:instr1` 0.64 (:101), 8b `raw`
   0.69 (:104), 8b `:instr1` 0.63 (:106) — range 97-106. Local
   `nomic-embed-code` keys are UNCALIBRATED → a literal default install
   abstains (`gate_uncalibrated`) with the flip in place, and post-fix fresh
   brains resolve `local:nomic-embed-code:instr1` only — an E7-worded
   raw-only nomic row (`spec.md:645-646`) would never apply to them. #415's
   campaign (deferred) targets `local:nomic-embed-code:instr1` as its primary
   deliverable (`spec.md:66-70`). The spec must say which default profiles
   actually become deliverable, so the fix does not just move fresh brains
   from "empty" to "abstains".
6. **Release framing.** Changelog + `docs/config-reference.md` note; the E7
   operator contract text stays true for existing brains either way, and its
   scope for pre-fix populated brains depends on the mechanism chosen (Q1).

## Constraints carried from the parent spec

- Doctor/status must keep resolving the READ scheme (never report calibrated
  on a scheme-less brain).
- Scope discipline: mechanism decisions here, not in any floors lane.
- Rollback remains a manual owner procedure — no auto path back to `raw`.

## RESEARCH_REQUEST receipts (Fable r1 items 1-3)

1. **#414 body + ruling comment `7299759217`:** verified via `gh issue view
   414` earlier this session — the issue's three design questions map to open
   questions 1/2/3 as cited, and the ruling comment is the verbatim E7
   option-1 record ("accept the explicit `activate_instr1` operator contract
   … no new brain-inspection warning code on #414"; "the issue's broader
   auto-activation direction (OD-4 referral) is not adjudicated here").
2. **#415 scope:** parent spec `specs/2026-11-28-embedder-calibration-floors/
   spec.md` — calibration targets the default profile `local:nomic-embed-code`
   with `:instr1` as "the primary deliverable" (:70-72) and a raw row in the
   calibration table (:94); the campaign is currently deferred/blocked on the
   macbook-01 LaunchAgent bounce (:5, :758); "primary deliverable" wording at
   :70-72 (Fable c2 N4).
3. **Transcript:** `/mnt/kv-work/scratch/tmp/ct414-repro/repro-table.txt`
   exists (the fresh-run table is reproduced verbatim in this doc); supplied
   in the cycle-2 review context.
