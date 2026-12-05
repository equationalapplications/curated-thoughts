# Plan — #396 watcher-lane kick ledger advance (PR #439), rev 8

Base: `origin/main` `9e07a07b` · Branch: `lane/396-kick-ledger-advance` ·
Worktree: `/mnt/kv-work/build/worktrees/curated-thoughts/ct-step2-residue`
Spec: `specs/2026-12-04-396-kick-ledger-advance/spec.md` rev 8 (this PR)

Rev 3-8 fold plan-review rounds 2-7 (Opus sole sanctioned rail; GLM tier
suspended). Current delta (rev 8 vs rev 7): the disk-hash probe NAMES the
hasher (crate::hasher::hash_bytes, pipeline/mod.rs:943) and the worker-side
flip uses it too (no stored-vs-stored anywhere); per-case tempdirs; never-Err
scoped to probe+guard; shadowing grep after hoist.


## Environment facts (verified)

- Repo is NOT a cargo workspace. Every cargo command uses
  `--manifest-path src-tauri/Cargo.toml` placed AFTER the subcommand
  (`cargo clippy --manifest-path ...`); the global-option position errors
  out. Never `-p`.
- Gate commands (canonical = CI's own, ci.yml:102):
  `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
  --features test-utils -- -D warnings` — the `test-utils` feature is
  REQUIRED for --all-targets (integration tests use `tauri::test` +
  `make_test_app`, both behind it; omitting it fails with E0432/E0433 in
  helpers/mod.rs, controller-verified). Tests:
  `cargo test --manifest-path src-tauri/Cargo.toml --lib --features
  test-utils`; integration targets `--test pipeline`,
  `--test pipeline_config`, `--test librarian_evidence_e2e`,
  `--test mcp_write_integration` (round-1 m3: these are the real target
  names; there is no `tests/wisdom_deposit.rs`).
- Clippy base state: T0 decides. If base is not clean under `-D warnings`,
  the gate is "no NEW findings", computed against a temporary WIP commit of
  the base state — NEVER via stash (worktree stash-safety rules, round-1 m6).
- Implementer runs in this worktree (Claude Code print-mode Sonnet).
  GLM/`delegate_task` children never write code (ZAI plan conservation).
- No generation-stub env var exists; the LLM leg is only reachable through
  the in-lib `generate_summary_with` completer seam
  (`librarian/mod.rs:298`). The worker-level test avoids the LLM entirely
  via the watermark short-circuit (`synthesis.rs:1769-1786`, `force=false`).
- Suite runtime budget: lib + named integration suites run serially; no
  frontend build. RAM headroom ~5.6G.

## Tasks

**T0 — clippy base pre-flight (controller, free).** VERDICT: base IS clean
under the canonical CI command (exit 0, 1m25s): `cargo clippy
--manifest-path src-tauri/Cargo.toml --all-targets --features test-utils
-- -D warnings`. Prerequisites discovered the hard way: fresh worktrees
need (1) the gitignored sidecar placeholder (`touch
src-tauri/binaries/curated-thoughts-mcp-x86_64-unknown-linux-gnu`,
build.yml:196) and (2) `--features test-utils` (integration tests gate
`tauri::test`/`make_test_app` behind it). T4 gate shape: STRICT `-D
warnings` clean.

**T1 — helper tests first (RED), then the shared helper (GREEN).** In
`src-tauri/src/wisdom_deposit.rs` (tests mirror the failure-arm matrix at
`:4025+`, key-form tests `:4151` legacy and `:4240` symlinked — round-2 m3
corrected ranges):
1. RED (stub-first per round-1 minor): declare
   `mark_watcher_lane_synthesis_succeeded(conn, vault_root, doc_path,
   active_model: &str)` with an `unimplemented!()` body so the new tests
   compile and FAIL, not fail-to-compile. Tests:
   (a) success + CURRENT watermark flips `queued_watcher` → `ingested`,
   error NULL — currency seeded by hashing the written bytes with
   `crate::hasher::hash_bytes` (the indexer's function, round-7 M1: tests
   that seed `synth_hash` with any ad-hoc digest would pass for the wrong
   reason); (b) success + stale/NULL watermark (skip class) writes
   nothing (spec D2); (c) does not clobber a `pending` row; (d)
   non-deposit key matches 0 rows; (e) `SynthesisFailure` through the
   shared helper still flips to `failed`; (f) key-form mirrors for success:
   canonical, virtual, symlinked-root, legacy-key; (g) model-mismatch:
   watermark stamped for another model string → no write (spec D2 via
   `is_doc_clean`'s model leg). The wrapper's currency check uses the
   DISK hash (`hash_bytes` over the file at `doc_path`) — symmetry with
   D5, no stored-vs-stored comparison anywhere (round-7 m1).
2. GREEN: extract the shared row-match + guarded flip into one private
   helper taking `(state, error)`, its `SELECT` filtered
   `WHERE state = 'queued_watcher'` (round-1 M3 — safe: the UPDATE guard
   already requires that state; adjudicated edge in spec §9). The success
   wrapper checks watermark currency with the PASSED `active_model`
   (round-2 M1: parameter, never a hidden lookup) against the doc's stored
   `hash`/`synth_hash`/`synth_model`, resolved by the same key forms. The
   failure wrapper's observable behavior is unchanged — its existing tests
   must pass untouched (if any changes, STOP and redesign).
3. Run lib suite; commit.

**T2 — D5 atomic kick-side write + wire the success arm (TEST-FIRST).**
0. RED: write the four spec §7.5 D5 cases FIRST (current watermark →
   `ingested`; missing document row → `queued_watcher`; stale watermark →
   `queued_watcher`; model mismatch → `queued_watcher`), plus the
   symlinked-root case, the uncanonicalizable-root case (lock held, root
   not canonicalizable → kick returns `Ok("queued_watcher")` — round-5 M1
   behavior pin), and the overwritten-deposit case (stale-clean row +
   new on-disk bytes → ends `queued_watcher`, round-6 M1). Each case gets
   its OWN tempdir vault and lock — independent lock paths, so the ~2.5 s
   waits run in parallel under libtest instead of contending (round-7 m2;
   wall estimate ≈ 2.5 s with independent tempdirs), and they are NOT
   `#[ignore]`d. `synth_hash` seeds come from `crate::hasher::hash_bytes`
   over the exact written bytes (round-7 M1 — never an ad-hoc digest).
   The lock-holding pattern to mirror is the test at `:4436`, with the
   documents row pre-seeded for the current case. Budget per case:
   `KICK_LOCK_RETRIES × KICK_LOCK_RETRY_MS` (defined at
   `wisdom_deposit.rs:600-601`, 5 × 500 ms = 2.5 s) — compute the wait from
   the constants in the test, so the suite doesn't silently slow if they
   change (round-5 m3).
1. GREEN (rev 8): HOIST ONLY `let model = active_generation_model(
   recommended_model());` to BEFORE the lock retry loop, and DELETE the
   `:783` binding outright — its consumers use the hoisted one (no two
   resolver calls, round-3 m2/round-6 m2). After the hoist, GREP the whole
   of `run_kick_with` for other `model` bindings between the loop and the
   old site — widened scope can expose shadowing clippy won't catch
   (round-7 m3). `deposit_root_forms(Some(&vault_dir))` is NOT hoisted:
   the lock-failure branch is its only consumer, so it moves INTO that
   branch (round-6 m2 — hoisting would cost a canonicalize syscall on
   every successful kick for a value the success path never uses). The
   KEY DERIVATION STAYS WHERE IT IS (after the lock): it is fallible
   (`?`) and hoisting it would turn today's retry-and-`queued_watcher`
   into an early `Err` on an uncanonicalizable root (round-5 M1). Then,
   in the lock-failure branch, derive the key forms locally, HASH THE
   BYTES ON DISK with `crate::hasher::hash_bytes` (the indexer's exact
   function — SHA-256 hex of raw bytes, `pipeline/mod.rs:943`; round-7
   M1), and write via ONE `BEGIN IMMEDIATE` transaction (INLINE — no new
   helper): probe documents by the derived key forms; `ingested` iff ANY
   matching row has `is_doc_clean(synth_hash, synth_model, disk_hash,
   model)` (round-6 M1 — a stored-vs-stored comparison is fooled by an
   overwritten deposit whose predecessor row reads clean, and the failure
   arm can never repair such a row); else `queued_watcher`;
   `set_kick_state` inside the same tx. Two-tier promise (round-4 m1):
   busy/failed BEGIN → roll back → retry once → plain
   `set_kick_state(queued_watcher)` + one stderr note. Never-`Err` scope:
   probe/guard decisions ONLY — derivation failure, missing row,
   unreadable hash, model mismatch all degrade to the plain write; the
   DB open (`:713`) and the final plain write (`:715`) keep their
   pre-existing `Err` behavior, unchanged from main (round-6 M2).
   OWN COMMIT — decided (round-3 m4).
2. Wire: `pipeline/mod.rs:337` is `if let Err(e)` today — restructure into
   a two-arm dispatch (round-1 m1). Pull the model resolver into ONE
   `let model = active_generation_model(recommended_model());` binding
   immediately BEFORE the `generate_summary` call block, OUTSIDE the
   `if let` (round-4 m3 — borrow-order note: this only reorders a pure
   call); the same binding feeds `generate_summary` and the success
   wrapper (round-3 m2 — never two resolver calls). The success arm calls
   `mark_watcher_lane_synthesis_succeeded` with `worker_vault_root` +
   `path` + `model`, SKIPPED entirely when `worker_vault_root` is `None`
   (mirroring the failure arm's `if let Some(root)`; never invent a root
   — round-3 m1). Ledger write errors print one stderr line, never fail
   the worker.

**T3 — docs.** `mcp_server.rs:275` description gains the transience
sentence (worded per spec D4); reword the module doc at
`wisdom_deposit.rs:618-631` to describe the worker-owned pair; fix BOTH
stale comments that cite `wisdom_deposit.rs:484-491` for the fallback —
`wisdom_deposit.rs:4444-4445` AND `db/wisdom.rs:1396-1397` — citing
`run_kick_with`'s queued_watcher fallback BY NAME, not line numbers, so
they cannot go stale again (round-4 m2). Commit with T2 step 2 (the wiring
commit — round-5 m2: the docs describe the worker-owned pair, and T2 now
has two commits, so the grouping must be explicit). Before editing,
VERIFY every remaining line cite by reading the range (round-6 m4:
`:618-631` module doc, flip tests at `:4025`/`:4151`/`:4240`, lock test
`:4436`); where a cite is off, fix it or switch to a symbol name.

**T4 — gates (controller).** Full lib suite + all four integration targets
(see Environment facts); clippy `-D warnings` per T0's clean-base shape.
Read real output; record counts in LEDGER.

**T5 — worker-level wiring test + review ladder + two-machine benchmark.**
1. Wiring test (round-1 M2/F1, round-2 m2 hardened): `tests/pipeline.rs` —
   run the real `ingest_file` first, stamp `synth_hash` FROM the row's
   stored `hash`, set `synth_model` to the exact model string the worker
   computes under the pinned env, seed the `queued_watcher` row, run the
   real `PipelineWorker` via `new_with_vault` with the stub embed env;
   assert the row ends `ingested` AND no completer was called. Runs in
   T4's `--test pipeline` gate.
2. Ladder per `pr-review-efficiency` binding order on
   `origin/main...origin/lane/396-kick-ledger-advance`: SOR → T1.5
   (haiku-high → fix → sonnet-xhigh → fix → haiku-max → fix) → T3 Opus
   cycle(s). T4 Fable: mechanical-PR exemption claimed (small mirrored
   change + tests); recorded in the run record — revisit if T3 returns
   substantive findings.
3. Two-machine benchmark (spec §8, driver named): two scratch brain dirs
   (`CURATED_BRAIN_DIR` per process), the same deposit file ingested
   through the `ct` CLI in both; compare minted fact IDs (identical, no
   duplicates) and retire authority. Real embeddings required; if no local
   embedding backend is reachable (strict privacy blocks external
   endpoints), record BLOCKED with the exact error in Errata + PR body.

**T6 — closeout.** Spec Status → Implemented; Errata gains benchmark
results + the D2 skip-class known-gap note + follow-up issue link (file the
issue: honest ledger state for skip-class deposits); ROADMAP Step-2 gate
line gains the dated #396 done-mark (round-1 m5; AGENTS.md requires it in
the cleanup commit); delete plan.md + LEDGER.md; `gh pr ready`; bot
gauntlet (CodeRabbit round-1 evaluation per policy); all reviews resolved +
CI green → merge ask to Kurt (owner merges).

## Risks / notes

- The success arm runs on EVERY synthesized file; its cost is the
  `queued_watcher`-filtered select (small deposit-only subset) — reviewers
  may still flag it; standing adjudication: spec §9.
- Watchdog arms every background child dispatch (implementer, GLM review
  rail) per the 2026-12-04 lesson.
- If the shared-helper refactor changes failure-arm behavior in any way,
  STOP and redesign — the existing flip tests pin the contract.
