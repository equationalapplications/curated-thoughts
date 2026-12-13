# T4 Cycle-1 Dispositions — PR #491 (Fable, effort-high, 2026-12-13)

Verdict: **APPROVE-with-nits — 0 BLOCKER / 0 MAJOR / 10 MINOR**. Session `a6bec1b9-13c8-4d38-8c7d-2ef67e236285`, 29 turns, metered **$5.3647** (cap $8). Full text: `t4-fable-c1-verdict.md`; fence: `t4-fable-c1-fence.md`. Convergence reached (zero MAJOR/BLOCKER) — per procedure the cycle STOPS here; no cycle 2 is launched for a nit-free verdict.

Every premise was re-verified against the tree before folding (review-reviewer rule). Dispositions:

| # | Finding | Verdict | Action |
|---|---------|---------|--------|
| 1 | Rename rewrote 4 references to files that were NOT renamed (config/mod.rs:102, connection.rs:844, schema.rs:488, MIGRATION_V12 SQL text schema.rs:230) | VERIFIED (`docs/superpowers/specs/2026-10-03-ontology-node-type-gate-and-heal-design.md` is the real file) | FOLDED — all four reverted to the pre-rename names |
| 2 | Wrong-command pointers post-split (ct.rs clap docs ×2, cmds.rs bodies ×3, ontology_repair.rs:674 recovery line, `ontology reconcile:` stderr prefix ×13) | VERIFIED (the former combined command is `ct heal`; no test pins the old prefix) | FOLDED — pointers now name `ct heal` / `ct ontology-repair`; prefix is `ontology-repair:` |
| 3 | `ct reconcile` without `--yes` still runs the ontology census | VERIFIED (shared refusal arm; split `ct reconcile --yes` performs no ontology writes) | FOLDED — `reconcile_refuse(alias: bool)`; census block gated to the `ct heal` alias path; `ct ontology-repair` keeps its own census refusal |
| 4 | Re-anchor reach regression under doc-id churn not in Errata (multi-source proposal loses one doc to delete-and-re-add → scope shrinks to survivors; pre-PR global match would have rescued; item counts `unresolved` → hold-0 regrade hand-off; single-source proposals fall to `Global` and still rescued) | VERIFIED as spec-sanctioned (§3.2/§7; reviewer requested NO code change) | ERRATA — recorded in spec §Errata as a deliberate scope-limited fallback consequence |
| 5 | Quote-grounded entries stay hash-dead until a manual re-anchor (sweep never rewrites the anchor; double renormalization per tick; hash-only consumers see unresolved) | VERIFIED; reviewer suggests counter/log line, cost trivial at Step-0 scale | ERRATA — parked as post-merge follow-up (behavior addition post-freeze, not folded) |
| 6 | Three verdict-path test gaps vs §3.2/§7 (unlinked+nonempty quote; out-of-scope-only quote; drifted `HashMismatch`) | VERIFIED (only `if let DocScope::Docs` enforces the no-fallback rule; only ambiguous case pinned) | FOLDED — 3 tests added to `source_ref_grounded_tests`: `unlinked_proposal_with_quote_gets_no_fallback`, `quote_outside_doc_set_does_not_ground`, `drifted_quote_match_does_not_rescue` (drift induced by position move: stored hash no longer reproduces, norm text still matches) |
| 7 | ROADMAP done-mark says "merged 2026-12-12" while the PR is open | VERIFIED | FOLDED — "Done — merging via PR #491" |
| 8 | Spec inconsistencies (wire key `healing` vs code `reconciling`; §3.1 join citation post-amendment; §4 "ct.rs untouched"/"no schema.rs change" claims) | VERIFIED (lib.rs:671 `reconciling`; folds touched ct.rs/schema.rs) | FOLDED — all three corrected |
| 9 | Fence committed pre-merge carries point-in-time §4 state | VERIFIED (would freeze transient PR state onto main) | FOLDED — §4 snapshot stripped; durable §1–§3/§5 retained |
| 10 | Generic English "heal" rewritten outside D6's scope | PARTLY VERIFIED — 3 Rust comment rewrites confirmed via `git show f99f49c0^`; the CSS premise was INVALID (current `src/index.css` comments are byte-identical pre/post rename except "Reconcile Database", which correctly names the CURRENT UI label; "Heal's description" is historical narrative about the pre-rename layout — skipping both with reason) | FOLDED (3 reverts) + SKIPPED-with-reason (CSS) |

## Gate receipt (this fold)

fmt `--check` clean on all touched files; `cargo clippy --all-targets -- -D warnings` exit 0 on both crates (src-tauri WITH `--features test-utils,mcp-server`); targeted src-tauri lib suites green (quote family + the 3 new pins + ontology-repair + merge-duplicates + evidence re-anchor/regrade/repair + reconcile filters); tools suite green (reconcile-refusal behavior change covered). CI re-runs the full 10-check matrix on push.
