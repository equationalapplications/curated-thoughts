# ROADMAP — what gets built, in what order

> **ROADMAP.md** · v1.1 · 2026-12-01 ·
> Authority: derived from [INTENT.md](../INTENT.md) and the live list of
> open issues in this repository on the date above. The nine-step
> sequence was proposed by an independent Opus consult (IOC) and
> adjudicated by Equational Applications' engineering AI (Tessera), and
> **approved by Kurt VanDusen on 2026-12-01** (on the record in the
> company vault, decision log
> `records/decision-logs/2026-12-01-ct-roadmap-pr426-owner-rulings.md`).
>
> v1.1 amendment (2026-12-01): the owner approved the sequence and ruled
> all eleven open questions in the same sitting (same decision log,
> entries D1–D13, plus the D7 extension), then added two follow-up
> rulings from the review rounds that evening (the D5 amendment and
> D14; the log carries entries D1–D14, plus the D7 extension). The open-questions section
> became the owner-rulings record, the affected gates name their
> ruling, and the working-memory spec-folder cleanup folded in here
> (D7). No order change.
>
> This file is the plan's status carrier (Kurt, 2026-11-05; ratified and
> recorded in the company vault, session record
> `2026-11-05-roadmap-status-ratification`). Steps carry
> dated done marks here; INTENT.md stays static and never records
> progress (Kurt, 2026-11-04, see AGENTS.md). Changing the order is an
> amendment: say so in the pull request, don't drift.

## How status works in this file

- **Promise class** (open steps only, required):
  **BINDING** (ruled — it will be built, in the priority order defined
  below),
  **PLANNED** (decided — awaiting its slot),
  **EXPLORATORY** (a spike or an open question).
  The owner approved the sequence on 2026-12-01, so the classes are in
  effect as proposed. The earliest ruling was #410 in step 4, whose fix
  shape the owner approved on 2026-11-28.
- **Gates, not dates.** Each step names what must be true before it
  starts. No step carries a forecast date.
- **Done mark**: when a step completes, dated line(s) go under its
  heading — `Done — merged YYYY-MM-DD, PR #N, spec <link>` — written only
  in a pull request that works on the step: a pre-merge commit in the
  completing PR, or the same in an absorbing PR for its part — never the
  post-merge follow-through commit on main, which touches the spec
  folder only (AGENTS.md lifecycle).
  Dates are Eastern. The date is the merge day; a done mark written
  before the merge records the day it expects, and a line whose date
  turned out wrong is corrected in the next pull request that works on
  this file. A step that ships as several pull requests lists
  several; when one pull request absorbs part of a step, its pre-merge
  commits may carry a dated per-issue line under that step. Never a
  status-only pull request.
- **Past tense only.** This file records facts that are already true,
  never forecasts. A step's body freezes when the step is done; the
  shipping story lives in the spec and the recorded decision history,
  not here.
- **Order.** The step numbers are priority, not a strict sequence: a
  lane may start any step whose gate is met, and when several are
  gate-ready the lowest-numbered one goes first. Changing the order is
  an amendment: say so in the pull request, don't drift.
- **Precedence** when surfaces disagree: `main` (the code) → the step's
  spec → this file → the vault record. INTENT.md sits above all of them
  on *intent*. This ordering governs status facts; for owner rulings,
  the decision log's verbatim text wins over this file's summary; a
  conflict with the log returns to the owner (as the D5 amendment did).

