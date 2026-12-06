# Plan — INTENT charter revision lane

**Status:** Approved (owner, 2026-12-06). Commit order guarantees no evicted
rule is ever homeless: CONTRIBUTING lands BEFORE the INTENT rewrite.

| # | Commit | Content |
|---|---|---|
| 1 | `docs(spec): INTENT charter revision — spec + plan + LEDGER` | this folder |
| 2 | `docs(contributing): add CONTRIBUTING.md — gates, review ladder, standing exceptions, mechanics by rule` | new root `CONTRIBUTING.md` |
| 3 | `docs(intent): rewrite INTENT.md as PM-readable product charter (rules 1–14, privacy 11.1–11.10)` | `INTENT.md` rewrite |
| 4 | `docs(agents): authority chain — incorporate CONTRIBUTING.md sections, cite INTENT by rule number` | `AGENTS.md` |
| 5 | `docs(readme): link the Company in a Box tutorial from the Integrations section` | `README.md` |
| 6 | cleanup: delete plan + LEDGER, spec Status → Implemented | this folder |

Reviews: §Review ladder — two independent AI reviews over the whole branch,
then CI. Merge held for the owner.
