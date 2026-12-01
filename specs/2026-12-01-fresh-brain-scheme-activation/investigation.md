# Investigation — #414: fresh brains read `raw` while every writer stamps `instr1`

**Date:** 2026-12-01
**Status:** Investigation — Step 0a live repro DONE (defect reproduced on ct-3.22.0); Step 0e Opus presentation next
**Lane:** `lane-414-fresh-brain-scheme` (worktree `/mnt/kv-work/ct-414-scheme`, base `bb46486f`)
**Issue:** equationalapplications/curated-thoughts#414 (OD-4 referral, parent spec `specs/2026-11-28-embedder-calibration-floors`)

## Problem

On a fresh default install, the reader and the writers disagree about the embed
scheme. Every writer stamps deposits `instr1` (there is no raw write path), but
the read scheme seeds and defaults to `raw`, so semantic recall returns nothing
until the operator manually runs the `activate_instr1` cutover. The E7 owner
ruling (2026-11-30, option 1) accepted the *documented operator contract* for
this; that contract text landed in PR #417 (`docs/config-reference.md`,
"Wisdom gate floors and `activate_instr1`"). This investigation covers the
still-un-adjudicated *auto-activation direction* the issue referred to OD-4.

## Reproduction (Step 0a) — REPRODUCED LIVE 2026-12-01 (ct-3.22.0, fresh scratch brain)

Environment: installed release binary `ct-3.22.0`; isolated scratch brain +
vault + cloned config under `/mnt/kv-work/scratch/tmp/ct414-repro/`
(`CURATED_BRAIN_DIR` / `CURATED_BRAIN_CONFIG` / `CURATED_VAULT_ROOT`); config
cloned from the production config via jq with only `vault_path` repointed and
`privacy.mode = "ephemeral"` (a fresh config ships `strict`, which fail-closed
cuts external generation for librarian synthesis — INTENT rule 11, verified at
`librarian/synthesis.rs:285-341`; production brains that run synthesis have
networking allowed). Production sidecar brain untouched. Transcript:
`/mnt/kv-work/scratch/tmp/ct414-repro/repro-table.txt`.

Repro table (fresh brain → ingest 2 docs → deposit 1 fact → re-ingest →
librarian run 2/2 ok):

| Probe | read scheme `raw` (fresh) | after `activate instr1` |
|---|---|---|
| `ct wisdom scheme status` | active `raw`; **raw: 0, instr1: 5** | active `instr1`; raw: 0, instr1: 5 |
| `ct wisdom match -- "when does the zanzibar quicksand fox walk"` | `wisdom_gate_decision … raw closed 0` — **gate CLOSES on the fact's own wording** | `instr1 open 2` — delivers 0.8374 / 0.7230 (above the 0.64 instr1 floor) |
| `ct recall --json` (`wiki` / `results`) | wiki: 5, chunks: 3 | wiki: 5, chunks: 3 (unchanged — see surfaces below) |

Reading: the librarian synthesized 5 `instr1`-stamped entries into a brain
whose read filter is `embed_scheme = 'raw'`; the semantic gate therefore finds
zero candidates and closes, on a query that scores 0.84 against the deposited
fact once the scheme matches. Recall is silent until manual activation —
reproduced exactly as filed.

### Affected surfaces (verified, not assumed)

The scheme filter applies to the SEMANTIC read surfaces only:

