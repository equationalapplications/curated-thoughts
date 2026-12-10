# Spec — commit-side decision contract, skipped-item identity, stale-area sweep (#423 + #424 + #365)

**Date:** 2026-12-10
**Status:** Reviewed (flipped from Draft 2026-12-10 after the four owner pins were folded; Tier-3 Opus plan review runs before implementation per the Nov 19 2026 directive)
**Branch:** lane/423-424-365-commit-contract
**Priority:** P2 — trustworthiness of the rejected-proposal test set (Step 5 bundle, board card t_c6b25270). One net-negative PR closes three open issues.
**Closes:** #423, #424, #365
**Cleanup:** per `AGENTS.md`, `plan.md` and `LEDGER.md` are transient scaffolding deleted in the same-PR cleanup commit; `investigation.md` (if any) stays in this folder.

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
3. `resolve_proposal_cmd` (`src-tauri/src/proposals_api.rs:42`) passes the desk frontend's decision list through unchanged.

The silent path therefore fires only on partial caller submits. Such submits are caller bugs; the lane fixes any it finds in this PR (owner directive, 2026-12-10).

## 3. Proposed change

### 3.1 Require a decision per live item (#423)

`resolve_proposal_with` must refuse the resolve when any live item has no submitted decision. Owner pin (2026-12-10): the completeness check runs **inside the `BEGIN IMMEDIATE` transaction** — immediately after `ImmediateTx::begin` and before any write — returning the missing-ID error without committing, rather than as an unguarded pre-transaction read, so a concurrent state change cannot slip between check and write. The error must list every missing item id. No row may change.

Caller-census re-verification (owner pin, 2026-12-10): the TypeScript desk caller of `resolve_proposal_cmd` is verified complete-set — `src/lib/tauri.ts` invokes `resolve_proposal_cmd` from exactly one site, fed by `buildDecisions` (`src/lib/reviewDecisions.ts`), which maps over EVERY `detail.items` entry with an `"accept"` default; filtered/partial UI views cannot send partial decision sets. Independently confirmed on `origin/main` by CT kanban 2 (board comment 2026-12-10 09:04: `approve_wiki_page`/`reject_wiki_page` in `proposals_api.rs` + `review_shim.rs` map over all items). No TypeScript change is required.

RED test: a two-item proposal resolved with one decision must fail, the error must name the missing item id, and both items must stay pending.

### 3.2 Record skipped-item identity; mark packs inspection-only (#424)

1. Schema: add a nullable `skipped_item_ids TEXT` column (JSON array) to `llm_wiki_events`. Migration home verified (owner pin, 2026-12-10): a **numbered migration, V36 post-V35**, following the V35 mirror pattern — body and stamp both gated on `stamped >= 22`, the stamp firing only when the fresh stamp equals the immediately preceding tail (35, re-read before the stamp), body idempotent via a `PRAGMA table_info` existence check. It does NOT go through the `okf_ddl.rs` schema-guard: the guard only verifies, and `llm_wiki_events`' base CREATE TABLE is the engine-mirrored `LLM_WIKI_PACKAGE_DDL`, which must not carry CT-local columns (engine `setupDatabase` parity, `package_ddl_matches_rust`). The `schema_guard.rs` `llm_wiki_events` TableExpectation gains `skipped_item_ids` with a dated CT-local comment (V27 `embed_scheme` / V30 `area` precedent). This keeps dogfood DB upgrades strictly monotonic.
2. Row shape (owner pin, 2026-12-10): `skipped_item_ids` records objects, not bare id strings — `[{"id": "<item id>", "reason": "unanchored" | "duplicate"}, ...]`. Rationale: `CommitContext` already distinguishes both classes internally, but the event row is the durable provenance surface for human inspection and for `harvest.rs`; a self-describing row lets both pair a flagged item to its skip class without re-deriving the class from commit-time context that no longer exists at harvest time.
3. `CommitContext` must carry the skipped item ids (unanchored class and duplicate class), not only counts. `write_resolution_event` must populate `skipped_item_ids`.
4. Harvest: a pack whose paired resolution event records a skip must be marked inspection-only. Item identity lets the harvest pair the flagged item to the recorded skip. Packs with no recorded skips keep current behavior. **Legacy fallback (owner pin, 2026-12-10):** pre-migration events with `skipped_item_ids IS NULL` that still carry non-zero legacy skip counts in the event summary text ("N duplicate fact(s) skipped" / "N unanchored fact(s) skipped") must ALSO be marked inspection-only — on historical rows, NULL must never read as "zero skips".

