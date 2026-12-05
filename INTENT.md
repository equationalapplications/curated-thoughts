# INTENT — Curated Thoughts

**Read this file first.** It explains why Curated Thoughts (CT) exists, the
rules it must follow, what it deliberately does not do, and how changes are
made. If this file and another document disagree, this file wins on
*intent* (what we are trying to do) and the specs win on *detail* (exactly
how).

This file is static. It states what CT is and must be — not what has
shipped. It carries no status lines and no delivery progress:
implementation status lives in the spec's status line and LEDGER while
in flight, and in the delivery records after merge. Everything below is
written as the target system; where the code does not yet match, the gap
is tracked in issues and specs, never here.

## Why CT exists

CT is a private, local-first "second brain." It is built for people whose
words are the final say on their work (engineers, product managers,
authors) and for the AI agents that work for them.

You put raw material in as ordinary files. A component called the **Active
Librarian** reads those files and turns them into short, trustworthy facts
(the "wisdom layer"). Any agent, even a weak one, can then recall those
facts. The goal is that good structure does the work, so agents don't need
to be clever.

There are two ways in, both over the same pipeline:

- **The app** — friendly, for any author writing anything.
- **The agent tools** — the MCP sidecar and the `ct` command line, tuned
  for software development. In this file, "agent tools" always means both.

## Glossary

- **Vault** — the folder of real files that CT reads.
- **Brain** — CT's database of facts built from the vault.
- **Wisdom layer** — the curated facts agents recall.
- **Deposit** — an agent saving knowledge as a new file in the vault.
- **Ingest** — the Librarian reading a file and turning it into facts.
- **Reconcile** — the Librarian's upkeep: removing facts whose source file
  is gone, flagging inconsistencies, applying supersessions. ("Heal" is
  the legacy name for part of this; see below.)
- **Tier** — how much a fact is trusted: *human* (a person stands behind
  it) or *agent*. (Not the database's `tier` column — `fact`/`wisdom`/none
  — used for ranking.)
- **Attestation** — a record that a person confirmed a file's exact
  content.
- **Attestation of record** — the `stated_attestations` row for a
  `stated/` file, mirrored to the vault.
- **Attribution** — the speaker recorded at deposit time when an agent
  relays a person's statement.
- **Confirmation** — a per-fact human vouch made in the app's confirmation
  queue.
- **Provenance** — how a fact earned its tier: `librarian_inferred`
  (agent), `user_stated` or `user_confirmed` (human), `immutable_document`
  (document-derived, unassigned).
- **Supersession** — marking an old fact as replaced by a newer one,
  instead of deleting it.
- **Recall** — looking up facts relevant to a question.
- **Injection** — facts automatically added to an agent's context at the
  start of a session (done by CTI, below).
- **ISF** — `immutable-source-files/`, the vault folder for source files.
  Agent deposits go in `immutable-source-files/agents/`.
- **CTI** — curated-thoughts-integrations, a separate repo that delivers
  wisdom into agent sessions using `ct wisdom match`.
- **System One** — small, fast, cheap models that make typed yes/no or
  category judgments (classification). They are part of CT's architecture.
  Two are named:
  - **Jev** — a System One model.
  - **Laya** — an open-weight System One model for fast, cheap
    classification.
- **Migration 13** — the wiki-engine database change that added fact
  history columns (`valid_from`, `valid_to`, `superseded_by`); CT's copy is
  its schema migration V24.

## The rules

### 1. Agents never write facts directly

Agents add knowledge only by depositing a file (`wisdom_deposit`). Only the
Librarian reads those files and turns them into facts. No agent tool may
add, change, approve, or archive facts in the database. The old tools that
did this (`curated_add_wisdom`, `curated_update_wisdom`,
`curated_proposal_decide`, `curated_archive_wisdom`) must not return.

*Why:* everything in the brain should trace back to a file, and the
Librarian should be the single gatekeeper.

### 2. A fact is human-trusted only if a person vouched for it

A file earns the human tier only when the app has recorded an attestation
for its exact content. Attestations are written only by the app, never by
agent tools. A fact also earns the human tier when the person confirms it
in the app's confirmation queue. The confirmation records who confirmed it
and when on the fact itself and stamps its provenance `user_confirmed`.
Confirmations, like attestations, are written only by the app, and each
has a durable record (`stated/.attestations.jsonl`, `.confirmations.jsonl`).
The app has no direct `user_stated` write: statements typed in it are
captured as `stated/` files and ingested through the Librarian, so they
gain evidence. Every file without an attestation is treated as
agent-written, no matter which folder it sits in.

*Why:* CT can't tell who wrote a file by looking at it, so it requires
proof instead of guessing. Through the normal tools an agent cannot create
that proof. If one goes around them, the mismatch between the file and its
recorded origin can be detected.

