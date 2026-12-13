# Spec — reconcile quote-resolution: global hash probes kept + doc-set quote fallback (#410 + #480)

**Date:** 2026-12-11
**Status:** Implemented (2026-12-13 — merge commit a6ec6240, PR #491, closes #410 + #480; full gate battery green, Tier-4 cycle converged APPROVE-with-nits, receipts in reviews/ledger.md)
**Branch:** lane/410-reconcile-quote-resolution
**Priority:** P1 — the reconcile sweep re-arms a mass soft-delete on every tick; hash-first anchors die under re-chunk churn while the quoted text survives. One PR closes two open issues.
**Closes:** #410, #480 (owner ruling 2026-12-11: fold #480 into this spec; this PR closes both).
**Cleanup:** `plan.md` and `LEDGER.md` are transient: the ready-time cleanup commit removes them BEFORE merge and folds durable receipts into this spec's §Errata; receipts archive under `specs/<name>/reviews/` (with a `ledger.md`) on main post-merge. A separate post-merge status update on main flips this status line to `Implemented`, citing the merge commit. No cleanup PR.
**References (parked / hands-off):** #341 stays parked (owner ruling 2026-12-11). Step-3 surfaces #420, #367, #297, #296, #465 are hands-off for this lane. Zero-new-issues freeze: spec discoveries go to Errata, never new tickets.

**Inputs:** owner rulings below, issue equationalapplications/curated-thoughts#410 (engine handoff from expo-llm-wiki#486/#500), issue #480, Step-0 dry-run 2026-12-11 (§Errata).

## Owner rulings this spec implements

- **D6 (verbatim):** "the heal → reconcile rename lands as the first commit of the step's first pull request (D6) — covering the Librarian job's names everywhere they appear: docs, user-facing messages, spec text, and the app UI (including the Heal Database button and the database heal pass, named in CONTRIBUTING.md §Mechanics by rule)."
- **D14 (verbatim):** "the Librarian database sweep moves to its reconcile-facing command (`ct reconcile`), with `ct heal` kept as a non-breaking deprecated alias pointing at it; the ontology repair section splits onto its own explicitly named subcommand; ... persisted DB/event identifiers (such as the healed event kind in the events table) are historical storage schema — stored event strings are not migrated or renamed."
- **Rename status:** commit `0151a5d2` IS the D6/D14 rename and is ALREADY LANDED as this PR's commit 1 (`db/heal.rs` → `db/reconcile.rs`, `db/heal_ontology.rs` → `db/ontology_repair.rs`, `heal_invalid_sources*` → `reconcile_*`, `ontology_heal_pass` → `ontology_repair_pass`, `HealScheduler` → `ReconcileScheduler`, `ct reconcile` real command, `ct ontology-repair` split, `ct heal` deprecated alias, UI "Reconcile Database", wire key `reconciling`). This spec documents it as landed, cites the commit, and does not re-spec it.
- **Fold ruling (owner, 2026-12-11):** #480 folds into this spec; the PR closes #410 AND #480. #480's D8 guard question is an explicit decision line at the spec gate (§8). The owner decides it; this spec does not pre-decide it.
- **Fix shape (b), owner-approved Q1 2026-11-28:** no schema change, no engine change. See §3.

## Terms

- **Live chunk** — a `chunks` row whose `content_hash` matches an evidence item's hash (after this spec: live anywhere under the global probe, or resolved by quote in the entry's own document set).
- **Verdict projection** — the reconcile sweep's per-entry decision that soft-deletes an entry whose source reference is "demonstrably" ungrounded.
- **Quote resolution** — resolving an evidence item's minted `quote` against the live chunk set of the entry's own document set (§3.2) via the `match_quote_prefix` tiers.
- **Tier 1 / tier 2** — the existing match tiers, run over the entry's own document set (§3.2): tier 1 = the full normalized quote in exactly one chunk of that set; tier 2 = a ≥60-char normalized prefix match, narrowed by suffix.
- **Straddle rescue** — a tier-2 match whose quote spans a chunk seam; the prefix chunk holds the anchor.

