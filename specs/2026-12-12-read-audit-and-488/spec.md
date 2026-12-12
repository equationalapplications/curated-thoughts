# Spec: Bundle 3 — read-audit enforcement (#445) + #488 undeny token bump, peer LWW contract, corrupt-tags repair

Status: PRE-DRAFT (2026-12-12) — owner-directed pre-draft while #491 is in
flight (Kurt, Discord msg 1581425941190807725). #445 was owner-approved as
a follow-up lane alongside the INTENT charter PR (see issue footer). This
spec's surfaces (tool_dispatch.rs, okf/write.rs-adjacent apply paths) only
partially overlap #491 — WI-B pins on `queue.rs`/`tier_switch_clear.rs`
are OUTSIDE #491's diff; WI-A pins on `tool_dispatch.rs` are outside it;
WI-C (repair/doctor surface) re-verifies `okf/repair_scan.rs` post-#491.
Issues: #445, #488 (closes together, per owner pin)
Branch: lane/bundle3-445-488-spec
Review state: pre-draft awaiting delta-review when the lane opens.
Evidence: §6 below — the controller-verified 2026-12-12 read-only trace of
the peer-apply path, folded into this spec per the spec-folder convention
(one folder per cycle carries only spec.md + plan.md + LEDGER.md;
trace-receipt.md was removed from the branch). Post-merge, if the full
receipt warrants archival, its designed home is this folder's `reviews/`.

| WI  | Issue | Kind | Surface |
|-----|-------|------|---------|
| WI-A | #445 | Rust | read-tool audit: writable conn + refuse-on-failure, `wisdom_*` coverage, sidecar, bridge |
| WI-B | #488 (1) | Rust + spec errata | undeny `updated_at` bump + documented peer LWW contract |
| WI-C | #488 (2) | Rust | user-facing repair path for corrupt `tags` rows |

## 1. Owner rulings and pins applying to this spec

- #488 stays OPEN until WI-B and WI-C land together (owner pin,
  msg 1581425941190807725: "items 1 & 2 must close together, so fold your
  #488 (1) result directly into Bundle 3's #488 (1)+(2) spec").
- WI-B's design folds the trace receipt's verdict and proposal verbatim
  (owner-approved: "Approved for Bundle 3").
