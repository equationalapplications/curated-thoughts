**Review — `origin/main...HEAD` (lane/intent-charter-revision)**

I checked the privacy mechanics in CONTRIBUTING §Mechanics by rule (Rule 11) against `src-tauri/src/privacy/{mod,enforce}.rs` and `embedder/mod.rs`. All of them match the code: the gate functions, the string-only loopback test that fails closed, the three Strict refusal messages, the pairing-token deletion when leaving Connected, and the migration that places earlier-paired users in Connected. `os_account()`, the PR #443 ruling, the `ct wisdom contradictions` / `ct wisdom signatures` commands, D14 and the #396 waiver in ROADMAP (lines 140–143) are also accurate. I found no BLOCKERs.

### MAJOR

**MAJOR-1 — `CONTRIBUTING.md:89` (E3) gets its source wrong and contradicts INTENT rule 3.**
E3 says "superseded facts read `pending` while the opt-out stands." The source it cites, `specs/2026-12-03-contradiction-precedence/spec.md:40-42`, says "supersessions do not apply, and **they** read `pending`". "They" means the supersession *deposits*: their deposit status reads `pending` (see also spec lines 645–651). It does not mean the facts. As written, a section that ranks with INTENT says ingested facts can be `pending`. INTENT rule 3 says the opposite: "A fact that has been ingested … is not pending." That puts two equal-ranking texts in direct conflict.
*Fix:* "…supersession deposits are not applied, and their deposit status reads `pending` while the opt-out stands."

### MINOR

**MINOR-1 — `INTENT.md` preamble plus rule 4: nothing says which text wins when INTENT and CONTRIBUTING disagree.**
The preamble says the five incorporated sections "rank with this file". E2 and E3 are written as "approved divergences" from rules 12 and 4, so they deliberately contradict INTENT's own text. Rule 12's stub has a hook for this ("except where … §Standing exceptions records an owner-approved divergence"). Rule 4 has none: it still says "Fixed, published rules decide it at once" without qualification. A reader of rule 4 cannot tell that E3 overrides it.
*Fix:* add one sentence to the preamble: "Where a §Standing exceptions entry names a rule, that exception governs." Or add the same hook to rule 4 that rule 12 has.

**MINOR-2 — `CONTRIBUTING.md:247-253` (Librarian naming) contains delivery status, which the file itself forbids.**
Line 11 says the file has "no status lines, no delivery progress". The heal bullet reads "**Today** `ct heal` is the separate ontology repair command. Under ruling D14 the … sweep **moves to** `ct reconcile`…". That is in-flight status, and it goes stale the day D14 ships.
*Fix:* state only the end state: "`ct reconcile` is the Librarian sweep; `ct heal` is a deprecated alias for it; ontology repair has its own named subcommand."

**MINOR-3 — `docs/ROADMAP.md:122-124`: the rewritten sentence is false and breaks the file's own tense rule.**
The sentence is "today outbound embedding calls and call-time text generation still break that." But #393 is marked Done (line 118, PR #437). ROADMAP's rule is "Past tense only… never forecasts", and a review of #396 already flagged the same kind of line in this file (`t4-fable-c2-delta-verdict.md:27`). Since this PR rewrites the sentence anyway, put it in the past tense.
The wrapping also broke at lines 124–126 ("facts\ndirectly; agents\nonly add…") and 134–136 ("with #393 plus\n#363 items 1–4 as the\nknown set"). These look like leftover fragments from the edit; please reflow them.

**MINOR-4 — `specs/2026-12-06-intent-charter-revision/spec.md:96,101`: wrong line counts in the Deliverables list.**
The spec says INTENT is "461 lines" and CONTRIBUTING is "246 lines". The real counts are 463 and 261. Commit 92b53cf8 fixed these numbers, and later commits (7cbbd1e3, bfab2bb8) made them wrong again. Also, line 104 says the AGENTS.md change is "two bullets replaced, one line added", but the diff changes three bullets. Correct the counts, or drop the numbers so they can't go stale.

**MINOR-5 — `INTENT.md` Part 7 and `CONTRIBUTING.md` §Review ladder describe the review requirement differently.**
Part 7 says "At least two independent reviews". §Review ladder says "Two independent AI reviews". They rank equally, so the wording should match. Either drop "AI" from the ladder or add it to Part 7.

### Nits

- `AGENTS.md:8` and `INTENT.md:362` are well past the ~72-column wrap used everywhere else in both files.
- `.gitignore:53-54`: `.hermes/*` is now ignored, yet `.hermes/plans/2026-09-24_151610-watcher-arming-self-check-and-ct-heal.md` is still tracked. Either untrack it (as commit 0d9a8318 intended for scratch files) or add an exception for `plans/`.
- `AGENTS.md:25-27` now says single-PR waivers live "only" in the spec's Errata and the PR body, but `docs/ROADMAP.md:141-143` also mentions the #396 waiver. That is just a pointer, and spec O10 accepts it, but the word "only" is slightly too strong.
- Spec §Non-goals says follow-up issues (a)–(c) were "filed alongside this PR" but gives no issue numbers. INTENT says gaps are "tracked in issues", so the numbers should be listed to make that checkable.
- The stale "INTENT rule 11: strict privacy mode cuts all networking" comments at `src-tauri/src/inference/mod.rs:439` and `src-tauri/src/librarian/synthesis.rs:380` are already listed as a follow-up. That's fine.

**Verdict:** REQUEST CHANGES. MINOR-1 through MINOR-5 can be done in the same fold-in round, but the E3 wording (MAJOR-1) must be fixed before merge.