Curated Thoughts (CT) is a private, local-first second brain. Files go
into the **vault** (the folder CT reads). The **Active Librarian** turns
them into short facts in the **brain** (CT's database), and those facts
form the **wisdom layer** that agents recall. This file turns INTENT.md
into an ordered plan for the open issues.

## Standing items (not steps)

- **Release-build alignment gate (#307).** A cheap check on every pull
  request that the app's npm packages and Rust crates are on matching
  versions. *Why:* it catches the "green pull request, empty release"
  failure before a release, not after. *Current state:* not built. Only
  `build.yml` runs the Tauri release build; pull-request CI has no
  npm↔crate alignment check. **PLANNED** until it lands, then a
  permanent gate.
- **Spec-folder tidiness.** `plan.md` + `LEDGER.md` are archived in-tree
  with their PR and are NOT deleted pre-merge; after merge, a follow-through
  commit on main flips the spec's status line to `Implemented` (citing the
  merge commit), so every merged spec's status line tells the truth
  (AGENTS.md lifecycle, amended by #462 — owner-approved 2026-12-08 in
  the PR #466/#467 sequence approval, Discord msg 1579908570978324594:
  "AGENTS.md updated
  to codify keeping `plan.md`/`LEDGER.md` archived in-tree + post-merge
  `Status → Implemented (<merge_sha>)`"). *Why:* a stale "Draft" misleads
  the next reader about what shipped. *Current
  state:* the three known violations were corrected under the prior
  transient-scaffolding rule in PR #426 (owner ruling D7 of 2026-12-01,
  extended by the owner in the same session to the engine9x folder; the
  third folder rests on the then-current AGENTS.md lifecycle rule and was found by
  the Fable round): `specs/2026-11-13-working-memory-age/` — honest status line,
  plan and ledger deleted; `specs/engine9x-followups/` — ledger deleted,
  status line records PR #379 merged 2026-11-25 Eastern (`02f05b8e`);
  and `specs/2026-11-28-expo-llm-wiki-9.20-bump-fmt-ci/` — status line
  corrected to PR #411's 2026-11-28 Eastern merge, found by the Fable
  round with the same stale line the other two had. Later spec folders
  (from #456 on) archive their plan and ledger in-tree with post-merge
  status flips; the #462 amendment codifies that practice rather than
  the old deletion rule.

## The plan

### Step 1 — Recall works on a fresh install

*Why here:* it is already in progress, and it carries the flagship
promise — facts arrive on their own — for users on default settings.
Today a fresh brain returns nothing from recall until a manual step.

**Gate:** none for #414. #415 waits on two things: the macbook-01
LaunchAgent being restarted (so local Ollama is available to measure
against), and #414 merging, because #415's local floors depend on the
scheme #414 sets up.
**Absorbs:** #414 (fresh brains read raw while every writer stamps
instr1), #415 (calibrate the local `nomic-embed-code` recall cutoffs).
**Promise:** **BINDING**.

#414 note (dated fact, 2026-12-01): tasks 1–2 of its implementation were
accepted that day on branch `lane-414-fresh-brain-scheme`, which lives in
the lane worktree (not on origin); no pull request existed then.

#414 — Done — merged 2026-12-04, PR #432, spec specs/2026-12-01-fresh-brain-scheme-activation/spec.md

### Step 2 — Strict privacy and agent trust boundaries hold

#393 — Done — merged 2026-12-03, PR #437, spec specs/2026-12-03-strict-embed-gate/spec.md

#327 — Done — merged 2026-12-05, PR #441, spec specs/2026-12-04-pty-human-verification-gate/spec.md

*Why here:* INTENT rules 11.1–11.2 promise that Strict mode makes no
remote connection, and outbound embedding calls and call-time text
generation broke that. Rules 1 and 9 (agents never write facts
directly; agents only add files to their deposit folder) are safety
rules too.

**Gate:** #363 items 1–4 shipped in PR #434, and #397 can start now. The
embedding cut (#393)
shipped in PR #437; the Strict-card copy flipped in it (D5, amended
2026-12-01), atomically with that final networking cut, and the pull
request carries the no-egress check — `src-tauri/tests/strict_no_egress.rs`,
a test audit showing no REMOTE networking under Strict (loopback sites
are exempt per the survey table), keyed to INTENT rules 11.1–11.2
(Strict makes no remote connection), with #393 plus #363 items 1–4 as
the known set. #396 is ruled a bug: the deposit ledger advances on
successful synthesis (D11); the ledger change touches ingest records, so
it runs INTENT's two-machine benchmark too.
#396 — Done — merged 2026-12-05, PR #439, spec
specs/2026-12-04-396-kick-ledger-advance/spec.md (two-machine benchmark
waived by owner ruling 2026-12-05, recorded in the spec Errata and PR
body).

#442/#331/#396 follow-up (synthesis ledger honesty) — Done — PR #477
(spec specs/2026-12-08-synthesis-ledger-honesty/spec.md), pre-merge done
mark 2026-12-09 in the completing PR; owner granted the §11 two-machine
benchmark waiver and the Draft→Ready flip 2026-12-09 (Discord msg
1580332408295657663; waiver recorded in the spec Errata and the PR body
appendix). This done mark records the expected merge day (2026-12-09);
the post-merge follow-through commit on `main` touches the spec folder
only (status flip; AGENTS.md lifecycle).

#327's item 2
is ruled (D12): the goal is blocking PTY-driven automation of
`ct proposals review`, and the must-not-break set is legitimate human
sessions over `tmux`, `ssh`, and standard terminal emulators — they are
PTYs too. The existing `is_terminal()` check already ships and its own
comment says a PTY-allocating agent defeats it, so the gate is: the spec
must name a concrete signal that separates agent PTYs from human PTYs,
and return to the owner if none is robust.
**Absorbs:** #363 (items 1–4; item 5 moves to #393), #393, #397, #396,
#327.
**Promise:** **BINDING**.

### Step 3 — Cheap tidy-ups from past reviews

#296 — Done — merged 2026-12-12, PR #492, spec specs/2026-12-11-tidyups-296-297-367-486/spec.md (queue modal width; issue closed outright by PR #492 — the summaries half is settled by the Step-3 Gate text, not left open on the issue)

#297 — Done — merged 2026-12-12, PR #492, spec specs/2026-12-11-tidyups-296-297-367-486/spec.md

#367 — Done — merged 2026-12-12, PR #492, spec specs/2026-12-11-tidyups-296-297-367-486/spec.md (items 2, 3, 4, 5, 7 and 8 built; items 1, 6, 9 and 10 recorded under "Outside the steps")

*Why here:* small fixes that are already ruled; doing them early stops
review leftovers from piling up.

**Gate:** #297, #296's UX half and #420 start now — #420's parent, PR
#418, has merged, and D8 settles #296's summaries half. #390, #367 and
#351's condition start now too; #324 needs a short spec first. #354's
doc corrections fold into PR #426 (D7); its residual
ask — opt-in to search older records — spun out to #465 (2026-12-08);
#465 closed as not planned by owner ruling 2026-12-11. #351 joins only
if one green CI log shows the test still fails; otherwise it closes.
**Absorbs:** #420, #390 (plus the one leftover from #376: engine
columns lost on wipe-and-reinsert; #390's item 4 is "keep as-is" and
drops out of scope), #367, #324, #297, #296, #465 (the #354
residual ask; closed as not planned by owner ruling 2026-12-11), and
#351 conditionally.
**Promise:** **PLANNED**.