- **`ct wisdom match`** — `wisdom_match.rs:830` interpolates `scheme_filter_sql`
  into the candidate SELECT. LIVE-REPRODUCED (table above). Consumer: CTI live
  delivery (issues #265/#282) — a fresh default brain delivers no wisdom facts.
- **MCP `wiki_search` / `wiki_context`** (the sidecar's semantic reads — the
  production recall surface for agents) — `tool_dispatch.rs:226/258` →
  `wiki_graph` SELECTs, `wiki_graph.rs:417` interpolates the same
  `scheme_filter_sql` (reader-inventory test pins the token,
  `embed_scheme.rs:698`). Code-verified; not separately live-run over
  JSON-RPC (identical filter mechanics already reproduced live via the gate).
- **NOT affected:** CLI `ct recall`'s wiki leg — `rank_wiki_entries_at`
  (`tools/src/queries.rs:181-220`) is a LIKE-based text match with no
  embedding and no scheme dimension (hence unchanged across activation), and
  the chunk search leg has no scheme column on chunks. Also NOT affected:
  `ct wiki list` / `ct wiki get` (direct row reads).

## Code-level root cause (verified on main `bb46486f`, 2026-12-01)

The mismatch is a designed-in property of the V27 cutover shape, not a
regression. Chain, with file:line:

1. **V27 seeds the read scheme `raw`.**
   `src-tauri/src/db/connection.rs` ~1095-1117: V27 adds
   `llm_wiki_entries.embed_scheme TEXT NOT NULL DEFAULT 'raw'` and seeds
   `llm_wiki_meta.wisdom_active_scheme = 'raw'`. A *missing* key also reads as
   `raw` (`src-tauri/src/embed_scheme.rs:118-131`, `read_scheme`; test
   `read_scheme_defaults_to_raw_when_meta_key_missing`, :764).
2. **Every write stamps `instr1`; no raw write path exists.**
   `WRITE_SCHEME = "instr1"` (`embed_scheme.rs:33`); the sweep stamps it on
   every embed (`src-tauri/src/embed_sweep.rs:103`, resumable workset :215,
   migration bin :461 — the V27 backfill itself stamps `WRITE_SCHEME`).
3. **Readers filter candidates by the read scheme.**
   `scheme_filter_sql` (`embed_scheme.rs` ~209-219) emits
   ` AND embed_scheme = '<scheme>'` into every candidate SELECT; readers
   resolve once per request via `reader_scheme`/`resolve_reader_scheme`
   (:169-200) — V27+ shape always yields `Some(read_scheme)`. So on a
   never-activated V27+ brain the filter is `embed_scheme = 'raw'` against an
   all-`instr1` table: structurally zero candidates. Same filter governs the
   wisdom match gate (`src-tauri/src/wisdom_match.rs:301-303`).
4. **The only sanctioned flip is manual and fail-closed.**
   `activate_instr1` (`embed_scheme.rs:240-281`) accepts only `instr1`
   (fail-closed, "rollback is a manual owner procedure"), refuses while
   unstamped rows exist (count + flip in one `BEGIN IMMEDIATE`), and is
   idempotent. On a fresh brain (zero unstamped rows) it succeeds
   immediately — the operator just has to know to run it.
5. **Visibility, post-E7.** `--doctor`/`ct status` warnings resolve the READ
   scheme; on a brain whose read scheme now has a calibrated floor row (8b raw
   row landed via #417), the warning goes quiet while recall stays empty —
   the exact never-activated-vs-deliberate ambiguity Kurt's E7 ruling (option
   1, operator contract) declined to disambiguate with new warning code.

## Why this bites now (not at cutover time)

At the #265 cutover, every live brain was an *existing* brain: an operator ran
the sweep + activation as part of the migration. The never-activated fresh
install only became a common shape with lane 3's default-profile campaign
(#415) and the calibrated external 8b floors (#417), where a fresh brain can
deposit successfully end-to-end without ever touching the scheme commands.

## Proposed fix directions (no decision made here — spec's job)

- **A. Fresh-brain-only seed flip.** A new migration seeds
  `wisdom_active_scheme = 'instr1'` only when `llm_wiki_entries` is empty
  (i.e. brand-new installs). Established brains — including ones whose owner
  deliberately stays on `raw` for rollback/pre-V27 shapes — keep their current
  value. Changing V27 itself is NOT enough: live brains already ran it
  (schema 33); only new migrations execute.
  - Pros: smallest mechanism, no new write-path coupling, activation
    precondition trivially satisfied on an empty table.
  - Cons: a brain created fresh but populated *before* the migration runs on
    the next launch could flip under deposited rows — need to verify migration
    ordering vs first deposit (likely fine: migrations run at open, before any
    write; VERIFY in repro/spec).
- **B. Onboarding-time auto-activation.** After a successful deposit on a
  brain whose read scheme is `raw` and whose rows are all `instr1`, auto-run
  the activation. Pros: covers brains created before the fix ships. Cons: a
  hidden state mutation that fights the fail-closed cutover design; races with
  concurrent readers (the read-scheme resolve-once rule exists precisely to
  avoid straddling); and it silently flips brains whose owner chose `raw` for
  rollback — question 1's hazard, in code.
- **C. Change the default resolution** (missing/unset → `instr1` on V27+).
  Rejected early: it flips established raw-reading brains silently, and V27
  seeds the key so "missing" only exists pre-V27 — the shape where `raw` must
  stay.

Direction A is the leading candidate; B's coverage gap (pre-fix brains) may be
acceptable to leave on the documented E7 operator contract. Decision belongs to
the spec + owner.

## Open questions (must be settled by the spec)

1. **Migration vs onboarding-time activation** — A vs B above; whether B's
   extra coverage justifies its hazards. (Issue design question 1.)
2. **Interaction with `activate_instr1` and cutover tooling** — a
   fresh-instr1 brain makes `ct wisdom scheme activate instr1` a no-op
   (AlreadyActive); verify the scheme sweep and `drift`/`heal` treat that
   shape identically to an activated brain. (Question 2.)
3. **Does `raw` stay a supported read scheme?** Spec §1.2 constraints say the
   pre-V27/rollback shapes keep `raw`; A preserves that by construction. The
   doctor's read-scheme resolution rule (never report calibrated on a
   scheme-less brain) must keep holding. (Question 3.)
4. **Fresh-brain definition.** "Zero `llm_wiki_entries` rows at migration
   time" — confirm this cannot misfire on a legitimately-raw *restored backup*
   (vault-switch restore paths touch meta keys; see #380/#382 family).
5. **Release framing.** A behavior change to fresh installs only — changelog
   + docs/config-reference.md note; E7 operator contract text stays true for
   existing brains.

## Constraints carried from the parent spec

- Doctor/status must keep resolving the READ scheme (never report calibrated
  on a scheme-less brain).
- Scope discipline: mechanism decisions here, not in any floors lane.
- Rollback remains a manual owner procedure — no auto path back to `raw`.
