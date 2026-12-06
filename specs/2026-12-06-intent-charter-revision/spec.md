# Spec — INTENT charter revision: PM-readable rewrite + CONTRIBUTING eviction

**Status:** Implemented (owner-approved 2026-12-06; merge held for owner)
**Lane:** thread 1574816807137841193 (Hermes HQ #general / CT repo kanban 1)
**Kind:** docs-only. No Rust/TS code, no schema, no CI-gated behavior changes.

## Problem

INTENT.md accumulated engineering-ledger content: issue numbers, SQL/matcher
mechanics, legacy tool names, migration numbers, dated per-PR benchmark
waivers, and CI gate mechanics — plus exactly one five-word privacy sentence
("Strict privacy mode cuts all networking") that is literally false. A
non-technical product owner cannot read the file end-to-end, and per-PR
waivers violate the INTENT-is-static rule (AGENTS.md, ruling 2026-11-04).

## Decision history (IOC series, 2026-12-06)

Three Opus 5.5 effort-high READ-ONLY consults (Claude session
`eea87058`, series $9.82; verdicts archived in the equational-wiki vault,
`records/investigations/2026-12-06-intent-revision/`):

1. **Consult 1** ($1.98/42t): proposed the 7-part PM-readable charter;
   controller re-verified 205 live "INTENT rule N" citations across 74 files
   (stronger than the consult's own 159/61) → rule numbers must never change.
2. **Consult 2** ($3.67/32t): evaluated the owner's alternative draft
   head-to-head against the live code. Found 12 factual errors in that draft
   (no "Standard/Connected" modes; "Strict cuts all traffic" false — loopback
   + local Ollama pulls; sync is plain-text one-way push to `DATABASE_URL`
   Postgres with no CT-added encryption; agent read auditing narrow —
   `wiki_*`/`wiki_context` best-effort on READ-ONLY connections silently
   fails; no project filter found on recall paths). Merged structure agreed.
3. **Consult 3** ($4.17/1t): confirmation pass emitting the final text; found
   and fixed one wording defect (rule 14 "never break" vs the required
   fail-closed refusals — now: refuse, say so, stop only that one action).

Two consecutive consults agreed on the merged design → convergence bar met.
The owner approved all ten open items (O1–O10) plus four execution folds on
2026-12-06, message `1579096163645395096`.

## Owner rulings in force

- **O1** Read-audit: INTENT promises full auditing (11.8); the gap closes via
  a follow-up issue, not by weakening the promise.
- **O2** Rule 8 project isolation stays target-state; enforcement gap → issue.
- **O3** 11.5 sync wording approved ("CT adds no encryption; protect the sync
  database the way you protect the brain"); "devices converge" is target
  state; false UI copy → issue.
- **O4** Rule 12 keeps its number as a stub (5 live citations).
- **O5/O6** New rules 13 (live brain) and 14 (degrade, never break, never
  silent) adopted; old rule-15 proposal folded into rule 10.
- **O7** Rule 4 incorporates the #346 contradiction rulings.
- **O8** Restorations: rule-10 recall-match confirmation prompt, rule-5
  open-decision sentence, rule 6 "never approves", both out-of-scope items.
- **O9** ONE `CONTRIBUTING.md` (§Change process, §Review ladder, §Benchmark
  gates, §Standing exceptions, §Mechanics by rule), incorporated by reference
  in INTENT's preamble and AGENTS.md's authority chain; ranks above specs;
  changes only by owner-approved PR.
- **O10** The 2026-12-05 #396 waiver is dropped from all standing files (it
  lives in that spec's Errata, the PR #439 body, and `docs/ROADMAP.md`).

Owner execution folds (message `1579096163645395096`):

1. CONTRIBUTING rule-13 bullet: "The app and the agent tools (MCP and `ct`
   CLI) are the only supported entry points; agents and scripts never touch
   vault deposit folders or `brain.db` out of band."
2. CONTRIBUTING rule-8 bullet: add the `ct` CLI twins
   (`ct wisdom contradictions`, `ct wisdom signatures`) to the all-project
   read views (verified present on origin/main, `tools/src/cmds.rs:3094,3119`,
   issue #440).
3. INTENT Part 7 gains a fourth bullet: "**Privacy boundaries.** Changes that
   add or alter network paths prove that Strict mode makes no remote
   connections." (mirrors CONTRIBUTING gate G5).
4. AGENTS.md/README.md sweep: no stale section-name or line-number references
   exist (verified 2026-12-06); README cites "INTENT rule 1" by number and
   rule numbers are permanent.

## Citation continuity

Rule **numbers** are permanent (INTENT preamble policy); **titles may evolve**
— rules 2, 4, 10, 11 and 12 were retitled in this rewrite, and rule 11's old
content survives as clause 11.10, so existing "rule 11" citations still land
on the privacy subject matter. Rules 1–12 map to themselves (11 gains clause
numbers, 12 becomes a stub). Rules 13–14 are new; nothing previously cited
them. The two pre-existing "rule 14" strings (`specs/2026-12-01-label-harvest/spec.md:55`,
`synthesis.rs:9816`) are spec-local parser rules, unrelated; the loose "Rule 13" in
`specs/2026-12-03-contradiction-precedence/investigation.md:97` is historical
investigation prose, not a governing cite, no file change. The step numbers of
the old "How changes are made" section do not survive; they were never cited
as rules, and that section maps to CONTRIBUTING §Change process, §Review
ladder and §Benchmark gates, while old "Out of scope" maps to INTENT Part 6.
Existing specs that cite those section names (e.g. `specs/2026-12-01-fresh-brain-scheme-activation/spec.md:980`,
`specs/2026-11-28-wisdom-brief/spec.md:61`) are historical records and are
deliberately not edited; this mapping is the lookup table. INTENT is cited by
rule number or part name, never by line number.

## Deliverables

- `INTENT.md` — full rewrite: Parts 1–7; rules 1–14; privacy
  clauses 11.1–11.10 verified against `src-tauri/src/privacy/{mod,enforce}.rs`
  and the privacy UI strings; target-system caveats where behavior is
  aspiration (11.5 sync encryption note, rule 5 convergence, rule 8 filter).
- `CONTRIBUTING.md` — new file: §Change process, §Review ladder,
  §Benchmark gates G1–G5, §Standing exceptions (E1–E3 — E2/E3 recorded from the
  contradiction-precedence spec per review; the #396 waiver is
  NOT carried over), §Mechanics by rule (all evicted detail, arranged by rule
  number, including the former rule-12 body, engine verbs, migration notes,
  identity stamps, decision-history pointer).
- `AGENTS.md` — authority-chain edits (bullets replaced and extended).
- `.gitignore` — ignore work-session scratch (`.hermes/*`) while
  keeping the deliberately tracked review/plan archives
  (`.hermes/reviews/`, `.hermes/plans/`) addable; the scratch files
  themselves were untracked in the review fix.
- `README.md` — add the Company in a Box tutorial link
  (https://equationalapplications.github.io/company-in-a-box-tutorial/) to the
  Integrations section (owner directive 2026-12-06; CTI was already linked
  there, the tutorial was not referenced anywhere).

## Non-goals / follow-ups (issues filed alongside this PR, not in it)

- (a) #445 — Read-audit fail-closed gap: non-`curated_*` tools attempt the audit
  write on READ-ONLY connections (`tool_dispatch.rs:1712-1718`,
  `mcp_server.rs:419-433`, `lib.rs:455-472`); `wisdom_pending` /
  `wisdom_deposit_status` write none. Sequencing: a writable audit connection
  must exist BEFORE refusal-on-failure is switched on, or every bridge/
  `wiki_*` read fails.
- (b) #446 — Rule 8 recall filter: no `works/<project>/` enforcement found on recall
  paths.
- (c) #447 — Privacy UI copy: Connected card's "nothing syncs" and Ephemeral modal's
  "embeddings remain local" are false under configured sync / non-local
  embeddings.
- Opportunistic (not blocking): `src-tauri/src/privacy/mod.rs:2` cites
  `docs/superpowers/plans/2026-07-06-privacy-modes.md`, which does not exist
  at that path.
- Stale comment quotes of the removed sentence (review MAJOR-3, follow-up
  **[#449](https://github.com/equationalapplications/curated-thoughts/issues/449)**):
  `src-tauri/src/inference/mod.rs:439` and
  `src-tauri/src/librarian/synthesis.rs:380` still say "strict privacy mode
  cuts all networking"; reword to cite rule 11.1/11.2 in a comment-only
  follow-up PR, keeping this one docs-only.

## Gates

Docs-only: no benchmark gate applies (no behavior, wire, or store change).
§Review ladder applies (two independent AI reviews; CI). Rungs per
the 2026-11-27 ruling: Opus rung = fresh-session Opus 5.5 effort-high;
GLM rung replaced (as that ruling allows) by a second Claude review =
Fable 5.2 effort-high design+code review **plus** the `/code-review`
leg (`pr-review --model sonnet --review-depth xhigh`). CodeRabbit
rounds are triaged per-head alongside, not counted as a rung. Reviewer
runs archived under `.hermes/reviews/2026-12-06_pr448/` (tracked);
fold receipts in the PR
thread. Cycle-1 verdicts: Opus REQUEST CHANGES (all folded),
Fable REQUEST CHANGES (all folded); cycle-2 re-reviews on the amended
tree.
