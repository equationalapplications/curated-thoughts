# INTENT — Curated Thoughts

**Read this file first.** It explains why Curated Thoughts (CT) exists,
who it serves, the promises it must never break, how privacy and human
control work, and how changes earn their way in. If this file and
another document disagree, this file wins on *intent* (what CT must
guarantee) and the specs win on *detail* (exactly how).

**Incorporated by reference.** Five sections of `CONTRIBUTING.md` —
§Change process, §Review ladder, §Benchmark gates, §Standing
exceptions and §Mechanics by rule — are part of this charter. They rank
with this file, above every spec, plan and prompt, and change only by
an owner-approved pull request. Where a §Standing exceptions entry
names a rule, that exception governs.

**This file is static.** It states what CT is and must always be — not
what has shipped. It carries no status lines, no delivery progress, no
database names and no per-release waivers. Everything below describes the
target system; where the code does not yet match, the gap is tracked in
issues and specs, never here.

**Rule numbers are permanent.** A rule is never renumbered, split,
merged or reused. A rule that is retired or moved keeps its number as a
short stub. New rules take the next free number. Clauses are cited as
"rule N.M". Cite this file by rule number or part name, never by line
number.

---

## Part 1 — Why Curated Thoughts exists

Curated Thoughts is a **private, local-first "second brain"** for people
whose words are the final say on their work — product managers,
engineers, researchers and authors — and for the AI agents that assist
them.

Most AI memory tools fail in one of two ways. Either they make you
organize everything by hand, or they let AI quietly invent, overwrite
and pollute your notes until you can no longer tell what is yours.

Curated Thoughts avoids both with a clear division of labor:

1. **You work in ordinary files.** Your notes and documents live in a
   folder you own on your computer — your **Vault**.
2. **The Active Librarian structures your knowledge.** Behind the
   scenes, CT reads those files and distills them into short, cited,
   trustworthy facts — your **Brain**.
3. **Agents get reliable context without needing to be clever.** Any AI
   assistant connected to CT can look up relevant facts, each labeled
   with *where* it came from and *whether a person vouched for it*. Good
   structure does the work, so even a weak agent recalls well.

There are two ways in, both over the same brain:

- **The desktop app** — for any person writing anything: reviewing,
  confirming facts, signing corrections and choosing privacy.
- **The agent tools** — the MCP connection and the `ct` command line,
  tuned for software development, through which agents look up context
  and contribute findings safely. In this file, "agent tools" always
  means both.

## Core concepts in plain language

- **Vault** — the folder of plain files on your computer that CT reads.
  You own these files.
- **Brain** — CT's searchable store of facts built from your vault.
- **Wisdom layer** — the curated facts agents recall.
- **Active Librarian** — CT's background curator. It **ingests** (reads
  files and turns them into cited facts) and **reconciles** (retires
  facts whose source file is gone, flags inconsistencies, applies
  replacements).
- **Trust tiers** — every fact carries an honest badge:
  - **Human-trusted** — a person stands behind it: they stated it in the
    app, or confirmed or signed it in the app.
  - **Agent-trusted** — an agent deposited it or the Librarian inferred
    it, and no person has vouched for it yet.
- **Provenance** — the recorded reason a fact has its trust tier.
- **Attestation** — the app's record that a person confirmed a file's
  exact content.
- **Confirmation** — a person's one-click vouch for a single fact, made
  in the app.
- **Attribution** — the speaker an agent records when it relays
  something a person said.
- **Deposit** — how an agent contributes: by adding a new file to its
  own folder in your vault, never by editing the brain.
- **Supersession** — replacing an outdated fact by linking it to the
  newer fact, keeping the history instead of erasing it.
- **Recall** — looking up the facts relevant to a question.
- **Injection** — facts added automatically to an agent's context at the
  start of a session.
- **Fast triage models ("System One")** — small, cheap models (Jev,
  Laya) that sort and classify. They never decide what is true.
- **CTI** — curated-thoughts-integrations, a separate project that
  delivers wisdom into agent sessions.

---

## Part 2 — Privacy and data boundaries

### 11. You choose what leaves this computer, and CT keeps that promise exactly

Your vault and your brain live on your computer. CT has three privacy
modes. You choose one, and it decides what — if anything — CT itself
sends off this computer. Like the rest of this file, this part describes
the target system; any gap is tracked in issues.

**11.1 Strict (the default).** CT sends nothing to any other computer.
Writing, searching, the Librarian's work and the models it uses all run
here. While Strict is on:
- no text goes to an outside AI service, either to generate text or to
  build the search index (embeddings);
- the Cloud Bridge is off;
- sync is off. Changes waiting to sync are kept on this computer, never
  dropped;
