# Spec: Ledger-honesty Wave A — #479, #481, #482, #483, #484 (owner-ruled)

Status: Reviewed (2026-12-14) — plan-review Opus ladder r1-r4 converged APPROVE WITH NITS (all
folds applied); whole-branch review r1 APPROVE WITH NITS (2 MINOR + 5 NIT, all folded in
`ae4c3c31`); T4 Fable r1 REQUEST CHANGES (1 MAJOR + 4 minors + 5 nits) — MAJOR + m1/m2/m4
folded in `4cf8f96f`, m3 DEFERRED with reason (Errata disposition note below); nits 1/2/3/5
folded, nit 4 rejected with evidence in §9. T4 Fable r2 delta REQUEST CHANGES (0 blockers,
1 MAJOR, 3 minors, 5 nits) — ALL folded in `9ff99e0d` (M1: the r1 nit-5 test had been lost in
a controller restore — re-landed as `v37_never_stamps_past_a_deferred_v22`; m1 staged-marker
test; m2/m3 receipt repairs). T4 Fable r3 delta REQUEST CHANGES (0 blockers, 1 MAJOR, 3
minors, 6 nits) — ALL folded in the T4-r3 fold commit; **T4 cap reached 3/3**, lane returns
to Tier-3 delta cycles with Fable outputs attached. Full battery receipts at the fold head:
lib suite `test result: ok. 2498 passed; 0 failed; 2 ignored` (fresh run, real tool output),
ALL integration targets 0 failed (pipeline 20/0), fmt src+tools 0, clippy `-D warnings`
src+tools 0; frontend untouched by the folds, last full vitest run green at `3e038885`; CI
SUCCESS at `65539347` (incl. rust-macos; the T4-r3 fold head's CI verifies on push). Errata
(21)/(22)/(24) need owner acknowledgement before merge. Merge held for owner word. — owner
rulings locked (Kurt, Discord msg
1581425941190807725); implementation GATED on PR #491 merge (this wave's
files overlap #491's diff territory). Every pinned site below was verified
against main `97e81325` (v3.38.1) by function anchor; line numbers drift
with #491 — RE-VERIFY each anchor at implementation time (§8).
Issues: #479, #481, #482, #483, #484
Branch: lane/bundle2-waveA-spec

This spec bundles the five ledger-honesty follow-ups (all surfaced by the
synthesis-ledger-honesty spec, PR #477, and its review ladder) whose owner
options were ruled in one shot on 2026-12-12. Each work item (WI) is
independent; no WI depends on another. They are bundled because they share
the deposit/ledger file surfaces and one review cycle.

| WI  | Issue | Ruled option | Surface |
|-----|-------|--------------|---------|
| WI-A | #479 | (b) retain early outcome, apply at seed | `wisdom_deposit.rs` watcher flip + seed |
| WI-B | #481 | (a) reorder eligibility before target validation | `librarian/synthesis.rs` discriminator |
| WI-C | #482 | (a) read-back inside the string contract | `wisdom_deposit.rs` `run_kick_with` outer Err |
| WI-D | #483 | (a) watcher gains the kick's config gate | `pipeline/mod.rs` + §7.3.8-pinned tests |
| WI-E | #484 | (a) `mark_watcher_lane_synthesis_failed` in the ingest Err arm | `pipeline/mod.rs` ingest leg |

## 1. Owner rulings (verbatim, Discord msg 1581425941190807725, 2026-12-12)

- **#479 → (b)** Retain the early watcher outcome and apply it at seed time.
- **#481 → (a)** Reorder eligibility before target validation so
  unknown-target completes as designed-empty while reporting the drop.
- **#482 → (a)** Add the spec-required read-back inside the existing string
  contract (persist → read back → return read value; no `Result` signature
  churn across callers).
- **#483 → (a)** Harmonize watcher with kick's config gate so no-host →
  `no_ingest_host` (non-terminal), updating §7.3.8's table + the two pinned
  tests.
- **#484 → (a)** Call `mark_watcher_lane_synthesis_failed` (best-effort) in
  the ingest `Err` arm so `queued_watcher` never hangs permanently on ingest
  error.

## 2. Lane constraints (hard)

- Implementation opens ONLY after #491 merges AND closes out (Wave A edits
  `pipeline/mod.rs`, `wisdom_deposit.rs`, `synthesis.rs` — all inside #491's
  diff territory) and after the build-hygiene lane (t_2c1d9357) lands its
  `line-tables-only` re-seed, so the gate battery runs on the fresh cache.
- Rust/cargo work follows AGENTS.md: shared machine cache
  `CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts` (worktree
  lanes), 30720 MiB `/mnt/kv-work` floor, `heavy-build.owner` coordination.
- No new GitHub issues from this lane; discoveries go to §9 Errata.
- This spec does NOT cover #468/#341/#380/#327 (ruled the same day; they are
  Bundle 2 later waves — #341 additionally re-verifies its call-site
  composition against #491 post-merge per the owner's ruling).

## 3. Work items

### 3.1 WI-A (#479) — pre-seed watcher outcome is lost

**Problem (verified).** The deposit FILE is created+fsynced
(`wisdom_deposit.rs`, `audit_and_seed_kick` caller path, fn anchor
`audit_and_seed_kick` at `:1275` on `97e81325`) BEFORE the ledger row is
seeded, and the two writes cannot share a transaction.
`flip_queued_watcher_row` (fn anchor `:901`) silently no-ops when no
matching row exists, so a watcher-lane synthesis outcome landing in that
pre-seed window is lost; the later-seeded `queued_watcher` row then drives a
fresh kick. The spec's D5 race coverage starts AFTER the seed and the
"queued_watcher is strictly transient with zero exceptions" claim
(spec.md:29-30 of PR #477) is false in this window. Recorded as Errata (16)
in the #477 spec.

**Ruled behavior (b).** Retain the early outcome and apply it at seed time.

**Design.**
1. When `flip_queued_watcher_row` (or its watcher-lane outcome equivalent)
   finds NO matching row, instead of silently no-oping, stage the outcome
   keyed by deposit path + a monotonically comparable token
   (`updated_at`-style) in a bounded pending-outcome record (new small
   table or a reuse of the existing kick-state row shape — decide at
   implementation; the table must survive restart like the ledger does).
2. `audit_and_seed_kick`, immediately after seeding the `queued_watcher`
   row, checks the staged outcome for the just-seeded path; if present and
   the staged token is not older than the seed's own token, applies the
   outcome to the fresh row (same state machine the post-seed flip uses)
   and clears the staging row.
3. The strictly-transient claim becomes true including the pre-seed window;
   document the mechanism in the §5 D5 race section of the #477 spec via a
   one-line errata note pointing here.
4. Bound the staging table: rows are consumed only by seed-time application;
   a reaper (or seed of a NEWER deposit for the same path) clears stale
   staged outcomes so a crashed watcher cannot poison a later deposit.
5. **Reply contract (owner ruling 2026-12-13, msg `1581867429640806502`).**
   When the seed applies a staged TERMINAL outcome, NO kick spawns — the
   deposit reply's `kick` field reports the spawn decision, not the ledger
   row state: the `kick` vocabulary becomes `started | no_ingest_host |
   skipped`, where `skipped` = "a staged terminal outcome already settled
   the seed; no kick spawned". The applied row state (`ingested`/`failed`/
   `skipped`) stays visible via `wisdom_deposit_status`, which reports
   ledger row state. Both call sites (normal deposit `wisdom_deposit.rs:1682`,
   supersession `:1998`) must route through the shared `spawn_decision`
   helper so neither hard-codes `"started"` when a staged terminal outcome
   applied. (Ruled value: `KICK_LABEL_APPLIED_TERMINAL = "skipped"`.)

**Tests.** (a) outcome lands in the window → row reaches the outcome state
after seed, no second kick; (b) no outcome in window → unchanged lifecycle;
(c) staged outcome older than a newer deposit's seed → dropped, new row
lifecycle proceeds; (d) restart between stage and seed (unit-level: staging
row read by a fresh connection) → still applied; (e, r3) seed applied a
staged terminal outcome → reply `kick` is `skipped` (both call sites).

### 3.2 WI-B (#481) — unknown-target designed empty fails the leg

**Problem (verified).** In `run_synthesis`'s validated-empty discriminator
(fn anchors `has_mode_eligible_item` `:1415`, the designed-empty branch and
`!dropped.is_empty() || eligible > 0` check around `:2043-2049` on
`97e81325`), a proposal whose target is an unknown `existing_id` AND
carries an `area` field is pushed to `dropped` by the candidate-gate branch
REGARDLESS of mode eligibility. In Summarize mode a fact-only proposal is a
designed empty, so `eligible = 0` and `!dropped.is_empty()` fires → the leg
FAILS instead of completing as a designed empty. Current behavior is
spec-conformant as written (spec.md:611-613 of PR #477; D7 mandates
reporting unknown targets).

**Ruled behavior (a).** Reorder eligibility before target validation: an
unknown-target proposal in a mode where the leg would otherwise be a
designed empty completes AS a designed empty while STILL reporting the
unknown-target drop (D7 reporting preserved; the leg does not fail).

**Design.**
1. In the discriminator, evaluate mode eligibility FIRST: if the leg has no
   mode-eligible item, the unknown-target push goes to a REPORTED-drop
   bucket that does not participate in the `!dropped.is_empty()` failure
   predicate (the §7.2 "designed-empty-only output" definition gains: a
   designed empty may carry reported drops that are not eligible-item
   drops).
2. The §7.2 case table and the §6/§7 spec text of PR #477 gain a
   corresponding amendment line (spec amendment is part of this WI, with
   the owner ruling cited).
3. Connected/labs modes keep today's behavior for eligible items: an
   unknown target on a MODE-ELIGIBLE item still fails the leg (D7 mandates
   reporting; the ruling only covers the designed-empty case).

**Tests.** (a) Summarize mode, single unknown-target area-carrying
fact-only proposal → leg completes as designed empty, unknown-target drop
reported; (b) same proposal in a mode where the item IS eligible → leg
fails as today; (c) existing §7.2 pinned cases unchanged.

### 3.3 WI-C (#482) — kick persistence failure silently swallowed

**Problem (verified).** In `run_kick_with`'s outer Err wrapper (fn anchors
`run_kick` `:1034`, `run_kick_with` `:1057`; the `let _ =
set_kick_state(...)` at `:1250` on `97e81325`), the failure persist is
best-effort and the wrapper unconditionally returns "failed" — a
persistence failure of the failure-write itself is swallowed and the state
is reported WITHOUT the read-back the #477 spec requires elsewhere
("the kick reads the row back and returns the state it reads").