### Step 4 — Reconcile never throws away good facts

#410, #480 — Done — merged 2026-12-12, PR #491, spec specs/2026-12-11-issue-410-480-reconcile-quote-resolution/spec.md (#480 folded into the #410 spec by owner ruling 2026-12-11; #341 stays parked)

Residual (PR #491, spec Errata): split `ct reconcile` silently discards `--confirm-drift`/`--waive-drift`; Wave B's #341 lane should fold or pin those flags on the same surface.

*Why here:* **reconcile** is the Librarian's upkeep job (part of it was
formerly called "heal"). Today its sweep can retire many facts at once even though
the text they quote still exists in their source file. That is the
largest live risk to the brain's data.

**Gate:** every ingest or reconcile change in this step runs INTENT's
two-machine benchmark (only the ingesting machine retires a fact). The
heal → reconcile rename lands as the first commit of the step's first
pull request (D6) — covering the Librarian job's names everywhere they
appear: docs, user-facing messages, spec text, and the app UI (including
the "Heal Database" button and the database heal pass, named in
`CONTRIBUTING.md` §Mechanics by rule). The CLI edge is ruled
(2026-12-01, D14): the Librarian database sweep moves
moves to its reconcile-facing command (`ct reconcile`), with `ct heal`
kept as a non-breaking deprecated alias pointing at it; the ontology
repair section splits onto its own explicitly named subcommand;
the `ct heal` gloss in `CONTRIBUTING.md` §Mechanics by rule already
reflects this ruling; this step lands the CLI migration so code and
charter match; and persisted DB/event identifiers (such as the
`healed` event kind in the events table) are historical storage schema —
stored event strings are not migrated or renamed. The spec states
whether the deprecated alias still runs the ontology section, or the
question returns to the owner. #410's Step-0 dry run ran on 2026-12-11,
before any code change: the old rule doomed 23 of 206 live facts, and
all 23 resolve by quote (spec Errata). #341 needs the owner to pick option (a), (b) or (c).
#331's retry policy is ruled (D9): stamp a "dropped" marker, auto-retry
once, park the document for human review after a second failure — its
spec encodes that. #413 moved to step 7 by owner directive (2026-12-03).
#410 goes before #341 because they change the same code.
**Absorbs:** #410, #480 (folded into the #410 spec by owner ruling 2026-12-11), #341, #331.
**Promise:** **BINDING** for #410 (fix shape owner-approved
2026-11-28); **PLANNED** for #341 and #331 inside the step.