Human files that predate attestation are attested once in bulk. Facts
wrongly stamped as human-stated (`user_stated`) are re-ingested as agent
facts and superseded.

### 3. A deposit shows as "pending" until it has been processed

Depositing a file immediately asks for that file to be ingested. Until
ingest finishes, `wisdom_deposit_status` reports it as pending, or says
there is no ingest host if this machine can't process files. Recall and
injection never read files that haven't been ingested. The one exception
is `wisdom_pending`, a separate read-only list of unprocessed deposits,
which is never mixed into recall results.

A fact that has been ingested but not yet confirmed by a person is not
pending. It is live, recallable, and labeled with its provenance, as
per-hit `source_type` and `verified` labels;
`wisdom_pending` never lists it.

*Why:* agents should get an honest answer ("not ready yet") rather than
half-processed knowledge.

### 4. Old facts are superseded, not deleted, and only humans overrule humans

An agent retires a fact only by depositing a supersession file
(`wisdom_propose_supersession`). If the old and new facts are both agent
tier, the Librarian applies it automatically. If the old fact is human
tier, it becomes a proposal that only a person can accept, in the app.
Superseded means the engine's `supersede`/`expire`; it never means
`deleted_at`, which is the engine's forgotten state.

*Why:* history is kept, and an agent can never overwrite something a
person stands behind.

### 5. All of a person's machines share one set of facts

Facts sync between machines through the outbox. Each fact records which
machine ingested it, and only that machine may decide its source file is
gone. Fact IDs are computed from the file's path, its content, and the
fact's position in it, so two machines ingesting the same file produce the
same facts instead of duplicates. A machine never raises the trust tier of
a fact it received from another. Attestations sync along with the facts
they cover. How a machine should trust tiers it receives from another is
an open decision, deliberately not designed here.

*Why:* several machines should agree on one brain without fighting over
it.

### 6. The fast model judges; it never writes

System One models (Jev, Laya) give quick, cheap judgments: should this file be
ingested, is this fact relevant to this question. Every judgment is logged
so it can be evaluated. It never writes facts, approves anything, rewrites
questions, or decides trust. It is optional: recall works without it.

*Why:* a small model is useful for sorting, not for deciding what is true.

### 7. Recall says "I don't know" rather than guess

If the best match is weak, recall returns nothing rather than presenting a
poor answer with confidence. The cutoff is set from benchmarks for each
model, and recall refuses to answer with a model that has no calibrated
cutoff. At ingest, each fact also gets embeddings for the
questions it answers, and recall uses whichever of a fact's embeddings
matches best.

*Why:* a confident wrong answer is worse than no answer.

### 8. Facts stay inside the project they came from

Facts ingested from `works/<project>/` are only recalled within that
project. Statements a person makes directly to the app are captured by the
app under `stated/<author>/<year>/` with frontmatter recording who said it,
how it was captured, and its attestation; the app records the attestation
of record, and such statements reach wisdom tier when the Librarian
finishes processing them. Statements a person makes to an agent may be
relayed by that agent into its deposit lane with an attribution naming the
speaker; such facts stay agent tier until the person confirms them in the
app. An agent may attribute only statements the person said or faithfully
restated at the person's direction — never the agent's own paraphrase.

*Why:* one project's knowledge shouldn't leak into another's answers.

### 9. Each area of the vault has its own editing rules

Agents may only add files to their deposit folder, never edit or delete
them. Corrections are new supersession deposits. People edit their own
areas freely, with git as the history. When a source file is gone, its
facts are retired, but only by the machine that ingested them.

*Why:* agent deposits become an append-only record you can audit.

### 10. Unconfirmed facts are recallable, labeled, and may be offered for confirmation

Every live fact is recallable on demand. The confirmation queue is the app's
list of facts the person has not yet confirmed; confirming stamps the fact,
it never asks the person to retype. When an unconfirmed fact matches during
an agent's recall, the app may offer the person a confirmation prompt. The
`confirmations.enabled` setting turns the whole confirmation surface off.

*Why:* human approval records accountability; it does not gate delivery.
Quality comes from the pipeline. Corrections and supersession are the
safety net.

### 11. Copies of memory outside the brain

Erase writes a report — runtime, whether the overwrite-on-delete setting
was on, every step's outcome, verified or not — outside the brain. The
`.bak` next to `brain.db` is a recovery snapshot: the app never destroys
or rewrites it to chase erasure; the next snapshot replaces it, and the
app's documentation states that window. OKF exports and OS backups are
the user's own files; the app does not police them.
Strict privacy mode cuts all networking.

