# Spec — commit-side decision contract, skipped-item identity, stale-area sweep (#423 + #424 + #365)

**Date:** 2026-12-10
**Status:** Reviewed (owner pins folded; Opus plan ladder converged r3 APPROVE WITH NITS; implementation C1–C6 + gates complete; Tier-1.5 code ladder running pre-ready)
**Branch:** lane/423-424-365-commit-contract
**Priority:** P2 — trustworthiness of the rejected-proposal test set (Step 5 bundle, board card t_c6b25270). One net-negative PR closes three open issues.
**Closes:** #423, #424, #365, #390 (owner ruling 2026-12-10, thread msg 1580783471960395777: #390 closes with this PR; items 4–6 remain parked, documented in the PR body's closing note — supersedes the r2-F2 Refs-not-Closes disposition retained in Errata below).
**Cleanup:** per `AGENTS.md` §Lifecycle (owner-approved 2026-12-08, #462): `plan.md` and `LEDGER.md` are **archived in-tree with the PR and NOT deleted pre-merge**; after merge, a follow-through commit on main (spec-folder status lines only) flips the status to `Implemented`, citing the merge commit. No cleanup PR.

**Inputs:** owner rulings below, `INTENT.md`, issues equationalapplications/curated-thoughts#423, #424, #365.

## Owner rulings this spec implements

- **#423 — Option 1** (Kurt, 2026-12-10, msg 1580562564931264593): refuse the resolve unless every proposal item has an explicit decision, returning the missing item ids; fix any frontend or tool caller that sends partial sets in this same PR.
- **#424 — owner-directed direction** (issue body, 2026-12-01): packs whose paired event records an unanchored or duplicate-class skip must be marked inspection-only, not promotable on count evidence alone; requires commit-side item identity.
- **#365 — D10** (owner ruling 2026-12-01, decision log `records/decision-logs/2026-12-01-ct-roadmap-pr426-owner-rulings.md`): sweep pending proposal payloads at rename time; commit stays config-free — Task-6 architecture preserved.

## Terms

- **Live item** — a `curated_proposal_items` row belonging to the proposal being resolved.
- **Skipped item** — an item whose commit outcome is an unanchored skip or a duplicate-class skip.
- **Inspection-only pack** — a reconciliation pack the harvest must not promote automatically; a human inspects it first.
- **Merge group** — the set of source area names an `areas rename` collapses onto the new name.

## 1. Problem

Three commit-side defects corrupt the record the rejected-proposal test set is built from. Each one converts "unknown" into a false definite.

### 1.1 Undecided items read as reviewer rejections (#423)

The `resolve_proposal_with` item loop (`src-tauri/src/db/commit.rs`, the `decisions_by_id.get(...)` else-arm) writes `status = 'rejected'` for every live item that has no submitted decision. A review that covers 5 of 6 items stores the 6th as "the reviewer rejected it". The label-harvest (`tools/src/harvest.rs`) labels rejected fact items as reviewer `leave_out` evidence. "Nobody decided" becomes "reviewer said no".

### 1.2 Skipped-item identity is lost (#424)

`write_resolution_event` (`src-tauri/src/db/commit.rs:3275`) records skip COUNTS only ("2 unanchored fact(s) skipped" in the summary text). Reconciliation pairs counts, not items. A pack can pass reconciliation on count equality while a specific accepted item is mislabeled. Issue #424 provenance: CodeRabbit post-ready review of #418, owner ruling recorded there.

### 1.3 Commit writes an area a later rename retired (#365)

Synthesis validates an area against the vocabulary snapshot taken when synthesis starts; the validated area rides the payload into the pending proposal (`src-tauri/src/librarian/synthesis.rs:1230`, "Deferred (gauntlet finding 9)" note). `ct wisdom areas rename` (`src-tauri/src/db/areas_rename.rs`) updates only `llm_wiki_entries` rows. Commit has no config and never re-checks the vocabulary (settled Task-6 architecture). A pending proposal can commit a retired area; scoped delivery then drops the fact, and a second rename of the old name refuses.

## 2. Verified caller census (no legitimate partial decision sets)

Read on disk at base `bde3618c`:

1. `auto_approve_proposal_with` (`src-tauri/src/librarian/synthesis.rs:1540-1546`) builds an accept-all decision over EVERY live item.
2. `load_accept_all_decisions` and `load_reject_decisions` (`src-tauri/src/db/proposals_review.rs:522` and `:551`) build complete sets over the proposal's live items.
3. `resolve_proposal_cmd` (`src-tauri/src/proposals_api.rs:42`) passes the desk frontend's decision list through unchanged; the desk's approve/reject wrappers (`approve_wiki_page`/`reject_wiki_page`, `proposals_api.rs`) and the legacy review shim (`review_shim.rs`) build complete decision sets over every live item (Opus r1 census re-check + CT kanban 2's origin/main verification).

The silent path therefore fires only on partial caller submits. Such submits are caller bugs; the lane fixes any it finds in this PR (owner directive, 2026-12-10).

## 3. Proposed change

### 3.1 Require a decision per live item (#423)

`resolve_proposal_with` must refuse the resolve when any live item has no submitted decision. Owner pin (2026-12-10): the completeness check runs **inside the `BEGIN IMMEDIATE` transaction** — immediately after `ImmediateTx::begin` and before any write — returning the missing-ID error without committing, rather than as an unguarded pre-transaction read, so a concurrent state change cannot slip between check and write. Opus r1 (M1) sharpens the pin: the check must re-read the live item ids (and the proposal status) **through the transaction** — comparing against the pre-tx `load_items` vector would still be a stale read. The error must list every missing item id. No row may change. (A race-window insert test — an item added between the pre-tx load and `begin` — is not drivable without a test hook; the in-tx re-read closes the window for the check itself, documented as accepted in the plan.)

Caller-census re-verification (owner pin, 2026-12-10): the TypeScript desk caller of `resolve_proposal_cmd` is verified complete-set — `src/lib/tauri.ts` invokes `resolve_proposal_cmd` from exactly one site, fed by `buildDecisions` (`src/lib/reviewDecisions.ts`), which maps over EVERY `detail.items` entry with an `"accept"` default; filtered/partial UI views cannot send partial decision sets. Independently confirmed on `origin/main` by CT kanban 2 (board comment 2026-12-10 09:04: `approve_wiki_page`/`reject_wiki_page` in `proposals_api.rs` + `review_shim.rs` map over all items). No TypeScript change is required.

RED test: a two-item proposal resolved with one decision must fail, the error must name the missing item id, and both items must stay pending.

### 3.2 Record skipped-item identity; mark packs inspection-only (#424)

1. Schema: add a nullable `skipped_item_ids TEXT` column (JSON array) to `llm_wiki_events`. Migration home verified (owner pin, 2026-12-10): a **numbered migration, V36 post-V35** in `connection.rs`. Owner-pin deviation, discovered in implementation and recorded here: the BODY follows the **V27/V30 additive-column precedent** (ungated, idempotent, pragma-guarded `ALTER TABLE ... ADD COLUMN` on every open, table-absent-safe), NOT the V35 mirror's V22-gated body — the schema guard demands the full column set on EVERY open, including V22-deferred rootless opens, so a gated body fails the guard on exactly those opens (verified live: the first V35-shape draft failed 1311 lib tests). The STAMP keeps the V35 tail predicate (fires only when the fresh stamp equals the preceding tail 35, re-read just before stamping). It does NOT go through the `okf_ddl.rs` schema-guard: the guard only verifies, and `llm_wiki_events`' base CREATE TABLE is the engine-mirrored `LLM_WIKI_PACKAGE_DDL`, which must not carry CT-local columns (engine `setupDatabase` parity, `package_ddl_matches_rust`). The `schema_guard.rs` `llm_wiki_events` TableExpectation gains `skipped_item_ids` with a dated CT-local comment (V27 `embed_scheme` / V30 `area` precedent). This keeps dogfood DB upgrades strictly monotonic.
2. Row shape (owner pin, 2026-12-10): `skipped_item_ids` records objects, not bare id strings — `[{"id": "<item id>", "reason": "unanchored" | "duplicate"}, ...]`. Rationale: `CommitContext` already distinguishes both classes internally, but the event row is the durable provenance surface for human inspection and for `harvest.rs`; a self-describing row lets both pair a flagged item to its skip class without re-deriving the class from commit-time context that no longer exists at harvest time.
3. `CommitContext` must carry the skipped item ids (unanchored class and duplicate class), not only counts. `write_resolution_event` must populate `skipped_item_ids`.
4. Harvest: a pack whose paired resolution event records a skip must be marked inspection-only. Item identity lets the harvest pair the flagged item to the recorded skip. Packs with no recorded skips keep current behavior. **Legacy fallback (owner pin, 2026-12-10):** pre-migration events with `skipped_item_ids IS NULL` that still carry non-zero legacy skip counts in the event summary text ("N duplicate fact(s) skipped" / "N unanchored fact(s) skipped") must ALSO be marked inspection-only — on historical rows, NULL must never read as "zero skips".

RED tests: (a) a resolve with one unanchored skip writes an event whose `skipped_item_ids` names that item with its reason; (b) the harvest marks the paired pack inspection-only and pairs the flagged item to the recorded skip id; (c) a legacy event row with `skipped_item_ids IS NULL` and a non-zero skip count in the summary marks its pack inspection-only — the legacy fallback parses the exact summary strings `write_resolution_event` writes (`"N duplicate fact(s) skipped"`, `"N unanchored fact(s) skipped"`, commit.rs ~:3298-3308), pinned by test against the live format (Opus r1 m3). C2 also updates the existing "V35 is the stamp tail" assertions (connection.rs tests: the stamp-tail asserts and the ladder-text asserts) to name V36 as the new tail (Opus r1 m2).

### 3.3 Sweep stale areas at rename time (#365)

`areas_rename` must, inside its existing single transaction, rewrite the `area` value in every pending `curated_proposal_items` payload whose area matches a merge-group source name. Commit stays config-free (D10). Resolved proposals must not be touched.

Owner pins (2026-12-10):

- **Pending filter matches BOTH status levels**: the proposal must satisfy `curated_proposals.status = 'pending'` (joined) AND the item row must satisfy `curated_proposal_items.status = 'pending'` — both tables carry the same pending/accepted/rejected status vocabulary, and the sweep must not touch items of a proposal that is itself resolved, nor items already accepted/rejected inside a pending proposal.
- **Payload formatting preserved**: the sweep leaves every byte of the payload JSON untouched outside the matched top-level `area` key — same fields, same key order, same serialization. **Primary implementation (Opus r1 M2): a surgical string-level replacement anchored on the top-level `area` key** — `serde_json::Map` ordering is feature-graph-dependent (`evidence_repair.rs` documents `preserve_order` as inactive for this crate's runtime graph, while the lockfile shows an indexmap dependency via feature unification; resolver-2 feature graphs can differ between test and production builds), so a parse→mutate→serialize round trip cannot be trusted to preserve byte order in every build. A RED byte-identity test still pins the guarantee; the parse-mutate-serialize shape is retired.
- **Outbox replication intentionally omitted (1-line note):** `curated_proposals` rows are local-only — no outbox replication exists for proposal rows anywhere in the engine (the rename path's outbox push replicates `llm_wiki_entries` rows, not proposals), so the sweep needs and takes no outbox action.

RED test: a pending proposal plus a rename must leave the payload carrying the new name; a resolved proposal's payload must stay byte-identical; a dry run (`execute=false`) must not touch any payload while still reporting the affected set (Opus r1 m4 — `areas_rename.rs` captures the affected set on both paths).

### 3.4 #390 fold — commit.rs residual minors (owner-directed, msg 1580588219458912409)

Kurt directed folding issue #390's items 1–3 into this PR after a read-only check confirmed they are mechanical (<40 LOC total, clear invariants, all inside `commit.rs`); ~~items 4–6 stay parked on #390, which stays OPEN (no `Closes #390` — see header; Opus r2 finding 2; Kurt's "closes #390" template in msg 1580588219458912409 is corrected here since the fold deliberately covers only items 1–3).~~ **SUPERSEDED 2026-12-10 (owner remote-write directive, thread msg 1580783471960395777): #390 CLOSES with this PR (see header); items 4–6 remain parked, documented in the PR body's closing note.** Verified against `origin/main` 2026-12-10:

1. **Stale doc comment (item 2):** commit.rs:394 still cites removed `CommitContext::strict_edge_types`; the field is `edge_endpoint_strict` (~:2903). One-line comment fix. (Kanban 2's audit said "looks fixed on main" — re-verified: only partially fixed.)
2. **Fail-open opt-out lookup (item 3, the one surviving site):** the edge-gate opt-out lookup arm (commit.rs ~:3008) logs "continuing with the edge ladder (fail-safe)" on a DB fault — a fault reads as no-optout, the R2.3.2a contradiction. Propagate the error instead (same posture `endpoint_fact_source_paths` already has — every lookup there uses `?`). The issue's other named functions (`single_hop_redirect`, `endpoint_has_optout`, `merge_precondition`) no longer exist on main; the fail-open class is otherwise gone.
3. **Test-strength gap (item 1):** `strict_source_folder_gates_edge_via_tier_fact_vocabulary` (commit.rs ~:10540) seeds a `tier_fact` row, so the rung-2/3 folder-prefix walk is undiscriminated. Tighten: drop the `tier_fact` seed, keep only the strict `ops/` folder prefix; current code must stay green (pre-r2.3.0 code would go red).

The propagation change (#390 item 3) alters behavior only on a DB fault (fail-open → error). Per `CONTRIBUTING.md` §Standing exceptions (:68-73, part of INTENT by reference): a single-PR waiver lives in **this spec's Errata and the PR body** — see the Errata entry recording it; a fault-injection RED test is not practical against a live schema without a fault hook, and the posture change is covered by the tightened gate test (item 3) keeping the path green plus review.

## 4. Files touched

**Owner scope constraint (2026-12-10, msg 1580586576898166805):** this PR stays strictly inside the files below — hands off `librarian/`, ontology, and watcher files (the `#451 + #474` burn-down bundle went to CT kanban 2 in the same message).

- `src-tauri/src/db/commit.rs` — the 3.1 bail; skipped-id vectors on `CommitContext`; `write_resolution_event` population; RED tests.
- `src-tauri/src/db/connection.rs` — the V36 numbered migration (body + stamp; §3.2 pin).
- `src-tauri/src/db/schema_guard.rs` — the `llm_wiki_events` TableExpectation gains `skipped_item_ids` (§3.2 pin).
- `src-tauri/src/db/okf_ddl.rs` — no DDL change expected; touched only if the parity/guard verification requires it (§3.2 pin).
- `src-tauri/src/db/areas_rename.rs` — the payload sweep; RED tests.
- `src-tauri/src/proposals_api.rs` — no change expected (caller verified complete-set); touched only if the C1 sweep finds a partial-set path here.
- `tools/src/harvest.rs` — inspection-only marking + identity pairing + legacy fallback; RED tests.
- `docs/ROADMAP.md` — done marks + stale-Gate corrections, written in this PR's pre-merge commits per the ROADMAP done-mark rules (~:40-49): Step 5 gains `#422 — Done — merged 2026-12-03, PR #435` (shipped without a mark) and this PR's marks for #423/#424, and its stale Gate text ("the owner picks how decisions are recorded for #423", ROADMAP ~:238) is corrected to the recorded Option 1 ruling; Step 6 gains a dated per-issue line for #365 (this PR absorbs its part; #380 stays open, Promise stays PLANNED) (Opus r2 finding 1; AGENTS.md requires these in the completing PR — Opus r1 B1).
- `specs/2026-12-10-issue-423-424-365-commit-side-contract/` — this folder.

## 5. Test plan (RED first)

Every change lands as RED test first, then the fix, run and read before the next change. Cargo runs go through `heavy-build.owner` with an absolute `CARGO_TARGET_DIR` export and the ≥30G `df` pre-flight (AGENTS.md requirement; Opus r1 B2):

- `cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils`
- `cargo test --manifest-path tools/Cargo.toml --lib` (the repo **IS** a cargo workspace — root `Cargo.toml` members `[src-tauri, tools]`; corrected from the r1-draft claim — and `tools/Cargo.toml` defines no `test-utils` feature, so the feature flag was an error: Opus r1 B2)

Ship gates (owner pin, 2026-12-10 — the `--lib`-only blind spot from #351 must not repeat):

- Integration targets: `cargo test --manifest-path src-tauri/Cargo.toml --tests --features test-utils -- --test-threads=1`, including the `mcp_write_integration` target, run through `heavy-build.owner` (integration targets are NOT covered by `--lib` or the CI lib gates).
- `vitest` is NOT required: no TypeScript caller changes (the desk caller is verified complete-set, §3.1).
- Both lib suites green, `cargo fmt --check` clean on touched files, no NEW clippy findings.

## 6. Rejected alternatives

- **Option 2, "not decided" item status** (Kurt rejected 2026-12-10): a new status ripples through every status-filtered query — harvest filters, proposal-detail views, the legacy review shim — and #424 then tracks two kinds of non-acceptance. Option 1 is smaller and honest.
- **Option 3, hybrid desk-vs-tool rules** (Kurt rejected 2026-12-10): two rules for one concept.
- **Revalidate at acceptance** (commit gains config access): rejected by D10 — it breaks the settled Task-6 architecture.
- **Count-only reconciliation retained**: rejected by the owner direction recorded in #424 — count equality cannot prove the flagged item is the skipped item.

## 7. Non-goals

- #474 (typed-ingest refusal honest ledger state) stays OPEN: it lives in the synthesis ingest kick-state path, not `commit.rs`; owner ruling OQ-4 part 2 (2026-12-09) holds it as a distinct concern. NOT folded.
- No new GitHub issues from this lane (owner burn-down directive, 2026-12-10). Findings go to `LEDGER.md` working notes; out-of-scope observations go to `ROADMAP.md` notes.

## Errata

(recorded during review; the spec is the durable home for measurement results)

- 2026-12-10: §3.1 originally placed the completeness check "before opening the transaction"; the owner pin moved it inside `BEGIN IMMEDIATE` (check after tx open, before any write, error without committing) so a concurrent state change cannot slip between check and write. §4 originally named `okf_ddl.rs` as the migration home; the pin's verification moved the column to a numbered V36 migration in `connection.rs` (V35 mirror pattern) plus a `schema_guard.rs` expectation update.
- 2026-12-10 (Opus plan review r1 — REQUEST CHANGES, 2 BLOCKER / 3 MAJOR / 5 minor, $0.72 / 18 turns / $3.00 cap, verdict archived at `review/opus-plan-r1.json`): B1 — the header's Cleanup line and plan C5 followed the generic 2026-11-14 Step-8 board rule; the CT repo's own lifecycle (AGENTS.md §Lifecycle, owner-approved 2026-12-08 via #462, msg 1580332408295657663) supersedes it: plan/LEDGER archived in-tree, post-merge follow-through status flip on main, dated ROADMAP done mark pre-merge. B2 — the "repo is not a cargo workspace" claim was false (root manifest declares `[workspace]`), and `tools` has no `test-utils` feature; §5 commands corrected. M1 — the §3.1 check must re-read items through the tx. M2 — the §3.3 sweep's primary implementation is the surgical top-level-`area` replacement (serde_json Map ordering is feature-graph-dependent; `evidence_repair.rs` documents preserve_order inactive). M3 — C1 runs both lib suites and migrates implicit-reject tests. m1–m4 folded into §2/§3.2/§3.3. Owner-directed #390 fold added as §3.4.
- 2026-12-10 (Opus plan review r2 delta — REQUEST CHANGES, 2 MAJOR / 1 minor, **$0.43 / 9 turns / $2.00 cap**, verdict archived at `review/opus-plan-r2.json`; all nine r1 findings verified FIXED): F1 — C6's ROADMAP coverage was incomplete: #365 belongs to Step 6 (Absorbs #380+#365, ROADMAP ~:250-259), not Step 5; C6 now adds the Step 6 per-issue done line for #365 (#380 open) and completes Step 5 (adds the missing `#422 — Done — merged 2026-12-03, PR #435` mark, merge verified live) and corrects the stale Step 5 Gate text (~:238). F2 — `Closes #390` would auto-close the issue and orphan parked items 4–6 under the no-new-issues rule; header corrected to `Refs #390 (items 1–3)`, #390 stays OPEN (deviation from the owner's template wording recorded here). F3 — C5 added to the src-tauri lib-suite line with the spec §3.4 waiver pointer.
- 2026-12-10 (Opus plan review r3 delta — **APPROVE WITH NITS**, 2 nits, **$0.39 / 6 turns / $2.00 cap**, verdict archived at `review/opus-plan-r3.json`; cycle CONVERGED, spend $1.54 of $8.00): **Standing-PR waiver (RED-first, C5/#390 item 3):** the fail-open → propagate change at the opt-out lookup arm (commit.rs ~:3008) lands without a RED test — no practical fault-injection test exists against a live schema without a fault hook; coverage is the tightened gate test (§3.4 item 3) keeping the path green plus review. Recorded here per CONTRIBUTING §Standing exceptions (:68-73) and restated in the PR body. **Mark-format nit:** ROADMAP done marks follow the `Done — merged YYYY-MM-DD, PR #N, spec <link>` shape (ROADMAP ~:41) — the #422 mark gains its spec link, and the #423/#424/#365 marks use this PR's number with the expected merge date.
- 2026-12-10 (implementation, C2): **V36 body-shape deviation from the owner pin's "V35 mirror pattern" wording** — the first draft gated the body on `stamped >= 22` (V35 mirror) and failed 1311 lib tests: on V22-deferred rootless opens the body skips, the fresh DDL lacks the column, and the schema guard panics (`llm_wiki_events` missing columns ["skipped_item_ids"]). The body now follows the V27/V30 additive-column precedent (ungated, idempotent, pragma-guarded ALTER on every open); the stamp keeps the V35 tail predicate. Recorded in spec §3.2 + plan C2.
- 2026-12-10 (owner remote-write directive, thread msg 1580783471960395777): **#390 CLOSES with this PR.** Items 4–6 remain parked and are documented in the PR body's closing note; this supersedes the r2-F2 Refs-not-Closes disposition above (retained as history). ROADMAP Step 5 mark text updated to match.
- 2026-12-10 (Tier-1.5 code ladder r1 — REQUEST CHANGES, 1 MAJOR / 3 MINOR, **$0.035 / 27 turns**, verdict archived at `~/.local/state/fable-review/pr489/t15-r1-haiku-high.json`): **MAJOR REAL** — §3.2 item 4 / RED test (b) required the harvest to pair the flagged item to the recorded skip, but `Reconciliation::event_skipped_ids` was populated and never consumed; the pairing test only substring-matched the raw event JSON. Fixed: `Reconciliation::pair_flagged_items` + `PairedSkip` (identity pairing keyed on item id, flag-consistency filter spanning `system_unanchored`/`system_unanchored_unverifiable` for the unanchored class); RED-verified (stub-empty → RED → GREEN). **MINOR 1 REAL** — §3.3 sweep's non-compact-payload path silently `continue`d, leaving the stale area (a hand-edited or future non-compact row); now fail-closed `bail!` + `rename_refuses_non_compact_pending_payload` test (behavior beyond §3.3's original text: a non-compact pending payload refuses the rename). **MINOR 2 REAL (coverage gap)** — the duplicate skip-identity path had no test; `resolve_proposal_records_duplicate_skip_identity_on_the_event` added and passed immediately (the C2 writer already recorded both classes). **MINOR 3 FP-by-repo-rule** — pre-merge done marks recording the expected merge day are sanctioned by ROADMAP's own done-mark rule (~:45-47, "a line whose date turned out wrong is corrected in the next pull request that works on this file"); "Promise: PLANNED" is §4-sanctioned (#380 stays open).
- 2026-12-11 (Tier-1.5 code ladder r3 — REQUEST CHANGES, 1 MAJOR / 1 MINOR, **$0.1853 / 26 turns / $1.00 cap**, haiku max over the full branch incl. the r2 folds, verdict archived at `~/.local/state/fable-review/pr489/t15-r3-haiku-max.json`): **MINOR REAL (folded)** — two comments misstated NULL `skipped_item_ids` semantics: `write_resolution_event` stores NULL for a post-V36 event with NO skips too (`commit.rs`, `if skipped.is_empty() { None }`), so NULL means "no identity recorded" (legacy OR clean post-V36), not "legacy pre-migration"; the NULL row is inspection-only only via non-zero summary counts. Both comments (the `event_skips_recorded`/`event_skipped_ids` docs and the `reconcile()` pairing arm) reworded; `has_recorded_skip` doc already read correctly. **MAJOR — OPEN OWNER RULING (not auto-folded)** — pending `new_entity` proposals carry NULL `entity_id` (the entity is minted only at commit, `create_entity_if_needed`), so the merge-group-scoped sweep (`p.entity_id IN (repo_group)`, the r2 BLOCKER fix) never matches them; a pending `new_entity` payload carrying a since-renamed area would write the stale name at approval — the #365 symptom for the `new_entity` kind. The rung itself ruled this "needs an owner ruling, not a guess": (a) sweep NULL-entity `new_entity` payloads too, stating the accepted cross-hub risk (a `new_entity` proposal is not tied to any hub until approval), or (b) keep the merge-group scope, record the gap here, and narrow the ROADMAP #365 done-mark to update-proposals only. Recorded as the one open owner question in the merge ask; either way a NULL-entity pin test follows the ruling. **Checked-clean by the same rung:** the sweep's byte-replacement safety, the in-transaction completeness check, skip-identity writer coverage, V36 migration shape, the harvest gate fixture path, and the zero-entries sweep-only path semantics (entry UPDATE + outbox skipped, audit row written).
- 2026-12-11 (Tier-1.5 code ladder r2 — REQUEST CHANGES, 1 BLOCKER / 1 MAJOR / 2 MINOR, **$0.4867 / 26 turns / $1.50 cap**, sonnet xhigh over the full branch base `bde3618c`→`cfcc40a6`, verdict archived at `~/.local/state/fable-review/pr489/t15-r2-sonnet-xhigh.json`): **BLOCKER REAL** — §3.3 sweep not entity-scoped: `sweep_pending_proposal_areas` filtered only on the dual pending status, so an out-of-group entity's pending payload sharing the area name would be silently rewritten (cross-hub corruption; the r1 tests only seeded `ent-hub`, so nothing caught it). Fixed: the sweep and its read-only match counter `count_sweepable_pending_payloads` take `repo_group` and add `AND p.entity_id IN (...)`; RED test `rename_sweep_leaves_out_of_group_pending_payloads_untouched` (seeds `ent-other` outside the survivor's redirect cluster, asserts byte-identity). **MAJOR REAL** — harvest selects `skipped_item_ids` but `REQUIRED_COLUMNS` lacked `("llm_wiki_events", "skipped_item_ids")`: a pre-migration brain passed the gate then died partway with a raw `no such column` instead of the "open the app once to migrate" message. Fixed: gate entry added + `harvest_schema_gate_names_missing_events_skipped_item_ids` (drop-column-with-dependents pattern mirrors the `chunks.content_hash` test). **MINOR REAL** — the zero-rows refusal counted only `llm_wiki_entries`, so an area used ONLY by pending proposal payloads could never rename (the #365 symptom returns at approval time, after the areas file already renamed). Fixed: the refusal fires only when NEITHER committed entries NOR sweepable pending payloads match; with zero entries the entry leg (bump/UPDATE/outbox) is skipped and the sweep + audit row still commit; RED test `rename_sweeps_pending_only_area_without_committed_entries`; `zero_matching_rows_refuses` unchanged-green (message byte-stable). **MINOR REAL** — two r1-fold doc comments attached to the wrong items (the resolution-event reconciliation comment documented `SkippedItemRef`; the "first failed promotion condition" doc sat on `RECORDED_SKIP_INSPECTION_ONLY`); comments re-anchored (split/restore; the const gains its own one-liner).