### Step 5 — The rejected-proposal test set is trustworthy

#422 — Done — merged 2026-12-03, PR #435, spec specs/2026-12-02-issue-422-gate-fidelity/spec.md

#423, #424 — Done — merged 2026-12-11, PR #489, spec specs/2026-12-10-issue-423-424-365-commit-side-contract/spec.md (with the owner-directed #390 fold; #390 closes with this PR — items 4–6 remain parked, documented in the PR closing note)

*Why here:* PR #418 shipped a benchmark built from rejected Librarian
proposals, and its labels are only as good as these fixes. The fixes
need a schema change on the side that records decisions, so they come
after the safety steps.

**Gate:** the #423 recording shape is decided (owner ruling 2026-12-10:
the commit refuses a decision set that omits a live item, erroring inside
the IMMEDIATE transaction; the recording contract + skipped-item identity
land via PR #489's spec). The #422 truncation contract is decided (owner
ruling 2026-12-02, option 1: the loaders check key phrases against the
4,000-character window the model sees;
`specs/2026-12-02-issue-422-gate-fidelity/`). The owner had deferred
#423 and #424 out of #418 on 2026-12-01; the ruling is recorded on the
issues themselves (#423 and #424 both carry "Owner ruling (2026-12-01) …
DEFERRED").
**Absorbs:** #422, #423, #424.

### Step 6 — Switching vaults and renaming areas leave nothing stale

#365 — Done — merged 2026-12-11, PR #489, spec specs/2026-12-10-issue-423-424-365-commit-side-contract/spec.md (this PR absorbs #365's part; #380 stays open). Scope narrowed per owner ruling (msg 1580973420177391717, Option b): the sweep covers entity-anchored / update proposals only — pending `new_entity` proposals (NULL `entity_id`) are NOT swept; that residual is documented in the spec's Errata (r3 2026-12-11 + the ruling entry).

*Why here:* these are integrity edges that need design choices first;
neither is urgent.

**Gate:** #380 needs a choice among its design options (a), (b) and
(c); PR #389 fixed only the restore path, not the live-writer window.
#365 is ruled (D10): sweep pending proposal payloads at rename time;
the commit step stays config-free.
**Absorbs:** #380, #365.
**Promise:** **PLANNED**.

### Step 7 — The Librarian applies replacements by fixed rules

Done — merged 2026-12-04, PR #438, spec specs/2026-12-03-contradiction-precedence/spec.md

*Why here:* **supersession** — marking an old fact as replaced instead
of deleting it — and contradiction handling are the core of the
Librarian's job (rule 4). The owner ruled the #346 conflicts on
2026-12-01: rule 4 stands — agent notes can never auto-retire
human-attested/confirmed facts, so contradictions against human-tier
facts route to the proposal queue, and #346's automatic supersession is
scoped strictly to agent-vs-agent (D2). #346's contradiction-strict mode, if built, labels
and surfaces but never withholds delivery; rule 10 stands unchanged
(D3). No INTENT amendment is needed.

**Gate:** a spec for #328 and #346 inside those rulings.
**Absorbs:** #328, #346, #413 (moved from step 4 by owner directive,
2026-12-03).
**Promise:** **PLANNED**.

