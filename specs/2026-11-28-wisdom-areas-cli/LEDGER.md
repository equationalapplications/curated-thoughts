# Delivery ledger — wisdom-areas-cli (Lane 4, PR #409)

Row per task: status, head SHA, adjudication summary. Companion crash-resume surface (gitignored): `.superpowers/sdd/lane4-wisdom-areas-cli/progress.md`. Deleted in the same-PR cleanup commit per the delivery flow.

| Task | Status | Head | Summary |
|---|---|---|---|
| (baseline) | PENDING | `c0959527` | Gate baseline to be recorded by the controller at plan commit — counts recorded in the SDD ledger when green. |

## Open questions (in-flight decisions awaiting owner ruling)

- **Dot-file walk invisibility (Q1) — OPEN, ruling REVERTED 2026-12-01.** The delegated default (dot-files invisible to the walk) was reverted at the T5 delta review: pruning any file class the matcher still routes makes patterns targeting it report DEAD while `match_area` routes it — walk/matcher disagreement. Reviving it needs a §5.1a amendment PLUS matcher-side design (refuse or downgrade dot-file patterns). Current spec-literal behavior: `.gitignore` (etc.) ARE walked and DO surface as uncovered findings.
- **Symlinked files — KNOWN EXCLUSION, pinned by test.** With `follow_links(false)`, symlinked files are never enumerated: never uncovered, and a pattern matching only a symlink reports dead. Same disagreement class as Q1; escalate together if the owner wants links walked.