**Ruled behavior (a).** Add the read-back INSIDE the existing string
contract: persist → read back → return the state that was read. No
`Result` signature churn; callers unchanged.

**Design.**
1. In the outer Err arm: attempt the `failed` persist as today; then read
   the row back (`set_kick_state` already has a read-back shape elsewhere —
   reuse it); return the READ state, not a hard-coded "failed".
2. If the read-back itself errors, return "failed" (the last known intended
   state) and log the double failure via the existing error channel — the
   caller-visible contract stays the D5.2 state string.
3. Errata (5) of PR #477 ("Err outcome persists failed and returns failed")
   gains one clarifying line: "returns the state it reads back after the
   failed persist" with the owner ruling cited.

**Tests.** (a) persist succeeds → read-back returns "failed" (unchanged
observable behavior); (b) persist fails, read-back shows prior state →
returns the prior state; (c) read-back errors → returns "failed" + logged.

### 3.4 WI-D (#483) — watcher worker lacks the kick lane's config gate

**Problem (verified).** The kick-owned lane checks
`llm_generation_configured()` (fn anchor `librarian/synthesis.rs:1645`)
BEFORE calling `generate_summary` and routes a missing host to
`host_unavailable_exit` (row → `no_ingest_host`, non-terminal, no attempt).
The pipeline worker has NO such gate: with no provider configured the
attempt errors (untyped "LLM provider not configured") and per OQ-2 ruling
A the row lands terminal `failed`. Same no-host condition → different
ledger states depending on which lane ran.

