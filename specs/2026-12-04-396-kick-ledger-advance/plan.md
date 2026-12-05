# Plan — #396 watcher-lane kick ledger advance (PR #439)

Base: `origin/main` `9e07a07b` · Branch: `lane/396-kick-ledger-advance` ·
Worktree: `/mnt/kv-work/build/worktrees/curated-thoughts/ct-step2-residue`
Spec: `specs/2026-12-04-396-kick-ledger-advance/spec.md` (this PR)

## Environment facts (verified)

- Repo is NOT a cargo workspace. Every cargo command uses
  `--manifest-path src-tauri/Cargo.toml`. Never `-p`.
- Gate command: `cargo --manifest-path src-tauri/Cargo.toml test --lib
  --features test-utils`. Integration targets: `--test pipeline`,
  `--test pipeline_config`.
- Clippy base state: run `cargo --manifest-path src-tauri/Cargo.toml clippy
  --all-targets -- -D warnings` on `9e07a07b` BEFORE promising a clean gate.
  If base is not clean, the gate is "no NEW findings" (stash-diff comparison).
- Implementer runs in this worktree (Claude Code print-mode Sonnet).
  GLM/`delegate_task` children never write code (ZAI plan conservation).
- Suite runtime budget: lib tests are the only heavy step (~minutes); no
  frontend build needed. RAM headroom 5.6G — run suites serially.

## Tasks

**T0 — clippy base pre-flight (controller, free).** Run clippy on the base
commit. Record verdict in LEDGER. Decides T5's clippy gate shape.

**T1 — tests first (RED), then the flip (GREEN).** In
`src-tauri/src/wisdom_deposit.rs`:
1. RED: add unit tests next to the existing watcher-lane flip tests
   (`:4019-4114`): (a) success flip moves `queued_watcher` → `ingested`,
   error NULL; (b) does not clobber a `pending` row (re-deposit guard);
   (c) non-deposit path key matches 0 rows; (d) zero-proposal success still
   advances (mirrors #298 D4 pin). Tests call the new function; they fail to
   compile = RED.
2. GREEN: refactor — extract the shared row-match + guarded flip SQL from
   `mark_watcher_lane_synthesis_failed` into one private helper taking
   `(state, error)`; add `mark_watcher_lane_synthesis_succeeded` as the
   `("ingested", None)` wrapper. Failure wrapper behavior byte-identical
   (its existing tests must pass untouched).
3. Run lib suite; commit `feat(deposit): watcher-lane kick advances to
   ingested on successful synthesis (#396)`.

**T2 — wire the success arm.** `src-tauri/src/pipeline/mod.rs` `Ok` arm of
`generate_summary` (`:337`): call the success wrapper with
`worker_vault_root` + `path`, mirroring the failure arm's `if let Some(root)`
shape; a ledger write error prints one stderr line and never fails the
worker. Commit `feat(pipeline): advance deposit kick ledger on synthesis
success (#396)` (or fold into T1's commit if landed together — one commit is
acceptable; keep T1/T2 separable only if the tests stay RED-compilable).

**T3 — docs.** `src-tauri/src/mcp_server.rs:275` description gains the
transience sentence; reword `mark_watcher_lane_synthesis_failed`'s module
doc (`wisdom_deposit.rs:618-631`) to describe the worker-owned pair. Commit
with T2.

**T4 — gates (controller).** Full lib suite + `--test pipeline` +
`--test pipeline_config`; clippy per T0's shape. Read real output; record
counts in LEDGER.

**T5 — review ladder + two-machine benchmark.**
1. Ladder per `pr-review-efficiency` binding order on
   `origin/main...origin/lane/396-kick-ledger-advance`: SOR (deterministic;
   expect near-empty — code-only diff is in scope for it), T1.5
   haiku-high → fix → sonnet-xhigh → fix → haiku-max → fix, then T3 Opus
   cycle(s). T4 Fable: claimed exempt as a mechanical PR (small mirrored
   change + tests); adjudication recorded in the run record — revisit if T3
   returns substantive findings.
2. Two-machine benchmark (spec §8): two scratch brains, real embeddings,
   shared deposit file; no duplicate facts, retire authority stays with the
   ingesting machine. Brain-locality grep (outbox carries no
   `deposit_kick_state`) → results into spec Errata.

**T6 — closeout.** Spec Status → Implemented; Errata gains benchmark
results; delete plan.md + LEDGER.md; `gh pr ready`; bot gauntlet
(CodeRabbit round-1 evaluation per policy); all reviews resolved + CI
green → merge ask to Kurt (owner merges).

## Risks / notes

- The success arm runs on EVERY synthesized pipeline file (deposits and
  normal documents). The probe is one indexed-key match; the failure arm has
  shipped this shape since #325. Reviewers may flag the per-file cost —
  standing adjudication: spec §9 covers it.
- Watchdog arms every background child dispatch (implementer, GLM review
  rail) per the 2026-12-04 lesson.
- If the shared-helper refactor changes failure-arm behavior in any way,
  STOP and redesign — the existing flip tests pin the contract.
