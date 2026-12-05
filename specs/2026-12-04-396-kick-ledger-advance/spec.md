# Spec: Watcher-lane kick ledger advances on successful synthesis (#396)

**Status:** Implemented (rev 10; round 9 APPROVE WITH NITS; nits folded)
**Branch:** `lane/396-kick-ledger-advance`
**Issue:** #396 — watcher-lane deposit rows stay `queued_watcher` forever after
a successful synthesis.
**Ruling:** owner-ruled a bug (D11, `docs/ROADMAP.md` Step 2 gate): the
deposit ledger advances on successful synthesis. The owner directed this lane
to proceed through implementation and bring the merge ask.

## Revision history

Note (2026-12-04 correction): review rounds 1-5 on the plan were dual-rail;
the GLM (Tier-2) legs were later VOIDED — the Tier-2 GLM review tier is
suspended (Kurt, 2026-10-28). The revision history below names GLM
observations for provenance only; every fold is backed by the Opus rail's
same-round findings. Round 5 onward ran Opus-only.

Rev 1 proposed flipping the ledger on ANY `Ok` from `generate_summary`.
Plan-review round 1 (two independent rails) rejected that: `generate_summary`
returns `Ok` on several skip paths that never synthesize — index-mode folders
(`librarian/mod.rs:322`), chunks-only tiers (`:334`), `wisdom: false` notes
(`:345`), supersession deposits (`:352`), empty chunk sets (`:441`), and the
vanished-source skips (`synthesis.rs:2006`, `:2130`). Rev 1 would have
marked never-synthesized deposits `ingested` — the same INTENT rule 3
dishonesty this lane fixes, pointed the other way. Rev 2 governed the flip
on the watermark instead.

Round 2 (GLM rail APPROVE WITH NITS; Opus rail REQUEST CHANGES) produced
rev 3: the `active_model` input is an explicit helper parameter resolved
identically on both sides (M1/N1); D5's check-then-write became one atomic
conditional write, and rev 2's "self-heal" claim was deleted because no
heal trigger exists — deposits are append-only and nothing reschedules an
unchanged file (M2/N3); a missing document row degrades to `queued_watcher`,
never `Err` (N2); test citations corrected and the wiring test now seeds
its watermark from a real `ingest_file` pass (m1-m3).

Round 5 (Opus only — see the correction note above) produced rev 6: the
hoist is narrowed to the pure pieces (`model` + the infallible root
forms); the fallible key derivation stays after the lock and the D5
branch derives its own keys, degrading to a plain `queued_watcher` write
on derivation failure — hoisting it would have turned today's
retry-and-`queued_watcher` into an early `Err` when the root is briefly
an uncanonicalizable root (M1, a contention-path behavior change). Also: the
uncanonicalizable-root behavior pin test, the test budget computed from
`KICK_LOCK_RETRIES × KICK_LOCK_RETRY_MS` (`:600-601`), T3 docs joining
the wiring commit explicitly, and the pre-B1 legacy-row clean-read edge
recorded in §9 (m1-m3).

Round 6 (Opus only) produced rev 7: the D5 probe now compares the
watermark against the hash of the BYTES ON DISK — a stored-vs-stored
comparison could be fooled by an overwritten deposit whose predecessor
row reads clean, and the failure arm's `queued_watcher`-only guard could
never repair such a row (M1). That disk-hash comparison RETIRES the
round-2 m4 / round-4 m4 / round-5 m1 accepted edges outright. The
never-`Err` rule is scoped to the probe/guard decisions; the DB open and
the final plain write keep their pre-existing `Err` behavior (M2).
Minors folded: plan header delta refreshed (m1); `:783`'s binding is
DELETED in favor of the hoisted one, and `deposit_root_forms` moves INTO
the lock-failure branch — its only consumer — instead of costing a
canonicalize per successful kick (m2); the lock-holding test suite's
serial runtime (~6 × 2.5 s ≈ 15 s) is stated (m3); T3 verifies remaining
line cites by reading before editing (m4).