RED tests: (a) a resolve with one unanchored skip writes an event whose `skipped_item_ids` names that item with its reason; (b) the harvest marks the paired pack inspection-only and pairs the flagged item to the recorded skip id; (c) a legacy event row with `skipped_item_ids IS NULL` and a non-zero skip count in the summary marks its pack inspection-only.

### 3.3 Sweep stale areas at rename time (#365)

`areas_rename` must, inside its existing single transaction, rewrite the `area` value in every pending `curated_proposal_items` payload whose area matches a merge-group source name. Commit stays config-free (D10). Resolved proposals must not be touched.

Owner pins (2026-12-10):

- **Pending filter matches BOTH status levels**: the proposal must satisfy `curated_proposals.status = 'pending'` (joined) AND the item row must satisfy `curated_proposal_items.status = 'pending'` — both tables carry the same pending/accepted/rejected status vocabulary, and the sweep must not touch items of a proposal that is itself resolved, nor items already accepted/rejected inside a pending proposal.
- **Payload formatting preserved**: the sweep leaves every byte of the payload JSON untouched outside the matched top-level `area` key — same fields, same key order, same serialization. A RED round-trip test pins this (the repo's serde_json builds order-preserving via indexmap; the test verifies it live rather than trusting the feature graph — if a parse→mutate→serialize round trip ever fails byte-identity, the sweep falls back to a surgical string-level replacement anchored on the top-level `area` key).
- **Outbox replication intentionally omitted (1-line note):** `curated_proposals` rows are local-only — no outbox replication exists for proposal rows anywhere in the engine (the rename path's outbox push replicates `llm_wiki_entries` rows, not proposals), so the sweep needs and takes no outbox action.

RED test: a pending proposal plus a rename must leave the payload carrying the new name; a resolved proposal's payload must stay byte-identical.

## 4. Files touched

**Owner scope constraint (2026-12-10, msg 1580586576898166805):** this PR stays strictly inside the files below — hands off `librarian/`, ontology, and watcher files (the `#451 + #474` burn-down bundle went to CT kanban 2 in the same message).

- `src-tauri/src/db/commit.rs` — the 3.1 bail; skipped-id vectors on `CommitContext`; `write_resolution_event` population; RED tests.
- `src-tauri/src/db/connection.rs` — the V36 numbered migration (body + stamp; §3.2 pin).
- `src-tauri/src/db/schema_guard.rs` — the `llm_wiki_events` TableExpectation gains `skipped_item_ids` (§3.2 pin).
- `src-tauri/src/db/okf_ddl.rs` — no DDL change expected; touched only if the parity/guard verification requires it (§3.2 pin).
- `src-tauri/src/db/areas_rename.rs` — the payload sweep; RED tests.
- `src-tauri/src/proposals_api.rs` — no change expected (caller verified complete-set); touched only if the C1 sweep finds a partial-set path here.
- `tools/src/harvest.rs` — inspection-only marking + identity pairing + legacy fallback; RED tests.
- `specs/2026-12-10-issue-423-424-365-commit-side-contract/` — this folder.

## 5. Test plan (RED first)

Every change lands as RED test first, then the fix, run and read before the next change. The repo is not a cargo workspace; every command passes `--manifest-path`:

- `cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils`
- `cargo --manifest-path tools/Cargo.toml test --lib --features test-utils`

Ship gates (owner pin, 2026-12-10 — the `--lib`-only blind spot from #351 must not repeat):

- Integration targets: `cargo --manifest-path src-tauri/Cargo.toml test --tests --features test-utils -- --test-threads=1`, including the `mcp_write_integration` target, run through `heavy-build.owner` (integration targets are NOT covered by `--lib` or the CI lib gates).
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
