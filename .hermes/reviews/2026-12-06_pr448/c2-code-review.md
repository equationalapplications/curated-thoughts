## Review: INTENT charter revision (docs-only)

The diff changes only `INTENT.md`, `CONTRIBUTING.md`, `AGENTS.md`, `ROADMAP.md`, `README.md`, `.gitignore` and one spec. It has no code, schema or CI changes, so the gates that need benchmarks don't apply.

**What I checked**
- **Tooling:** No Rust, TS, CI or script file reads `INTENT.md`, so no test or build step depends on the rewritten text. The `tests/fixtures/leave_out/*.md` files only mention "INTENT.md glossary" as corpus prose.
- **Rule citations:** The rule-number citations in code (`INTENT rule 11`) still resolve to the privacy subject matter. Rule 11's old content now lives in clause 11.10, and the rest is Part 2.
- **Roadmap references:** The remaining `INTENT` references in `docs/ROADMAP.md` stay valid. The "INTENT's two-machine benchmark" wording now points at CONTRIBUTING G2, which the INTENT preamble incorporates.
- **`.gitignore`:** `.hermes/*` with `!.hermes/reviews/` and `!.hermes/plans/` works as intended. The pattern ignores the directory's contents, not the directory, so the negations apply. The archived files in those two directories are already tracked.

### Findings

**MINOR 1 — Comments still quote the removed false sentence**
- **Where:** `src-tauri/src/inference/mod.rs:439` and `src-tauri/src/librarian/synthesis.rs:380`.
- **Problem:** Both comments say "INTENT rule 11: strict privacy mode cuts all networking". The sentence no longer exists, and the new rules 11.1 and 11.2 say loopback is allowed. A reader who follows the citation finds contradicting text.
- **Fix:** Reword the comments to cite rules 11.1–11.2. The spec already lists this as a follow-up (its "Non-goals / follow-ups" section) and keeps this PR docs-only. Make sure the follow-up issue exists.

**MINOR 2 — Rule 4 doesn't point to its exception**
- **Where:** `INTENT.md`, rule 4, against `CONTRIBUTING.md` E3.
- **Problem:** Rule 4 says "Fixed, published rules decide it at once". E3 says that in opted-out ingests supersession deposits aren't applied and their deposit status reads `pending`. The preamble says an exception that names a rule governs. A reader of rule 4 alone never learns the exception exists.
- **Fix:** Add one clause or pointer to rule 4, for example "(see `CONTRIBUTING.md` §Standing exceptions)". Rule 12 already does this.

**MINOR 3 — Spec status line**
- **Where:** `specs/2026-12-06-intent-charter-revision/spec.md`, status line.
- **Problem:** It reads "Implemented … merge held for Kurt". The folder holds only `spec.md`, so the plan and ledger are already cleaned up, which matches AGENTS.md. The status line carries a conditional ("in review") and an internal thread ID on the `Lane:` line.
- **Fix:** Keep the PR in draft until the review ladder clears. Trim the thread ID if the spec is meant to be durable.

No correctness or security issues. The rule numbering is preserved and the citation continuity mapping in the spec is accurate against the code I grepped.

**Verdict: APPROVE WITH NITS**

--- STATS: models=claude-sonnet-5-5 turns=5 cost=$0.2035 cache: read=121490 write=37354 ratio=3.25