- CT downloads nothing — no runtime, no model files. Anything already
  installed keeps working.

A new brain starts in Strict. If you never chose a mode, you are in
Strict, except for the one migration described in 11.4.

**11.2 What "this computer" means.** CT may talk to programs running on
this same computer, such as a local model runtime you installed. A
connection counts as local only when its address plainly names this
computer. CT decides that from the address alone, never by asking the
network. An address CT cannot be sure about is treated as remote. A
model server elsewhere on your home or office network is remote, and
Strict blocks it. A local program you run is your own software: if CT
asks your local model runtime to fetch a model for you, the runtime does
the downloading, not CT.

**11.3 Ephemeral cloud inference.** If you set up an outside AI service,
CT may send it the text a task needs — instructions plus quoted
passages from your files. If you set up an outside embedding service,
CT may also send it text to index. Each send is a one-off request, and
CT keeps no copy on the outside service; what that service itself
retains is governed by its own terms. The Cloud Bridge stays off. Before
you first switch to Ephemeral, CT shows you what will be sent and asks
you to acknowledge it.

**11.4 Connected agent (Cloud Bridge).** Everything Ephemeral allows,
plus the Cloud Bridge: an agent you have paired may ask questions of
your vault over a read-only channel. Individual answers leave this
computer when that agent asks. Nothing can be written back over this
channel. The bridge runs only in Connected, and only while a pairing
exists. Leaving Connected disconnects the bridge and deletes the pairing,
so reconnecting means pairing again. Someone who was paired before
privacy modes existed is placed in Connected, because that matches what
was already happening, and is told so once and asked to acknowledge it.

**11.5 Sync.** Sync is off in Strict. In Ephemeral and Connected it runs
only if you have configured a sync database. When it runs, CT sends every
change to your brain to that database. CT adds no encryption of its own,
so protect the sync database the way you protect the brain.

**11.6 When in doubt, nothing leaves.** Each outgoing request is checked
against your saved setting at the moment it is made, so a mode change
applies to the very next request. If CT cannot read its privacy setting,
it sends nothing off this computer and says why.

**11.7 A blocked service never breaks your work.** When your mode blocks
something a feature needs, CT tells you what is blocked, why, and how to
restore it. Everything else keeps working (rule 14).

**11.8 Agents read; only you vouch; every read is recorded.** Privacy
modes govern what leaves this computer, not which agents on this
computer may read. The agent tools run here and can read the brain in
every mode. Every agent read — through the agent tools or over the
Cloud Bridge — is recorded, and the app's timeline shows which agent
read what. If the record cannot be written, the read does not happen.
Reading changes no facts. Only you, in the app, can vouch: attest a
file, confirm a fact, sign a correction, or accept any change to a fact
you stand behind (rules 2, 4, 8 and 10). Approvals made outside the app
never raise a fact above agent trust.

**11.9 Projects stay separate.** A project's facts are recalled only
inside that project, in every mode (rule 8). The review lists agents may
read — the confirmation queue, corrections awaiting your signature, and
the report of replaced facts — deliberately cover the whole brain: they
show work waiting for you, not answers to a question.

**11.10 Copies of memory outside the brain.** Erasing writes a report
outside the brain: when it ran, whether the overwrite-on-delete setting
was on, and every step's outcome, verified or not. The recovery snapshot
kept beside the brain is never destroyed or rewritten to chase an
erasure; the next snapshot replaces it, and the app's documentation
states that window. Exports and your operating system's backups are your
own files; CT does not police them.

*Why a PM cares:* privacy is a promise about behavior, not a label. The
mode you pick is enforced at every point where data could leave; when CT
is unsure, your data stays home; you can always see which agent read
what. The brain itself is guaranteed, copies CT keeps are named rather
than chased, and a snapshot you might need is never destroyed to honor a
promise nobody is waiting on.

---

## Part 3 — Product rules

### 1. Agents never write facts directly

Agents add knowledge only by depositing a file into their own folder.
Only the Librarian turns files into facts. No agent tool may add,
change, approve or archive facts in the brain, and tools that once did
must never return.

*Why a PM cares:* every fact traces back to a file you can audit, with
the Librarian as the single gatekeeper. A confused or rogue agent cannot
quietly corrupt your knowledge.

### 2. A fact is human-trusted only if a person vouched for it, in the app

A file earns human trust only when the app has recorded an attestation
of its exact content. A fact earns human trust when the person confirms
it in the app; the confirmation records who confirmed it and when.
Attestations and confirmations are written only by the app, never by
agent tools, and each leaves a durable record. Statements a person types
in the app are saved as files and go through the Librarian like
everything else, so they carry evidence. Any file without an attestation
counts as agent-written, whatever folder it sits in.