## 1. Problem

### 1.1 Hash-first anchors die under re-chunk churn (#410)

The chunk hash is position-bound. `compute_chunk_hash` (`src-tauri/src/db/chunk_hash.rs:18-29`) hashes `sha256(text || doc_path || position_le)`, keeps the first 16 bytes (32 hex chars). Any re-chunk that changes byte boundaries or positions mints new hashes and wipes the old ones (`delete_document_chunks`, `src-tauri/src/db/queries.rs:50-52`). The verdict projection then reads a hash-first, quote-blind, unscoped probe:

- The projection walks live `librarian_inferred` entries (`src-tauri/src/db/reconcile.rs:48-50`, `:75` `WHERE e.deleted_at IS NULL`) and calls `source_ref_is_still_grounded` at `reconcile.rs:97` and `:142`.
- `source_ref_is_still_grounded` (`src-tauri/src/db/commit.rs:799`) reaches `evidence_has_live_chunk` (`commit.rs:713`, called at `commit.rs:863`).
- `evidence_has_live_chunk` probes `SELECT 1 FROM chunks WHERE content_hash = ?1 LIMIT 1` (`commit.rs:728`) — a GLOBAL probe over `idx_chunks_content_hash` (`src-tauri/src/db/schema.rs:561`). The path term inside the hash is the only doc scoping today. The re-anchor path repeats the same global probe (`SELECT EXISTS(SELECT 1 FROM chunks WHERE content_hash = ?1)`, `src-tauri/src/db/evidence_reanchor.rs:303`; a second site at `:593`).

Result: every reconcile sweep soft-deletes entries whose quoted text still survives in the same document under a new chunk hash. The wipe+renumber churn re-arms this on every tick. The soft-delete stamp uses the seconds-vs-ms `deleted_at` convention guarded by `SEC_VS_MS_THRESHOLD` (`src-tauri/src/db/schema.rs:9`, migration at `schema.rs:216-235`) — that convention is unchanged by this spec.

### 1.2 The fix machinery already exists, unwired

CT owns the resolution machinery in the re-anchor path; the verdict path does not use it:

- `normalize_for_match` (`evidence_reanchor.rs:740`) — alphanumeric-only, whitespace runs collapse to one space.
- `ChunkIndex` + `load_chunk_index` (`evidence_reanchor.rs:780`, `:793`) — the per-run chunk snapshot the matcher searches.
- `match_quote_prefix` (`evidence_reanchor.rs:861`) — tier 1 = full quote in exactly one chunk; tier 2 = ≥60-char normalized prefix with suffix narrowing.
- `drift_checked` (`evidence_reanchor.rs:942`) — a single match recomputes the hash and rewrites `chunk_id`/`content_hash`/lines; ambiguous or drifted outcomes go to adjudication, never a silent rescue.

### 1.3 The quote survives the wipe (#410)

Evidence items store the minted quote as the whole old chunk text: `quote: chunk.text.clone()` inside `resolve_evidence` (`src-tauri/src/librarian/synthesis.rs:1038`). The quote lives in `librarian_evidence.evidence_json`, so it survives the chunk wipe. This is the resolution key.

### 1.4 The rechunk path can re-enter synthesis (#480)

`requeue_unembedded_docs` (`src-tauri/src/pipeline/mod.rs:1357`) selects `status = 'indexed' AND embed_key IS NULL` documents (`pipeline/mod.rs:1368-1372`) and sends `PipelineJob::rechunk` (`pipeline/mod.rs:1384`). The rechunk Ok arm reaches `generate_summary` (`pipeline/mod.rs:342`). An `indexed` document with NULL `embed_key` can therefore re-enter synthesis autonomously — including re-paying an LLM call for a document whose deposit previously landed `failed`. This contradicts the synthesis-ledger-honesty census line ("the heal tick queues indexed documents for embedding only; it never reaches generate_summary"), corrected as Errata (17) of that spec. The guard question is §8 decision line (b); no code change is pre-decided here.