Round 7 (Opus only) produced rev 8: the disk-hash probe NAMES the hasher —
`crate::hasher::hash_bytes`, the SHA-256-hex of raw file bytes the ingest
path itself applies (`pipeline/mod.rs:943`); `is_doc_clean` is strict
string equality, so any other digest silently no-ops the feature (M1,
fails safe). The worker-side success wrapper switches to the SAME
disk-hash comparison — no stored-vs-stored comparison remains in the lane
(m1). Minors folded: each D5 test case gets its own tempdir vault + lock,
so the ~2.5 s waits run in parallel rather than contending on a shared
lock path (m2); the implementer greps for other `model` bindings after the
hoist, since widening scope can expose shadowing clippy won't catch (m3);
"not `#[ignore]`d" wording (nit).

Round 8 (Opus only, full plan pass with pipeline/mod.rs in context)
produced rev 9: the lock-held tests CANNOT parallelize — `KICK_SERIAL`
(`:608`) is a process-wide mutex held through the whole retry loop, so
the probe+write is extracted as a standalone function tests drive
directly, with exactly ONE lock-held end-to-end case pinning the retry
wiring (MAJOR-1); the kick-side `model` hoist is REVERTED to a local
binding inside the branch — the branch always returns, so `:783` can
never double-run, and the hoist only changed resolver timing and added
shadowing risk (MINOR-1); the D5 branch applies no generation gate and
no supersession exemption, recorded with the supersession-class known
gap (MINOR-2); the hasher cite names its definition site
(`hasher.rs:3`) with `pipeline/mod.rs:943` as the ingest call site
(MINOR-3).

[voided rounds omitted from this history: GLM review rounds halted mid-run
by the Tier-2 GLM suspension (owner policy 2026-12-04), and a rung verdict
voided on a receipt artifact — a two-dot Cargo.lock diff misread against
the lane's base — rerun on the corrected three-dot evidence. The rounds
below are the corrected record.]

