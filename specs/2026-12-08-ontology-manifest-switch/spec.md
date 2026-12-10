---
status: Implemented (2026-12-10 — PR #485 merged as 38a6efd54f881cb196c11a4c2f8d735fdde420c9;
  owner rulings Q1/Q2/Q3 msg 1580248228807450656, Q4/Q5 msg 1580411241766199329)
date: 2026-12-09
lane: issue #451 (ontology-manifest switch), kanban card t_dcdfffda, CT kanban 2
base: main @ da11f93c624fe8bae0c8fb523a5d0820ff19b95a
authority: INTENT rule 5 (machines share one set of facts); Lane 2 outbox-parity
  rule; issue #451 thread; Lane 5 spec (specs/2026-12-06-lane5-kind-tagging) Q6 fold;
  OKF v0.3 sync contract (PR #458 spec §3.1, PR #459 carry spec)
---

# Spec: ontology-manifest switch — outbox parity for typed-data clears, edge restoration for kept kind rows

Status: Reviewed (2026-12-09). Owner ruled: emit parity events (Q1), engine
lane for edge restoration (Q2), edge deletes stay local-only (Q3). Source:
issue #451, found in the Lane 5 kind-tagging spec review (PR #450, cycles
2–4, 2026-12-06).

## 1. Problem

A manifest switch runs `clearTierTypedData` on every seeded tier. The clear
NULLs every non-kind `okf_type` and deletes every entity edge. It writes raw
SQL through `wiki_run`. It emits no outbox event. Two defects survive on
current main:

- **D1 — sync divergence.** The switching machine clears typed rows in
  silence. Peers apply no event and keep their typed rows. The machines no
  longer hold one set of facts. This breaks INTENT rule 5.
- **D2 — edge loss for kept kind rows.** Lane 5's Q6 fold makes kind rows
  survive the clear. The edge delete stays entity-wide (owner-confirmed
  reading, issue #451 comment). The backfill scans untyped facts only. So a
  kept kind row persists edge-less across every switch, forever. Lane 5
  deferred edge restoration to this issue, by name.

A third defect rides along: the rollback path reclassifies from the cleared
state. Deleted edges never come back, even when the rollback succeeds.

## 2. Evidence (author re-read every cite at `da11f93c`)

- `src/lib/wiki.ts:120-146` — `clearTierTypedData`: two parameterized UPDATEs
  NULL `okf_type` where the slug is not in `KIND_VOCAB` (`:128-139`), then one
  entity-wide `DELETE FROM edges` (`:140-145`). The Q6 skip comment names
  issue #451 as the edge-restoration lane (`:140-141`).
- `src/lib/wikiAdapter.ts:23-28` — `runAsync` calls the Tauri command
  `wiki_run` with raw SQL. No outbox write exists on this path.
- `src/lib/wiki.ts:191-208` — post-switch backfill loop. The comment states
  the engine's backfill scans untyped facts only; classifier mode proposes
  no edges.
- `src/lib/wiki.ts:217-253` — rollback: re-run backfill from the cleared
  state. No snapshot, no undo, no edge restore.
- `src-tauri/src/db/commit.rs:1465-1522` — `wiki_fact_outbox_payload` carries
  `okf_type` at `:1504`. Column and payload never disagree (Lane 2 parity).
- `src-tauri/src/db/commit.rs:4817-4820` — the pinned parity test
  `commit_fact_add_payload_kind_binds_okf_type_and_outbox_parity`.
- `src-tauri/src/db/kind_retag.rs:1-15` — Lane 5 T3 precedent: per changed
  row, one full-row outbox `Update` whose payload `okf_type` equals the
  column, usage pair carried from the stored row.
- `src-tauri/src/db/commit.rs:2559-2561` — "No outbox rows: edges are not
  replicated." Edge non-replication is a recorded design choice.
- `src-tauri/src/db/bundle_apply.rs:1505-1525` — a received bundle fact keeps
  its `okf_type`; `:1649-1673` — an incoming payload does not overwrite a
  locally retagged row. Peer apply honors the payload's typed state.
- `src-tauri/src/db/bundle_apply.rs:1419-1443` — the OKF v0.3 contract in
  test form: an explicit `null` clears on apply; an omitted key is
  preserved-absent.
- `src-tauri/src/lib.rs:5673-5728` — ontology selection is machine-local
  config (`config.json` → `ontology.schema`). Nothing syncs it.
- `src-tauri/src/db/restore_sync.rs:1-45` — the outbox reaches replicas; the
  vault-switch capture flow preserves undrained rows verbatim.

## 3. What Lane 5 already fixed

Lane 5 (spec `specs/2026-12-06-lane5-kind-tagging`, Q6 as folded) made the
clear skip `KIND_VOCAB` slugs and pinned the Rust↔TS vocab equality with a
drift-guard vitest (`src/__tests__/clearTierTypedData.test.ts`). Kind slugs
now survive a switch. Their edges do not. The issue body's direction 2
(preserve kind slugs) is therefore landed; D1 and D2 remain open.

## 4. Design (final per owner rulings 2026-12-09)

### 4.1 D1 — outbox parity for the switch clear (ruled: emit)

Move the typed-data clear out of raw frontend SQL. Add one Rust command that
runs in the `kind_retag.rs` posture: one `BEGIN IMMEDIATE` transaction; per
changed row, NULL `okf_type`, bump `updated_at`, and push one full-row
outbox `Update` whose payload `okf_type` equals the column. The frontend
command replaces the two UPDATEs in `clearTierTypedData`. The entity-wide
edge delete stays frontend-side, local-only (ruling Q3).

**Carry-contract pin (owner ruling, msg 1580248228807450656):** every
emitted payload must honor the OKF v0.3 contract from #458/#459:

- The cleared typed fields ride as an **explicit `null`** (`okf_type: null`,
  key present). A peer apply then clears its row (contract:
  `bundle_apply.rs:1419-1443`).
- The payload must replay the row's **stored** `last_accessed_at`,
  `access_count`, `stale_after_raw`, and `okf_extra`, so a peer apply never
  wipes those fields. The carry struct from #459 provides the pair;
  `stale_after_raw` and `okf_extra` ride from the row the same way.
- The payload carries every other column from the stored row, so the Update
  replays the row verbatim apart from the cleared type. Column and payload
  never disagree (Lane 2 parity, `commit.rs:4817-4820`).

**Re-typing propagation — RULED (Q4, 2026-12-09): engine lane, interim
asymmetry accepted.** The engine's backfill re-typing
(`entryRepo.updateOkfType`, core-llm-wiki dist :1609-1616) emits NO outbox
events and does not bump `updated_at`. So after a successful switch, peers
apply the clears but do NOT receive the re-typed values: re-typed rows
exist only locally until the peer's own backfill runs (its own machine-
local manifest, its own schedule). Ruling: **(C)** — re-typing outbox
propagation is routed to the D2 engine lane (expo-llm-wiki#535, which
must add emission on `updateOkfType` to its scope); **(A)** — peers stay
untyped until their own local backfill — is the ACCEPTED INTERIM posture
until D2 lands. CT must NOT emit re-typed rows from the frontend or a
CT-side command. §7's parity language describes the CLEAR side; the
re-typing side is intentionally asymmetric until D2 ships.