### Step 8 — Many machines, project scoping, and the remaining INTENT gaps

*Why here:* large and research-shaped. Ingest and reconcile changes
here must pass INTENT's two-machine benchmark (only the ingesting
machine retires a fact; the same file ingested twice makes no
duplicates).

**Gate:** #330 splits into one piece per INTENT rule as each piece is
picked up. #329 travels with #330's rule-5 piece, the record of which
machine ingested each fact, because they share that root cause.
**Absorbs:** #329, #330 (its "only `ct wisdom match` skips superseded
facts" line is out of date — PRs #404 and #407 fixed it).
**Promise:** **EXPLORATORY**.

### Step 9 — Fast search at large scale

*Why here:* expensive research, and the charter defers it: the design
target is about 10,000 live facts, and approximate nearest-neighbor
search "can wait until about 100,000" (`CONTRIBUTING.md` §Mechanics by
rule, Librarian naming and scale).

**Gate:** ruled (D4): exploratory — a feasibility spike for `sqlite-vec`
may start now; no production switch until about 100,000 facts.
**Absorbs:** #412.
**Promise:** **EXPLORATORY**.

### Outside the steps

- **Landing with PR #426's merge** (already fixed by merged work, so no
  step): #382 and #385 (PR #389), #326 (PR #407), #376 (PRs #379, #395,
  #402; its one leftover moves to #390), #356 (PRs #408 and #417; the
  rest is #414 and #415).
- **Closed by owner ruling (2026-12-01, D13):** #125 — accepted risk per the
  2026-09-03 remediation spec (the owner confirmed after the full
  explanation; the race is real but unreachable, and the honest fix
  costs Medium effort for no exposure). Closes on PR #426's merge.
- **Known gap routed out of PR #490 by owner ruling (2026-12-11):** on the
  usable-generation-host path a typed ingest refusal is not consulted —
  `ingest_refusal` is dropped there, so a refused document can still end
  `ingested` (documented in code at the wisdom_deposit.rs downcast site and
  in the lane spec's Errata). Reachable only if a future change makes
  refusals reachable on that path (e.g. `force=true`). No tracking issue
  under the owner's burn-down freeze; surface it if that path ever opens.
- **Deferred from #367 by owner ruling (2026-12-11):** item 1 (the
  config reloads 2-4 times per synthesis, and its diagnostics reach
  the output unfiltered) and item 6 (§7 of
  `specs/2026-12-11-tidyups-296-297-367-486/spec.md`). Reason: the
  item-1 fix edits `src-tauri/src/librarian/synthesis.rs`, the
  re-entry surface of the sibling lane's #480. Item 6 shares the
  diagnostic-filter design. No tracking issue under the owner's
  burn-down freeze.