**Ruled behavior (a).** Harmonize: give the watcher worker the kick's
config gate so a no-host watcher attempt is a non-outcome (row stays
`no_ingest_host`; "nothing drives again automatically" per the spec line
that pins it). §7.3.8's table and the two pinned tests are updated (owner
ruled the change explicitly).

**Design.**
1. In the pipeline worker's ingest/synthesis entry (fn anchors: the
   `catch_unwind` legs at `pipeline/mod.rs:255` and `:309` bound the worker
   leg), check the same readiness helper the kick uses before any
   `generate_summary` call; on not-configured, route to
   `host_unavailable_exit` semantics: row → `no_ingest_host`, no attempt
   recorded, non-terminal.
2. Update the PR #477 spec §7.3.8 untyped-error row: no-host now routes to
   `no_ingest_host` in BOTH lanes; genuinely untyped provider errors during
   a configured attempt still land `failed`.
3. Update the two pinned tests to the new expectation; add one
   cross-lane parity test (same no-host input through kick and watcher →
   identical row state).

**Tests.** (a) watcher, no host configured → `no_ingest_host`, no attempt;
(b) watcher, configured host that errors mid-call → `failed` (unchanged);
(c) kick/watcher parity test; (d) the two previously-pinned tests updated
and green.

### 3.5 WI-E (#484) — ingest-leg error never advances `queued_watcher`