*Why a PM cares:* CT can't tell who wrote a file by looking at it, so it
requires proof instead of guessing. Agents cannot create that proof
through the normal tools, and if one goes around them, the mismatch
between the file and its recorded origin can be detected. Users see at a
glance what they vouched for and what an AI summarized.

### 3. A deposit shows as "pending" until it has been processed

Depositing a file immediately asks for it to be ingested. Until ingest
finishes, CT reports the deposit as pending, or says plainly that this
computer is not set up to process files. Recall and injection never read
files that haven't been ingested. The one exception is a separate,
read-only list of unprocessed deposits, which is never mixed into recall
results.

A fact that has been ingested but not yet confirmed by a person is not
pending. It is live, recallable and labeled with its provenance, and it
never appears on the unprocessed list.

*Why a PM cares:* agents and people get an honest "not ready yet"
instead of half-processed knowledge.

### 4. Old facts are replaced, never erased — and only a person overrules a person

When two facts disagree, a model may point out the conflict, but it never
decides it. Fixed, published rules decide it at once (see
`CONTRIBUTING.md` §Standing exceptions for recorded divergences):

- The newer statement replaces the older one, by the date the source
  gives, or else the file's date.
- A correction a person makes directly in the app outranks any date.
  After that, only a person can replace it.
- A fact is replaced only when the whole of it is contradicted. When only
  part of it conflicts, both facts stay and the conflict goes on the
  person's report.
- An agent asks for a replacement only by depositing a note that names
  what it replaces (rule 1). Between two agent-trusted facts, the
  Librarian applies it automatically. An agent can never retire a fact a
  person stands behind: that becomes a proposal only the person can
  accept or reject, in the app.
- A correction a person gives through an agent is still an agent note. It
  changes agent-trusted facts at once but is not yet protected. The app
  keeps a short list of the person's own corrections awaiting their
  signature; signing protects a correction from later agent override.
- Nothing is erased. A replaced fact is kept, marked as replaced, and
  linked to what replaced it. "Replaced" never means "forgotten";
  forgetting is a separate, deliberate act.
- The person gets a report of what was replaced and can reverse any of
  it. Nothing waits on them: answers keep flowing while the report sits
  unread.

*Why a PM cares:* history is kept, conflicts are settled the same way
every time, and an assistant can never overrule your word behind your
back.

### 5. All of a person's machines share one set of facts

A person's machines converge on one brain. Each fact records which
machine read its source file, and only that machine may decide the file
is gone. Two machines reading the same file produce the same facts, never
duplicates. A machine never raises the trust tier of a fact it received
from another. Attestations travel with the facts they cover. Sync pauses
in Strict (rule 11.1). How a machine should trust tiers it receives from
another is an open decision, deliberately not designed here.

*Why a PM cares:* moving between a desk machine and a laptop feels
seamless — no split-brain duplicates, no machine deleting another's
facts.

### 6. The fast model judges; it never writes

Fast triage models (Jev, Laya) give quick, cheap judgments: should this
file be ingested, is this fact relevant to this question. Every judgment
is logged so it can be evaluated. A triage model never writes facts,
approves anything, rewrites questions or decides trust. It is optional:
recall works without it.

*Why a PM cares:* cost and speed shortcuts can never invent facts or
decide what is true.

### 7. Recall says "I don't know" rather than guess

If the best match is weak, recall returns nothing rather than a poor
answer presented with confidence. The cutoff for each model is set from
benchmarks, and recall refuses to answer with a model that has no
calibrated cutoff.

*Why a PM cares:* a second brain loses trust the moment it pads answers
with noise. Silence beats a confident wrong answer.

### 8. Facts stay inside the project they came from

Facts learned from a project's folder are recalled only within that
project. Statements a person makes directly to the app are saved by the
app with a record of who said it, how it was captured, and its
attestation; they become human-trusted facts once the Librarian has
processed them. Statements a person makes to an agent may be relayed by
that agent into its deposit folder, naming the person as speaker; those
facts stay agent-trusted until the person confirms them in the app. An
agent may attribute only what the person actually said, or a faithful
restatement made at the person's direction — never its own paraphrase.

*Why a PM cares:* one project's or client's knowledge never leaks into
another's answers, and nobody's words are put in their mouth.

### 9. Each area of the vault has its own editing rules

Agents may only add files to their deposit folder, never edit or delete
them. Corrections are new deposits. People edit their own folders
freely, with git as the history. When a source file is gone, its facts
are retired, but only by the machine that read it.

*Why a PM cares:* you keep full editorial control of your files, and
everything an AI contributed forms an append-only record you can audit.

### 10. Confirmation adds accountability without a bottleneck — and you control the noise

