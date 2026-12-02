# ROADMAP — what gets built, in what order

> **ROADMAP.md** · v1.0 · 2026-12-01 ·
> Authority: derived from [INTENT.md](../INTENT.md) and the live list of
> open issues in this repository on the date above. The nine-step
> sequence was proposed by an independent Opus consult (IOC) and
> adjudicated by Equational Applications' engineering AI (Tessera). It is
> **pending Kurt VanDusen's approval**; until he approves it, the order
> below is a proposal, not a ruling.
>
> This file is the plan's status carrier (Kurt, 2026-11-05; ratified and
> recorded in the company vault, session record
> `2026-11-05-roadmap-status-ratification`). Steps carry
> dated done marks here; INTENT.md stays static and never records
> progress (Kurt, 2026-11-04, see AGENTS.md). Changing the order is an
> amendment: say so in the pull request, don't drift.

## How status works in this file

- **Promise class** (open steps only, required):
  **BINDING** (ruled — it will be built, in this order),
  **PLANNED** (decided — awaiting its slot),
  **EXPLORATORY** (a spike or an open question).
  In v1.0 the classes are the ones the IOC proposed. They take effect
  when the owner approves the sequence. The one exception is #410 in
  step 4, whose fix shape the owner already approved (2026-11-28).
- **Gates, not dates.** Each step names what must be true before it
  starts. No step carries a forecast date.
- **Done mark**: when a step completes, one dated line goes under its
  heading — `Done — merged YYYY-MM-DD, PR #N, spec <link>` — written only
  in the pull request that completes the step, in its cleanup commit.
  Never a status-only pull request.
- **Past tense only.** This file records facts that are already true,
  never forecasts. A step's body freezes when the step is done; the
  shipping story lives in the spec and the recorded decision history,
  not here.
- **Precedence** when surfaces disagree: `main` (the code) → the step's
  spec → this file → the vault record. INTENT.md sits above all of them
  on *intent*.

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
- **Spec-folder tidiness.** No `plan.md` or `LEDGER.md` stays on `main`
  after a merge, and every merged spec's status line tells the truth
  (AGENTS.md lifecycle). *Why:* a stale "Draft" or a leftover ledger
  misleads the next reader about what shipped. *Current state:* two live
  violations. `specs/2026-11-13-working-memory-age/` still says
  "Status: Draft" and keeps its `plan.md` and `LEDGER.md` (#354).
  `specs/engine9x-followups/LEDGER.md` is still on `main`, and its spec
  still says "awaiting owner merge" although PR #379 merged. This is a
  watch item; fixing either needs the owner's ruling (open question 6).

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

#414 in progress: Tasks 1–2 accepted on branch
`lane-414-fresh-brain-scheme`, no PR yet.

### Step 2 — Strict privacy and agent trust boundaries hold

*Why here:* INTENT rule 11 says strict privacy mode cuts all networking,
and today outbound embedding calls and call-time text generation still
break that. Rules 1 and 9 (agents never write facts directly; agents
only add files to their deposit folder) are safety rules too.

**Gate:** #363 items 1–4 and #397 can start now. #393 needs a spec first
(a search-only fallback when embeddings are blocked). #396 and #327's
item 2 each need an owner ruling (open questions 10 and 11). When #393
lands, the Strict card wording changed in PR #394 flips back in the same
pull request (open question 4).
**Absorbs:** #363 (items 1–4; item 5 moves to #393), #393, #397, #396,
#327.
**Promise:** **BINDING**.

### Step 3 — Cheap tidy-ups from past reviews

*Why here:* small fixes that are already ruled; doing them early stops
review leftovers from piling up.

**Gate:** none for #420, #390, #367 and #324 (#324 needs a short spec
first). #420's parent, PR #418, has merged, so it is unblocked. #354
needs the owner's cleanup ruling (open question 6). #351 joins only if
one green CI log shows the test still fails; otherwise it closes.
**Absorbs:** #420, #390 (plus the one leftover from #376: engine
columns lost on wipe-and-reinsert; #390's item 4 is "keep as-is" and
drops out of scope), #367, #324, #297, #296, #354, and #351
conditionally.
**Promise:** **PLANNED**.

### Step 4 — Reconcile never throws away good facts

*Why here:* **reconcile** is the Librarian's upkeep job (its legacy name
is "heal"). Today its sweep can retire many facts at once even though
the text they quote still exists in their source file. That is the
largest live risk to the brain's data.

**Gate:** #410 waits on its Step-0 dry run — a count, taken before any
code changes, of how many facts the new rule would treat differently.
#341 needs the owner to pick option (a), (b) or (c). #413 and #331 each
need their own spec decision (open question 8 for #331). #410 goes
before #341 because they change the same code.
**Absorbs:** #410, #341, #413, #331.
**Promise:** **BINDING** for #410 (fix shape owner-approved
2026-11-28); **PLANNED** for #341, #413 and #331 inside the step.

### Step 5 — The rejected-proposal test set is trustworthy

*Why here:* PR #418 shipped a benchmark built from rejected Librarian
proposals, and its labels are only as good as these fixes. The fixes
need a schema change on the side that records decisions, so they come
after the safety steps.

