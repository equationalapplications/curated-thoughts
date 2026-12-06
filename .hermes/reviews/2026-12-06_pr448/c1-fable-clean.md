# Review — `origin/main...HEAD` (INTENT charter revision, docs-only)

## BLOCKER

None.

## MAJOR

**MAJOR-1 — E3 misstates the ruling it records, and the misstatement carries INTENT authority.** `CONTRIBUTING.md:85-89`
- E3 says "supersessions do not apply, and **superseded facts read `pending`** while the opt-out stands."
- The source says the *deposit* reads `pending`: "a deposit one of them suppresses records no outcome, so it reads `pending` … the supersession is not applied" (`specs/2026-12-03-contradiction-precedence/spec.md:647-651`; summary at `:40-42`).
- As written, E3 contradicts INTENT rule 3, where pending is a deposit state and an ingested fact "is not pending".
- Fix: "the supersession is not applied, and the deposit reads `pending` while the opt-out stands."

**MAJOR-2 — ROADMAP still points step 4 at INTENT text this PR removes.** `docs/ROADMAP.md:184-185`, `:189`, `:332`
- The roadmap says INTENT "names explicitly" the "Heal Database" button and heal pass, and that "INTENT.md's mismatched `ct heal` gloss is corrected in this step".
- After this PR, INTENT Part 5 only says "older names are being retired". The gloss now lives at `CONTRIBUTING.md:248-254` and is already rewritten to the D14 reading.
- A step-4 implementer following the roadmap would re-add mechanics to the static charter.
- This is the same class as the earlier review's MAJOR-3, in a file this PR already edits. Fix: retarget those three references to `CONTRIBUTING.md` §Mechanics by rule and say what remains for step 4.

## MINOR

**MINOR-1 — Rule-level divergences sit in a section scoped to gate waivers, with uneven cross-references.**
- `INTENT.md:358-363` (rule 12) carves out §Standing exceptions, but rule 4 has no such pointer, though E3 diverges from it. INTENT and the incorporated sections are equal rank, so the rule 4 ↔ E3 conflict has no stated tie-break.
- `CONTRIBUTING.md:83` says "INTENT text is not amended for it", yet this PR amends rule 12 for exactly that purpose. Drop or reword the sentence.
- `AGENTS.md:25` describes §Standing exceptions as "rulings on gates"; E2 and E3 are rule divergences.
- `CONTRIBUTING.md:89` quotes rule 4 as "fixed rules decide at once"; the text is "Fixed, published rules decide it at once".
- E3 carries no owner-ruling date or message id, unlike E1 and E2, though the section admits "only owner rulings".

**MINOR-2 — Spec deliverables are inaccurate.** `specs/2026-12-06-intent-charter-revision/spec.md:98,102,108`
- Line counts say 461 and 246; the files are 463 and 261.
- AGENTS.md is described as "one line added"; it is a three-line sentence.
- The `.gitignore` change is not listed, and "docs-only" does not cover it.

**MINOR-3 — A status statement sits in a section declared static.** `CONTRIBUTING.md:250`
- "Today `ct heal` is the separate *ontology* repair command" conflicts with `CONTRIBUTING.md:11-13` ("no status lines").
- It becomes false when step 4 lands and then needs an owner-approved PR to fix. State only the D14 target.

**MINOR-4 — Review-ladder wording and record.**
- `INTENT.md:445` says "At least two independent reviews"; `CONTRIBUTING.md:32` says "Two independent AI reviews".
- `CONTRIBUTING.md:34-37` requires a GLM-rung substitution to be recorded in the spec and PR body. The spec's Gates section (`spec.md:136-139`) names no reviewer pair.
- The local `.hermes/` scratch holds Sonnet and Opus review files (names only; I did not read them). Sonnet + Opus is neither the default pair nor the ruled substitution, so confirm and record which rung was used.

**MINOR-5 — Follow-up issues have no numbers.** `spec.md:114`
- "Issues filed alongside this PR" lists none. INTENT's "the gap is tracked in issues" depends on them for 11.8, rule 8 and the 11.5 UI copy.
- I did not check GitHub; record the numbers before merge.

**MINOR-6 — Nits.**
- `CONTRIBUTING.md:209-211` lists three Strict refusal strings; the code has a fourth with the same prefix (`privacy-mode-strict: synthesis aborted mid…`). Say "include" or add it.
- `INTENT.md:99` and `:354` are both `### 11.` headings, giving duplicate anchors.
- `.gitignore:53` ignores `.hermes/*`, but `.hermes/plans/2026-09-24_151610-…md` is still tracked.

## Verified

- **Privacy code:** the permission functions, `is_loopback_url` semantics, `set_privacy_mode_config` deleting the pairing on leaving Connected, the Strict default, the paired-user migration to Connected, and the outbox Strict gate (`lib.rs:5362`) all match.
- **Cited files and commands:** `strict_no_egress.rs`, `calibrate_wisdom_gate.rs`, `setup/ollama.rs`, the "Wisdom gate floors" doc section and the `ct wisdom contradictions`/`signatures` commands at `tools/src/cmds.rs:3094,3119` exist.
- **Rulings:** strict-embed-gate DD4, ROADMAP D14, the PR #443 ruling, and E2 against merge-gate D3 with its message id all match their sources.
- **Tool names:** every tool, table and sidecar name I grepped from §Mechanics exists in the code; I did not grep `curated_update_wisdom` or `curated_archive_wisdom`.

Not checked: rule 4's text against R3/R4 line by line, the 11.5 "only if you have configured a sync database" condition, and CI status.

**Verdict: REQUEST CHANGES — no blockers; fix MAJOR-1 (E3 subject) and MAJOR-2 (stale ROADMAP pointers), both small text edits, then mergeable with the MINORs at owner discretion.**