Every live fact can be recalled on demand. The confirmation queue is the
app's list of facts the person has not yet confirmed. Confirming stamps
the fact with one click and never asks the person to retype it. When an
unconfirmed fact comes up during an agent's recall, the app may offer the
person a confirmation prompt.

The person controls the noise. One setting turns the whole confirmation
surface off, including the list of corrections awaiting signature.
Whether replaced facts are only reported or are also flagged for
signature is a setting. Turning any of these down never stops fact
delivery and never hides a proposal that needs the person's decision.

*Why a PM cares:* human approval records accountability; it does not
gate delivery. Quality comes from the pipeline, and corrections and
supersession are the safety net. Users who don't want prompts aren't
nagged.

### 11. Privacy and data boundaries (stated in full in Part 2)

See Part 2.

### 12. CT follows the memory engine's own meanings

CT uses the memory engine's own states and operations and never
invents its own, except where `CONTRIBUTING.md` §Standing exceptions
records an owner-approved divergence. The detail lives in
`CONTRIBUTING.md` §Mechanics by rule, Rule 12, which carries this
rule's full authority.

### 13. Nobody touches the live brain outside the app and its tools

People, agents, operators and scripts reach the live brain only through
the app and the agent tools. Tests and experiments use scratch brains,
never a real vault or the live brain.

*Why a PM cares:* every safeguard in this file runs through those front
doors. Going around them silently bypasses all of them.

### 14. Degrade, never break, never silent

When something CT depends on is unavailable — a model, a service, a
setting, a privacy block — CT keeps everything else working. It tells
the person plainly what is degraded, why, and how to restore it. Reading
your own files is never blocked, and automatic fact delivery to agents
answers "nothing to offer" rather than raising an error into their work.
Where a privacy or audit rule requires refusing (rules 11.6 and 11.8),
CT refuses, says so, and stops only that one action.

*Why a PM cares:* a failure costs one feature, never the whole flow, and
never happens behind the user's back.

---

## Part 4 — Who verifies: people, machines and vaults

CT is scoped by vault, not by user account: one brain per vault, and no
accounts. Identity is recorded on each action — who approved a proposal,
who confirmed a fact and when. Who said something is recorded with the
statement itself. All of a person's machines share one brain (rule 5).
A team means separate vaults and separate brains per person; shared or
cross-person verification is an open decision, deliberately not designed
here.

---

## Part 5 — The Active Librarian

The Librarian has two jobs:

- **Ingest** — read files and turn them into facts.
- **Reconcile** — keep the brain healthy: retire facts whose source is
  gone, flag inconsistencies, apply replacements. ("Reconcile" is the
  name; older names are being retired.)

The Librarian must provide:

- Fact identities derived from content, so duplicates cannot appear.
- At ingest, a record of the questions each fact answers; recall matches
  on whichever of a fact's questions fits best.
- Recall that skips replaced and expired facts.
- Human trust inherited from attested sources: a fact whose every source
  carries an attestation lands as human-stated.

Design target: about 10,000 live facts per brain.

---

## Part 6 — Product scope boundaries (what CT deliberately does not do)

- **No user accounts.** One brain per vault;
  collaboration across people is deliberately deferred, not half-built.
- **No general-purpose agent tools.** The agent tools stay tuned for
  software work; the app covers everything else.
- **No following graph links during session-start injection (v1).**
  Graph exploration stays in on-demand tools.
- **No reading un-ingested files in injection or recall** (rule 3 names
  the one exception).
- **No silent trust penalties.** CT never quietly ranks facts lower
  because of where they came from. Origin is recorded and shown, and any
  ranking change needs a spec and benchmark results.
- **No deleting your files.** Retiring or replacing a fact never deletes
  its source file.

---

## Part 7 — Product quality bar

Every change starts from a written spec, grounded in an investigation of
the real code (not memory). Spec, plan and implementation ship in one
pull request. At least two independent AI reviews and green CI come before
merge, and unresolved questions hold the pull request. Owner rulings are
recorded where they bind.

Behavior changes must prove themselves before they ship:

- **Recall and delivery.** Replaced facts never come back as current
  truth, weak matches still abstain, rephrased questions still find the
  right answer, and each fact is delivered exactly once.
- **Multi-device safety.** Ingest and reconcile changes prove that
  duplicates never appear and that one machine never retires another
  machine's facts.
- **Live data safety.** All of this is proven on scratch brains (rule
  13).
- **Privacy boundaries.** Changes that add or alter network paths prove
  that Strict mode makes no remote connections.

The exact gates, standing exceptions and mechanics live in
`CONTRIBUTING.md` and carry this file's authority (see the preamble).