**Gate:** the owner picks how decisions are recorded for #423 and the
truncation contract for #422 (cut the check to the 4,000-byte window the
model sees, or document it as a whole-document check). #424 waits on
#423's recording shape. The owner ruled on 2026-12-01 that #423 and #424
are deferred out of #418.
**Absorbs:** #422, #423, #424.
**Promise:** **PLANNED**.

### Step 6 — Switching vaults and renaming areas leave nothing stale

*Why here:* these are integrity edges that need design choices first;
neither is urgent.

**Gate:** #380 needs a choice among its design options (a), (b) and
(c); PR #389 fixed only the restore path, not the live-writer window.
#365 needs a ruling on whether the commit step may read config (open
question 9).
**Absorbs:** #380, #365.
**Promise:** **PLANNED**.

### Step 7 — The Librarian applies replacements by fixed rules

*Why here:* **supersession** — marking an old fact as replaced instead
of deleting it — and contradiction handling are the core of the
Librarian's job (rule 4). But the proposal in #346 conflicts with INTENT
as written, so INTENT must be amended first.

**Gate:** an INTENT amendment pull request that settles open questions 1
and 2; then a spec.
**Absorbs:** #328, #346.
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

*Why here:* expensive research, and INTENT defers it: the design target
is about 10,000 live facts, and approximate nearest-neighbor search
"can wait until about 100,000."

**Gate:** an owner ruling on open question 3; then a feasibility spike
for `sqlite-vec`.
**Absorbs:** #412.
**Promise:** **EXPLORATORY**.

### Outside the steps

- **Close when this roadmap lands** (already fixed by merged work, so no
  step): #382 and #385 (PR #389), #326 (PR #407), #376 (PRs #379, #395,
  #402; its one leftover moves to #390), #356 (PRs #408 and #417; the
  rest is #414 and #415).
- **Close after the owner's nod:** #125, as an accepted risk per the
  2026-09-03 remediation spec. No step until the owner confirms.

## Open questions for the owner

These gate parts of the plan. The steps named below cannot fully start
until each is ruled.

1. **#346 vs INTENT rule 4.** #346 lets a newer note replace an older
   fact automatically, protecting only direct corrections; rule 4 says
   replacing a human-tier fact (including facts from attested files)
   needs a person's acceptance. Amend INTENT or narrow #346. Unblocks
   step 7.
2. **#346's strict mode vs INTENT rule 10.** #346 wants some kinds of
   statement to need a person's signature before delivery; rule 10 says
   human approval "does not gate delivery." Needs an INTENT amendment,
   perhaps an opt-in per brain. Unblocks step 7.
3. **#412 vs INTENT's scale target.** INTENT defers fast approximate
   search until about 100,000 *facts*; #412 measured 20,000 *chunks*
   against a 250 ms p95 limit. Rule whether the threshold counts facts
   or chunks, and whether the 250 ms limit outranks the deferral.
   Unblocks step 9.
4. **#393 and #363 vs the shipped PR #394.** PR #394 made the Strict
   card say honestly that embeddings still leave the machine. Confirm
   that #393 must flip that wording back in the same pull request, so
   the app does not under-promise. Affects step 2.
5. **#341 and #410 vs #330's naming item.** INTENT retires the name
   "heal" in favor of "reconcile," but both step-4 issues and their
   specs still say "heal." Rule whether the rename comes before step 4
   or stays a separate cleanup. Affects step 4.
6. **#354 vs the AGENTS.md lifecycle.** AGENTS.md says the cleanup
   commit is never written after a merge, yet fixing the working-memory
   spec folder (and `specs/engine9x-followups/LEDGER.md`) is exactly
   that. Rule the form of the fix, and whether #354's opt-in to search
   older records is built or dropped. Unblocks #354 in step 3 and the
   tidiness standing item.
7. **#296's follow-up note vs rule 10.** The note says agent-written
   summaries should resolve at agent tier without reaching the person;
   rule 10 defines the confirmation queue as every fact the person has
   not confirmed. Excluding some kinds needs a ruling. Affects #296 in
   step 3.
8. **#331 vs the shipped PR #368.** PR #368 chose fail-and-retry only
   when every item in one area is dropped; doing that for every
   all-dropped output risks repeated model calls. Pick one retry rule
   for all drop kinds. Unblocks #331 in step 4.
9. **#365 vs the settled "Task-6" design.** Re-checking areas when a
   proposal is accepted means the commit step reads config, reversing a
   settled decision; the alternative, sweeping pending proposals on
   rename, needs locking the proposal path lacks. Pick one. Unblocks
   #365 in step 6.
10. **#396 vs #323's meaning.** If the deposit ledger is meant to record
    only failures, staying at `queued_watcher` is by design and only the
    docs change. Say which. Unblocks #396 in step 2.
11. **#327 item 2.** The pseudo-terminal route around the human-only
    `ct proposals review` still waits on the maintainer ruling the issue
    asks for. Unblocks #327 in step 2.

## Where progress goes

When a step completes, its dated done mark is written under its heading
here, only in the pull request that completes the step, in that pull
request's cleanup commit — never in a separate status pull request, and
never in INTENT.md.