### 4.2 D2 — edge restoration for kept kind rows (ruled: engine lane)

The owner ruled O1: edge restoration is an engine lane in `expo-llm-wiki`
(`@equationalapplications/core-llm-wiki`). The engine gains a typed-row edge
backfill: `runOntologyBackfill` re-classifies edges for typed rows whose
type exists in the active manifest. The engine lane owns the release and
the 14-day npm maturity gate. CT wires the pass after the engine lands.
**This lane must file a follow-up tracking issue for D2** so the engine
work does not get lost. **Filed: expo-llm-wiki#535** (2026-12-09) — it
records the ruling, the engine scope, and the 14-day gate. CT-side wiring waits for that issue's engine release; it
is not part of the D1 implementation PR.

## 5. Owner rulings (recorded 2026-12-09)

- **Q1 — emit** (msg 1580248228807450656). The switch clear emits outbox
  parity events (§4.1).
- **Q2 — engine** (msg 1580248228807450656). Edge restoration runs as a
  separate engine lane (§4.2).
- **Q3 — local-only** (msg 1580248228807450656). Edge deletes do not
  replicate; `commit.rs:2560` stays authoritative.
- **Q4 — re-typing propagation routed to the engine lane** (Kurt,
  2026-12-09 evening, msg 1580411241766199329): (C) D2 engine lane owns
  re-typing emission (expo-llm-wiki#535); (A) peers re-type from their own
  manifest on their own schedule is the accepted interim posture until D2
  lands; CT emits no re-typed rows (§4.1).
- **Q5 — tombstones stay IN the clear's scope** (Kurt, 2026-12-09 evening,
  msg 1580411241766199329): parity kept. `undeny_fact_at`
  (`queue.rs:1056`) resurrects tombstones across replicas (`deleted_at =
  NULL` + outbox Update), so filtering `deleted_at IS NULL` would let a
  resurrected row wake with stale typed data after a tier switch. The
  command emits only for CHANGED rows, so already-untyped tombstones
  generate no churn (§10 E3).
- **Q5 OPEN ITEM (flagged 3-3 cycle 1, untraced):** a CONCURRENT undeny on
  a peer racing this fresher switch-clear token could re-tombstone a
  resurrected row IF the peer apply is last-writer-wins on `updated_at`.
  The apply-side LWW behavior was not traced in this lane; recorded as an
  open item for a focused apply-path trace (not a blocker — Q5's
  resurrection rationale dominates the filter decision either way).

## 6. Files touched (D1 scope)

- `src-tauri/src/db/` — new module (a `kind_retag.rs` sibling) for the
  switch-clear command; the carry struct from `commit.rs` provides the
  usage pair.
- `src-tauri/src/lib.rs` — command registration.
- `src/lib/wiki.ts` — `clearTierTypedData` calls the new command for the
  okf_type clears; the edge delete stays frontend-side, local-only.
