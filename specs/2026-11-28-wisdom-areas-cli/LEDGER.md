# Delivery ledger — wisdom-areas-cli (Lane 4, PR #409)

Row per task: status, head SHA, adjudication summary. Companion crash-resume surface (gitignored): `.superpowers/sdd/lane4-wisdom-areas-cli/progress.md`. Deleted in the same-PR cleanup commit per the delivery flow.

| Task | Status | Head | Summary |
|---|---|---|---|
| (baseline) | PENDING | `c0959527` | Gate baseline to be recorded by the controller at plan commit — counts recorded in the SDD ledger when green. |

## Open questions (in-flight decisions awaiting owner ruling)

- **Dot-file walk invisibility (Q1) — OPEN, ruling REVERTED 2026-12-01.** The delegated default (dot-files invisible to the walk) was reverted at the T5 delta review: pruning any file class the matcher still routes makes patterns targeting it report DEAD while `match_area` routes it — walk/matcher disagreement. Reviving it needs a §5.1a amendment PLUS matcher-side design (refuse or downgrade dot-file patterns). Current spec-literal behavior: `.gitignore` (etc.) ARE walked and DO surface as uncovered findings.
- **Symlinked files — KNOWN EXCLUSION, pinned by test.** With `follow_links(false)`, symlinked files are never enumerated: never uncovered, and a pattern matching only a symlink reports dead. Same disagreement class as Q1; escalate together if the owner wants links walked.
- **`truncated` in the check report — T6 review M1 resolution, owner-confirmable.** §5.1a mandates the cap marker but the §5.3 JSON example omitted it (spec-internal conflict). Resolved per §5.4 (never a false clean): the report carries `truncated: bool`, a truncated walk is never clean (exit 3), and the §5.3 example gained the key. Owner may later prefer a refusal (exit 1) instead — one-line change in `areas_check_hub`.
- **Refusal-ladder CLI tests (unknown hub / collision / dead hub) — planned for task 7.** Per spec §9 ct_areas_check 6/7/11, the CLI-level refusals land in `tools/tests/ct_areas_check.rs` with the task-7 shell; the engine-level `bail!` paths are covered indirectly by the task-6 ladder tests. Task 7 must also format refusal errors with `{:#}` so parse causes survive (T6 review m3).