*Why:* the engine guarantees the store file; copies the app keeps are named,
not chased — and a recovery snapshot the user might need is never destroyed
to honor a promise nobody is waiting on.

### 12. The Rust side follows the engine's words

The Rust side writes the engine's tables only with the engine's own
states and verbs, and goes through the engine wherever the engine
exposes the operation.

## Who verifies: users and scope

CT scopes by VAULT, not by user account. One brain per vault (issue
#213); there are no user accounts. Identity is a string stamped on
the action: proposal approvals record `reviewed_by` (`desktop-ui` for the
app; for the CLI review loop, the operator's OS account via
`os_account()`), fact verifications record `last_verified_by` (by convention
prefixed `human:`) and `last_verified_at`. Authorship of spoken statements
lives in file paths and frontmatter (`stated/<author>/<year>/`, deposit
attribution). All of a person's machines share one brain (Rule 5); a team
means separate vaults and separate brains per person — shared or
cross-person verification is an open decision, deliberately not designed
here.

## The Active Librarian

The Librarian has two jobs:

- **Ingest** — read files and turn them into facts.
- **Reconcile** — keep the brain healthy: retire facts whose source is
  gone, flag inconsistencies, apply supersessions.

The Librarian's repair job is called "reconcile". "Heal" is a legacy name
for part of it (the database heal pass and the app's "Heal Database"
button) and is to be retired. Separately,
`ct heal` is also the name of the *ontology* repair command (fixing entity
and edge types). That command is not part of the Librarian, and this
rename does not apply to it.

The Librarian must provide:

- Fact IDs computed from content, so duplicates can't appear.
- Question embeddings at ingest, with recall using a fact's best-matching
  embedding.
- Recall that skips superseded and expired facts.
- Provenance from attested source documents: a proposal whose every source
  carries an attestation of record lands as `user_stated`.

Design target: about 10,000 live facts per brain. Approximate
nearest-neighbor search (ANN) can wait until about 100,000.

## Out of scope (don't build these here)

- Making the agent tools general-purpose for non-software work. The app
  covers that.
- Following graph links during session-start injection (v1). Graph
  traversal stays in on-demand tools like `wiki_context`.
- Reading un-ingested files in injection or recall (see rule 3 for the
  one exception).
- Quietly ranking facts lower because of where they came from. Origin is
  recorded and shown (CTI labels it); any ranking change needs a spec and
  benchmark results.
- Deleting source files when a fact is retired.

## How changes are made

1. **Spec first.** Write a spec under `specs/<name>/` (older specs remain
   in `docs/superpowers/specs/`), based on an investigation that reads
   the real code (not memory). Spec, plan and implementation go in one
   pull request.
2. **Decision history** for the wisdom-deposit design lives in the
   equational-wiki vault (`wisdom-deposit-file-first-intent-2026-10-01.md`
   and its review, 2026-10-01). That vault is separate from this repo.
3. **Review, then merge.** Two independent AI reviews (GLM and Opus), CI
   green, then merge. Unresolved questions hold the pull request.
   *Owner ruling 2026-11-27: the GLM rung may be replaced by a second Claude review (Fable design+code review plus /code-review), recorded in the spec and PR body.*
4. **Benchmarks gate behavior changes.**
   - Recall and injection changes must pass: no superseded fact is ever
     injected; LongMemEval hit rate and abstention precision; paraphrase
     tests across models (at least 200); exactly-once tests; and tests
     that cached output stays byte-identical.
   - Ingest and reconcile changes must pass the two-machine test: only
     the ingesting machine retires a fact, and ingesting the same file
     twice creates no duplicates.
   - Benchmarks run on scratch brains with real embeddings. Fake
     embeddings are only for unit tests.

   *Owner ruling 2026-11-27: a compliance or eligibility fix whose matcher SQL stays byte-identical may waive the LongMemEval, abstention and paraphrase runs by owner ruling, recorded in the spec and PR body; the no-superseded, exactly-once and byte-identical tests still apply.*

   *Owner ruling 2026-11-27: `ct wisdom brief`, a query-less session-start surface, is gated by fixture tests (drop order, budget, determinism, no superseded fact) and a scratch-brain p95 <= 250 ms at 10,000 facts instead of LongMemEval, abstention and paraphrase runs, which measure query matching.*

   *Owner ruling 2026-12-05: #396's deposit-ledger change — a brain-local, post-ingest cursor fix with zero outbox/sync wire surface and zero chunking/embedding/LLM-extraction hot-path impact — is exempt from the two-machine test while macbook-01 awaits #415's LaunchAgent restoration; recorded in the spec Errata and PR body, and the next routine two-machine run covers `main` inclusive of #396.*
5. **Never touch the live brain** outside the app. Tests use scratch
   profiles.
