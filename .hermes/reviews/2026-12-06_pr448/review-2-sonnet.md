**Review: INTENT charter revision (docs-only)**

I found no BLOCKERs or MAJORs. I checked that the files the new text cites exist: `docs/ROADMAP.md`, `docs/config-reference.md`, `tools/src/bin/calibrate_wisdom_gate.rs` and `src-tauri/tests/strict_no_egress.rs`. `docs/ROADMAP.md` also still carries the #396 waiver, which matches the spec's claim. G5's "INTENT rule 11.2" resolves to a real clause. I did not check the spec's claims about the privacy and Rust code, such as the `privacy/{mod,enforce}.rs` clause mapping.

**MINOR 1: the spec's line counts are wrong.**
- Location: `specs/2026-12-06-intent-charter-revision/spec.md`, Deliverables section.
- It says INTENT.md is "458 lines" and CONTRIBUTING.md is "244 lines". `wc -l` on the branch gives 460 and 245.
- Fix: correct the numbers or drop them. They are the kind of progress detail that goes stale.

**MINOR 2: the spec overstates the permanence rule.**
- Location: spec "Citation continuity" section ("Rules 1–12 keep their numbers and titles permanently").
- The INTENT preamble promises only that numbers are permanent. Several titles did change:
  - Rule 11 went from "Copies of memory outside the brain" to "Privacy and data boundaries".
  - Rules 2, 4, 10 and 12 were also retitled.
- Rule 11's old content survives as clause 11.10, so existing "rule 11" citations still land somewhere sensible.
- Fix: change the spec to say numbers are permanent and titles may evolve.

**MINOR 3: old section-name citations in existing specs now dangle.**
- Location: `specs/2026-12-01-fresh-brain-scheme-activation/spec.md:980`, `specs/2026-12-02-issue-422-gate-fidelity/spec.md:541`, `specs/2026-11-27-recall-eligibility-provenance/spec.md:21,98`, `specs/2026-11-28-wisdom-brief/spec.md:61,74,155` and others.
- These cite INTENT "How changes are made" (steps 1–5), "Out of scope", and `INTENT.md:268-271` by line number. Those sections no longer exist after the rewrite.
- The spec mentions only the single "Rule 13" mention in an investigation doc. It does not mention these citations.
- Because the cited specs are historical, I don't think they need edits. The spec should still say plainly that "How changes are made" maps to CONTRIBUTING §Change process, §Review ladder and §Benchmark gates, and "Out of scope" maps to Part 6. One sentence in the spec's Citation continuity section would do it.

**Observations (no action needed)**
- Dropping the 2026-12-05 #396 waiver from standing files matches the "INTENT is static" rule.
- AGENTS.md edits are consistent with the new charter.
- Both INTENT.md and CONTRIBUTING.md lack a trailing newline. That is cosmetic.

**Verdict: APPROVE WITH NITS**

--- STATS: models=claude-sonnet-5-5 turns=2 cost=$0.1499 cache: read=38039 write=31048 ratio=1.23
