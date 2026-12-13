## Review — PR #491 (`lane/410-reconcile-quote-resolution`, verified against the branch worktree at `0817777e`)

No builds or tests were run. I read in full the spec/docs, `commit.rs`, `evidence_reanchor.rs`, `quote_match.rs`, `reconcile.rs`, `ontology_repair.rs`, `pipeline/mod.rs`, `ct.rs`, `cmds.rs` and the non-test frontend. The `lib.rs` tail and all test files (`src-tauri/tests`, `src/__tests__`, `tools/tests`) were only grep-skimmed.

### BLOCKER
None.

### MAJOR
None.

### MINOR

1. **Rename rewrote references to files that were not renamed** — `src-tauri/src/config/mod.rs:102`, `src-tauri/src/db/connection.rs:844`, `src-tauri/src/db/schema.rs:488`
   - All three now cite `2026-10-03-ontology-node-type-gate-and-reconcile(-design.md)`.
   - The file on the branch is still `docs/superpowers/specs/2026-10-03-ontology-node-type-gate-and-heal-design.md`, so the references dangle.
   - `schema.rs:230` likewise renames the historical audit doc to `curated-thoughts-runwikireconcile-bug-2026-08-26`, inside the `MIGRATION_V12` SQL text.
   - Fix: revert these four references.

2. **Split left wrong-command pointers in help text and stderr** — `tools/src/bin/ct.rs:133`, `:150`; `tools/src/cmds.rs:264-266`, `:339`, `:380-382`; `src-tauri/src/db/ontology_repair.rs:674`
   - `ct.rs:133` and `:150` are clap doc comments, so `--help` now says "the former combined `ct reconcile`"; the former combined command was `ct heal`.
   - `cmds.rs:265-266` says "`ct reconcile` remains a deprecated alias that runs BOTH sections"; the alias is `ct heal`. The spec Errata records this slip class as fixed in `4d4b587d`/`f8e4cdaa`, but these instances remain.
   - `ontology_repair.rs:674` tells the operator to "re-run reconcile to re-evaluate" an alias retype; post-split only `ct ontology-repair` does that.
   - The pass's stderr prefix is "ontology reconcile:" for a command named `ontology-repair`.

3. **`ct reconcile` without `--yes` still runs the ontology census** — `tools/src/bin/ct.rs:1750` (`reconcile_refuse`)
   - The refusal arm is shared with the `ct heal` alias, where the census is correct.
   - For the split `ct reconcile`, it prints drift and "ensure pending" text for work that `ct reconcile --yes` no longer performs.
   - This is distinct from the already-dispositioned drift-flag residual (Errata Minor 2). Fix: gate the census on the alias.

4. **Re-anchor reach regression under doc-id churn is not in the Errata** — `src-tauri/src/db/evidence_reanchor.rs:289`, `src-tauri/src/db/quote_match.rs:342`, `:353`
   - `curated_proposal_sources.doc_id` is `ON DELETE CASCADE` (`okf_ddl.rs:273`).
   - A multi-source proposal that loses one document to delete-and-re-add keeps a scope of the surviving documents only.
   - Before this PR, re-anchor matched globally and rescued the quote in the re-created document; now the item counts `unresolved`, which is the hold-0 regrade hand-off (purge-eligible).
   - A single-source proposal in the same situation falls to `Global` and is still rescued, so the two cases diverge.
   - This is spec-sanctioned (§3.2, §7) and deliberately pinned, so no code change is requested. It is the same churn hazard §3.1 cites for keeping the hash probe global, and it deserves an Errata line.

5. **Quote-grounded entries stay hash-dead indefinitely, with no signal** — `src-tauri/src/db/commit.rs:746-823`, `src-tauri/src/db/reconcile.rs:100`, `:145`
   - The sweep grounds by quote but never rewrites the anchor; only a manual `ct evidence re-anchor --yes` does.
   - Each tick therefore reloads and renormalizes the document set's chunks twice per such entry, the second time inside the per-row IMMEDIATE transaction.
   - Hash-only consumers such as `resolve_source_core` still classify these entries as unresolved.
   - Cost is trivial at the Step-0 scale (23 entries). Suggest a counter or log line so the operator knows a re-anchor is due.

6. **Verdict-path test gaps against spec §3.2 and §7** — `src-tauri/src/db/commit.rs` (`source_ref_grounded_tests`)
   - `unlinked_proposal_keeps_global_hash_probe` uses an empty quote, so "unlinked rows run no fallback" is unpinned. Only the `if let DocScope::Docs` guard in `evidence_live_anchor` enforces it; `match_quote_prefix` with `Global` would match brain-wide.
   - There is no verdict-side test that a quote surviving only outside the document set does not ground. Only the re-anchor side has one.
   - There is no verdict-side test that a drifted match (`HashMismatch`) does not rescue. Only the ambiguous case is pinned.

7. **ROADMAP done mark carries a date that is already wrong** — `docs/ROADMAP.md:204`
   - It says "merged 2026-12-12", but the fence records the PR as open on 2026-12-13.
   - The file's own rule (`ROADMAP.md:46-49`) allows an expected date but wants it corrected. This PR is still open and touches the file, so fix it here.

8. **Spec is internally inconsistent** — `specs/2026-12-11-issue-410-480-reconcile-quote-resolution/spec.md:17`, `:113-114`, `:122`, `:184`
   - Line 17 says the wire key is `healing`; §5 (line 122) and the code (`lib.rs:671`) say `reconciling`.
   - Line 184 cites "the join that §3.1 uses"; after the 2026-12-12 amendment the join is in §3.2.
   - §4 says `ct.rs` is "untouched" and that there is "no `schema.rs` change", but both are in the diff (`schema.rs` comments only; `ct.rs` via the round-1 string fold).

9. **Fence file is committed before merge with point-in-time state** — `specs/2026-12-11-issue-410-480-reconcile-quote-resolution/reviews/t4-fable-c1-fence.md:1`
   - AGENTS.md archives receipts in `reviews/` post-merge.
   - This file will land on main saying "PR OPEN", "CI pending" and "63-file" (the diff is 64 files). Either drop it from the PR and archive it with the other receipts, or strip its §4.

10. **Rename hit generic English "heal" outside D6's scope** (nit) — `tools/src/cmds.rs:139`, `src-tauri/src/okf/write.rs:144`, `src-tauri/src/db/connection.rs:530`, `src/index.css:2803-2804`
    - Examples: "Reconciliation is a reconciling pass", "issue #231 reconciling path", "self-reconciling state".
    - The CSS comment now reads "Reconcile Database … with Heal's description"; same in `docs/a11y/index.css`.

### Verified OK
- **#480 guard:** the early `return` at `pipeline/mod.rs:371-387` exits only the job closure; pending-count bookkeeping at `:469` still runs, and a watermark read error fails closed.
- **Document scope:** `curated_proposal_sources` has primary key `(proposal_id, doc_id)`, so the per-document index load cannot duplicate chunks.
- **Supersede path:** `commit.rs:2669` does not use `deposit_origin_tier`, so the round-1 NULL-tier bug has no twin there.
- **Stale strings:** no user-facing `ct heal` remains in Rust or TypeScript beyond the alias itself.
- **Wire key:** backend and frontend both use `reconciling`.

**Verdict: APPROVE-with-nits — 0 BLOCKER / 0 MAJOR / 10 MINOR; items 1, 2, 7 and 8 are quick folds worth doing before the owner's merge tap, and item 4 needs an Errata line.**