- `src/__tests__/clearTierTypedData.test.ts` — command-path and kind-skip
  assertions; new outbox-parity Rust tests in
  `src-tauri/src/db/tier_switch_clear.rs` (the `commit.rs:4817-4820` pinned
  parity test stays in place).

## 7. Test plan

- Rust: per changed row, one full-row `Update` payload; payload `okf_type`
  is an explicit `null`; payload replays the stored `last_accessed_at`,
  `access_count`, `stale_after_raw`, `okf_extra`; kind rows produce no event
  and no NULL; unchanged rows produce no bump and no event; the task path
  mirrors the fact path. All in `--features test-utils` form.
- TS: drift-guard test stays green; switch-to-`off` still skips the backfill
  loop; rollback still reclassifies; the edge delete still runs local-only.
- Manual repro against a scratch brain, never `~/.brain/brain.db`.

## 8. Rejected alternatives

- We rejected selective edge retention in the clear (keep kind rows' edges).
  The owner ruled this out in Lane 5: edges typed under the old manifest's
  vocabulary could strand.
- We rejected emitting one outbox event per tier. The outbox contract is
  row-level; a tier-level event has no apply semantics on a peer.
- We rejected widening the backfill to scan typed rows inside this lane.
  The owner routed that work to a separate engine lane (ruling Q2).
- We rejected replicating the edge delete. The owner ruled edges stay
  local-only (ruling Q3); `commit.rs:2560` records that design.

## 9. Out of scope

- The `kind set` CLI path (`kind_retag.rs`) — already parity-correct.
- Bundle import apply semantics — already honor the payload's typed state.
- The engine's typed-row edge backfill — owns its own lane (§4.2) and
  tracking issue.
- Backfill re-typing outbox emission — RULED Q4: engine lane
  (expo-llm-wiki#535) after D2; CT emits no re-typed rows (§4.1).
- Any `.rs` implementation before plan sign-off (lane boundary).

## 10. Errata (implementation-time, 2026-12-09)

Recorded during the #451 implementation lane (PR #485) per the house
convention that implementation-time deviations live here, not only in
the LEDGER.

- **E1 — Backfill re-typing does NOT replicate (verified).** The engine's
  `entryRepo.updateOkfType` (core-llm-wiki dist :1609-1616) is a bare
  UPDATE: no outbox push, no `updated_at` bump. This PR's events give
  peers the CLEAR (§4.1, ruling Q1) but not the re-typed values: after a
  successful switch a peer is untyped until its own local backfill runs.
  §4.1's "apply is the normal Update path" parity language described the
  clear correctly but implied more than the engine delivers. **RULED Q4
  (Kurt, 2026-12-09 evening, Discord msg 1580411241766199329): (C)** —
  re-typing emission is D2 engine-lane scope (expo-llm-wiki#535, ruling
  comment recorded there); **(A)** is the accepted interim posture;
  §4.1 amended accordingly before `gh pr ready`.
- **E2 — The clear and the edge delete are two transactions. DISPOSITION
  (3-3 cycle 1): the rollback-order half was FIXED in code, the
  two-transaction shape stays DOCUMENTED-AS-ACCEPTED (not owner-ruled —
  damage is local-graph-only).** The Rust command commits (and emits)
  before the frontend's entity-wide edge delete runs. A delete failure
  after a committed clear previously SKIPPED the tier in the rollback
  (the tier registered only after `clearTierTypedData` returned) — fixed
  (M1 fold): the tier registers before the delete, so the rollback
  reaches it; stale local edges remain under re-typed rows
  (local-graph-only, edges do not replicate, Q3). Pre-existing pattern
  (the old raw SQL had the same two-step shape, minus the emit).
- **E3 — Tombstoned rows are IN scope for the clear. RULED Q5 (Kurt,
  2026-12-09 evening): parity KEPT** — `undeny_fact_at` (`queue.rs:1056`)
  resurrects tombstones across replicas, so a `deleted_at IS NULL` filter
  would let a resurrected row wake with stale typed data after a tier
  switch. No filter added; the changed-rows-only emission means
  already-untyped tombstones generate no churn. The tombstone payload
  (`deleted_at` rides; test `switch_clear_payload_carries_deleted_at_for_tombstones`)
  pins the wire shape. OPEN ITEM (cycle 1, tracked in §5 and the LEDGER):
  the concurrent-undeny LWW race is untraced.
- **E4 — Malformed `tags` JSON now FAILS the tier's clear (accepted
  deviation, 3-3 cycle 2).** The command parses each entry's `tags` column
  and propagates a parse failure (`?`), rolling the whole clear back — a
  single corrupt row blocks ontology switching for its tier until
  repaired. The old raw SQL never parsed tags, so the switch went through.
  Intentionally diverges from the `kind_retag.rs` `unwrap_or_default()`
  precedent (that writer is an id-capped batch; this one sweeps every
  typed row in the tier, so a silent `tags: []` on the wire would wipe
  peer tags tier-wide). No user-facing repair path yet — a corrupt-tags
  brain needs a manual fix; flagged for follow-up if it ever surfaces in
  the wild.