## 2. Verified cite census (read at HEAD `0151a5d2`)

All cites below were re-verified on this checkout after the rename (pre-rename cites in the issues are stale: `heal.rs`/`heal_ontology.rs` are now `reconcile.rs`/`ontology_repair.rs`, symbols carry the `reconcile_`/`ontology_repair_` names):

| Site | Current cite |
|---|---|
| Verdict projection predicate + walk | `src-tauri/src/db/reconcile.rs:48-50`, `:75` |
| Verdict → grounded calls | `reconcile.rs:97`, `:142` |
| Shared consumer | `src-tauri/src/db/commit.rs:799` (`source_ref_is_still_grounded`) |
| Liveness probe | `commit.rs:713` (`evidence_has_live_chunk`), called `:863`; callers `:2018`, `:2544` |
| Global hash probe (root cause) | `commit.rs:728` |
| Re-anchor EXISTS probes | `evidence_reanchor.rs:303` (hash), `:312` (chunk id), `:593` (second hash site) |
| Match machinery | `evidence_reanchor.rs:740` (`normalize_for_match`), `:780`/`:793` (`ChunkIndex`/`load_chunk_index`), `:861` (`match_quote_prefix`), `:942` (`drift_checked`) |
| Hash mint | `src-tauri/src/db/chunk_hash.rs:18-29` (`compute_chunk_hash`) |
| Wipe | `src-tauri/src/db/queries.rs:50-52` (`delete_document_chunks`) |
| Quote mint | `src-tauri/src/librarian/synthesis.rs:1038` |
| Schema constraints | `src-tauri/src/db/schema.rs:163-166` (`idx_chunks_doc_hash` UNIQUE `(doc_id, content_hash)` partial on `content_hash != ''`), `:561` (`idx_chunks_content_hash` global) |
| `deleted_at` unit convention | `schema.rs:9` (`SEC_VS_MS_THRESHOLD`), `:216-235` (V12 migration) |
| GUI reconcile pass | `src-tauri/src/lib.rs:2766` (`reconcile_lost_librarian_inferred`), `lib.rs:693` (CLI wrapper) |
| CLI surface | `tools/src/bin/ct.rs:96-131` (`Cmd::Reconcile`), `:135` (`Cmd::OntologyRepair`), `:152-153` (`ReconcileAlias`, name `heal`), `:305` (`OntologyCmd{Set}`), `:248` (`WikiCmd`) |
| #480 path | `pipeline/mod.rs:1357` (`requeue_unembedded_docs`), `:1368-1372` (NULL-`embed_key` select), `:1384` (`PipelineJob::rechunk`), `:342` (`generate_summary` Ok arm) |

## 3. Proposed change (fix shape (b) — no schema change)

### 3.1 Hash probes stay global (owner ruling 2026-12-12, superseding the Reviewed rev)

`evidence_has_live_chunk` keeps today's global `content_hash` probe (`SELECT 1 FROM chunks WHERE content_hash = ?1`), and the re-anchor EXISTS probes (`evidence_reanchor.rs:303`, `:593`) keep today's global shape. Superseding ruling (owner, 2026-12-12, option 1 of the doc-scope question): the chunk hash already binds the document path — `sha256(text || doc_path || position_le64)` (`chunk_hash.rs:16-26`) — and `documents.path` is UNIQUE (`schema.rs:33`), so two LIVE documents can never share a hash; the Tier-3 plan review (MAJOR-1, controller-verified 2026-12-12) showed the doc-scoped probe protects nothing and can newly doom entries when a document's `doc_id` changes (watcher Remove → `delete_document`, `queue.rs:128-133`; sources cascade, `okf_ddl.rs:273`). The reverse Step-0 count (read-only scratch copy, 2026-12-12) measured **0 reverse-doomed entries** on the live corpus either way; the global probe carries no doc-id-churn risk and less code. `idx_chunks_doc_hash` (`schema.rs:163-166`) is not consumed by this fix.

### 3.2 Quote-resolution fallback in `evidence_has_live_chunk`