**Problem (verified).** `wisdom_deposit_status`'s description and the V35
schema comment promise `queued_watcher` is transient, but the worker's
`ingest_file` `Err` arm (fn anchors: the pipeline worker leg bounded by the
`catch_unwind` calls at `pipeline/mod.rs:255`/`:309`) only journals the
error — embed-provider failures, read errors and DB faults never touch the
ledger; a `catch_unwind` panic is the same. A deposit whose kick lost the
lock followed by an ingest-leg failure stays `queued_watcher` forever.
OQ-2 ruling A covers watcher SYNTHESIS errors only; the ingest leg is
unanswered.

**Ruled behavior (a).** Call `mark_watcher_lane_synthesis_failed`
(best-effort, same shape) in the ingest `Err` arm too.

**Design.**
1. In the worker's ingest `Err` arm (and the `catch_unwind` panic arm for
   the ingest leg), call the same best-effort failure marker the synthesis
   side uses, with an honest reason string (`ingest_failed:...`) — the row
   reaches terminal `failed`, matching the description's promise.
2. Keep the mark best-effort: if the ledger write itself fails, journal the
   error as today (the double-failure path is WI-C's read-back on the kick
   side, not here).
3. The description and V35 schema comment need NO text change (the promise
   becomes true); verify the wording covers ingest errors — if it says
   "synthesis error" only, widen the word to "ingest or synthesis" in the
   same PR (comment-only change, D9 text source pin updated accordingly).

**Tests.** (a) ingest `Err` (embed provider failure, mocked) → row lands
`failed` with an ingest reason; (b) ingest panic arm → same; (c) ledger
write fails during the mark → error journaled, no crash; (d) the existing
synthesis-error rows' behavior unchanged.

## 4. Gates

Full battery after implementation (post-#491, post-re-seed):
`cargo check`, `--lib`, `--tests` with the canonical feature set
(`--features test-utils,mcp-server` for focused lib runs), frontend suite,
parity copy check (`docs/a11y/index.css` only if frontend CSS changes —
none planned here), CodeQL. Rust runs serial in the shared machine cache
per AGENTS.md; announce on the coordination card; executable-prune after
the battery-bearing close per the standing rule.

## 5. Sequencing

1. PR #491 merges + closes out (kanban 2).
2. Build-hygiene lane (t_2c1d9357): profiles + re-seed + gates + merge.
3. This lane: re-verify §3 anchors against post-#491 main (§8), fold any
   drift, open the PR (branch carries this pre-draft), run the review
   ladder, ready + merge held for owner word.

## 8. Re-verification checklist (implementation-time, §2 constraint)

Post-#491 re-verify run 2026-12-13 on `28fcf5e0` (rebase `e7fc8071`):
ALL SIX RESOLVE. Per-item results:

- [x] `audit_and_seed_kick`/`flip_queued_watcher_row` anchors (WI-A):
      `:1275` / `:901` — resolve exactly; `wisdom_deposit.rs` is
      byte-identical to the `97e81325` pre-draft base (#491 did not
      touch it).
- [x] `has_mode_eligible_item` / designed-empty discriminator (WI-B):
      `:1415` / `:2043-2049` — resolve; the #491 delta in
      `synthesis.rs` is COMMENT-ONLY (`heal` → `reconcile` renames,
      equal line count). The predicted "largest drift" did not occur.
- [x] `run_kick_with` outer Err + `set_kick_state` shapes (WI-C):
      `:1057` / `:298` (call site `:1250`, matching §9 pin) — resolve.
- [x] pipeline worker leg boundaries + `llm_generation_configured`
      call shape (WI-D): `catch_unwind` legs now `:275`/`:329`
      (pure +20 shift, see Errata); `llm_generation_configured`
      `synthesis.rs:1645`, signature unchanged — resolve.
- [x] ingest `Err` arm + panic arm (WI-E): resolve — CORRECTED per the
      Tier-3 r1 review (m7): these arms live in `pipeline/mod.rs`
      (ingest `Err` arm `:448`, panic arm `:463-468` post-#491), NOT in
      `wisdom_deposit.rs`; the "wisdom_deposit.rs untouched" claim
      covers the WI-A/WI-C anchors only. Both arms are structurally
      unchanged by the #491 delta (the nearby additions at `:380`/
      `:407` are the embed-recovery watermark guard, a different leg).
- [x] PR #477 spec errata targets still resolve (on r7, live on
      main): Errata (16) resolves — its deferred-exposure list cites
      #479 explicitly (`:1704`); Errata (5) at `:1651`; §7.2 case
      table at `:1087`; untyped-Err row = the D2 table row at
      `:370`; "strictly transient" claim now at `:33`/`:276`/`:1406`.

