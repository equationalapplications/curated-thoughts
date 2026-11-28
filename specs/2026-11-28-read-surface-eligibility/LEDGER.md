# Delivery ledger — read-surface-eligibility (Lane 1, PR #407)

Row per task: status, head SHA, adjudication summary. Companion crash-resume surface (gitignored): `.superpowers/sdd/lane1-read-surface-eligibility/progress.md`. Deleted in the same-PR cleanup commit per the delivery flow.

| Task | Status | Head | Summary |
|---|---|---|---|
| (baseline) | GREEN | `82252b2f` | lib 1895/0 (after `pnpm install --frozen-lockfile`: the ddl_compat test needs node_modules — environmental, not code), tools lib 72/0, tools suites green, clippy workspace green; fmt --check known-RED (rustfmt drift, per plan). Full log: SDD `baseline-gates.log`. |
| Task 1 alias variant | DONE (review closed) | `c7170145` | `temporal_arms_sql_for_alias` + shape guard + tests; implementer `6972a45e` (lib 1898/0), Opus review REQUEST CHANGES (1 MAJOR adjudicated NO-CHANGE per spec §5.1/B-m4; MINOR+2 NIT accepted) -> fold `c7170145` (lib 1900/0, clippy clean, byte-identity 30/0, controller-verified). Findings + disposition: SDD `task-1-review.md`, `task-1-fold-report.md`. | 
| Task 2 S7 corrections | DONE (review closed) | `c1c4cec2` | load_item + resolve_head gate forgotten on every hop (no new branch); 5 RED tests + Q-D6 pin split (byte-identical fixture forgotten-free; changed-output test forgets the HEAD). Gates controller-run: lib 1905/0, clippy clean, byte-identity 30/0, exactly-once 89/0. Opus APPROVE (1 NIT adjudicated correct: unqualified valid_to_col); reviewer budget-limited -> controller completed all residual duties (documented in SDD progress) -> full approval. |
