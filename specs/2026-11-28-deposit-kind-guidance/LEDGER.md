# Delivery ledger — deposit-kind-guidance (Lane 2, PR #406)

Row per task: status, head SHA, adjudication summary. Companion crash-resume surface (gitignored): `.superpowers/sdd/lane2-deposit-kind-guidance/progress.md`. Deleted in the same-PR cleanup commit per the delivery flow.

| Task | Status | Head | Summary |
|---|---|---|---|
| (baseline) | GREEN 2026-11-29 | `96ee58c5` | Cold build, heavy-build wrapper. lib 1895/0 (369.68s); tools lib 72/0 + integration suites green; ct_wisdom_match 30/0; clippy 0 warnings; check --tests test-utils ok. Log: gitignored SDD `baseline-gates.log`. Wrapper exit 2 after `done rc=0` = post-chain bash brace artifact, all gates green (ledger correction: single-line `bash -c` strings in future wrapper launches). |
| Task 1 | COMPLETE + FOLDED @ b460947c, Opus APPROVE | `73873ead`→`b460947c` | GLM-5.3-flash child (62 calls, 20m). kind param + KIND_VOCAB door (pre-write) + frontmatter render; RED honest; gates: lib 1898/0, tools 72/0, byte 30/0, clippy clean. areas_carrier.rs +1 forced struct-literal — CONFORMANT errata. Controller acceptance chain GREEN (lib 1898/0, clippy 0, byte 30/0). Opus APPROVE m-1,n-1,n-2 → GLM fold child (15 calls, 14m) landed b460947c (m-1 golden ordering test as own fn, n-2 assert tightened, n-1 reflow); scope-clean single file; fold acceptance chain proc_e1ee15814dfd running. |