## 9. Errata (pre-draft)

- Pin drift already observed vs the issue bodies (verified against older
  main): `let _ = set_kick_state` issue-said `:1162` → `:1250` on
  `97e81325`; `flip_queued_watcher_row` `:843-846` → fn at `:901`;
  `audit_and_seed_kick` `:1573-1584` → fn at `:1275`; `catch_unwind`
  `:416` → `:255`/`:309`; discriminator `:2036-2046` → `:2043-2049`
  region. Function anchors are authoritative; line numbers in this spec
  are `97e81325` snapshots only.
- 2026-12-13 post-#491 re-verify (rebase onto `28fcf5e0`): §8 above
  records the per-item results. Additions to the pin table:
  `catch_unwind` legs `:255`/`:309` → `:275`/`:329` on `28fcf5e0`
  (pure +20 shift from #491/#480 `embed_recovery` fields added above
  them; leg semantics unchanged); `PipelineJob::Ingest` gained an
  `embed_recovery` field and the Ingest synthesis sub-leg gained a
  #480 watermark guard (`embed_recovery_may_synthesize`,
  `mod.rs:1388`) — WI-D/WI-E edits must not disturb that guard (out
  of scope here); `#477` spec cross-refs re-resolved on r7: the
  "strictly transient with zero exceptions" claim pinned in this spec
  as `spec.md:29-30` now sits at `:33` (intro), `:276`, `:1406`;
  the untyped-Err row this spec's WI-C calls "§7.3.8" lives in the
  D2 case table at `:370` — "§7.3.8" is the #477 spec's own dangling
  internal label (no such heading exists on r7), to be resolved as
  "the D2 table untyped-Err row" when WI-C's spec amendment lands.
- #479's staging-table choice (new table vs kick-state row reuse) is
  deliberately left to implementation-time verification — both keep the
  ledger crash-safe; the spec pins behavior, not storage.