When no evidence item's `content_hash` is live under the global probe, `evidence_has_live_chunk` must attempt quote resolution before returning false. The quote search space is the entry's own document SET, derived through `librarian_evidence.proposal_id` → `curated_proposal_sources.doc_id` (a set: one `trigger` row plus zero or more `evidence` rows, `okf_ddl.rs:271-276`). An entry with no `proposal_id`, or whose proposal has no `curated_proposal_sources` rows, runs no fallback: it keeps today's global-probe-only behavior (adds no new soft-delete).

1. Extract the shared matcher (`normalize_for_match`, `ChunkIndex`/`load_chunk_index`, `match_quote_prefix`, `drift_checked`) so the verdict path and the re-anchor path cannot drift.
2. Tier 1: the full normalized quote appears in exactly one chunk of the entry's document set.
3. Tier 2: a ≥60-char normalized prefix appears in one chunk of the entry's document set, narrowed by suffix.
4. An entry with a resolving quote is GROUNDED, not soft-deleted.
5. Adjudication holds keep blocking exactly as today; ambiguous or drifted matches never silently rescue.

### 3.3 Re-anchor policy

- Tier 1 → the containing chunk's own span (today's behavior).
- Tier 2 straddle → the prefix chunk, flagged as a straddle rescue in the report.
- Q5 default (owner-approved 2026-11-28): a verbatim quote anywhere in the same document counts as live; the re-anchor points at the surviving copy. Position-neighborhood scoping is deferred.

### 3.4 Scope rationale (corrected 2026-12-12)

The global hash probe is safe by construction: the hash binds the document path (`chunk_hash.rs:16-26`) and `documents.path` is UNIQUE (`schema.rs:33`), so a hash can never survive in a different live document — the Reviewed rev's "a different document that re-chunked to the same bytes" scenario cannot occur (Tier-3 review MAJOR-1, verified 2026-12-12). Quote resolution alone confines the rescue to the entry's own document set; the probe needs no confinement. The superseded rationale is recorded in the Errata.

## 4. Files touched