- No owner ruling needed for WI-A (issue pre-approved) or WI-C (mechanical
  repair surface; the corrupt-row refusal behavior it restores is already
  the shipped #451 posture).

## 2. Lane constraints (hard)

- Implementation opens only after #491 merges AND closes out and after the
  build-hygiene re-seed lands (gate battery runs on the fresh cache).
- Rust work per AGENTS.md: shared machine cache, 30720 MiB floor,
  `heavy-build.owner` coordination, serial builds.
- No new GitHub issues; discoveries go to §9 Errata.
- INTENT rule 14 applies to WI-A (a refusal must tell the caller why); G1
  is NOT triggered (no matcher change — issue's own determination).

## 3. Work items

### 3.1 WI-A (#445) — every agent read recorded, and refused if the record cannot be written

**Problem (issue-verified 2026-12-12 anchors on `97e81325`).** INTENT rule
11.8 promises every agent read is recorded and refused if the record cannot
be written. Today only the seven `curated_*` read tools audit and refuse on
failure (`tool_dispatch.rs` — the failing-propagates helper fn anchor
`log_curated_access_rw` at `:1776`, and the §7 carve-out comment block
around `:1471` distinguishing it from the best-effort `log_agent_access`
path at `:1074`/`:1144`). All other read tools
(`wiki_search`, `wiki_context`, `wiki_traverse_graph`,
`wiki_get_ontology`, `vault_semantic_search`, `vault_related_chunks`)
write their audit row best-effort through `ctx.conn` — a connection opened
`SQLITE_OPEN_READ_ONLY` in the `--mcp` server (fn anchor
`retrieval/mod.rs:163/171`) and for the Cloud Bridge — so the INSERT cannot
succeed and the error is discarded. `wisdom_pending` and
`wisdom_deposit_status` write no audit row at all. The sidecar
(`curated_thoughts_mcp`) audits best-effort on its own writable connection
so its rows can land but failures are swallowed. The Cloud Bridge — the
only path where answers leave the machine — is in practice unaudited.
NOTE: the issue cites `mcp_server.rs:419-433` + `lib.rs:455-472` for the
read-only opens; on `97e81325` the grep matched the shared retrieval helper
— re-locate the exact open sites at implementation (§8).

**Design (issue's four required steps).**
1. Route every read tool's audit through a writable connection that refuses
   on failure (pattern: `log_curated_access_rw`). Do this BEFORE switching
   on refusal, or every bridge and `wiki_*` read will fail. Concretely: a
   dedicated short-lived writable connection (or a shared audit-writer
   handle) used ONLY for `agent_access` INSERTs, opened lazily per audit
   write so read-only serving connections stay read-only.
2. Cover the `wisdom_*` read tools (`wisdom_pending`,
   `wisdom_deposit_status`) with the same audit + refusal.
3. Make the sidecar's audit writes refuse on failure (drop the
   best-effort swallow).
4. Confirm bridge reads appear in the Timeline as `agent_access` (fn anchor
   `db/events.rs` event-mapping block — re-locate at implementation).

**Tests (issue's matrix).** Each read tool, on each surface (`--mcp`,
sidecar, bridge): writes exactly one row on success; writes none on error;
is refused when the audit write fails — with the refusal reason carried per
INTENT rule 14. Plus: read-only serving connection still cannot write
anything EXCEPT via the dedicated audit writer; bridge read with audit
write forced to fail → the read is refused, not silently served.

### 3.2 WI-B (#488 item 1) — undeny token bump + peer LWW contract

**Problem (controller-verified trace, `trace-receipt.md`).** The
concurrent-undeny LWW race is impossible TODAY (vacuously): the outbox is
push-only to an append-only Postgres event log
(`outbox/postgres.rs:52-66`, `ON CONFLICT (id) DO NOTHING` — no row state,
no `updated_at` comparison) and the only inbound row apply is OKF v0.3
bundle import, which is skip-if-exists in Merge mode
(`bundle_apply.rs:447-452`, merge-skip test pin `:1653`). But the race is
DETERMINISTIC under any future LWW apply: `undeny_fact_at` resurrects via
`UPDATE llm_wiki_entries SET deleted_at = NULL WHERE id = ?1` WITHOUT
bumping `updated_at` (`queue.rs:1100` on `97e81325`; the issue's cite
`1078-1081` has drifted), while switch-clear bumps its token to
`MAX(wall, stored+1)` (`tier_switch_clear.rs:165-172`). Both payloads start
from the same pre-state token, so the switch-clear token is strictly
fresher BY CONSTRUCTION — a future LWW apply would always re-tombstone the
resurrected row, even when the undeny ran later.

**Design (trace receipt's minimal proposal, owner-approved).**
1. Bump `updated_at` in the undeny resurrect with the same skew-safe
   per-row shape switch-clear uses (`MAX(wall, stored+1)` per restored
   row) — one statement change in `queue.rs`, plus the outbox payload is
   built AFTER the bump (verify the payload builder reads the row
   post-UPDATE so the fresh token rides the payload; if it reads a
   pre-state snapshot, reorder).
2. Document the peer LWW contract in the OKF v0.3 apply contract docs +
   the #451 spec §10 E3 open item (close it with a pointer): when a peer
   row apply is ever written, LWW compares payload `updated_at` and
   HONORS the carried `deleted_at` (switch-clear already transports it,
   `tier_switch_clear.rs:667-674`) so a fresher tombstone wins and a
   fresher resurrect wins — no re-tombstone of a later resurrect.
3. No sync-intake code is added in this lane (none exists to amend); the
   contract documentation is the deliverable, the token bump is the
   protection.

**Tests.** (a) undeny bumps `updated_at` to the skew-safe value per
restored row; (b) the undeny outbox payload carries the bumped token;
(c) simulation-level: apply the documented LWW rule to
(switch-clear-fresher, undeny-later) pairs → resurrect survives (this pins
the contract even though no apply path exists yet); (d) existing undeny
tests unchanged otherwise.

### 3.3 WI-C (#488 item 2) — user-facing repair path for corrupt tags rows

**Problem.** The #451 switch-clear command FAILS the whole tier's clear on
malformed `tags` JSON (intentional — a silent `tags: []` would wipe peer
tags tier-wide). A brain with one corrupt tags row cannot switch ontology
until the row is repaired by hand.

**Design.**
1. Detection: extend the existing scan/repair surface (fn anchors in
   `okf/repair_scan.rs` — INSIDE #491's diff territory; re-locate and
   re-verify post-merge, §8) with a `tags`-JSON parse check over
   `llm_wiki_entries.tags`, reporting path + entity id + the parse error.
2. Repair: a user-facing fix command (doctor/lint UX; exact command shape
   decided at implementation against the existing `ct` repair-command
   conventions) that, per corrupt row, offers: reset `tags` to `[]` (with
   a printed warning that peer tags on that row are lost — the same
   honesty the switch-clear refusal protects, made explicit and
   row-scoped instead of tier-wide), or abort. Dry-run prints without
   writing.
3. The switch-clear refusal stays EXACTLY as shipped — the repair path
   just gives operators a first-class way to clear the blocker.

**Tests.** (a) scan reports a corrupt tags row with path + error; (b)
repair dry-run prints, writes nothing; (c) repair applied → switch-clear
succeeds; (d) clean brain → scan reports nothing, repair refuses to run.

## 4. Gates

Full battery (post-#491, post-re-seed): `cargo check`, `--lib`
(`--features test-utils,mcp-server` for focused runs), `--tests`,
frontend suite (no frontend changes planned), CodeQL. WI-A's audit matrix
is the gate centerpiece. Serial Rust in the shared machine cache;
coordination card announcements; executable-prune after battery close.

## 5. Sequencing

1. PR #491 merges + closes out; build-hygiene re-seed lands (t_2c1d9357).
2. Re-verify §8 anchors, fold drift, open the PR from this branch, run the
   review ladder, ready + merge held for owner word.
3. #488 closes ONLY when WI-B and WI-C are both merged (owner pin).

## 6. Folded trace receipt — #488(1) concurrent-undeny LWW trace (2026-12-12)

Controller-verified read-only trace (subagent run, every decisive pin
re-checked against `97e81325` by the controller before folding; full call
chains lived in the removed `trace-receipt.md` and are re-derivable from
the pins below in one grep pass).

**Verdict: RACE IMPOSSIBLE (vacuously) — no peer apply with LWW exists in
this tree.**
- Outbox is push-only to an append-only Postgres event log:
  `outbox/postgres.rs:52-66`, `ON CONFLICT (id) DO NOTHING` — no row
  state, no `updated_at` comparison.
- The only inbound row apply is OKF v0.3 bundle import, skip-if-exists in
  Merge mode: `bundle_apply.rs:447-452` (merge-skip test pin `:1653`) — a
  bundle cannot re-tombstone a resurrected row.
- Repo-wide grep for last-writer/LWW hits only the spec comment itself
  (`tier_switch_clear.rs:661`).
- Ruled out as an apply path: `okf/write.rs:369-399` is a vault-file
  If-Match guard, not a row merge.

**Latent defect (makes the race deterministic under any future LWW):**
`undeny_fact_at` resurrects via `UPDATE llm_wiki_entries SET deleted_at =
NULL WHERE id = ?1` WITHOUT bumping `updated_at` (`queue.rs:1100` on
`97e81325`), while switch-clear bumps its token to `MAX(wall, stored+1)`
(`tier_switch_clear.rs:165-172`). Both payloads start from the same
pre-state token, so the switch-clear token is strictly fresher BY
CONSTRUCTION — a future LWW apply would always re-tombstone the
resurrected row, even when the undeny ran later.

**Minimal proposal (owner-approved, implemented by WI-B):**
1. Bump `updated_at` in `undeny_fact_at` with the same skew-safe per-row
   shape (`MAX(wall, stored+1)`); payload built after the bump.
2. When a peer apply is eventually written, LWW on payload `updated_at`
   honoring the carried `deleted_at` (switch-clear already transports it,
   `tier_switch_clear.rs:667-674`).

**#491 overlap flags (re-verify post-merge, §8):** `stated_ledger.rs`
(`:175`, undeny's `remove_denial` leg) and `okf/write.rs` are inside
#491's diff territory; `ontology_set.rs` is #491 territory but contains no
switch-clear code (the clear lives in `tier_switch_clear.rs`, which is
outside #491's list, as are `queue.rs`, `bundle_apply.rs`, `outbox/*`).

## 8. Re-verification checklist (implementation-time)

- [ ] `log_curated_access_rw` + best-effort block + §7 carve-out cites
      (WI-A) — `tool_dispatch.rs` is outside #491's diff but drifts with
      any main movement
- [ ] exact `SQLITE_OPEN_READ_ONLY` open sites for `--mcp`, sidecar,
      bridge (WI-A) — issue cited `mcp_server.rs:419-433`/`lib.rs:455-472`;
      on `97e81325` the grep matched the shared `retrieval/mod.rs` helper
- [ ] `db/events.rs` Timeline mapping (WI-A)
- [ ] `queue.rs` undeny UPDATE + payload builder read order (WI-B) —
      outside #491's diff
- [ ] `tier_switch_clear.rs` bump shape + `deleted_at` transport (WI-B) —
      outside #491's diff
- [ ] `okf/repair_scan.rs` scan surface (WI-C) — INSIDE #491's diff;
      expect drift, re-derive the anchor post-merge
- [ ] PR #451 spec §10 E3/E4 wording still resolves post-#491 (errata
      targets)

## 9. Errata (pre-draft)

- The #488(1) trace receipt is folded into §6 per the spec-folder
  convention; its cites were controller-verified on `97e81325` 2026-12-12
  (one line-number drift corrected in transit: the no-bump UPDATE is
  `queue.rs:1100`, the subagent's `1078-1081` was stale).
- WI-C's command shape is deliberately unpinned: the corrupt-row UX must
  match whatever `ct` repair conventions exist post-#491 (its lane
  renamed heal→reconcile); the spec pins behavior (detect, offer,
  row-scoped reset, dry-run), not the CLI spelling.