- 2026-12-14 (T4 r1 folds, verdict REQUEST CHANGES — 0 blockers, 1 MAJOR,
  4 minors, 5 nits; MAJOR + m1/m2/m4 folded in `4cf8f96f`, m3 DEFERRED with
  the disposition note at the end of this section):
  - **Errata (21) — a THIRD §7.3.8-pinned behaviour changed (m1, owner ack
    owed):** WI-D's config gate also parks a `wisdom: false` deposit in the
    watcher lane at `no_ingest_host` when no generation host is configured —
    it no longer reaches terminal `skipped` without a host, even though that
    skip class needs no generation provider. This matches the kick lane's
    gate placement (which exempts supersession only), so it is defensible
    parity, but spec §3.4/WI-D Tests (d) named "the two pinned tests" and
    this third re-stimulation was unrecorded: the gate now precedes
    skip-class detection. The affected test
    (`ledger442_worker_wisdom_false_deposit_ends_skipped`) is re-stimulated
    with a configured host at `3e038885`.
  - **Errata (22) — WI-A × WI-E interaction (m2, owner ack owed):** a
    transient ingest failure in the PRE-SEED window is staged (WI-A) and
    applied at seed time as terminal `failed`; `kick_decision` then
    suppresses the kick. Deposits are append-only, so the path cannot be
    retried — whereas the same failure AFTER the seed is recoverable (the
    in-flight kick's unguarded success write overrides it). Each half is
    owner-ruled; the combination is recorded here because the spec called
    the work items independent.
  - **Errata (23) — post-review production change (m4):** `aabfd5c8`
    (post-whole-branch-review, rust-macos CI fix) widened folder-rule
    matching in `source_path_candidates`
    (`src-tauri/src/librarian/mod.rs`): a source path spelled through a
    symlink (macOS `/var` → `/private/var` TempDir spellings, symlinked
    vault roots, CLI-supplied paths) now resolves its V25 folder rule —
    previously it degraded to the default `summarize`. WI-B's mode gate
    made that resolution load-bearing for the §7.2 all-dropped failure
    predicate, so the miss silently landed `ingested` where the
    rule-matched lane lands `failed`. RED-first regression test:
    `get_folder_mode_matches_v25_rules_for_non_canonical_absolute_paths`.
  - **Disposition notes (no code change):** staging rows for
    already-deposited/cleared paths are never consumed but are bounded by
    the on-open reaper (7-day TTL, LIMIT 1000) and the file count (T4 r1
    m3 — deferred, the suggested mtime gate adds a staleness failure mode
    to the stranding-window fix); the source-text dispatcher pin stands as
    the chosen guard with behavioral equivalence held by the
    `kick_decision` unit test + both lanes' integration tests (T4 r1 nit).
- 2026-12-14 (T4 r2 folds, verdict REQUEST CHANGES — 0 blockers, 1 MAJOR,
  3 minors, 5 nits; ALL folded in `9ff99e0d`):
  - **M1 — a controller receipt defect, not a reviewer error:** the r1
    nit-5 test (`v37_never_stamps_past_a_deferred_v22`) was clobbered when
    the controller restored fold files from a backup taken BEFORE that
    patch landed; the r1 targeted-gate filter string was invalid cargo
    syntax, so the loss went unnoticed. Re-landed in `9ff99e0d`; its
    assertion tightened to the full deferral invariant (`v < 22`) per the
    T4 r3 nit.
  - **m1 — the STAGING half of the privacy-marker carry is pinned** by
    `wi_a_staged_privacy_blocked_outcome_keeps_the_marker` (stage → seed →
    apply, marker end-to-end).
  - **m2/m3 — receipts repaired:** all LEDGER scratch paths repointed to
    `reviews/…`; plan-dispositions.md rewritten with the ACTUAL r4
    dispositions (its first draft copied the reviewer's suggested fix
    instead of the folded reality — caught by T4 r3 M1) and the correct
    plan commit (`d3dcfb37`; the previously cited `4659377e` was
    pre-rebase, unreachable from any ref).
- 2026-12-14 (T4 r3 folds, verdict REQUEST CHANGES — 0 blockers, 1 MAJOR,
  3 minors, 6 nits; ALL folded in the T4-r3 fold commit; **T4 cap reached
  3/3** — the lane returns to Tier-3 delta cycles with Fable outputs
  attached):
  - **Errata (24) — staged NON-OUTCOME staleness semantics (owner ack
    owed):** a watcher non-outcome staged in the pre-seed window is
    redundant when readiness is unchanged at seed time (the seed writes the
    non-outcome itself via `initial_kick_state` + `kick_error_marker`) and
    STALE when readiness CHANGED (a row seeded `pending` under a
    now-usable host is flipped back to
    `(no_ingest_host, blocked_by_privacy_mode)` by the apply,
    `wisdom_deposit.rs:1169-1175`). The T4 r2 reviewer's "do not stage
    non-outcomes" alternative was REJECTED on the (imprecise) ground that
    dropping the stage loses the pre-seed record; the accurate framing is
    this redundancy/staleness pair, and the keep-vs-drop choice is the
    owner's. The staging test remains a valid pin of the marker carry
    either way.
- 2026-12-14 (CodeRabbit fold sweep, owner-directed): **Errata (25) — the
  kick's final outcome writes stay PLAIN (D3), now live in the WI-A window
  (owner awareness, no change):** a CodeRabbit thread proposed guarding the
  kick's success/failure writes with `set_kick_state_if_non_terminal` so a
  kick can never replace a terminal outcome the watcher applied after the
  spawn decision. REJECTED: the predecessor spec's D3 normative section
  rules the opposite ("Only the kick-owned outcome writes may replace a
  terminal state... They stay plain writes. That lane ran the attempt
  itself, so its result is the newest fact about the deposit",
  `specs/2026-12-08-synthesis-ledger-honesty` §D3, owner-ruled via the
  controller's MAJOR-1 disposition). The WI-A staging window makes D3's
  replacement case REACHABLE where the original design assumed it could not
  be (terminal lands between seed and the kick's final write): the kick
  re-derives its verdict from the current bytes under the lock, so both
  outcomes are honest and D3's freshness rationale applies. If the owner
  prefers the guarded behavior for this window, it is a one-line change to
  both final writes plus a test — say the word and it lands as its own
  owner-ruled errata.
