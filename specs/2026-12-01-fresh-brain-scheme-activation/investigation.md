# Investigation — #414: fresh brains read `raw` while every writer stamps `instr1`

**Date:** 2026-12-01
**Status:** Investigation — Step 0a live repro DONE; Step 0e Opus r1 adjudicated (3 MAJOR + 5 minor, all verified real and folded); Fable tier next
**Lane:** `lane-414-fresh-brain-scheme` (worktree `/mnt/kv-work/ct-414-scheme`, base `bb46486f`)
**Issue:** equationalapplications/curated-thoughts#414 (OD-4 referral, parent spec `specs/2026-11-28-embedder-calibration-floors`)

**Revision history**
- r2 (2026-12-01): Opus r1 ($0.67 / 17 turns, `.hermes/step0/investigation-opus-r1.json`) — every MAJOR/minor verified against the live tree and folded: M1 V27-backfill claim corrected (V27 stamps `raw`, not `WRITE_SCHEME`); M2 A/B coverage mislabel fixed + coverage matrix + A′ added; M3 B-hazard corrected + Direction D added; m1 gate-filter cites fixed; m3 activation ordering added; m4 floor keys named + floor-coverage question added; m5 RESEARCH_REQUEST answered with receipts (inlined below).
- r1 (2026-12-01): initial investigation with live repro.

## Problem

On a fresh default install, the reader and the writers disagree about the embed
scheme. Every runtime write stamps deposits `instr1` (there is no raw write
path), but the read scheme seeds and defaults to `raw`, so semantic recall
returns nothing until the operator manually runs the `activate_instr1` cutover.
The E7 owner ruling (2026-11-30, option 1) accepted the *documented operator
contract* for this; that contract text landed in PR #417
(`docs/config-reference.md`, "Wisdom gate floors and `activate_instr1`"). This
investigation covers the still-un-adjudicated *auto-activation direction* the
issue referred to OD-4.

## Reproduction (Step 0a) — REPRODUCED LIVE 2026-12-01 (ct-3.22.0, fresh scratch brain)

