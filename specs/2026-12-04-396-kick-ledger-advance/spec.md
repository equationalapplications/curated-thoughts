# Spec: Watcher-lane kick ledger advances on successful synthesis (#396)

**Status:** Draft (rev 2 — plan-review round 1 folded)
**Branch:** `lane/396-kick-ledger-advance`
**Issue:** #396 — watcher-lane deposit rows stay `queued_watcher` forever after
a successful synthesis.
**Ruling:** owner-ruled a bug (D11, `docs/ROADMAP.md` Step 2 gate): the
deposit ledger advances on successful synthesis. The owner directed this lane
to proceed through implementation and bring the merge ask.

## Revision history

Rev 1 proposed flipping the ledger on ANY `Ok` from `generate_summary`.
Plan-review round 1 (two independent rails) rejected that: `generate_summary`
returns `Ok` on several skip paths that never synthesize — index-mode folders
(`librarian/mod.rs:322`), chunks-only tiers (`:334`), `wisdom: false` notes
(`:345`), supersession deposits (`:352`), empty chunk sets (`:441`), and the
vanished-source skips (`synthesis.rs:2006`, `:2130`). Rev 1 would have
marked never-synthesized deposits `ingested` — the same INTENT rule 3
dishonesty this lane fixes, pointed the other way. Rev 2 governs the flip on
the watermark instead.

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
`mark_watcher_lane_synthesis_succeeded(conn, vault_root, doc_path)` in
`src-tauri/src/wisdom_deposit.rs`, which flips the row to `ingested` with
`error = NULL`, guarded exactly like the failure flip: only while the row
still reads `queued_watcher`, matched through `deposit_doc_key_forms` so
canonical and virtual root spellings both fire. Non-deposit documents match
no ledger row and update 0 rows.

The flip fires only when the document's watermark is CURRENT —
`is_doc_clean(synth_hash, synth_model, hash, active_model)`
(`src-tauri/src/librarian/mod.rs:256`) with the document's stored `hash`,
the same test the watermark gate uses to skip re-synthesis
(`synthesis.rs:1769-1786`). A current watermark is the issue's own
authoritative success record: it exists exactly when a real synthesis pass
completed (zero-proposal synthesis stamps it too — the #298 D4 pin). Skip
paths leave it stale or NULL, so they can never read as success. The two
flips share one helper; its row `SELECT` gains
`WHERE state = 'queued_watcher'` (round-1 finding M3: the failure arm's
select is an unfiltered full scan, and the success arm would run per file —
the filter is safe because the `UPDATE` guard already requires that state).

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

**D5 — the kick side self-heals the lock-race window.** Round-1 finding M4:
`run_kick_with` writes `queued_watcher` only after
`KICK_LOCK_RETRIES × 500 ms` ≈ 2.5 s (`wisdom_deposit.rs:696-716`). A fast
watcher can finish the deposit's synthesis inside that window; the success
flip then finds no `queued_watcher` row, the kick writes `queued_watcher`
afterwards, and the row sticks forever — the #396 symptom through a second
mechanism. Fix at the write site: before writing `queued_watcher`, the kick
checks whether the document's watermark is already current; if it is, the
kick writes `ingested` directly. A row stranded by a crash between stamp and
flip is healed the same way by the next kick or pass.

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
  mirroring the existing watcher-lane flip tests at `:4018-4142` and the
  key-form tests at `:4144+` and `:4318`.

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
   arm's matrix at `:4018-4142`, `:4144+`, `:4318`).
4. **D2 pin (zero proposals):** drive `generate_summary_with` (the in-lib
   completer seam, `librarian/mod.rs:298`) with a zero-proposal stub
   completer, then the helper: watermark stamped → row flips `ingested`.
   This pins that a real, successful, zero-proposal synthesis counts.
5. **D5 pin (kick-side):** with the watermark current, a lock-contended
   `run_kick_with` writes `ingested`, not `queued_watcher` (existing
   lock-held test seams at `:4298+` provide the harness shape).
6. **Worker-level wiring test (integration, `tests/pipeline.rs`):** seed a
   deposit document whose watermark is current (SQL-stamped, the pattern
   `clean_doc_skipped_with_zero_completer_calls` uses at
   `synthesis.rs:4018`) plus a `queued_watcher` ledger row; run the real
   `PipelineWorker` over the file (existing `new_with_vault` harness, stub
   embed env, no LLM — the watermark gate skips synthesis); assert the row
   ends `ingested`. This closes round-1 M2: the production call site is
   exercised end-to-end.
7. **Gates:** `cargo clippy --manifest-path src-tauri/Cargo.toml
   --all-targets` per the T0 base shape; `cargo test --manifest-path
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
Errata and the PR body, per the fail-open rule.

Brain-locality: `deposit_kick_state` appears in no outbox module
(verified 2026-12-04); the PR body records the negative result.

**Errata (filled at closeout):** benchmark results, skip-class known-gap
note (D2), follow-up issue link for the honest skip state.

## 9. Risks

- The success arm runs on every synthesized file. Its cost is one
  `state = 'queued_watcher'`-filtered select plus at most one key-derivation
  per ledger row in that (small, deposit-only) subset — the unfiltered
  full-scan shape of the failure arm does not carry over (D1).
- Adjudicated edge: filtering the select changes which row is found when two
  ledger rows derive the same doc key and only the second is
  `queued_watcher`. The flipped row is still the right one (the guard
  requires the state); accepted.
- A crash between watermark stamp and ledger flip leaves `queued_watcher`
  until the next kick or pass — D5's watermark check heals it then. This
  replaces rev 1's "one statement wide" claim, which understated the
  window.
