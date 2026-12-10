---
status: v1-signed-off
date: 2026-12-09
lane: issue #451 (ontology-manifest switch), kanban card t_dcdfffda, CT kanban 2
spec: specs/2026-12-08-ontology-manifest-switch/spec.md (Reviewed 2026-12-09)
rulings: Q1 emit, Q2 engine, Q3 local-only (owner msg 1580248228807450656)
sign-off: plan + ledger signed off (owner msg 1580249338058383571, 2026-12-09)
---

# Plan: ontology-manifest switch parity (D1) + D2 tracking (v1, signed off)

The spec is Reviewed; this plan is owner-signed-off (Kurt, msg
1580249338058383571, 2026-12-09). Implementation runs in a separate
worktree, branch from post-PR-E main. Anchors re-derive by symbol name at
implementation time.

## Implementation guardrails (owner-ruled, msg 1580249338058383571)

- Stay parked with zero `.rs` edits, no worktree, and no
  `heavy-build.owner` claim until PR #477 is `MERGED` on `origin/main`.
- The `#451` implementation PR opens as `--draft`. Run the proportional
  review ladder and the full gates (T6). Hold both `gh pr ready` and
  `--merge` for the owner's word.


## T1 — Scratch repro of D1 (evidence baseline)

Reproduce the divergence on a scratch brain (never `~/.brain/brain.db`). Run
a manifest switch, dump `okf_type` and the edges table, and confirm zero
`llm_wiki_outbox` rows appear. Save the dump to the lane evidence file.
Gate: the dump shows cleared rows, surviving kind rows, and an empty outbox
delta.

## T2 — Rust switch-clear command (parity posture, carry-contract pin)

New module beside `kind_retag.rs`. One `BEGIN IMMEDIATE` transaction. Per
changed row: NULL `okf_type`, skew-safe `updated_at` bump, and one full-row
outbox `Update` via `push_entries_outbox` + `wiki_fact_outbox_payload`, with
payload `okf_type` equal to the column. Carry-contract pin (spec §4.1): the
payload carries `okf_type` as an explicit `null` and replays the row's
stored `last_accessed_at`, `access_count`, `stale_after_raw`, and
`okf_extra`, so a peer apply never wipes those fields. Verify that EVERY
typed column `clearTierTypedData` NULLs rides the payload as an explicit
`null` (today that is `okf_type` alone; re-check at implementation time in
case the UPDATE set grows). Kind rows
(`KIND_VOCAB`) are skipped, matching the Q6 fold. Register the command in
`lib.rs`. Tests: payload parity per row, explicit-null assertion,
stored-field replay assertions, kind-row skip, unchanged-row skip (no bump,
no event), and the task path mirroring the fact path.

## T3 — Frontend rewiring

`clearTierTypedData` calls the new command for both okf_type clears. The
entity-wide edge delete stays frontend-side, local-only (ruling Q3). The
Rust↔TS drift-guard vitest stays green. Tests: the updated
`src/__tests__/clearTierTypedData.test.ts` asserts the command path, the
kind skip, and the switch-to-`off` behavior.

## T4 — Rollback-path review

Re-read the rollback path after T2. Confirm a failed switch leaves outbox
rows whose apply state matches the rolled-back local state; a compensating
event may be needed. Decide from the T1 repro mechanics, then amend the
spec before implementing any compensation.

## T5 — D2 follow-up tracking issue — DONE: expo-llm-wiki#535

Filed 2026-12-09: expo-llm-wiki#535 (engine lane: typed-row edge backfill
in `runOntologyBackfill`). The issue records: the ruling (engine lane), the
engine scope, the 14-day npm maturity gate, and the CT-side wiring
dependency on the release. No further action in this lane.

## T6 — Full-suite gates

`cargo fmt --all -- --check`, clippy on both manifests, and the canonical
all-targets suite: `cargo test --manifest-path src-tauri/Cargo.toml --tests
--features test-utils -- --test-threads=1` (through heavy-build, with the
`heavy-build.owner` claim held). Frontend: the repo pnpm test script. All
local gates green before any push.

## Risks

- Peer-apply cost: every peer re-runs its backfill after a switch (LLM
  calls). Mitigation: one row-level event per changed row; apply is the
  normal Update path. Recorded in the spec; the owner accepted it with Q1.
  IMPLEMENTATION-TIME CORRECTION (spec Errata E1, PR #485): nothing
  triggers a peer's re-run — the engine's backfill re-typing
  (`entryRepo.updateOkfType`) emits no events, so peers apply the clears
  and stay untyped until their OWN local backfill runs. RULED Q4 (Kurt,
  2026-12-09 evening): (C) D2 engine lane owns re-typing emission
  (expo-llm-wiki#535); (A) is the accepted interim posture; CT emits no
  re-typed rows.
- Rollback/event asymmetry (T4): a switch failure mid-way may leave events
  that peers apply although the local state rolled back. Decide in T4.
  DECIDED (spec §10 Errata E1/E2, PR #485): no compensating event for the
  clear side (rollback never un-clears); the delete-failure rollback-order
  gap was fixed in code (M1); re-typing asymmetry ruled Q4.
- Anchor drift: main moves under the lane; re-derive every anchor by symbol
  name before implementation.