- `src-tauri/src/db/commit.rs` — global probe kept unchanged; quote-resolution fallback with a doc-set-scoped search; shared matcher extraction; RED tests.
- `src-tauri/src/db/evidence_reanchor.rs` — EXISTS probes (`:303`, `:593`) stay global; consume the extracted matcher (quote match scoped to the row's own document set for linked rows); straddle-rescue flag.
- `src-tauri/src/db/reconcile.rs` — no logic change expected; the projection consumes the fixed `source_ref_is_still_grounded` unchanged; touched only if tests require.
- New shared module for the extracted matcher (location pinned in plan.md) — or the matcher stays in `evidence_reanchor.rs` and `commit.rs` imports it; the plan pins the choice.
- `pipeline/mod.rs` — ACTIVE per §8(b) owner ruling (2026-12-11): the rechunk re-entry (`requeue_unembedded_docs` → `PipelineJob::rechunk` → `generate_summary`) gains the §7.5.6 transient-watermark ledger-state guard.
- `tools/src/bin/ct.rs` — behavior untouched by the rename (§8(a) owner ruling keeps flat `ct ontology-repair`); the CodeRabbit round-1/round-2 folds and the T4 cycle-1 fold updated split-command strings in its help text and refusal gate (see §Errata).
- No schema migration, no `schema_guard.rs` change; `schema.rs` carries comment/SQL-text-only updates from the rename folds (T4 cycle-1 item 1 reverts).

## 5. User-facing strings and CLI surface (already landed; pinned by this spec)

Commit `0151a5d2` fixed the reconcile wording. The PR must not regress it; any touched string keeps reconcile wording:

- `ct reconcile` (real), `ct ontology-repair` (split), `ct heal` (deprecated alias, stderr deprecation notice, combined pre-split behavior).
- Log targets `[ct::reconcile WARN]` and `[reconcile] scheduler: ...`.
- App UI "Reconcile Database" / "Reconciling"; wire key `reconciling` (legacy `heal` fallback key kept).
- Historical storage identifiers stay: the `healed` event-kind string in `events`, `heal_checked_at` columns, `breaker_L_heal` breaker key. No migration, no rename (D14).

## 6. Test plan (RED first)

Every change lands as a RED test first (in-memory SQLite), then the fix, run and read before the next change. New failing tests pin:

1. **Re-chunked same-doc rescue:** an entry whose hash died but whose quote tier-2-resolves in its own document must stay grounded and must re-anchor with a recomputed hash (rewritten `chunk_id`/`content_hash`/lines asserted, not just a true verdict).
2. **Hash-probe scope pin:** the hash probe is global — an entry whose evidence hash is live in any document stays grounded even when its own document set misses that document; the doc set can never narrow the hash probe (owner ruling 2026-12-12). A cross-document hash match is unreachable in live data (the hash binds the path), so no cross-doc test is written.
3. **Adjudication hold unchanged:** an entry under an adjudication hold stays blocked.
4. **Tier-1 preference:** a unique full-quote match re-anchors to the containing chunk's own span.
5. **Edited-text entry:** a quote that resolves nowhere still soft-deletes.

Gate battery (CI-exact): the src-tauri suite with `--test-threads=1` (lib + integration targets), the tools suite, clippy on both crates, frontend vitest (UI strings touched by the rename are already in-tree; run vitest to guard them). Warm-cache cycle times go in the lane record (LEDGER).

## 7. Rejected alternatives

- **Fix shape (a), text-only hash column:** a hash over normalized text alone breaks `idx_chunks_doc_hash` UNIQUE `(doc_id, content_hash)` on same-document duplicates (`schema.rs:163-166`), and keeping the column means a new column — a schema change, which shape (b) forbids.
- **Fix shape (c), schema change generally:** rejected by the owner-approved shape (b) ruling (Q1 2026-11-28).
- **Global quote resolution without doc scoping:** a quote matching in another document false-grounds the entry and re-anchors it to the wrong document's chunk.
- **Position-only normalized-hash variant:** rescues 0 of 3 dead hashes in the Step-0 measurement (§Errata) — the boundary-trimmed re-chunks changed bytes; a normalized-text hash would rescue nothing today at real churn cost.

## 8. Decision lines at the spec gate (owner decides; recommendations stated)

### (a) Ontology-repair command naming

D14 named the split subcommand `ct ontology-repair` (flat), and commit `0151a5d2` already shipped it (`ct.rs:135`). The existing `ct ontology` noun group (`Cmd::Ontology` → `OntologyCmd`, `ct.rs:60-63`, `:305`) currently hosts only `Set`; the repair-adjacent sweeps (`Forget`, `Sweep`, `MergeDuplicates`) live on `WikiCmd` (`ct.rs:248`), not under `ct ontology`.

- Option A (recommended): keep flat `ct ontology-repair`. Zero churn — it is shipped, parse-tested, and named verbatim by D14. Nesting buys nothing: the noun group is config-oriented, and the other sweeps are not nested either.
- Option B: nest as `ct ontology repair`. Matches the noun group; small churn — rename the variant, keep an alias, re-point parse tests.

**Recommendation: Option A.**

**OWNER RULING (2026-12-11, Kurt VanDusen, delivered in-thread): "Approved — keep flat `ct ontology-repair`" (matches D14 verbatim).** Option A is settled; §4's conditional `ct.rs` touch stays inactive.

### (b) #480 rechunk re-entry guard

The rechunk path (`requeue_unembedded_docs` → `PipelineJob::rechunk` → `generate_summary` Ok arm) lets an `indexed` document with NULL `embed_key` re-enter synthesis autonomously, including a re-paid LLM call after a `failed` deposit. Three options:

- Option 1: a D8-style attempt bound on the rechunk re-entry.
- Option 2: a ledger-state guard (the §7.5.6 transient-condition watermark rule — a transient condition must never reach Ok without a current watermark).
- Option 3: autonomous re-entry is intended embedding-recovery behavior; document it and change nothing.

**Recommendation: Option 2** — the watermark rule is the existing honesty mechanism and this is exactly a transient-condition Ok without a current watermark. But this is owner-decides-at-spec-gate; the spec does not pre-decide it. §4 carries the conditional `pipeline/mod.rs` touch.

**OWNER RULING (2026-12-11, Kurt VanDusen, delivered in-thread): "Approved — use the ledger-state guard (§7.5.6 transient-watermark rule)" rather than an attempt-count cap or permitting autonomous synthesis re-entry on un-embedded docs.** Option 2 is settled; §4's `pipeline/mod.rs` touch becomes ACTIVE for the implementation plan.

### (c) `ct heal` alias behavior (D14 deferred this question to this spec)

- Chosen default (landed in `0151a5d2`, `ct.rs:149-153`): the deprecated alias keeps the combined pre-split behavior (source sweep + ontology repair section) with a byte-identical stdout shape — JSON keys `evaluated`/`soft_deleted`/`edges_purged` plus the ontology section unchanged. This spec states that as the default.
- Alternative: the alias runs only the source sweep. That breaks scripts that parsed the ontology section — the opposite of "non-breaking alias".

**Recommendation: keep the combined default (landed).** Marked revisable at the gate; the owner may narrow it.

**OWNER RULING (2026-12-11, Kurt VanDusen, delivered in-thread): "Approved — keep the combined pre-split behavior with byte-identical stdout"** so existing callers/scripts keep working while `ct reconcile` and `ct ontology-repair` expose the clean split. The landed default is final.

## Errata

(The spec is the durable home for measurement results; plan.md and LEDGER.md are transient, so the Step-0 record lives here.)

- **Step-0 dry-run, 2026-12-11 (read-only scratch copy of the brain; methodology: a faithful Python port of the `match_quote_prefix` tiers + drift gate + hash mint, cross-checked against an independent SQL projection):**
  - Corpus: 206 live `librarian_inferred` facts. The reconcile projection dooms 23 of them across 3 distinct dead content hashes.
  - **(i) Fix reach: 23/23 (100%) quote-resolvable** — every doomed entry resolves via the ≥60-char normalized prefix tier (tier 2), and every resolution is within the same document (doc linkage derivable via the `curated_proposal_sources` proposal→`doc_id` join that §3.2 uses).
  - **(ii) 0 of the 3 dead hashes are pure position moves.** They are boundary-trimmed re-chunks — bytes changed, normalized text survives. A position-only normalized-hash variant would rescue nothing today (§7).
  - **(iii) Edited-text remainder: 0.**
  - **The 2026-11-24 audit's 249/1427/43 counts are stale.** The corpus shrank because post-audit reconcile/supersede work HARD-deleted entries (zero soft-deleted rows exist), not because any fix landed. Do not cite 249/1427/43 as current.
- **Discovery, 2026-12-11 (zero-new-issues freeze):** the `Cmd::Reconcile` doc comment in `tools/src/bin/ct.rs` (~:102-103) reads "`ct reconcile` remains as a deprecated non-breaking alias" — the alias is `ct heal`; the comment names the wrong command (a `0151a5d2` wording slip). RESOLVED: fixed comment-only in `4d4b587d` (this PR's commit 3).
- **Cite drift:** all issue-body cites were re-verified at HEAD `0151a5d2` (§2). The issue's `heal.rs:50,97,142` → now `reconcile.rs:97,142` (the `:50` predicate moved into the doc block at `reconcile.rs:48-50`); `commit.rs:694/707-711/780/844` → now `:713/:728/:799/:863`; `synthesis.rs:911-921` → now `:1038`; `schema.rs:160-166` → now `:163-166`.
- **OWNER RULING — doc scope, 2026-12-12 (Kurt VanDusen, delivered in-thread; supersedes §3.1/§3.4 of the Reviewed rev): option 1 — drop hash-probe `doc_id` scoping; scope only the quote-fallback search space.** Basis verified 2026-12-12: the chunk hash binds the document path (`chunk_hash.rs:16-26`) and `documents.path` is UNIQUE (`schema.rs:33`), so a cross-document hash match is impossible among live documents (Tier-3 plan review MAJOR-1, controller-verified; the Reviewed rev's §3.4 rationale was factually wrong). The review-required reverse Step-0 count (`step0_reverse.py`, read-only scratch copy, 2026-12-12) measured **0 reverse-doomed entries** on the live corpus — all 23 differently-treated entries are the forward rescues of the original Step-0. Residual doc-id-churn risk is eliminated by keeping the probe global.
- **OWNER WAIVED (2026-12-12) — G2 two-machine benchmark/test.** Waived on the same precedent as `#396` (2026-12-05) and PR `#477` (2026-12-10): PR #491 changes local reconcile grounding resolution (strictly reducing false retirements) and the local `#480` ledger-watermark guard, with zero changes to outbox payload schema or peer-replication transport. Recorded here and in the PR #491 body per CONTRIBUTING.md §Benchmark gates G2 ("Ingest and reconcile changes must pass the two-machine test").
- **Rebase-drift fix, 2026-12-12 (commit `940dedbc`):** the branch was rebased onto `origin/main` after `#492`/`#493` merged; `#493`'s new `run_rearm_attempt` state lookup still referenced the pre-rename `HealScheduler` (the lane's `f99f49c0` renamed it to `ReconcileScheduler` before the rebase existed). Controller fixed the one line in `src-tauri/src/lib.rs:453`; the full gate battery below ran green on the fixed tree.
- **Gate-battery receipt, 2026-12-12 (plan Task 7, re-run after the drift fix):** fmt clean both crates; clippy `--all-targets --features test-utils -- -D warnings` exit 0 both crates; src-tauri CI-exact suite exit 0 in 778s — 66 `test result: ok` targets, 2945 passed / 0 failed (lib 2462 + 2 ignored); tools CI-exact suite exit 0 in 1216s — 64 targets, 576 passed / 0 failed (lib 151, incl. both `heal_alias_*` reconcile tests); vitest 107 test files, 718 passed / 1 skipped. Rebase check vs `origin/main` `e6d288bf`: UP-TO-DATE at ready time.
- **Whole-branch review verdict, 2026-12-12 (proportional rung over the full 63-file PR diff): SHIP-READY** — cross-task coherence, rebase seams, dead code, and commit hygiene all PASS; 0 Critical / 0 Important. Durable dispositions of the four Minor findings (zero-new-issues freeze: recorded here, no tickets):
  - **Minor 1 — GUI "Reconcile Database" button semantics:** the button's re-embed path (`run_wiki_reconcile` → `requeue_unembedded_documents`, the only `embed_recovery` sender) now also skips synthesis on un-embedded docs. Direction is conservative (embedding still runs; only the LLM leg is gated) and consistent with the §7.5.6 guard's intent, but it is a human-path semantic change without a pinning test. Disposition: accepted as correct-under-D8; a pinning test is left to future reconcile work.
  - **Minor 2 — split `ct reconcile` silently discards drift flags:** `reconcile_run` parses `--confirm-drift`/`--waive-drift` and drops them (`let _ = flag;`) with no stderr note; a script passing the old combined invocation gets exit 0 with no ontology section and no hint. Disposition: recorded as a residual in `ROADMAP.md` Step 4 for Wave B's `#341` lane to fold or pin on the same surface (owner ruling 2026-12-12).
  - **Minor 3 — linked-row counter shift:** a linked, quote-resolvable row now counts as `entries_already_anchored` (not `entries_regrounded`) because the shared contract grounds it pre-pass; declared in plan deviation item 7. Symmetric gap (the old counter was equally unpinned), not a regression. Disposition: accepted; no pin added.
  - **Minor 4 — `reconcile_refuse` doc-comment typo:** fixed comment-only in `f8e4cdaa` (alias is `ct heal`, not a second `ct reconcile`).
- **CodeRabbit round-1 fold, 2026-12-13 (all 9 threads fixed in the fold commit):** the Major — a fact passing the commit gate via the quote fallback landed NULL tier — fixed by carrying the matched chunk out of the gate (`evidence_live_anchor` → `EvidenceAnchor::QuoteChunk`) into deposit-tier classification (`quote_chunk_deposit_tier`), pinned RED→GREEN by `commit_fact_add_quote_fallback_carries_deposit_tier`; doc-scope lookup moved below the anchor probes (a scope-query fault can no longer roll back a hash-grounded approval); six stale `ct heal`→`ct reconcile`/`ct ontology-repair` split strings fixed (merge-duplicates hint/refusal + its tools pin test, drift confirm/waive + schema-pending notices, okf_migration abort messages, heal deprecation notice); ROADMAP/spec doc polish.
- **Fold gate receipt, 2026-12-13:** fmt clean on all touched files; clippy `--all-targets -- -D warnings` exit 0 both crates (src-tauri with `--features test-utils,mcp-server`); targeted src-tauri lib suites 199 passed / 0 failed (quote family + ontology-repair + merge-duplicates + evidence re-anchor/regrade/repair + reconcile filters); tools suite 576 passed / 0 failed. Full CI-exact matrix runs on push.
- **CodeRabbit round-2 fold, 2026-12-13 (1 new Minor after re-review):** quote-fallback tier classification now inspects ALL uniquely grounded quote matches — `EvidenceAnchor::QuoteChunks(Vec<i64>)` carries every matched chunk and `commit_fact_add` applies the deposit tier if any grounded match is under the agent deposit directory (parity with `deposit_origin_tier`'s any-deposit-item rule; admission gate unchanged). Pinned RED→GREEN by `commit_fact_add_quote_fallback_deposit_tier_checks_all_quotes` (watched fail: ordinary quote resolved first masked the deposit quote, tier `None` vs `Some("wisdom")`).
- **Tier-4 cycle-1 fold, 2026-12-13 (verdict APPROVE-with-nits: 0 BLOCKER / 0 MAJOR / 10 MINOR; full review receipt `reviews/t4-fable-c1-verdict.md`, metered $5.36, 29 turns):** folded — item 1 (four dangling rename-rewritten doc references reverted: config/mod.rs, connection.rs, schema.rs ×2 incl. MIGRATION_V12 audit-doc text), item 2 (split-command pointers: `ct heal` named as the former combined command in clap docs + bodies, "re-run `ct ontology-repair`" recovery line, `ontology-repair:` stderr prefix), item 3 (the no-`--yes` refusal's read-only ontology census now runs ONLY on the `ct heal` alias path — the split `ct reconcile` refusal no longer reports ontology work it does not perform; `ct ontology-repair` keeps its own census refusal; two tools pin tests updated to the census-carrying refusals: `heal_alias_refusal_on_old_schema_db_reports_schema_pending_readonly`, `split_reconcile_refusal_skips_the_ontology_census`, and the `ct_librarian_set` drift-report test now runs the report arm via `ct ontology-repair`), item 6 (three verdict-side pins added: unlinked proposal + nonempty quote gets no fallback, out-of-scope quote does not ground, drifted `HashMismatch` match does not rescue), item 7 (ROADMAP done-mark corrected to "merging via PR #491"), item 8 (spec: wire key `reconciling`, §3.1→§3.2 join citation, §4 file-touch claims corrected), item 9 (fence §4 point-in-time snapshot stripped), item 10 (three generic-prose "heal" rewrites reverted: cmds.rs, okf/write.rs, connection.rs; the CSS comment premise was INVALID — "Reconcile Database" matches the current UI label and "Heal's description" is historical narrative, both skipped with reason). Dispositioned in Errata (no code change): item 4 (multi-source proposal doc-id-churn re-anchor reach — spec-sanctioned §3.2/§7) and item 5 (quote-grounded entries stay hash-dead until a manual `ct evidence re-anchor --yes`; counter/log suggestion parked as a post-merge follow-up, cost trivial at Step-0 scale). Full dispositions: `reviews/t4-fable-c1-dispositions.md`.