Environment: installed release binary `ct-3.22.0`; isolated scratch brain +
vault + cloned config under `/mnt/kv-work/scratch/tmp/ct414-repro/`
(`CURATED_BRAIN_DIR` / `CURATED_BRAIN_CONFIG` / `CURATED_VAULT_ROOT`); config
cloned from the production config via jq with only `vault_path` repointed and
`privacy.mode = "ephemeral"` (a fresh config ships `strict`, which fail-closed
cuts external generation for librarian synthesis — INTENT rule 11, verified at
`librarian/synthesis.rs:285-341` (`build_llm_completer`: `Unconfigured` →
`Ok(None)`, External gated on `effective_mode` / `allows_external_generation`);
production brains that run synthesis have networking allowed). Production
sidecar brain untouched. Transcript:
`/mnt/kv-work/scratch/tmp/ct414-repro/repro-table.txt`.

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
  resolution in `entry_eligibility_where` (`wisdom_match.rs:828-834`
  interpolates `scheme_filter_sql(t.scheme)`; resolution happens in
  `temporal_columns`, `wisdom_match.rs:559-569` → `resolve_reader_scheme`).
  LIVE-REPRODUCED (table above). Consumer: CTI live delivery
  (issues #265/#282) — a fresh default brain delivers no wisdom facts.
- **MCP `wiki_search` / `wiki_context`** (the sidecar's semantic reads — the
  production recall surface for agents) — verified at
  `tool_dispatch.rs:224-226` (`dispatch_wiki_search` →
  `wiki_graph::wiki_search_in_scheme(conn, …, scheme)`, comment: "`scheme` is
  the request's ONE read-scheme resolution — the same value the query text was
  prefixed under") and `tool_dispatch.rs:258-270` (`dispatch_wiki_context` →
  `wiki_context_in_scheme(…, scheme)`); the SELECTs interpolate the filter at
  `wiki_graph.rs:417` (reader-inventory test pins the token,
  `embed_scheme.rs:698`). Code-verified; not separately live-run over
  JSON-RPC (identical filter mechanics already reproduced live via the gate).
- **NOT affected:** CLI `ct recall`'s wiki leg — `rank_wiki_entries_at`
  (`tools/src/queries.rs:181-220`) is a LIKE-based text match with no
  embedding and no scheme dimension (hence unchanged across activation), and
  the chunk search leg has no scheme column on chunks. Also NOT affected:
  `ct wiki list` / `ct wiki get` (direct row reads).

## Code-level root cause (verified on main `bb46486f`, 2026-12-01)

The mismatch is a designed-in property of the V27 cutover shape, not a
regression. Chain, with file:line (r1's two wrong cites corrected per Opus
M1/m1 — see revision history):

1. **V27 seeds the read scheme `raw`, and its backfill stamps `raw` too —
   coherent at cutover time.**
   `src-tauri/src/db/connection.rs` ~1093-1119: V27 adds
   `llm_wiki_entries.embed_scheme TEXT NOT NULL DEFAULT 'raw'`, backfills
   `UPDATE … SET embed_scheme = 'raw' WHERE embed_scheme IS NULL` (:1106-1108,
   the explicit spec-pinned backfill — it stamps **`raw`**, matching the
   `raw` read seed, not `WRITE_SCHEME`), and seeds
   `llm_wiki_meta.wisdom_active_scheme = 'raw'` (:1114-1117, `INSERT OR
   IGNORE`, riding the column-add transaction — runs ONCE per brain, when the
   column is added; the V24-style column-add ladder re-runs on every open but
   is PRAGMA-guarded, `connection.rs:840-851`, `apply_v27_embed_scheme`).
   A *missing* key also reads as `raw`
   (`src-tauri/src/embed_scheme.rs:118-131`, `read_scheme`; test
   `read_scheme_defaults_to_raw_when_meta_key_missing`, :764).
2. **Every runtime write stamps `instr1`; no raw write path exists.**
   `WRITE_SCHEME = "instr1"` (`embed_scheme.rs:33`); the sweep stamps it on
   every embed (`src-tauri/src/embed_sweep.rs:103`, resumable workset :215).
   The `graph_reanchor` migration bin shares the same writer via
   `apply_embeddings` (`embed_sweep.rs:458-461` test doc comment — the "stamps
   WRITE_SCHEME" note lives there, NOT in V27). Consequence: on an EXISTING
   brain, V27's raw backfill + raw read seed are self-consistent until the
   operator runs the cutover sweep + activation; on a FRESH brain there is
   nothing to backfill, so every row is runtime-stamped `instr1` while the
   read seed stays `raw` — the incoherence is fresh-install-specific.
3. **Readers filter candidates by the read scheme.**
   `scheme_filter_sql` (`embed_scheme.rs` ~212-217) emits
   ` AND embed_scheme = '<scheme>'`; each reader resolves ONCE per request via
   `reader_scheme`/`resolve_reader_scheme` (:169-200) — V27+ shape always
   yields `Some(read_scheme)` — and interpolates the filter into its candidate
   SELECT (gate: `wisdom_match.rs:559-569` + `:828-834`; MCP wiki reads:
   `tool_dispatch.rs:224-226/258-270` → `wiki_graph.rs:417`). So on a
   never-activated V27+ brain the filter is `embed_scheme = 'raw'` against an
   all-`instr1` table: structurally zero candidates.
4. **The only sanctioned flip is manual and fail-closed.**
   `activate_instr1` (`embed_scheme.rs:240-281`) accepts only `instr1`
   (fail-closed, "rollback is a manual owner procedure"). Ordering detail
   (r1 m3): `activate_instr1_locked` counts unstamped rows BEFORE the
   AlreadyActive check (:268-274) — an `instr1`-seeded brain holding a raw row
   (e.g. written by an older binary or restored from a raw backup) gets
   `Refused { outstanding }`, not a no-op. On a fresh brain (zero unstamped
   rows) activation succeeds immediately — the operator just has to know to
   run it.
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
read seed were self-consistent until then. A fresh install has no backfill
rows and no operator in the loop — it is born incoherent — but the shape only
became common with lane 3's default-profile campaign (#415) and the calibrated
external 8b floors (#417), where a fresh brain can deposit successfully
end-to-end without ever touching the scheme commands.

## Proposed fix directions (no decision made here — spec's job)

Coverage matrix (brain classes × directions; "pre-fix populated" = brains
created on current releases that already hold `instr1` rows and still read
`raw` — the repro case):

| Direction | post-fix fresh | pre-fix empty | pre-fix populated | deliberately raw |
|---|---|---|---|---|
| A (new empty-table migration) | fixed | fixed | **stays broken** | untouched |
| A′ (edit V27 seed: `instr1` when table empty) | fixed | fixed | **stays broken** | untouched |
| B (onboarding-time auto-activation) | fixed | fixed | fixed | hazard — see below |
| D (one-time marker-guarded migration running `activate_instr1_locked`) | fixed | fixed | fixed | refuses (raw rows present → outstanding > 0), or AlreadyActive |

- **A. Fresh-brain-only seed flip via a NEW migration** seeding
  `wisdom_active_scheme = 'instr1'` only when `llm_wiki_entries` is empty.
  (r1's reason for rejecting a V27 edit — "only new migrations execute" — was
  WRONG and is withdrawn: `apply_v27_embed_scheme` runs on every open and its
  seed fires at column-add time, which on every fresh install IS the first
  open, while the table is still empty — `connection.rs:840-851, 1093-1119`.)
- **A′. Edit V27's seed itself** to `instr1`-when-table-empty (same
  condition, no new migration step). Covers every post-release fresh install
  by the same argument; vs A it is one less migration step, but it rewrites a
  shipped migration's recorded behavior — a spec-level call (migration
  history honesty vs step count). A and A′ differ ONLY on the pre-fix
  still-empty class (tiny; those brains fix themselves on the next launch
  under either).
- **B. Onboarding-time auto-activation.** After a successful deposit on a
  brain whose read scheme is `raw`, auto-run the activation. r1's hazards,
  corrected per Opus M3:
  - *"Silently flips deliberately-raw brains"* — weaker than r1 claimed: a
    brain that meets the flip precondition has zero live unstamped/raw
    embedded rows (raw-embedded rows exist only where V27 backfilled and the
    sweep hasn't run — and then the precondition REFUSES). What B could hide
    is only the never-activated *decision*, not visible raw recall.
  - *"Races with concurrent readers"* — mostly already handled: readers take
    the declared scheme through `resolve_reader_scheme` (:173-175), so a
    mid-request cutover cannot pair one scheme's query text with another
    scheme's rows.
  - Remaining real cost: a hidden state mutation that fights the fail-closed
    cutover design (no operator in the loop), and it fires per-deposit rather
    than once.
- **C. Change the default resolution** (missing/unset → `instr1` on V27+).
  Rejected early: it flips established raw-reading brains silently, and V27
  seeds the key so "missing" only exists pre-V27 — the shape where `raw` must
  stay.
- **D. One-time marker-guarded migration that calls
  `activate_instr1_locked`** under the same `BEGIN IMMEDIATE` (added per
  Opus M3). Reuses the reviewed fail-closed precondition: raw-backfilled
  brains refuse (outstanding > 0), `instr1`-reading brains are AlreadyActive,
  fresh/populated raw-seeded brains with all-`instr1` rows flip safely.
  Covers pre-fix populated brains without B's per-deposit trigger; needs a
  marker (`llm_wiki_meta` key or version stamp) so it never re-fires, and the
  same one-shot semantics question as A (see open question 4).

r1's "Direction A is the leading candidate" is downgraded: A/A′ and D fix
different slices of the coverage matrix, and the choice between
"seed-level for new installs only" vs "one-time flip that also rescues
populated pre-fix brains" is exactly the owner question the spec must put to
Kurt (it trades the E7 operator contract's scope for migration complexity).
Decision belongs to the spec + owner.

## Open questions (must be settled by the spec)

1. **Which mechanism** — A/A′ (seed-level, new installs only) vs D (one-time
   flip, also rescues pre-fix populated brains) vs B (per-deposit trigger;
   weakest design fit). Coverage matrix above. (Issue design question 1.)
2. **Interaction with `activate_instr1` and cutover tooling** — ordering
   detail from r1 m3: an `instr1`-seeded brain holding a raw row returns
   `Refused`, NOT `AlreadyActive` (count precedes the check,
   `embed_scheme.rs:268-274`); the spec must state which outcome each brain
   class gets and verify the scheme sweep + `drift`/`heal` treat seeded
   brains identically to activated ones. (Question 2.)
3. **Does `raw` stay a supported read scheme?** Spec §1.2 constraints say the
   pre-V27/rollback shapes keep `raw`; seed-level options preserve that by
   construction, D preserves it via the refusal precondition. The doctor's
   read-scheme resolution rule (never report calibrated on a scheme-less
   brain) must keep holding. (Question 3.)
4. **Fresh-brain definition + one-shot semantics.** "Empty" = `COUNT(*)` or
   live rows (`deleted_at IS NULL`)? One-shot (marker/meta key) so a
   deliberately-raw brain that is later emptied is not flipped on a next
   open? Restore-shape interaction (vault-switch restore paths touch meta
   keys; #380/#382 family). Migration ordering vs first deposit is NOT a
   concern: `migrate()` runs on first open, before any write (r1's VERIFY
   item resolved — moot for fresh brains).
5. **Floor coverage after the flip** (r1 m4): the external keys are
   calibrated — 8b `raw` 0.69 / `:instr1` 0.63, 4b `:instr1` 0.64
   (`wisdom_match.rs:98-106`) — so an external default profile gets a
   calibrated gate on both schemes after the flip; local
   `nomic-embed-code` keys are UNCALIBRATED, so a local default still
   abstains (`gate_uncalibrated`) with the flip in place. The spec must say
   which default profiles actually become deliverable, so the fix does not
   just move fresh brains from "empty" to "abstains".
6. **Release framing.** Changelog + `docs/config-reference.md` note; the E7
   operator contract text stays true for existing brains either way, and its
   scope for pre-fix populated brains depends on the mechanism chosen (Q1).

## Constraints carried from the parent spec

- Doctor/status must keep resolving the READ scheme (never report calibrated
  on a scheme-less brain).
- Scope discipline: mechanism decisions here, not in any floors lane.
- Rollback remains a manual owner procedure — no auto path back to `raw`.
