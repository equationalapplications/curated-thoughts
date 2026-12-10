# Spec — commit-side decision contract, skipped-item identity, stale-area sweep (#423 + #424 + #365)

**Date:** 2026-12-10
**Status:** Draft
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

`resolve_proposal_with` must bail before opening the transaction when any live item has no submitted decision. The error must list every missing item id. No row may change.

RED test: a two-item proposal resolved with one decision must fail, the error must name the missing item id, and both items must stay pending.

### 3.2 Record skipped-item identity; mark packs inspection-only (#424)

1. Schema: add a nullable `skipped_item_ids TEXT` column (JSON array) to `llm_wiki_events` via the repo's schema-guard migration pattern.
2. `CommitContext` must carry the skipped item ids (unanchored class and duplicate class), not only counts. `write_resolution_event` must populate `skipped_item_ids`.
3. Harvest: a pack whose paired resolution event records a skip must be marked inspection-only. Item identity lets the harvest pair the flagged item to the recorded skip. Packs with no recorded skips keep current behavior.

RED tests: (a) a resolve with one unanchored skip writes an event whose `skipped_item_ids` names that item; (b) the harvest marks the paired pack inspection-only and pairs the flagged item to the recorded skip id.

### 3.3 Sweep stale areas at rename time (#365)

`areas_rename` must, inside its existing single transaction, rewrite the `area` value in every pending `curated_proposal_items` payload whose area matches a merge-group source name. Commit stays config-free (D10). Resolved proposals must not be touched.

RED test: a pending proposal plus a rename must leave the payload carrying the new name; a resolved proposal's payload must stay byte-identical.

## 4. Files touched

- `src-tauri/src/db/commit.rs` — the 3.1 bail; skipped-id vectors on `CommitContext`; `write_resolution_event` population; RED tests.
- `src-tauri/src/db/okf_ddl.rs` (or the repo's schema-guard home) — the `llm_wiki_events.skipped_item_ids` column.
- `src-tauri/src/db/areas_rename.rs` — the payload sweep; RED tests.
- `tools/src/harvest.rs` — inspection-only marking + identity pairing; RED tests.
- `specs/2026-12-10-issue-423-424-365-commit-side-contract/` — this folder.

## 5. Test plan (RED first)

Every change lands as RED test first, then the fix, run and read before the next change. The repo is not a cargo workspace; every command passes `--manifest-path`:

- `cargo --manifest-path src-tauri/Cargo.toml test --lib --features test-utils`
- `cargo --manifest-path tools/Cargo.toml test --lib --features test-utils`

Ship gate: both suites green, `cargo fmt --check` clean on touched files, no NEW clippy findings.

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
