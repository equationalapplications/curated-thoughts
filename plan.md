# Implementation plan — CT #393 Strict embedder gate (W1–W11)

Spec: `specs/2026-12-03-strict-embed-gate/spec.md` (rev 9, APPROVED).
Branch: `lane/393-strict-embed` · PR #437 (draft until ready-flip).
Implementer: Claude Code print-mode (Sonnet, effort high), phased.
Controller: Tessera thread 1576700037201666129 · kanban `t_511abc4d`.

## Ground rules (AGENTS.md + lane)

- `export CARGO_TARGET_DIR=<worktree-abs>/.cargo-shared-target` before EVERY
  cargo command (absolute path).
- Pre-flight: `df -Bm` on the fs holding the target ≥ 30000M. ENOSPC/Bus
  error → STOP, report to controller. Never delete caches.
- Serial cargo; machine-wide ≤2 concurrent cargo worktrees (sibling ct-422
  holds one slot; heavy-build lock claimed by this lane before cargo).
- Clippy gate: `cargo clippy --all-targets --features test-utils -D warnings`
  FROM `src-tauri/`. Lib tests: serial `--features test-utils,mcp-server`.
- Frontend: vitest. No commits by the implementer — the controller
  verifies and commits at phase boundaries.

## Phase 1 — Rust privacy core (W1, W2, W3, W11, W4)

Order: W1 (enforce fn) → W2 (chokepoint + helper + tri-state + bypass
closure + watchdog) → W3 (typed refusal constant/predicate) → W11
(generation Sidecar host-aware) → W4 (gated-ingest semantics incl. the
W4.7 heal-tick bounded re-queue). TDD: RED test per AC before the code.
Unit tests in-module; `provider_privacy_gates.rs` seam cases per the spec.

## Phase 2 — Read surfaces + warnings + flip (W5, W6, W7)

W5 (query-time: rust surfaces, frontend degraded state, ct recall,
wisdom match) → W6 (status read, Settings panel, doctor) → W7 (Strict
card copy flip — AFTER W2–W6 are green on the branch, per its
precondition). Frontend vitest suites per spec.

## Phase 3 — No-egress + companions + docs (W8, W9, W10, sweep)

W8 (survey table, strict_no_egress battery, tripwire) → W10 (companion
items) → W9 (ROADMAP updates + status flip to Implemented + delete
plan.md/LEDGER.md — in the cleanup commit only).

## LEDGER

Spend and gate receipts append to `LEDGER.md` (this directory, branch
root) after every implementer run and gate. Deleted in W9's cleanup
commit per the spec.
