# LEDGER — #410 + #480 reconcile quote-resolution (PR #491)

Lane record. Archived in-tree with the PR (AGENTS.md §Lifecycle).

## Diff baseline (owner check 2026-12-12): git diff 0151a5d2..881cbe01 — 11 files outside specs/ trace to rename commit 0151a5d2 + 4d4b587d (ct.rs comment) + b6542074 (fmt-only over the rename's own files, verified non-whitespace changes are rustfmt line-wrapping only) + 1510ac66 (docs/a11y/index.css CI payload mirror regen); b665d83c touched only plan.md. No Task 1-7 .rs code landed ahead of the go gate.

## Cite drift (read at 1510ac66)

- `reconcile.rs` grounded calls: spec §2 says `:97`, `:142`; HEAD has `:100`, `:145` (b6542074 fmt drift).

## Task records

- T1 (matcher extraction, no behavior change): db::evidence_reanchor 22 passed before, 22 passed after; db::commit 148 passed. Review verdict APPROVED (0 Critical / 0 Important / 1 Minor). Minor recorded: commit subject used the binding Commits constraint's type (`refactor:`) instead of Step 1.11's `fix:` — constraint wins, reviewer concurred; no change needed.
- T2 (DocScope + scoped re-anchor quote match): RED 3 passed/1 failed (predicted) recorded pre-change; GREEN 4/4; guards db::evidence_reanchor 23 passed, db:: 967 passed. Review verdict APPROVED (0 Critical / 0 Important; ⚠️ items closed by controller: trailer verified, counts accepted pending T7 CI-exact battery).

- T2 RED (2026-12-12, before any production change): ran the 4-test Step 2.3 filter (`cargo test --lib --features test-utils,mcp-server -- --test-threads=1 hash_probe_is_global... linked_row_does_not... same_doc... unlinked...`); result `test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 2439 filtered out`. All three pins green (`hash_probe_is_global_when_own_doc_set_misses_the_document`, `same_doc_hash_still_grounds_linked_entry`, `unlinked_proposal_keeps_global_hash_probe`). RED failure exactly as the brief predicted — `db::evidence_reanchor::tests::linked_row_does_not_reanchor_into_another_document panicked at src-tauri/src/db/evidence_reanchor.rs:1744:9: assertion \`left == right\` failed: the rescue must stay inside the proposal's documents / left: 1 / right: 0` — the unconfined quote match re-anchors into a document outside the proposal's source set.
- T2 GREEN (2026-12-12): same 4-test filter → `test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 2439 filtered out`. Module guards: `db::evidence_reanchor` → `test result: ok. 23 passed; 0 failed` (22 before + 1 new scoped test); `db::` → `test result: ok. 967 passed; 0 failed`. Clippy `-D warnings` clean; `cargo fmt --check` clean after rustfmt on the three touched .rs files. No existing test updated — no test encoded the #410 quote-rescue leak.