Round 3 (GLM APPROVE WITH NITS N-1/N-2; Opus REQUEST CHANGES M1/M2, m1-m4)
produced rev 4: D5's shape is settled as a `BEGIN IMMEDIATE` transaction
with a Rust-side read — a single `INSERT … SELECT` both inserts zero rows
when the document row is absent and misses watcher-staged rows under
symlinked roots (GLM N-1, Opus M2); the key form is named
(`virtual_path_key_at_root`, the kick's own ingest form, `:736-738`); the
plan now carries every test the spec requires (§7.4 zero-proposal, §7.5's
four D5 cases, T2 test-first at `:4436`'s lock-holding pattern, M1/m1);
the model resolver is one `let` binding per side (m2); the success arm is
explicitly skipped when `worker_vault_root` is `None` (m1); remaining
stale cites fixed (m3); D5 is its own commit (m4).

## 1. Problem

When a deposit kick loses the vault-lock race to a running watcher, the kick
records `queued_watcher` and the pipeline worker owns the deposit's outcome
(`src-tauri/src/wisdom_deposit.rs:692-717`). The worker's failure arm honors
that ownership: a typed `SynthesisFailure` flips the row to `failed` via
`mark_watcher_lane_synthesis_failed`
(`src-tauri/src/wisdom_deposit.rs:632-667`, called from
`src-tauri/src/pipeline/mod.rs:358-377`). The worker's success path does
nothing. A deposit that synthesizes fully — the librarian stamps
`documents.synth_hash` (`src-tauri/src/librarian/synthesis.rs:1566`) — keeps
its ledger row at `queued_watcher` forever. The crash-honesty ledger then
says "queued" for a deposit that succeeded. Live evidence: two rows on the
2026-11-26 ledger check (#396 issue body), one post-#323.

INTENT rule 3 (honest answers) is violated by the ledger itself. This is the
same class of dishonesty #298 fixed for the kick-owned lane; the watcher lane
kept the gap as a #298 non-goal
(`specs/2026-11-09-deposit-kick-honest-failure/spec.md` §3) and now gets its
own fix.

## 2. Root cause

`src-tauri/src/pipeline/mod.rs:337-386` handles `generate_summary` with a
single `if let Err(e)` arm:

- `Err` arm: flips the ledger to `failed` for `SynthesisFailure` (#325),
  journals other errors.
- No `Ok` arm exists. The fall-through does nothing, so the ledger never
  hears about success. The librarian stamps the watermark internally.

## 3. Decisions

**D1 — watermark-governed success flip.** The `Err`-only shape becomes a
two-arm dispatch. The success arm calls a new
`mark_watcher_lane_synthesis_succeeded(conn, vault_root, doc_path,
active_model: &str)` in `src-tauri/src/wisdom_deposit.rs`, which flips the
row to `ingested` with `error = NULL`, guarded exactly like the failure
flip: only while the row still reads `queued_watcher`, matched through
`deposit_doc_key_forms` so canonical and virtual root spellings both fire.
Non-deposit documents match no ledger row and update 0 rows.

The flip fires only when the document's watermark is CURRENT —
`is_doc_clean(synth_hash, synth_model, disk_hash, active_model)`
(`src-tauri/src/librarian/synthesis.rs` helper re-exported at
`librarian/mod.rs:255`) with the DISK hash of the file being processed
(`crate::hasher::hash_bytes` over its raw bytes — the indexer's own
function, as the ingest path applies it), the same currency test the
watermark gate uses to skip re-synthesis (`synthesis.rs:1769-1786`).
`active_model` is a parameter, not a hidden lookup (round-2 M1/N1): the
worker passes the exact string it hands `generate_summary` — the
`active_generation_model(recommended_model())` expression at
`pipeline/mod.rs:340-343`; the D5 kick side resolves it the same way. The
resolver is deterministic per brain config (`synthesis.rs:303-306`:
unconfigured generation returns the same fallback string on both sides),
so worker and kick cannot drift apart. A current watermark is the issue's
own authoritative success record: it exists exactly when a real synthesis
pass completed (zero-proposal synthesis stamps it too — the #298 D4 pin).
Skip paths leave it stale or NULL, so they can never read as success. The
two flips share one helper; its row `SELECT` gains
`WHERE state = 'queued_watcher'` (round-1 finding M3: the failure arm's
select is an unfiltered full scan, and the success arm would run per file
— the filter is safe because the `UPDATE` guard already requires that
state).

**D2 — skips are not success.** An `Ok` without a current watermark is a
skip path. The helper writes nothing. Skip-class deposits keep reading
`queued_watcher` — a documented known gap (§8 Errata), not a new lie. The
CHECK vocabulary gains no state in this lane; an honest skip state is a
follow-up issue.

**D3 — no new state, no migration.** The CHECK vocabulary
(`pending|chunked|ingested|failed|no_ingest_host|queued_watcher`,
`src-tauri/src/db/connection.rs:793-800`) already contains `ingested`. The
spec adds no state and no migration.

**D4 — document `queued_watcher` as transient.** The
`wisdom_deposit_status` tool description
(`src-tauri/src/mcp_server.rs:275`) gains one sentence: `queued_watcher` is
transient — the watcher-lane worker advances the row to `ingested` on a
successful synthesis or `failed` on a typed synthesis failure. The module
doc on `mark_watcher_lane_synthesis_failed` (`wisdom_deposit.rs:618-631`) is
reworded to describe the worker-owned pair.

**D5 — the kick side closes the lock-race window atomically.** Round-1
finding M4: `run_kick_with` writes `queued_watcher` only after
`KICK_LOCK_RETRIES × 500 ms` ≈ 2.5 s (`wisdom_deposit.rs:696-716`). A fast
watcher can finish the deposit's synthesis inside that window; the success
flip then finds no `queued_watcher` row, the kick writes `queued_watcher`
afterwards, and the row sticks forever — the #396 symptom through a second
mechanism. Rev-2's check-then-write guard left a narrower version of the
same race (round-2 M2), and rev 2's "self-heal on the next kick or pass"
had no mechanism behind it: deposits are `create_new(true)` and
append-only (`wisdom_deposit.rs:1185-1190`), so the same path never gets a
second kick, and nothing schedules a reprocess of an unchanged file.

The write itself (rev 9; final — later paragraphs supersede the earlier
layered attempts, now deleted). Bindings: the D5 branch resolves its OWN `let
model = active_generation_model(recommended_model());` locally — the
resolver is pure and cheap, the branch always returns, so the
kick-owned lane's later model binding can never double-run in one kick,
and leaving that binding untouched avoids
both the timing change and the shadowing risk a hoist creates
(round-8 MINOR-1). Root forms and key derivation happen in-branch
(fallible → degrade; round-5 M1). The probe+write is a STANDALONE
function taking `(conn, canonical_root, virtual_root, rel_path, model)`
so unit tests drive it directly on a scratch connection — the
`KICK_SERIAL` mutex (`:608`, held through the whole retry loop)
serializes ALL kick calls in a test binary regardless of tempdirs, so
lock-held tests cannot parallelize (round-8 MAJOR-1); exactly ONE
lock-held end-to-end case drives `run_kick_with` through the retry loop
to pin the wiring, and the budget is
`N_lock_held_cases × KICK_LOCK_RETRIES × KICK_LOCK_RETRY_MS`
(`:600-601`). Inside the function: hash the BYTES
ON DISK with the indexer's own hasher — `crate::hasher::hash_bytes`
(defined `src-tauri/src/hasher.rs:3`; the ingest path applies it to the
raw file bytes in `pipeline/mod.rs`) — and require `is_doc_clean(synth_hash,
synth_model, disk_hash, model)`: `ingested` only when the stored
watermark certifies exactly the on-disk content, under the current
model. `is_doc_clean` is strict string equality, so the probe MUST reuse
this exact function over the same raw bytes; any other digest silently
misses every probe and turns D5 into a no-op that fails safe (round-7
M1). A stored-vs-stored comparison (rev ≤6) could be fooled by an
overwritten deposit whose predecessor row reads clean — unrecoverable,
since the failure arm's `WHERE state = 'queued_watcher'` guard can never
repair an `ingested` row (round-6 M1). The worker-side success wrapper
uses the SAME disk-hash comparison (round-7 m1: symmetry — no
stored-vs-stored comparison remains anywhere in the lane). Probe
results: any matching row clean → `ingested`; no match, mismatch, or a
hashing failure → `queued_watcher`. `set_kick_state` in the same `BEGIN
IMMEDIATE` transaction. Two-tier write promise (round-4 m1): if `BEGIN
IMMEDIATE` fails or times out busy (past the 5 s `busy_timeout`), roll
back, retry once, then fall back to the pre-existing plain
`set_kick_state(..., "queued_watcher", None)` with one stderr note — the
atomic path is best-effort with a defined degraded fallback, and the
degraded path is exactly rev-1 behavior. Degrade scope (round-6 M2): the
never-`Err` rule covers the PROBE and GUARD decisions only — derivation
failure, missing document row, unreadable hash, or model mismatch all
read as NOT current and write `queued_watcher`. Pre-existing failure
paths are unchanged: the DB open and the final plain write
keep returning `Err` today exactly as they do on main; this
lane does not promise away those errors. The D5 branch applies NO
generation-config gate and NO supersession-prefix exemption (round-8
MINOR-2): it is a pure watermark read, and supersession-class deposits —
which the supersession applier processes without synthesis — keep
`queued_watcher`, a documented member of the D2 skip-class known gap
absorbed by the follow-up issue. Lane asymmetry, deliberate (round-9
MINOR-1): the kick-owned lane writes `ingested` for ANY `Ok` from
`generate_summary`, including skip classes; the worker lane
(this lane) writes only on watermark currency. A skip-class deposit can
therefore read `ingested` when its kick held the lock and
`queued_watcher` when the watcher lane handled it — recorded here and in
the follow-up issue; aligning the kick-owned lane is a follow-up
candidate, not this lane.

Worker-side mirror details (round-3 m1/m2): the model resolver call is
pulled into ONE `let` binding before the two-arm dispatch, and the same
binding feeds both `generate_summary` and the success wrapper — the
resolver is never called twice. When `worker_vault_root` is `None` the
success arm is SKIPPED (mirroring the failure arm's `if let Some(root)`);
it never invents a root.

## 4. Non-goals

- Not changing the kick-owned lane's success semantics: `run_kick_with`'s
  own path maps its `Ok` arms to `ingested` at `:796` and keeps doing so.
  (That lane shares the skip-as-`Ok` shape; aligning it is a candidate for
  the follow-up issue, not this lane.)
- Not adding an honest state for skip-class rows (D2 Errata + follow-up).
- Not adding replication for `deposit_kick_state`: the ledger is brain-local
  by design (§8 confirms no outbox surface carries it).
- Not touching `ct librarian run` recovery behavior.
- Not refactoring `generate_summary`'s signature into an outcome enum — the
  watermark check delivers the same discrimination without touching every
  caller.

## 5. Rejected alternatives

- **Flip on any `Ok` (rev 1 D2)** — marks skipped synthesis as ingested;
  rejected with round-1 evidence (§ Revision history).
- **Outcome enum from `generate_summary`** — invasive signature change for
  information the watermark already carries.
- **Advance from `synthesis.rs` at the watermark write** — synthesis is
  document-generic and has no deposit context; only the worker layer knows
  the vault root needed for the ledger key match (#325 review).
- **Advance from `ct librarian run`** — the run is a recovery path; the
  watcher-lane worker owns the outcome by #325's contract.
- **New ledger state `synthesized`** — a CHECK-constraint change and
  migration for zero information gain over `ingested`.

## 6. Files touched

- `src-tauri/src/wisdom_deposit.rs` — shared flip helper with the filtered
  select, success wrapper with the watermark check, D5 guard at the
  `queued_watcher` write site, reworded module docs, unit tests.
- `src-tauri/src/pipeline/mod.rs` — the `if let Err` becomes a two-arm
  dispatch; success arm calls the wrapper.
- `src-tauri/src/mcp_server.rs` — tool description sentence.
- `src-tauri/tests/pipeline.rs` — one worker-level wiring test (§7.6).
- `docs/ROADMAP.md` — Step-2 gate line gains the dated #396 done-mark.
- Unit tests live in `src-tauri/src/wisdom_deposit.rs` `#[cfg(test)]`,
  mirroring the existing watcher-lane flip-test family and the legacy-key
  and symlinked-root key-form tests (locate by test name — line ranges
  shift with this diff).

## 7. Test plan

1. **Helper RED→GREEN (unit, in-lib):** stub the helper first (compile-RED),
   then implement. Success + current watermark flips `queued_watcher` →
   `ingested`, error NULL. Success + stale/NULL watermark (skip class)
   writes nothing. `SynthesisFailure` flips to `failed` (existing behavior,
   now through the shared helper). Other errors write nothing.
2. **Clobber pins:** neither flip touches a row a re-deposit moved to
   `pending`; both flips require `state = 'queued_watcher'`.
3. **Key-form pins mirrored for success:** canonical-root, virtual-spelling,
   symlinked-root, and pre-B1 legacy-key forms all flip (mirrors the failure
   arm's matrix (failure flip, legacy-key, symlinked-root tests) — locate
   by name).
4. **D2 pin (zero proposals):** drive `generate_summary_with` (the in-lib
   completer seam, `librarian/mod.rs:298`) with a zero-proposal stub
   completer, then the helper: watermark stamped → row flips `ingested`.
   This pins that a real, successful, zero-proposal synthesis counts.
   Model-string pin: the completer's watermark stamp and the helper's
   `active_model` argument use the SAME string in every test (round-2 M1).
5. **D5 pins (kick-side):** the standalone probe+write function is tested
   DIRECTLY on scratch connections (no lock, no retry wait — fast):
   current watermark → `ingested`; missing document row → `queued_watcher`;
   stale watermark → `queued_watcher`; model mismatch → `queued_watcher`;
   symlinked-root key forms → `ingested`; overwritten deposit (stale-clean
   row + new disk bytes) → `queued_watcher` (round-6 M1). Exactly ONE
   lock-held end-to-end case (the `:4436` `deposit_attribution_surfaces_
   through_watcher_ingest` pattern, documents row pre-seeded) drives
   `run_kick_with` through the retry loop to pin the real wiring; budget:
   `N_lock_held × KICK_LOCK_RETRIES × KICK_LOCK_RETRY_MS`, written
   symbolically (`:600-601`; the `0..=RETRIES` loop sleeps only RETRIES
   times — the last attempt returns before sleeping, round-9 nit 3;
   round-8 MAJOR-1: `KICK_SERIAL` (`:608`) serializes all kick calls in
   a test binary, so lock-held cases cannot parallelize and the count is
   kept to one or two).
6. **Worker-level wiring test (integration, `tests/pipeline.rs`):** run the
   real `ingest_file` first (the worker does, at `pipeline/mod.rs:325`,
   before `generate_summary`), then stamp `synth_hash` FROM the row's
   stored `hash` and set `synth_model` to the exact model string the
   worker computes under the test's pinned env, seed the `queued_watcher`
   row, and run the real `PipelineWorker` (`new_with_vault` harness, stub
   embed env); assert the row ends `ingested`. ERRATA (implemented state,
   T5.1): a "no provider" proof method (the original plan's) is WRONG — `run_synthesis`
   builds the completer BEFORE the watermark check, so with no provider
   the kick errors and the row stays `queued_watcher` for a different
   reason. The shipped test instead configures an external provider
   pointing at a LOCAL LISTENER that must never be contacted, asserts the
   row ends `ingested` AND nothing connected (a built-in no-egress
   proof), and carries a negative control: with a stale model the
   listener IS hit and the row ends `failed` — proving the outcome
   depends on the watermark gate (round-9 MINOR-2 resolved beyond the
   original ask). The seeding discipline still applies (round-2 m2: an
   SQL-seeded hash that disagrees with `ingest_file`'s hashing makes the
   watermark stale and the test passes or fails for the wrong reason).
   Closes round-1 M2: the production call site is exercised end-to-end.
7. **Gates (canonical = CI's own, ci.yml:102):** `cargo clippy
   --manifest-path src-tauri/Cargo.toml --all-targets --features
   test-utils -- -D warnings` (the feature is required for --all-targets;
   fresh worktrees also need the gitignored sidecar placeholder — CI's own
   `touch`, `build.yml:196`); `cargo test --manifest-path
   src-tauri/Cargo.toml --lib --features test-utils`; integration targets
   `--test pipeline`, `--test pipeline_config`,
   `--test librarian_evidence_e2e`, `--test mcp_write_integration` (spec
   §7's "wisdom_deposit integration suite" corrected to the real target
   names per round-1 m3).

## 8. Two-machine benchmark (D11 requirement) and Errata

D11 rules the ledger change runs INTENT's two-machine test (INTENT quality
bar: only the ingesting machine retires a fact; ingesting the same file
twice creates no duplicates).

Driver: two scratch brain dirs (`CURATED_BRAIN_DIR` per process) fed the
same deposit file through the `ct` CLI; compare minted fact IDs across
brains (identical IDs, no duplicates) and confirm retire authority stays
with the ingesting machine. Real embeddings required; if no local embedding
backend is reachable on this machine (strict privacy mode blocks external
endpoints), the benchmark records BLOCKED with the exact error in the
Errata and the PR body (the plan's fail-open rule, restated here so the
rule survives the plan's deletion).

Brain-locality: `deposit_kick_state` appears in no outbox module
(verified 2026-12-04); the PR body records the negative result.

**Errata (closeout 2026-12-05):**
- **Two-machine benchmark: WAIVED by owner ruling 2026-12-05** (Kurt
  VanDusen; recorded here, in the PR body, and as a dated owner-ruling line
  under INTENT rule 4 — the authority chain now runs top-down: the rule
  lives in INTENT, not in the deleted plan). Grounds: (1) **brain-local
  scope** —
  #396 touches only local post-ingest deposit-ledger cursor state, no
  outbox/cross-machine sync protocol surface, and no change to the
  chunking, embedding, or LLM extraction hot paths the two-machine ingest
  benchmark exists to guard; (2) **external infra blocker tracked
  separately** — macbook-01's Ollama LaunchAgent is offline (#415 /
  kanban `t_49005a62`), and holding a verified bugfix on unrelated
  remote-host ops leaves the deposit-ledger bug live on `main` for zero
  diagnostic gain. The benchmark itself remains BLOCKED meanwhile — no
  local embedding backend on this Linux machine (no Ollama at :11434;
  strict privacy mode blocks external embedding endpoints) — and the
  fact-ID determinism invariant it would have pinned is unchanged by this
  lane (the ledger is brain-local and post-ingest). Once macbook-01 is
  back up, the next routine two-machine benchmark run covers `main`
  inclusive of #396 (noted on #415 and kanban `t_49005a62`).
- **Brain-locality verified:** `deposit_kick_state` appears in no outbox
  module (grep-verified 2026-12-04); the ledger does not replicate.
- **Integration gates (T4):** green EXCEPT 4 base-identical pre-existing
  lib env-flake failures:
  `db::ddl_compat::tests::rust_llm_wiki_ddl_matches_core_llm_wiki_package`,
  `outbox::sync_batch_tests::halt_policy_stops_on_first_failure_and_acks_prior`,
  `outbox::sync_batch_tests::sync_batch_passes_supersession_fields_through_unchanged`,
  `outbox::sync_batch_tests::sync_batch_processes_all_events_and_acks`
  (a 5th named flake,
  `strict_embed_command_tests::search_vault_returns_exactly_the_refusal_constant`,
  passed on a later run). Clippy canonical clean; lib 2272+ passed;
  pipeline 11/11 (`--features test-utils`), pipeline_config 2/2,
  librarian_evidence_e2e 1/1, mcp_write_integration 17/17.
- **Skip-class known gap (D2)** and the **kick-owned-lane asymmetry**
  (round-9 MINOR-1), plus the **pre-existing fast-failure race**, are
  consolidated in follow-up issue #442.
- Review ladder: the GLM (Tier-2) tier is suspended; the Tier-3 Opus
  full-range review stood as the rail in its place (APPROVE WITH NITS,
  $0.7881). The Fable second review per the owner ruling 2026-11-27
  (INTENT rule 3) is this PR's Tier-4 cycle: cycle 1 returned
  REQUEST CHANGES (2026-12-05, $3.0874) — the process BLOCKER (this
  benchmark gate) resolved by the INTENT rule 4 owner ruling above, and
  all MINOR/NIT findings adjudicated and folded (receipts in the PR);
  cycle 2 delta returned REQUEST CHANGES ($2.2240) — MAJOR-1 (a timing
  test's start-window math error, twice over) folded by replacing the
  wall clock with a deterministic custom busy handler; MAJOR-2 resolved
  by the INTENT amendment; MINORs folded or declined with reasons in the
  PR receipts. The paired /code-review leg (pr-review sonnet high,
  depth xhigh) returned APPROVE WITH NITS ($0.8559): MINOR 1 folded (the
  wisdom_deposit_status description now scopes the advance to the
  desktop app's pipeline worker and names the skip/error/headless
  classes; the headless ct librarian lane is consolidated on #442),
  MINOR 2 declined (the INTENT line is the owner's verbatim ruling).
  Cycle 3 delta (the last allowed) returned **APPROVE WITH NITS**
  ($2.0190, 2026-12-05): 0 BLOCKER / 0 MAJOR / 4 MINOR, no code defects —
  **the 3-3 review cycle is CLOSED at Tier 4**. Residual MINORs: the
  INTENT "zero hot-path impact" phrasing is an owner-call follow-up (the
  line is the owner's verbatim ruling; accurate phrasing recorded in the
  cycle-3 dispositions); the headless-lane note now names `ct watch` and
  `ct librarian`; the base-run receipt for the four named env flakes is
  recorded in the PR review receipts and the lane session record; the
  degrade-test hardening and bare-cite cleanups are consolidated on #442.
  Tier-1.5 concluded; SOR unavailable (Jev key 401 — flagged for
  reissue).

Review round 2: the `wisdom_deposit_status` tool description now says
`queued_watcher` is normally transient and may remain when synthesis is
skipped, instead of claiming it always advances. A pre-existing
fast-failure race, found in review and recorded for the follow-up issue,
predates this lane: if watcher synthesis fails while the kick is still
retrying the lock, the row is still `pending`, so the failure flip updates
nothing, the kick then writes `queued_watcher`, and the failure never
reaches the ledger.

## 9. Risks

- The success arm runs on every synthesized file. Its cost is one
  `state = 'queued_watcher'`-filtered select plus at most one key-derivation
  per ledger row in that (small, deposit-only) subset — the unfiltered
  full-scan shape of the failure arm does not carry over (D1).
- Adjudicated edge: filtering the select changes which row is found when two
  ledger rows derive the same doc key and only the second is
  `queued_watcher`. The flipped row is still the right one (the guard
  requires the state); accepted.
- Accepted edges RETIRED (round-6 M1): the round-2 m4, round-4 m4 and
  round-5 m1 stored-hash edges no longer exist — rev 7 compares the
  watermark against the hash of the BYTES ON DISK, so a stale-clean row
  for predecessor content can never read as current for new bytes. The
  disk hash is computed inside the D5 branch from the file being kicked;
  a hashing failure degrades to `queued_watcher`.
- Two-tier write promise (round-4 m1): the atomic `BEGIN IMMEDIATE` path
  is best-effort — busy or failed (past the 5 s `busy_timeout`) rolls
  back, retries once, then falls back to the plain `queued_watcher` write
  with one stderr note; derivation or hashing failure inside the D5
  branch degrades the same way (round-5 M1). The degraded path is exactly
  pre-lane behavior, so no failure mode makes the ledger less honest than
  main. Never-`Err` scope (round-6 M2): probe and guard decisions only;
  the DB open and the final plain write keep their pre-existing `Err`
  behavior.
- Worst-case kick latency: under sustained writer contention a contended
  kick can now wait up to two 5 s `BEGIN IMMEDIATE` attempts plus the 5 s
  plain write (~15 s), on top of the 2.5 s lock retry. `KICK_SERIAL` is held
  throughout, so queued deposits stall behind it.
- Rev 2's "healed by the next kick or pass" claim is DELETED (round-2 M2):
  no heal trigger exists. The atomic D5 step is what closes the window;
  no other mechanism is claimed.