- **Optional, not built (#367 items 9 and 10, 2026-12-11):** item 9
  (harden the status-hub re-read) and item 10 (bound the dedupe set
  with a least-recently-used (LRU) policy). Recorded only.
- **Deferred from PR #492's T4 review fold (2026-12-12):** re-arm
  spacing — `last_attempt` is stamped at attempt START
  (`src-tauri/src/lib.rs`, watcher re-arm monitor), so on a vault whose
  pre-lock reconcile exceeds a gap the early attempts run back-to-back.
  Bounded at five attempts and already spec'd (`specs/2026-12-11-tidyups-296-297-367-486/spec.md`
  §3.3), so shipped as-is; the follow-up would stamp at attempt end to
  restore the intended spacing. Found by the T4 Fable review (m3); no
  tracking issue under the owner's burn-down freeze.

## Owner rulings (2026-12-01)

All eleven questions were ruled by Kurt VanDusen on 2026-12-01, together
with his approval of the sequence. Full record: company vault decision
log `records/decision-logs/2026-12-01-ct-roadmap-pr426-owner-rulings.md`
(entries D1–D14, plus the D7 extension).

1. **#346 vs rule 4 (D2).** Rule 4 intact: agent notes never auto-retire
   human-attested/confirmed facts; contradictions against human-tier
   facts route to the proposal queue; #346's automatic supersession is
   scoped strictly to agent-vs-agent.
2. **#346 strict mode vs rule 10 (D3).** No delivery gating, ever:
   recall always flows; strict mode, if built, is visible flags, not a
   hold.
3. **#412 vs the scale target (D4).** Step 9 stays exploratory: a spike
   is allowed now, no production switch until about 100,000 facts.
4. **#393 / Strict card copy (D5, amended 2026-12-01).** The card copy
   flips atomically with the pull request that closes the LAST remaining
   Strict-mode networking path (#393 plus #363 items 1–4) — one pull
   request or several small ones; it never flips before the last cut.
   Flipped in PR #437 (merged 2026-12-03), the last Strict-mode
   networking cut, with the no-egress check
   `src-tauri/tests/strict_no_egress.rs`.
5. **heal → reconcile rename (D6).** First commit of step 4's own pull
   request.
6. **#354 cleanup (D7).** Folded into PR #426; the residual
   ask (opt-in to search older records) stays tracked by #354 in step 3.
   (Dated note 2026-12-08, PR #466: #354 closes with that PR; the
   residual ask now tracks #465.)
7. **#296 summaries (D8).** Agent-written session summaries stay agent
   tier and never surface in the human confirm queue.
8. **#331 retry policy (D9).** Stamp a "dropped" marker, auto-retry
   once, park the document for human review after a second failure.
9. **#365 (D10).** Sweep pending proposal payloads at rename time; the
   commit step stays config-free.
10. **#396 (D11).** A bug: the deposit ledger advances on successful
    synthesis.
11. **#327 item 2 (D12).** Block PTY-driven automation of
    `ct proposals review`; require an interactive terminal and log
    refused attempts, preserving legitimate human sessions over `tmux`,
    `ssh`, and standard terminal emulators — they are PTYs too; do not
    treat only `/dev/tty*` hardware consoles as human.
12. **`ct heal` CLI edge (D14).** The sweep moves to `ct reconcile`
    with `ct heal` kept as a non-breaking deprecated alias; the ontology
    repair section splits onto its own explicitly named subcommand;
    the `ct heal` gloss in CONTRIBUTING §Mechanics by rule already
    reflects D14; step 4 ships the CLI migration; persisted DB/event
    identifiers (the `healed` event kind) are historical storage schema
    and are never migrated or renamed.

## Where progress goes

When a step completes, its dated done mark is written under its heading
here, only in a pull request that works on the step — a pre-merge commit
in the completing PR, or the same in an absorbing PR for its part —
never in a separate status pull request, and never in INTENT.md.
