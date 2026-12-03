# Implementation plan — CT Step 7: #346+#328+#413 contradiction precedence (W1–W10)

Spec: `specs/2026-12-03-contradiction-precedence/spec.md` (status Reviewed —
owner spec gate PASSED 2026-12-03, msg 1578061398964043871).
Branch: `lane/346-contradiction-precedence` · PR #438 (draft until ready-flip).
Implementer (next session): Claude Code print-mode (Sonnet, effort high), phased,
RED-first per acceptance criterion.
Controller (this plan): Tessera thread 1576792477128589464 · kanban `t_f680747f`.

## Ground rules (AGENTS.md + lane)

- `export CARGO_TARGET_DIR=<worktree-abs>/.cargo-shared-target` before EVERY
  cargo command (absolute path); pre-flight `df -Bm` on that fs ≥ 30000M.
- Serial cargo; machine-wide ≤ 2 concurrent cargo worktrees. Claim
  `~/.hermes/resource-coordination/heavy-build.owner` for THIS lane before the
  first cargo run; release at lane close (the #393 lane may hold it — coordinate).
- Clippy gate: `cargo clippy --all-targets --features test-utils -D warnings`
  FROM `src-tauri/`. Lib tests serial with `--features test-utils,mcp-server`.
  Integration gates need `--features test-utils` (the gate-string trap —
  handoff 2026-12-02). Always `--manifest-path`, never a workspace invocation.
- No commits by the implementer — the controller verifies and commits at phase
  boundaries. Frontend: vitest only.
- Schema: if any work item needs a migration (W8's contradiction log is the
  likely one), pin the next `MIGRATION_V` LIVE at phase start (grep
  `src-tauri/src/db/`), additive-column/table mechanism only. Do NOT list
  "update the DDL gate" as work.
- W2 must read the engine's `supersede` in the pinned `core-llm-wiki`
  `dist/index.js` and mirror its exact column set; cite the dist line in the
  implementer brief.

## Phase 1 — Rust precedence core (W1 → W5 → W2 → W3)

W1 judge (`librarian/precedence.rs`: candidate record, precedence table,
whole-conflict test W1.3 — deterministic + logged per owner guardrail 1) →
W5 statement dates (`valid_from` keys per OQ6; no backfill, no mtime per DD2)
→ W2 keep-and-link `commit_fact_update` (engine-dist mirror; new row + retire)
→ W3 the Librarian applies supersession deposits (#328; P1–P7 verdict paths;
DD3 target_newer; DD12 status/outcome). RED test per AC before code.

## Phase 2 — Detection boundary + config (W4 → W7)

W4 synthesis conflicts go through the judge (frozen prompt, DD5; archive
routing DD6) → W7 signature-flag mode (`ContradictionConfig`; absent block =
`auto`; **malformed/corrupt block fails CLOSED to `flag_unsigned` + diagnostic
— DD10 as overridden**; flags only, D3; `WisdomItem` flags; settings read paths
for app + ct CLI). Phase 2 exits green before Phase 3 UI lands.

## Phase 3 — Correction notes, signature list, report (W6 → W8)

W6 correction notes + attribution + signature list (QueueMode "Your
corrections"; CLI `ct proposals review` stamp recognized alongside `desktop-ui`
— guardrail 2a; DD9 `confirmations.enabled`) → W8 contradiction log table +
report + reversal (append-only, never expires per OQ3; DD11 reversal rules;
Timeline fourth source). MCP integration test: tool list unchanged; one
`wisdom_propose_supersession` call with `attribution`.

## Phase 4 — Temporal hardening + docs (W9 → W10)

W9 temporal-arm hardening (#413: typeof/cast guards in the shared arms, writer
contract; DD7 malformed-value semantics; DD8 no sweep; OQ7 waiver fixture proof
— byte-identical matcher output on INTEGER/NULL-only brains) → W10 ROADMAP
updates (guardrail 3: marks ONLY Step 7 + the #413 move; Steps 5/6
byte-identical; PR body names the amendment) + status flip to `Implemented` +
delete plan.md/LEDGER.md in the SAME cleanup commit (never separate, never
post-merge). §8 harvest test `reconcile_rewritten_fact_is_unreconciled`
rewrites to the keep-and-link storage shape ONLY — no `resolve_proposal`
completeness change (guardrail 2b, Step 5 boundary). CodeRabbit gauntlet, then
ready-flip requires CI green on the exact head.

## Spend caps (announced 2026-12-03, controller)

Implementation ceiling **$35**: P1 $12 · P2 $7 · P3 $10 · P4 $6. Plan +
LEDGER authored by the controller: $0 API. Spec authoring spent $6.02
(investigation + authoring, see LEDGER). Spec review ladder skipped per the
owner's alternative branch (msg 1578061398964043871); the T3→T4 implementation
review ladder at lane end is budgeted INSIDE the ceiling.

## LEDGER

Spend and gate receipts append to `LEDGER.md` (branch root) after every
implementer run and gate. Deleted in W10's cleanup commit per the spec.
