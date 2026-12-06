# Spec: The Librarian applies replacements by fixed rules — #346, #328, #413

**Date:** 2026-12-03
**Status:** Implemented — W1-W10 landed in this PR (4 phases, RED-first);
controller gate GREEN on the final review-cycle tree 2026-12-04 (lib
2271/0/2 serial, integration 0 fail, tools full, clippy -D warnings
both manifests, tsc --noEmit, vitest). NOTE: the review cycle changed
commit-path behavior after the phase gates — duplicate eligibility and
scheduled-supersession capture are judged against `write_now_ms`, read
when the write transaction opens (see the rulings header below).
Spec gate PASSED 2026-12-03
(msg 1578061398964043871): OQ1–OQ7 approved at recommended defaults; DD
defaults approved EXCEPT DD10, overridden fail-closed (see §5.3).
Owner guardrails 1–3 of that message are pinned in W1.3, W6.3/W2, W10.
Errata folded at implementation: §W7 body "degraded reads auto" superseded
by the DD10 owner override; undated replacement rows carry
`valid_from = supersession time` (engine-follower, INTENT rule 4 — near-
equivalent under COALESCE(valid_from, created_at)).
Owner merge-gate rulings (2026-12-04):
- **D1** (msg 1578461419131637961): §W3.5 narrowed to at most one TERMINAL
  (non-failed) outcome row per deposit.
- **D2** (msg 1578461804487770123): the `fact_add` duplicate check lets a
  retired copy suppress a re-statement only from the same unchanged source
  document (same document and hash, recorded as `source_docs` in the
  evidence JSON). The hash is the one read at extraction time and carried on
  the item payload, never the one on disk at commit. Live copies suppress as
  before. A retired row whose evidence records no `source_docs`, or an
  incoming item that carries none, suppresses nothing. Matching criterion
  for a SOURCE-LESS retired row: it has no `source_docs`, so it can match no
  incoming document and suppresses nothing; the retired row is never
  restored to current status automatically (enforced by `commit_fact_add`
  always minting a new `fact_` id).
- **D3** (msg 1578462202308993221): intentional divergence from the embedded
  engine's scheduled-supersession guard (INTENT rule 12): the writer refuses
  only a supersession in effect; a scheduled link may be overwritten, and its
  schedule is captured in the log row's reason JSON (`scheduled`) and
  reinstated by Reverse. The in-effect writer gate is an APPROVED divergence
  from INTENT rule 12's refusal of any scheduled link, recorded per this
  ruling. `INTENT.md` is untouched by design.
- **Opt-out exception to INTENT rule 4** (§W3, errata m5): in opted-out
  ingests (`index`, `chunks-only`, `wisdom: false`) supersessions do not
  apply, and they read `pending` while the opt-out stands. `INTENT.md` is
  untouched by design.
- **Legacy pending proposals** (errata m1, delta review): a pending
  proposal stored before `read_sources` existed carries no read-time
  identity, and "unrecorded earns nothing" applies — resolved off the
  desktop surface it lands `librarian_inferred` even when every source is
  attested at its current hash. Approval in the app still lands
  `user_confirmed`. Accepted as the D2 fail-open cost; no migration.
**Issues:** #346 (closes), #328 (closes), #413 (closes).
**Roadmap:** Step 7, "The Librarian applies replacements by fixed rules"
(`docs/ROADMAP.md:224-238`). #413 moved into this lane from Step 4 by
owner directive on 2026-12-03 (W10).
**Lane:** branch `lane/346-contradiction-precedence`, base `8caf8122`.
**Dossier:** `specs/2026-12-03-contradiction-precedence/investigation.md`.
Every cite below was re-read on `8caf8122`. Section 3 lists the places
where this spec corrects the dossier or the brief.

## Outline

1. Problem
2. Evidence (verified on `8caf8122`)
3. Errata against the dossier and the brief
4. Terms used in this spec
5. Owner rulings, open owner questions, delegated decisions
6. Work items
   - W1 — The precedence judge (fixed rules)
   - W2 — Keep-and-link replacement in the commit step
   - W3 — The Librarian applies supersession deposits (#328)
   - W4 — Synthesis conflicts go through the judge (detection boundary)
   - W5 — Statement dates
   - W6 — Correction notes and the signature list
   - W7 — Signature-flag mode (flags only, D3)
   - W8 — The contradiction report and reversal
   - W9 — Temporal-arm hardening (#413)
   - W10 — ROADMAP updates
7. Read surfaces after the change, per tier
8. Test fallout survey
9. Files touched
10. Gate recipes
11. Rejected alternatives
12. Non-goals
13. Bindings carried from the owner

## 1. Problem

INTENT rule 4 (`INTENT.md:130-141`) says: "Old facts are superseded, not
deleted, and only humans overrule humans." It says the Librarian applies
an agent-tier supersession automatically. It says a supersession against a
human-tier fact becomes a proposal that only a person can accept, in the
app. It says superseded "never means `deleted_at`".

The code does not do this. Four defects exist on `8caf8122`:

1. **Supersession deposits are never applied (#328).** An agent can
   deposit a supersession file. The Librarian ingests it, gets zero facts
   by design, and stops. The status stays `pending` forever. No
   production code writes `superseded_by` or `superseded_at`.
2. **The model decides contradictions, and the commit step erases
   history.** The synthesis prompt tells the model to resolve a
   contradiction with `fact_update` or `fact_archive`. `fact_update`
   overwrites the old body in place. No link and no history row remain.
   `fact_archive` sets `deleted_at`, which rule 4 says is not
   supersession. Nothing checks the tier of the fact that the model
   replaces.
3. **No statement date exists.** Owner ruling 2 of #346 says the newer
   statement replaces the older one, by the date the source gives. The
   brain records only the ingest time.
4. **The temporal arms trust the column type (#413).** The eligibility
   arms compare `superseded_at` and `valid_to` with `:now` and no type
   guard. A TEXT value in either column defeats the arm on every read
   surface that uses it.

This spec builds the fixed rules that the owner ruled on 2026-11-13 and
2026-12-01. A model only detects a conflict. Fixed Rust rules decide it
at once. Agent notes never retire a human-tier fact (D2). Nothing holds
delivery (D3).

## 2. Evidence (verified on `8caf8122`)

### 2.1 Supersession deposits drain to zero facts and stay pending

1. `src-tauri/src/wisdom_deposit.rs:1516-1520` — the kick comment:
   "Librarian APPLICATION of the supersession is the follow-up reconcile
   spec (rule 4 mechanics); until then status stays pending."
2. `src-tauri/src/wisdom_deposit.rs:455-458` — `wisdom_deposit_status`
   maps an `ingested` kick on the supersession lane to `pending`. The
   first match arm (`(_, false, _) => "ingested"`) wins when facts back
   the deposit.
3. `src-tauri/src/wisdom_deposit.rs:1763-1767` — the pinning test
   `status_supersession_lane_stays_pending_after_ingested_kick`.
4. `src-tauri/src/db/connection.rs:774-779` — the V25 folder rule seeds
   `immutable-source-files/agents/supersessions` as `summarize` with
   auto-approve 1. The comment at `:754-757` says the override exists so
   the lane does not generate standalone facts.
5. `src-tauri/src/wisdom_deposit.rs:239-259` — `render_supersession_file`
   writes `# Supersession: {title}`, then the bullets `supersedes`,
   `deposited_at` (from `now_ms()`) and `reason`, then the replacement
   title and body.
6. `src-tauri/src/wisdom_deposit.rs:1382-1431` — the target is a
   `librarian-<32 hex>` token. A `target_fact_id` resolves to the live
   row's `source_ref`. The token derives from a hash of the entry id
   (`src-tauri/src/db/commit.rs:510-515`), so one token names one fact.
7. Writers of `superseded_by`: repo-wide grep over `src-tauri/` and
   `tools/` finds only test fixtures (`db/queue.rs:1950`, `:2056`;
   `wisdom_match.rs:2206`; `librarian/synthesis.rs:2509`;
   `tool_dispatch.rs:2299`, `:2317`, `:2419`, `:2424`, `:2932`, `:2965`;
   `wisdom_brief.rs:989`). All sit inside `#[cfg(test)]` modules.
8. `src-tauri/src/mcp_server.rs:293` — the `wisdom_propose_supersession`
   description promises automatic application for agent-tier targets and
   proposals for human-tier targets. No code implements either promise.

### 2.2 Conflict handling today

1. `src-tauri/src/librarian/synthesis.rs:722` and `:740` — the live
   prompt rules: "Contradictions with existing facts: propose fact_update
   or fact_archive+fact_add" and "contradictions become fact_update or
   fact_archive proposals".
2. `src-tauri/src/librarian/synthesis.rs:2225-2256` — byte-exact frozen
   copies of the prompt bases. The comment says they are the benchmark's
   old-prompts arm and "must NEVER be regenerated".
3. `src-tauri/src/librarian/synthesis.rs:1214-1235` — an `update` fact op
   becomes a `fact_update` item when its `target_id` is in the injected
   candidate set.
4. `src-tauri/src/librarian/synthesis.rs:2180-2198` —
   `write_proposal_bundle` inserts the proposal, then calls
   `auto_approve_proposal` when the folder rule says so.
5. `src-tauri/src/librarian/synthesis.rs:1420-1452` —
   `auto_approve_proposal` accepts every item.
6. `src-tauri/src/db/commit.rs:1820-1870` — `commit_fact_update` loads the
   target row. It has no tier check (grep of `:1820-2040` for
   `source_type`, `user_`, `tier`: no tier guard).
7. `src-tauri/src/db/commit.rs:1973-1997` — both branches of the update
   overwrite `title` and `body` in place.
8. `src-tauri/src/db/commit.rs:2072-2075` — `commit_fact_archive` sets
   `deleted_at`.
9. `src-tauri/src/db/commit.rs:1653-1676` — `commit_fact_add` returns
   `Duplicate` on an exact normalized-body match in the entity cluster.
   This is dedupe, not conflict detection.
10. `src-tauri/src/db/commit.rs:3103-3109` — the provenance arms:
    all-sources-attested gives `user_stated`; a human surface gives
    `user_confirmed`; everything else gives `librarian_inferred`.
11. `src-tauri/src/prompt_drop.rs:102` — `is_human_tier` is the one
    Rust predicate for the human tier (`user_stated`, `user_confirmed`).

### 2.3 Statement dates

1. `src-tauri/src/db/commit.rs:1734-1755` — the `fact_add` INSERT binds
   `created_at` and `updated_at` to `ctx.now_ms`. It does not write
   `valid_from`.
2. `src-tauri/src/db/okf_ddl.rs:45-49` — `valid_from INTEGER`,
   `valid_to INTEGER`, `superseded_by TEXT`, `superseded_at INTEGER`,
   `prior_valid_to INTEGER`.
3. `src-tauri/src/db/connection.rs:728-732` — the V24 comment: "upstream
   reads a NULL `valid_from` as 'since created_at'".
4. Repo-wide grep for `valid_from` over `src-tauri/src`, `tools/src` and
   `src/` finds schema, repair and guard code only. No writer exists.
5. `src-tauri/src/okf/write.rs:10` — "File mtimes are NEVER consulted."
6. `src-tauri/src/wisdom_deposit.rs:200-224` — deposit frontmatter
   carries `kind`, attribution lines and `hub`. It carries no date.

### 2.4 Signature and identity surfaces

1. `src-tauri/src/db/queue.rs:538-600` — `confirm_fact_at` appends a
   `.confirmations.jsonl` line, stamps `user_confirmed`, writes an outbox
   Update row and an event. Re-confirm is idempotent.
2. `src-tauri/src/db/queue.rs:306-328` — confirmation-queue membership:
   live, `lifecycle_status = 'stable'`, not human tier (`:321`), plus the
   shared temporal arms (`:328`).
3. `src-tauri/src/db/proposals_review.rs:72` — `os_account()` for the CLI
   reviewer. `src-tauri/src/db/proposals_review.rs:316-321` — reject
   stamps `reviewed_by`.
4. `src-tauri/src/wisdom_deposit.rs:110-120` — `DepositAttribution`
   (`speaker`, `kind`, `source`), rendered as `attributed_speaker`,
   `attribution_kind`, `attribution_source` frontmatter (`:214-218`).
5. `src-tauri/src/config/mod.rs:1252-1281` — `confirmation_enabled_for_db`
   and `confirmation_enabled_at` read `config.json` through
   `brain_paths_for`, which honors `CURATED_BRAIN_CONFIG` and
   `CURATED_BRAIN_DB`. A degraded config resolves to the default.
6. `src-tauri/src/config/mod.rs:2938-2945` — `write()` must insert each
   typed block explicitly, or a flip is never persisted (CodeRabbit #349).

### 2.5 The temporal arms (#413)

1. `src-tauri/src/wisdom_match.rs:851` —
   `SUPERSEDED_ARM_CLAUSE = "e.superseded_by IS NULL OR e.superseded_at > :now"`.
2. `src-tauri/src/wisdom_match.rs:882-893` — `temporal_arms_sql` adds the
   superseded arm and `(e.valid_to IS NULL OR e.valid_to > :now)`.
3. `src-tauri/src/wisdom_match.rs:861-875` — `superseded_in_effect_sql`
   derives the `superseded` label guard by splitting the clause on
   `" OR "`. It panics through `unreachable!` on any other disjunct shape.
4. SQLite stores a non-numeric TEXT value in an INTEGER-affinity column
   as TEXT. A TEXT value compares greater than any INTEGER. So
   `superseded_at > :now` is always true (the supersession never takes
   effect) and `valid_to > :now` is always true (the fact never
   expires). The label guard's `superseded_at <= :now` is always false,
   so the row is neither hidden nor labeled.
5. `src-tauri/src/wisdom_match.rs:2097-2101` — `resolve_head` reads
   `valid_to` as `Option<i64>`. A TEXT value on a chain hop raises
   `InvalidColumnType`, and the `?` fails the whole `wisdom match` call.
6. No production writer can write TEXT today: every writer in §2.1 item 7
   is a test fixture that binds an integer. The risk is any future or
   external writer.

### 2.6 Callers of the shared arms

Grep for `temporal_arms_sql(`, `entry_eligibility_where(`,
`entry_recall_arms(` and `superseded_in_effect_sql()` over `src-tauri/`
and `tools/`:

| Caller | Cite | Surface |
|---|---|---|
| Confirmation queue (S5) | `src-tauri/src/db/queue.rs:328` | app queue |
| Synthesis candidate facts | `src-tauri/src/librarian/synthesis.rs:619` | Librarian input |
| App recall | `src-tauri/src/tool_dispatch.rs:481` | MCP recall (app) |
| `curated_get_wiki_entry` (S1b) | `src-tauri/src/tool_dispatch.rs:787` | MCP (app) |
| Two-stage matcher | `src-tauri/src/two_stage.rs:96`, `:132` | `ct wisdom match` |
| v1 matcher | `src-tauri/src/wisdom_match.rs:1064`, `:1134` | `ct wisdom match` |
| `wiki_search` (S4a) | `src-tauri/src/wiki_graph.rs:423` | MCP `wiki_search`, `wiki_context` |
| Graph traversal (S4b) | `src-tauri/src/wiki_graph.rs:534` | MCP `wiki_traverse_graph`, `wiki_context` |
| `ct wisdom brief` | `src-tauri/src/wisdom_brief.rs:430` | session start |
| `ct recall` wiki leg | `tools/src/queries.rs:205` | CLI |
| `curated_get_wiki_entry` (S1a), `ct wiki list` (S2) | `tools/src/queries.rs:691` | sidecar MCP, CLI |
| `ct wiki get` (S3) and its label | `tools/src/queries.rs:846`, `:885` | CLI |
| Calibration driver (S6) | `tools/src/bin/calibrate_two_stage.rs:1175`, `:1226` | benchmark |

All of these derive from the two lines at `wisdom_match.rs:851` and
`:888`. One edit there reaches every row. `resolve_head` (S7b) reads in
Rust and needs its own fix.

## 3. Errata against the dossier and the brief

- **E1. `curated_proposals.status = 'superseded'` is live, not dead.**
  The dossier (§1.3) and the brief say nothing writes it.
  `supersede_stale_pending` (`src-tauri/src/db/proposals.rs:188-240`)
  writes it at `:203` and `:233`. It marks an older pending proposal for
  the same entity and trigger document. Consequences: this lane must not
  reuse that status for fact retirement. The routed-sibling insert in W4
  must not trip it.
- **E2.** The dossier cites `db/commit.rs:3266-3277` for the
  normalized-body dedupe comment. Those lines are the `fact_add` dispatch
  arm. The dedupe check sits at `db/commit.rs:1653-1676`.
- **E3.** The in-code #365 deferral note is at
  `src-tauri/src/librarian/synthesis.rs:1174`, not near `:1046`.
- **E4.** `mcp_server.rs:293` says the token is "in frontmatter".
  `render_supersession_file` writes it as a body bullet
  (`wisdom_deposit.rs:253-257`). This spec keeps the description text
  unchanged (W3).
- **E5.** The brief describes #413 as a silent comparison failure only.
  A second shape exists: `resolve_head` hard-fails the whole
  `wisdom match` call (§2.5 item 5). W9 fixes both.
- **E6.** The dossier's S7 cites drifted. `resolve_head` is now at
  `wisdom_match.rs:2063`. `load_item` is at `:2127`.
- **E7.** The brief's OQ6 default proposes a backfill stamp for
  existing rows. The engine already reads a NULL `valid_from` as "since
  `created_at`" (§2.3 item 3). A backfill adds no information. OQ6
  carries a different recommended default.
- **E8.** INTENT rule 5 says fact IDs derive from path, content and
  position. `commit_fact_add` mints `generate_llm_id("fact_")`
  (`db/commit.rs:1679`). Step 8 (#329, #330) owns that gap. W3's
  idempotency must not depend on content-derived IDs.
- **E9.** The dossier (§9 Q6) suggests a new `reviewed_by` value
  convention for signatures. The confirmation record already carries
  identity and time (§2.4 item 1). OQ5 recommends no new value.

## 4. Terms used in this spec

- **Fact.** One `llm_wiki_entries` row. The owner rulings say
  "statement"; this spec says "fact" for the row.
- **Human-tier fact.** A fact for which `is_human_tier`
  (`prompt_drop.rs:102`) is true: `source_type` is `user_stated` or
  `user_confirmed`.
- **Agent-tier fact.** Every other fact.
- **Target fact.** The existing fact that a candidate names.
- **Incoming fact.** The new fact that a candidate proposes.
- **Candidate.** A typed record that says "this incoming fact may
  conflict with this target fact" (W1). A detector writes it. The judge
  reads it.
- **Detector.** The code that writes a candidate: the supersession
  applier (W3) or the synthesis hook (W4). A detector never decides.
- **Judge.** The pure Rust function that maps a candidate to a verdict
  by the precedence table (W1).
- **Verdict.** One of `retire`, `keep_both`, `route`, `no_target`,
  `already_replaced`.
- **Retire.** Stamp the target fact's `superseded_by` with the incoming
  fact's id and `superseded_at` with the decision time. Never
  `deleted_at`.
- **Keep both.** The incoming fact lands as a new live fact. The target
  stays live. The report records an open conflict.
- **Route.** Put the replacement in a pending proposal that only a
  person can accept, in the app.
- **Statement date.** `COALESCE(valid_from, created_at)` of a fact, in
  epoch milliseconds (W5).
- **Whole conflict.** A conflict that passes the whole-conflict test
  (W1.3). Only a whole conflict retires a fact.
- **Correction note.** A supersession deposit that carries an
  attribution naming the person who gave the correction (W6).
- **Sign.** A person's act in the app that makes a correction human
  tier (W6.3).
- **Signature list.** The in-app list of a person's own corrections that
  wait for a signature (W6).
- **Signature-flag mode.** The owner's "contradiction strict mode"
  (W7). This spec never calls it "strict", because privacy Strict mode
  (`privacy/enforce.rs`) is a different system.
- **Contradiction log.** The new append-only table that backs the
  report (W8).
- **Report.** The in-app list of retired facts and open conflicts (W8).

## 5. Owner rulings, open owner questions, delegated decisions

### 5.1 Owner rulings (binding — encoded, not re-opened)

- **R1 — D2 (2026-12-01, `docs/ROADMAP.md:283-286`).** Agent notes never
  auto-retire human-attested or confirmed facts. Contradictions against
  human-tier facts route to the proposal queue. Automatic supersession is
  agent-vs-agent only.
- **R2 — D3 (2026-12-01, `docs/ROADMAP.md:287-289`).** No delivery
  gating, ever. Recall always flows. Signature-flag mode is visible
  flags, not a hold. Rule 10 stands unchanged.
- **R3 — #346 owner rulings (2026-11-13, issue body).**
  (1) A model only detects a contradiction; fixed rules decide it at
  once. (2) Newer replaces older, by the date the source gives, else the
  file's date. (3) A person's direct correction in Curated Thoughts
  outranks date; afterwards only a person can replace it. (4) Only a
  whole conflict retires a fact; a single-clause conflict keeps both and
  goes to the report. (5) Nothing is deleted; a replaced fact is kept
  and linked to its replacement. (6) The person gets a report they can
  reverse from; nothing waits for them.
- **R4 — #346 comment rulings (2026-11-13T16:03Z).** A correction a
  person gives to an agent is deposited by the agent as a correction note
  that names what it replaces. It takes effect at once (newest wins) and
  is not yet protected. The app shows the person a short list of their
  own corrections awaiting a signature. Signing protects a correction from
  later agent override. The full report is an in-app list of retired
  facts.
- **R5 — Scope (owner, 2026-12-03).** This PR carries #346, #328 and
  #413 only. #423 and #424 stay in Step 5. #365 stays in Step 6 per D10.
  The commit step gains no new settings reads.

### 5.2 Open owner questions (recommended defaults, vetoable at the owner spec gate)

None of these questions re-opens R1–R5. Each has a recommended default
that the lane builds unless the owner vetoes it at the spec gate.

- **OQ1 — Config shape (W7).** Recommended: one `contradiction` block in
  `config.json`: `{ "mode": "auto" | "flag_unsigned", "signature_kinds":
  [<okf_type>, ...] }`. Absent block = `auto`, empty list. The value name
  `flag_unsigned` replaces the owner's word "strict" to avoid a collision
  with privacy Strict mode. Veto alternative: two separate top-level
  settings, or the literal value `strict`.
- **OQ2 — Whole-conflict test (W1.3).** Recommended: a conservative
  start. A supersession deposit is a whole conflict by declaration: it
  names exactly one target and supplies a full replacement. A synthesis
  candidate is a whole conflict only when it is a near-verbatim pair
  (W1.3 defines the test). Every other candidate is `keep_both` and goes
  to the report. Veto alternative: deposits only; synthesis candidates
  always `keep_both`.
- **OQ3 — Report location and retention (W8).** Recommended: an in-app
  list backed by the contradiction log (a CT-owned table) plus the
  routed proposals that already live in `curated_proposals`. The
  Timeline gains the log as a fourth source. Append-only. Never expires.
  The UI filters by recency. Veto alternative: a retention window.
- **OQ4 — Fast judging model (W1.2).** Recommended: optional and off by
  default. This PR builds no fast-model client. The candidate record
  carries a `detector` field, so a later detect-only pre-filter can add
  candidates. It can never decide a verdict. Every judgment it makes must
  be logged (INTENT rule 6). Veto alternative: build the pre-filter in
  this PR, off by default.
- **OQ5 — Signature identity (W6.3).** Recommended: reuse the existing
  records. A correction that took effect is signed by the existing
  confirmation: `user_confirmed`, `last_verified_by`, and the durable
  `.confirmations.jsonl` line (`db/queue.rs:538-600`). A routed
  correction is signed by approving its proposal in the app, which
  stamps `reviewed_by = 'desktop-ui'` and lands the replacement as
  `user_confirmed` (`db/commit.rs:3103-3109`). No new identity value.
  Veto alternative: a `signature:<os_account>` value in `reviewed_by`.
- **OQ6 — Statement-date scope (W5).** Recommended: `valid_from` carries
  the source-given date. The source keys are the supersession file's
  `deposited_at` bullet, a `stated_at` frontmatter key, and the OKF
  `created_at` frontmatter key, in that order. With no source date,
  `valid_from` stays NULL, and the statement date reads `created_at`
  (the engine's own NULL rule). No backfill. No file mtime (DD2). Veto
  alternative: a backfill stamp, or a new column.
- **OQ7 — Benchmark waiver for #413 (W9).** W9 changes the matcher SQL
  text. The 2026-11-27 waiver (`INTENT.md:309`) covers only fixes whose
  matcher SQL stays byte-identical. Recommended: extend the waiver to W9,
  with a fixture proof that matcher output is byte-identical on brains
  whose temporal columns hold only INTEGER or NULL. The no-superseded,
  exactly-once and byte-identical tests still apply. Veto alternative:
  run LongMemEval, abstention and paraphrase for W9.

### 5.3 Delegated decisions (controller recommendation, vetoable at the owner spec gate)

- **DD1 — Human versus human routes (W1).** A human-tier incoming fact
  against a human-tier target routes to a person. Both stay live.
  Rationale: rule 4 says only humans overrule humans, and the person is
  the one who decides which of their own facts wins. Veto alternative:
  newest wins.
- **DD2 — No file mtime (W5).** "The file's date" in ruling R3(2) reads
  as the date the brain first ingested the file (`created_at`).
  Rationale: a git checkout or a file copy resets mtime per machine. Two
  machines would then reach different verdicts on the same file, against
  INTENT rule 5. Veto alternative: read mtime at ingest.
- **DD3 — An older incoming fact keeps both (W1).** When an agent-tier
  incoming fact is older than its agent-tier target, the verdict is
  `keep_both`, with the reason `target_newer`. The lane does not retire
  the incoming fact on arrival. Veto alternative: insert the incoming
  fact already retired by the target.
- **DD4 — `fact_update` becomes keep-and-link on every path (W2).** This
  includes a person's approval in the app. A metadata-only update (same
  body) stays in place. Consequence: the #418 harvest test
  `reconcile_rewritten_fact_is_unreconciled` changes (§8).
- **DD5 — The synthesis prompt does not change (W4).** The frozen
  prompt goldens (`synthesis.rs:2225-2256`) are a benchmark arm. W4
  treats the model's `update` op as detection. Veto alternative: rewrite
  the prompt lines and re-run the #418 benchmark arms.
- **DD6 — `fact_archive` (W4).** An auto-path `fact_archive` against a
  human-tier target routes (R1). Against an agent-tier target it stays as
  today. Rationale: archive is the forgotten verb, not supersession.
  Veto alternative: convert agent-tier contradiction archives too.
- **DD7 — Malformed temporal values hide the fact (W9).** A non-numeric
  `superseded_at` with a non-NULL `superseded_by` counts as in effect, the
  same as NULL today. A non-numeric `valid_to` counts as expired. REAL
  values compare as numbers and stay valid. Veto alternative: treat a
  malformed `valid_to` as NULL (never expires).
- **DD8 — No repair sweep for malformed values (W9).** The read-side
  guard and the writer contract are enough. Veto alternative: a startup
  sweep that rewrites malformed values.
- **DD9 — The signature list follows `confirmations.enabled` (W6).**
  The list is part of the confirmation surface (`INTENT.md:205-206`).
  Routed proposals still show in the review queue when it is off.
- **DD10 — OVERRIDDEN BY OWNER (2026-12-03, msg 1578061398964043871):**
  a malformed or corrupt `contradiction` block fails CLOSED to
  `flag_unsigned`, with a diagnostic (standing fail-closed config rule).
  The absent block still reads `auto` (OQ1). Recall is unaffected either
  way: D3 guarantees `flag_unsigned` never withholds delivery.
- **DD11 — Reversal rules (W8).** Only the app reverses. A person may
  reverse a `retire` row once. A person may retire the older fact of a
  `keep_both` row. No agent surface (MCP or CLI) reverses. Veto
  alternative: report rows are read-only.
- **DD12 — Deposit status after application (W3).** A routed
  supersession reads `pending` (it waits for a person). Every other
  processed supersession reads `ingested`, and the reply gains an
  `outcome` field that names the verdict.

## 6. Work items

### W1 — The precedence judge (fixed rules)

**Where:** a new module `src-tauri/src/librarian/precedence.rs`.

#### W1.1 The candidate record

The module defines the candidate type. Fields:

| Field | Type | Meaning |
|---|---|---|
| `detector` | enum `SupersessionDeposit`, `Synthesis` | Which detector wrote the candidate. |
| `target_id` | `String` | The target fact's brain id. |
| `incoming_title` | `String` | The incoming fact's title. |
| `incoming_body` | `String` | The incoming fact's body. |
| `incoming_date_ms` | `i64` | The incoming statement date (W5). |
| `incoming_human` | `bool` | True when the incoming fact will land human tier. |
| `declared_whole` | `bool` | True only for a supersession deposit. |
| `source_path` | `String` | The vault-relative path of the source file. |

`incoming_human` must reuse the predicate behind `all_sources_attested`
(`db/commit.rs:3005`) over the candidate's source documents. The plan
must extract a shared helper. It must not copy the SQL.

The judge also reads a target snapshot: `source_type`, `deleted_at`,
the forgotten state (through `forgotten_entry_arm`), `superseded_by`,
`superseded_at`, `valid_from`, `created_at`, and `body`.

#### W1.2 The precedence table

The judge is a pure function: `judge(candidate, target_snapshot) ->
Verdict`. It reads no settings and no clock. It evaluates the rows in
order. The first matching row decides.

| Row | Condition | Verdict | Reason code |
|---|---|---|---|
| P1 | The target is missing, archived, or forgotten. | `no_target` | `target_gone` |
| P2 | The target already has a supersession in effect. | `already_replaced` | `target_replaced` |
| P3 | The target is human tier. | `route` | `human_target` (R1, DD1) |
| P4 | The incoming fact is human tier. | `retire` | `human_correction` (R3(3)) |
| P5 | The conflict fails the whole-conflict test. | `keep_both` | `partial_conflict` (R3(4)) |
| P6 | The incoming date is earlier than the target date. | `keep_both` | `target_newer` (DD3) |
| P7 | Otherwise. | `retire` | `newer_replaces_older` (R3(2)) |

Rules for the table:

- The judge compares statement dates as integers. Equal dates fall
  through to P7, so the later arrival wins.
- Rows P3 and P4 come before the date rows. A human target is never
  retired automatically, at any date. A human incoming fact outranks
  date.
- No row reads the signature-flag mode. Both modes decide identically
  (R2).
- A fast-model pre-filter (OQ4) may only add candidates. It never edits
  a candidate and never sees a verdict before the judge returns.

#### W1.3 The whole-conflict test

The test returns true in two cases only:

1. `declared_whole` is true (a supersession deposit, OQ2).
2. The pair is near-verbatim. Normalize both bodies with
   `normalize_fact_body` (`db/commit.rs`). Split each on whitespace into
   tokens. Strip the longest common token prefix and the longest common
   token suffix. The pair is near-verbatim when both remainders hold
   between 1 and 3 tokens, and the shared tokens are at least 75% of the
   longer sequence.

An identical normalized pair is not a conflict. It falls to the
existing dedupe (`db/commit.rs:1653-1676`).

Owner guardrail 1 (2026-12-03): this test is a strictly deterministic,
logged Rust rule — pure functions over the two bodies. It never calls a
model and never consults a heuristic that a rung cannot re-run and get
the same verdict. Every whole-conflict verdict the judge records in the
contradiction log (W8) carries the two normalized remainders, so Rule 6
audits cleanly.

Example: "the deploy port is 8080" against "the deploy port is 9090"
leaves one token on each side and shares 4 of 5 tokens. It passes.

#### W1 acceptance criteria

- `judge` takes no config, no connection and no clock (API shape).
- Each table row has a truth-table case, plus the tie case and both
  human rows against every date order.
- The whole-conflict test has cases for: one-token swap (pass), four
  changed tokens (fail), 70% shared (fail), identical (fail), empty body
  (fail).

#### W1 tests

- New in-file battery `librarian::precedence::tests`:
  `precedence_truth_table`, `human_target_routes_at_every_date`,
  `human_incoming_retires_at_every_date`, `equal_dates_incoming_wins`,
  `whole_conflict_near_verbatim_cases`.

### W2 — Keep-and-link replacement in the commit step

**Where:** `src-tauri/src/db/commit.rs`, `commit_fact_update`
(`:1820`).

1. When the body changes, `commit_fact_update` must stop overwriting.
   It must insert a new row and retire the target. The new row carries:
   a fresh id from the same generator as `commit_fact_add`; its own
   `librarian-…` token and evidence row; the target's `entity_id`,
   `okf_type`, `area` and stored `tier`; the payload's body, tags and
   confidence; the resolution's `source_type`; and the payload's
   `valid_from` (W5).
2. The target row gets `superseded_by = <new id>` and
   `superseded_at = ctx.now_ms`. The plan must read the engine's
   `supersede` in the pinned `core-llm-wiki` `dist/index.js` and mirror
   its exact column set, including any `valid_to` and `prior_valid_to`
   writes (INTENT rule 12). The plan must cite the dist line it read.
3. When the body does not change, the update stays in place. That is the
   existing `else` branch at `:1985-1997`.
4. Both rows must get an outbox row through `push_entries_outbox`
   (`:1362`): an Insert for the new row, an Update for the retired row.
   `wiki_fact_outbox_payload` (`:1267`) must gain `valid_from`,
   `superseded_by` and `superseded_at`. The receive path is the
   `PgSink` write of `event.payload` as JSON into `wiki_outbox_events`
   (`src-tauri/src/outbox/postgres.rs:48-62`). No CT-side inbound
   applier exists (Step 8 owns cross-machine trust, INTENT rule 5).
5. **Human-target backstop.** `resolve_proposal` must refuse, before any
   write, an accepted `fact_update` whose target is human tier when
   `options.human_surface` is false. The error text must name the app.
   This is a tier read from the brain, not a settings read (R5).
6. The commit step must stay config-free. W2 adds no settings read.

#### W2 acceptance criteria

- After an accepted body-changing `fact_update`, both rows exist. The
  old body is unchanged. The old row's `superseded_by` names the new
  row.
- The outbox carries an Insert for the new row and an Update for the old
  row. Each payload carries the three new fields.
- `ct proposals review` cannot accept a `fact_update` against a
  human-tier target. The desktop resolve path can.

#### W2 tests

- `db/commit.rs` tests: new `fact_update_keeps_old_row_and_links_it`,
  `fact_update_metadata_only_stays_in_place`,
  `fact_update_human_target_refused_off_app_surface`,
  `fact_update_human_target_accepted_on_app_surface`,
  `fact_update_outbox_carries_supersession_fields`.
- New round-trip test at the transport boundary: the payload carries the
  three fields, `sync_batch` passes them through unchanged, and the
  `CountingSink` in `outbox/mod.rs:401` receives them (GROUND-TRUTHS §3).
- `tools/tests/ct_proposals.rs`: new
  `review_refuses_fact_update_on_human_target`.
- Existing tests that change: see §8.

### W3 — The Librarian applies supersession deposits (#328)

**Where:** a new function `apply_supersession_deposit` in
`src-tauri/src/librarian/supersession.rs`, called from
`generate_summary_inner` (`src-tauri/src/librarian/mod.rs`) after the
`index` folder-mode return, the `chunks-only` tier gate and the per-note
`wisdom: false` check, and before the `synthesize`/`summarize` choice.
The extraction opt-outs therefore win: a deposit one of them suppresses
records no outcome, so it reads `pending` for as long as the opt-out
stands. This is an explicit exception to INTENT rule 4: in an opted-out
(`index`, `chunks-only` or `wisdom: false`) ingest the supersession is not
applied while the opt-out stands.

1. When `source_path` sits under `SUPERSESSIONS_PREFIX`
   (`wisdom_deposit.rs:23`), the Librarian must run the applier and
   return. It must not run synthesis. The applier needs no generation
   model (INTENT rule 6: recall works without the fast model).
2. The applier parses the file written by `render_supersession_file`:
   the `supersedes` token, `deposited_at`, `reason`, the replacement
   title and body, and the optional attribution frontmatter (W6).
3. The applier resolves the token to the live fact with that
   `source_ref`. It builds one candidate with `detector =
   SupersessionDeposit` and `declared_whole = true`, and calls the judge.
4. The applier acts on the verdict:
   - `retire`: insert a `curated_proposals` row (kind `update_entity`,
     the target's entity) with one `fact_update` item (target id, the
     replacement body, evidence = the deposit's chunks). Then resolve it
     through `auto_approve_proposal`. W2 does the keep-and-link.
   - `route`: insert the same proposal and leave it `pending`. A person
     resolves it in the app.
   - `no_target`, `already_replaced`: write nothing to the facts.
   - Every verdict appends one contradiction-log row (W8).
5. **Idempotency.** There is at most one TERMINAL (non-failed) outcome row
   per deposit. A terminal row has an incoming fact, or a verdict of
   `route`, `no_target` or `already_replaced`. A re-run after one writes no
   second fact and no second log row. The row of a failed attempt (a writing
   verdict with no incoming fact) does not block: a successful retry appends
   a complete, reversible row and leaves the failed row untouched. A failed
   row offers no Reverse.
6. **Only the ingesting machine applies.** The applier runs only inside
   the ingest pipeline of the machine that ingests the file. No synced
   row triggers it.
7. `wisdom_deposit_status` (`wisdom_deposit.rs:455-458`) follows DD12.
   The reply gains `outcome` (`#[serde(skip_serializing_if =
   "Option::is_none")]`) with the verdict and reason code.
8. The comment at `wisdom_deposit.rs:1516-1520` and the doc comment at
   `:445-454` must be rewritten to describe the applier.
9. The MCP description at `mcp_server.rs:293` stays byte-identical. Its
   two promises become true with this work item.
10. The `summarize` folder rule (`db/connection.rs:774-779`) stays. The
    applier preempts it.

#### W3 acceptance criteria

- An agent-tier target is retired within the deposit's ingest. A recall
  for the old body returns the replacement, not the old fact.
- A human-tier target stays live. A pending proposal names it. The
  deposit status reads `pending`.
- Re-ingest of the same file changes nothing.
- Two scratch brains over one vault, each ingesting the same deposit,
  reach the same verdict and the same link shape. (Fact ids differ, E8.)

#### W3 tests

- `wisdom_deposit.rs` tests: `status_supersession_lane_stays_pending_after_ingested_kick`
  keeps its assertion for the not-yet-applied case. Its doc comment
  changes. New `status_supersession_lane_reads_ingested_after_application`
  and `status_supersession_lane_routed_reads_pending_with_outcome`.
- New integration battery `src-tauri/tests/supersession_apply.rs`:
  `agent_target_is_retired_and_linked`, `human_target_routes_to_queue`,
  `reingest_is_idempotent`, `missing_target_logs_target_gone`,
  `two_brains_one_vault_same_verdict`, `apply_runs_without_generation_model`.
- New CLI battery `tools/tests/ct_supersession_apply.rs` (spawns `ct`):
  `propose_supersession_then_status_reads_ingested`,
  `wisdom_match_delivers_replacement_as_correction` (S7 goes live).

### W4 — Synthesis conflicts go through the judge (detection boundary)

**Where:** `write_proposal_bundle` (`librarian/synthesis.rs:2180`),
before `insert_proposal` at `:2187`, only when `auto_approve` is true.

The model's `update` op is the detection (DD5). The judge decides. A
proposal that waits for a person needs no judge: the person decides.

1. For each `fact_update` item, build a candidate with `detector =
   Synthesis` and `declared_whole = false`. Call the judge.
2. Act on the verdict inside the bundle, before the insert:
   - `retire`: the item stays a `fact_update`. W2 applies it.
   - `keep_both`: the item becomes a `fact_add` with the same body,
     tags, confidence and evidence.
   - `route`: the item moves to a new sibling proposal for the same
     entity, inserted `pending`.
   - `no_target`, `already_replaced`: the item becomes a `fact_add`.
3. For each `fact_archive` item whose target is human tier, the item
   moves to the routed sibling (DD6).
4. **Sibling hazard (E1).** `insert_proposal` calls
   `supersede_stale_pending` (`db/proposals.rs:331-333`). That function
   would mark one sibling `superseded`, because both share entity and
   trigger. The sweep must exclude the sibling ids of the same bundle.
   The auto-approved sibling must still reach `resolve_proposal` as
   `pending`.
5. A routed sibling carries exactly one item. So the #423 gap (omitted
   decisions read as rejected, `db/commit.rs:3238-3243`) cannot reach it.
6. Every candidate appends one contradiction-log row (W8).
7. The prompt text does not change (DD5).

#### W4 acceptance criteria

- An auto-approved synthesis never changes a human-tier fact.
- A near-verbatim agent-vs-agent update retires and links.
- A non-near-verbatim update keeps both facts live and logs
  `partial_conflict`.
- The auto-approved proposal and its routed sibling both exist after
  the write. Neither is `superseded`.

#### W4 tests

- `librarian/synthesis.rs` tests, beside `deposit_kind_never_rides_a_fact_update_payload`
  (`:4810`): new `auto_update_on_human_target_routes_sibling`,
  `auto_update_partial_conflict_becomes_fact_add`,
  `auto_update_near_verbatim_retires`, `auto_archive_on_human_target_routes`,
  `routed_sibling_is_not_superseded_by_stale_sweep`.
- `db/proposals.rs` tests: new
  `stale_sweep_skips_same_bundle_siblings`; the existing
  `supersede_marks_older_pending_for_same_target_and_trigger` (`:780`)
  must stay green.

### W5 — Statement dates

**Where:** the source-date reader in `librarian/precedence.rs`; the
`fact_add` and `fact_update` payloads; the INSERT at
`db/commit.rs:1734-1755`.

1. The reader extracts one date per source file, in this order: the
   supersession `deposited_at` bullet; the `stated_at` frontmatter key;
   the OKF `created_at` frontmatter key (parsed by
   `okf/frontmatter.rs:465`). Accepted forms: RFC 3339 and `YYYY-MM-DD`
   (read as 00:00 UTC). Any other value counts as absent.
2. Synthesis puts the date in each `fact_add` and `fact_update`
   payload as `valid_from` (epoch ms). Commit binds it verbatim, NULL
   when absent. This is the same carrier posture as `area` and `kind`
   (`db/commit.rs:1716-1729`). It is not a settings read.
3. The judge reads `COALESCE(valid_from, created_at)` for the target.
   Existing rows need no backfill (OQ6, E7).
4. No code reads a file mtime (DD2).
5. `stated_at` is a new frontmatter term. The PR must propose it for
   the glossary (EA new-term gate).

#### W5 acceptance criteria

- A fact from a file with `stated_at: 2026-01-05` stores
  `valid_from = 1767571200000`.
- A fact from a file with no date stores NULL. Its statement date reads
  `created_at`.
- An older-dated agent update against a newer agent target logs
  `target_newer` and keeps both.

#### W5 tests

- `librarian::precedence::tests`: `source_date_key_order`,
  `source_date_rejects_free_text`.
- `db/commit.rs` tests: `fact_add_binds_valid_from_from_payload`,
  `fact_add_absent_valid_from_binds_null`.
- `src-tauri/tests/timestamp_units.rs`: one new case pinning `valid_from`
  as milliseconds.

### W6 — Correction notes and the signature list

#### W6.1 The correction note

1. `WisdomProposeSupersessionParams` (`wisdom_deposit.rs:79-93`) gains
   `attribution: Option<DepositAttribution>` with `#[serde(default)]`.
2. `render_supersession_file` writes the attribution frontmatter in the
   same keys as a deposit (`wisdom_deposit.rs:214-218`). With no
   attribution, the file stays byte-identical to today.
3. The derived `deposit_attribution` row is written as for a deposit.
4. `ct wisdom propose-supersession` (`tools/src/bin/ct.rs:869-878`)
   gains the same attribution flags as `ct wisdom deposit`.
5. A correction note against an agent-tier target takes effect at once
   (W3, P7). Its replacement fact is agent tier. It is not protected
   (R4).
6. A correction note against a human-tier target routes (W3, P3).

#### W6.2 The signature list

1. A new query `signature_list` in `db/queue.rs` returns two kinds of
   rows:
   - live agent-tier facts whose evidence document is a supersession
     deposit with a `deposit_attribution` row;
   - pending routed proposals whose trigger document is such a deposit.
2. In signature-flag mode, the list also holds every live agent-tier
   fact that retired another fact automatically and whose `okf_type` is
   in `signature_kinds` (W7).
3. The app shows the list as a section of `QueueMode`
   (`src/components/modes/QueueMode.tsx`), titled "Your corrections".
4. The list follows `confirmations.enabled` (DD9).
5. No agent surface lists or signs (INTENT rule 2).

> **Errata 2026-12-05 (issue #440):** (a) the listing half of item 5 is
> amended — agents may read this list, strictly read-only; signing stays
> app-only. (b) Routed corrections whose target is not live (archived,
> healed or deleted) — or whose target already has an IN-EFFECT supersession
> (a replacement target is signable only while it is the live head; a
> supersession scheduled for the future keeps the row listed) — are now
> excluded from `signature_list`, so the app's "Your corrections" no longer
> lists them; the proposal stays pending. The in-effect-supersession class
> was flagged to the owner at the #443 merge ask and owner-CONFIRMED
> 2026-12-05 (verbatim ack in the #440 spec DD3).

#### W6.3 Signing

- For a fact row, "Sign" calls the existing `queue_confirm_cmd`
  (`src-tauri/src/queue_api.rs:40`) → `confirm_fact_at`. The fact
  becomes `user_confirmed`. P3 then protects it from agent retirement.
- For a routed proposal row, "Sign" calls the existing
  `resolve_proposal_cmd` with the desktop surface. The replacement lands
  `user_confirmed` and the target retires.
- Owner guardrail 2a (2026-12-03): **SUPERSEDED** by the owner ruling on
  PR #441 (2026-12-04, Q3 = No, msg 1578577854294392895): the CLI human
  stamp counts NO MORE. A `ct proposals review` approval resolves at
  agent tier (spec §3.7-A) and is NOT a person's confirmation anywhere —
  `signature_list` clears only in the app, and off-app surfaces cannot
  decide routed corrections at all, reject included. (The original text
  — the CLI stamp "recognized alongside `desktop-ui`" as a person's
  confirmation — is preserved in git history and no longer governs.)
- No new identity value is written (OQ5).

#### W6 acceptance criteria

- A correction note with attribution appears in the signature list.
- After "Sign", the fact is human tier and leaves the list. A later
  agent supersession of it routes.
- With `confirmations.enabled = false`, the list is empty.

#### W6 tests

- `wisdom_deposit.rs` tests: `supersession_with_attribution_renders_frontmatter`,
  `supersession_without_attribution_is_byte_identical`.
- `db/queue.rs` tests: `signature_list_holds_attributed_corrections`,
  `signed_correction_leaves_list_and_resists_agent_supersession`,
  `signature_list_empty_when_confirmations_disabled`.
- `src/__tests__/QueueMode.test.tsx`: new cases for the "Your
  corrections" section and the two "Sign" paths.
- `src-tauri/tests/mcp_integration.rs`: the tool list at `:559-560` is
  unchanged; add one call with `attribution` to
  `wisdom_propose_supersession`.

### W7 — Signature-flag mode (flags only, D3)

**Where:** `src-tauri/src/config/mod.rs`; `WisdomItem`
(`wisdom_match.rs:140-160`); the signature list (W6.2).

1. **Config.** New `ContradictionConfig { mode: ContradictionMode,
   signature_kinds: Vec<String> }` with `ContradictionMode { Auto,
   FlagUnsigned }` serialized `auto` and `flag_unsigned`. `BrainConfig`
   gains `#[serde(default)] pub contradiction: ContradictionConfig`.
   `write()` must persist the block, like `confirmations`
   (`config/mod.rs:2938-2945`).
2. **Read path.** New `contradiction_config_for_db(db_path)` and
   `contradiction_config_at(config_path)`, built like
   `confirmation_enabled_for_db` and `confirmation_enabled_at`
   (`config/mod.rs:1252-1281`). They resolve through `brain_paths_for`.
   So the desktop app, the MCP sidecar, and a `ct` child process spawned
   by an agent hook read the same file when their
   `CURATED_BRAIN_CONFIG` and `CURATED_BRAIN_DB` overrides agree. A
   malformed or corrupt block fails closed to `flag_unsigned`, with a
   diagnostic; the absent block reads `auto` (DD10 as overridden by the
   owner).
3. **Flag.** `WisdomItem` gains `#[serde(skip_serializing_if =
   "Option::is_none")] pub awaits_signature: Option<bool>`. The value is
   `Some(true)` only when the mode is `flag_unsigned`, the item's `kind`
   is in `signature_kinds`, and the item is not human tier. Otherwise it
   is `None`. In `auto` mode every output stays byte-identical.
4. **Surfaces that carry the flag.** Every serializer of `WisdomItem`:
   `ct wisdom match` entries and corrections, and every other
   `WisdomItem` producer the plan finds with `rg "WisdomItem \{"` over
   `src-tauri/` and `tools/`. The plan must list each producer.
5. **Never.** The mode never holds delivery. It never holds a
   retirement. It never changes a verdict. The judge and the commit
   step never read it (R2, R5).
6. **Name.** No identifier, config key or UI string for this feature
   may contain the word "strict".

#### W7 acceptance criteria

- With the block absent, `message_mode_output_byte_identical`
  (`tool_dispatch.rs:2493`) passes unchanged.
- In `flag_unsigned` mode with `signature_kinds = ["decision"]`, an
  agent-tier `decision` item carries `"awaits_signature": true`. A
  human-tier one does not.
- The same config resolves identically in the app and in a spawned `ct`
  child that points at the brain through `CURATED_BRAIN_CONFIG`.

#### W7 tests

- `config/mod.rs` tests: `contradiction_block_absent_is_auto`,
  `contradiction_block_round_trips_through_write`,
  `contradiction_block_degraded_fails_closed_to_flag_unsigned`.
- `src-tauri/tests/config_leniency.rs` and `config_write.rs`: one case
  each for the new block.
- `tool_dispatch.rs`: the byte pin comment names `awaits_signature` as
  the exception, emitted only in `flag_unsigned` mode (GROUND-TRUTHS §5).
- `tools/tests/ct_wisdom_match.rs`: new
  `flag_unsigned_marks_listed_kind_in_child_process`.

### W8 — The contradiction report and reversal

#### W8.1 The contradiction log

The log is a CT-owned table. It is created by an ungated, idempotent
DDL file `src-tauri/src/db/migrations/0003_contradiction_log.sql`. The
precedents are `0001_deposit_attribution.sql` and
`0002_stated_verification.sql` (`db/connection.rs:887`, `:894`). It
writes no `schema_version` stamp.

```sql
CREATE TABLE IF NOT EXISTS contradiction_log (
    id          TEXT PRIMARY KEY,
    created_at  INTEGER NOT NULL,
    verdict     TEXT NOT NULL CHECK(verdict IN
                  ('retire','keep_both','route','no_target',
                   'already_replaced','reversed')),
    reason      TEXT NOT NULL,
    detector    TEXT NOT NULL,
    target_id   TEXT NOT NULL,
    incoming_id TEXT,
    proposal_id TEXT,
    source_path TEXT,
    reverses_id TEXT
);
CREATE INDEX IF NOT EXISTS idx_contradiction_log_created
    ON contradiction_log(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_contradiction_log_source
    ON contradiction_log(source_path);
```

Rules:

- Append-only. No code may UPDATE or DELETE a row. A test greps for
  writers.
- No retention window. Rows never expire (OQ3).
- The log stays on its machine. The fact links it describes sync through
  the outbox (W2).
- The log is not an engine table. It does not touch
  `LLM_WIKI_PACKAGE_DDL`. So `package_ddl_matches_rust` is not affected
  (GROUND-TRUTHS §2).

#### W8.2 The report

1. A new Tauri command `contradiction_report_cmd(filter)` returns log
   rows joined to the target and incoming titles, newest first.
2. Routed rows show the live state of their proposal.
3. The Timeline (`db/events.rs:1-2`, `list_events`) gains the log as a
   fourth source, `kind = 'other'` with `raw_type = 'contradiction'`.
4. The app shows the report as a new tab in the timeline area
   (`src/components/timeline/`).
5. The report must not write `llm_wiki_events` rows. Reason: an event
   with `related_entry_id` set and `forgotten_at` NULL counts as a live
   backing event for the forgotten arm (`wisdom_match.rs:4797`, golden
   text). It would bring a forgotten fact back.

#### W8.3 Reversal

1. New Tauri command `contradiction_reverse_cmd(log_id)`. It exists only
   in the app (DD11, INTENT rule 1).
2. For a `retire` row, in one transaction: clear the target's
   supersession (restore the engine's `prior_valid_to` rule, W2 item 2);
   retire the incoming fact with `superseded_by = target_id`; write
   outbox Updates for both rows; append a `reversed` log row with
   `reverses_id`.
3. Reversal refuses when the incoming fact is no longer live, or when
   the row was already reversed.
4. For a `keep_both` row, the app offers "Retire the older fact". It
   resolves through W2 with `human_surface = true` and appends a
   `retire` row with reason `person`.

#### W8 acceptance criteria

- Every judge verdict appears in the report within the same ingest.
- After reversal, the target is live, the incoming fact is retired and
  linked, and a `reversed` row exists. No row was deleted.
- `rg "UPDATE contradiction_log|DELETE FROM contradiction_log"` over
  `src-tauri/` and `tools/` finds nothing.

#### W8 tests

- New integration battery `src-tauri/tests/contradiction_report.rs`:
  `report_lists_every_verdict`, `reverse_restores_target_and_relinks`,
  `reverse_twice_refuses`, `retire_older_from_keep_both`,
  `report_writes_no_wiki_events`, `log_has_no_update_or_delete_writer`.
- `db/events.rs` tests: `timeline_includes_contradiction_rows`.
- New `src/__tests__/ContradictionReport.test.tsx`.

### W9 — Temporal-arm hardening (#413)

**Where:** `src-tauri/src/wisdom_match.rs:851`, `:861-875`, `:888`,
`:2097-2101`.

1. The superseded arm becomes:
   `e.superseded_by IS NULL OR (typeof(e.superseded_at) IN
   ('integer','real') AND e.superseded_at > :now)`.
2. The `valid_to` arm becomes:
   `e.valid_to IS NULL OR (typeof(e.valid_to) IN ('integer','real')
   AND e.valid_to > :now)`.
3. `superseded_in_effect_sql` must derive the guard from the new clause:
   `e.superseded_by IS NOT NULL AND (e.superseded_at IS NULL OR
   typeof(e.superseded_at) NOT IN ('integer','real') OR
   e.superseded_at <= :now)`. The derivation must stay a function of
   `SUPERSEDED_ARM_CLAUSE`, never a hand-typed twin (#378 class). Its
   `unreachable!` must cover the new shape.
4. `resolve_head` must read `valid_to` as `rusqlite::types::Value`. A
   non-numeric value ends the chain as expired. It must never fail the
   call.
5. **Writer contract.** Every writer of `superseded_at`, `valid_to` and
   `valid_from` binds `i64`. W2, W3, W5 and W8 are the only new writers.
6. Surfaces touched: every row of §2.6, through the shared constant, plus
   S7b (`resolve_head`). The hand-typed twin in
   `tools/tests/calibrate_two_stage_harness.rs:371-374` and `:468-469`
   must change with it.
7. Benchmarks: OQ7.

#### W9 acceptance criteria (RED first)

The lane must commit the new tests first, failing, then the fix.

- A fact with `superseded_by = 'x'` and `superseded_at = 'garbage'` is
  hidden on: `ct wisdom match` (two-stage and v1), `ct wisdom brief`, the
  confirmation queue, `ct recall`, `ct wiki list`, MCP
  `curated_get_wiki_entry` (app and sidecar), `wiki_search`, graph
  traversal. `ct wiki get` labels it `superseded`.
- A fact with `valid_to = '2099-01-01'` (TEXT) is hidden on the same
  surfaces.
- A chain hop with a TEXT `valid_to` does not fail `ct wisdom match`.
- On a brain whose temporal columns hold only INTEGER or NULL, matcher
  output is byte-identical before and after (OQ7 fixture proof).

#### W9 tests

- `wisdom_match.rs` tests: the goldens at `:4793-4817`, `:4885-4886`,
  `:4968-4969` and `:4999` change to the new text. New
  `text_superseded_at_is_in_effect`, `text_valid_to_is_expired`,
  `real_valid_to_compares_numerically`,
  `resolve_head_text_valid_to_ends_chain_without_error`,
  `superseded_label_guard_derivation_covers_typeof_shape`.
- `two_stage.rs`: new `text_temporal_values_never_eligible` beside the
  test at `:565-572`.
- `db/queue.rs`: new `queue_hides_text_superseded_and_text_expired`.
- `tools/src/queries.rs:1957-1962`: the derived-guard golden changes.
- `tools/tests/read_surface_eligibility.rs`: new cases for S1a, S2, S3
  with TEXT values.
- `src-tauri/tests/wiki_graph.rs` and `wiki_graph.rs:2609-2628`: the
  markers `"superseded_at > "` and `"valid_to > "` still match the new
  text. The plan must confirm by running them.
- `tools/tests/ct_wisdom_brief.rs`, `tools/tests/ct_recall_eligibility.rs`:
  one TEXT-value case each.
- `src-tauri/src/tool_dispatch.rs:2493` `message_mode_output_byte_identical`:
  stays green unchanged (INTEGER-only fixture).

### W10 — ROADMAP updates

Owner guardrail 3 (2026-12-03): these edits mark ONLY Step 7 and the
#413 move. They must not read as, or imply, that Steps 4, 5 or 6 have
completed out of sequence. Step 4 keeps its open Promise wording for
#341 and #331; Steps 5 and 6 stay byte-identical.

These edits land in the PR's cleanup commit, per the "How status
works" rules (`docs/ROADMAP.md:28-63`).

1. **Step 7.** Under the heading, add the done mark in the form
   `Done — merged <date>, PR #<n>, spec
   specs/2026-12-03-contradiction-precedence/spec.md`. The cleanup
   commit writes the real Eastern merge day and PR number.
2. **Step 7 Absorbs** (`:237`): add "#413 (moved from step 4 by owner
   directive, 2026-12-03)".
3. **Step 4.** Replace "#413 still needs its own spec." (`:189`) with
   "#413 moved to step 7 by owner directive (2026-12-03)." Remove #413
   from Absorbs (`:191`). Change the Promise line (`:192-193`) to
   "**PLANNED** for #341 and #331 inside the step".
4. **Step 5 and Step 6** stay byte-identical.
5. The PR body must say that moving #413 between steps is an amendment
   (`docs/ROADMAP.md:25-26`).
6. INTENT.md does not change (`docs/ROADMAP.md:234`: "No INTENT
   amendment is needed").

#### W10 acceptance criteria

- `git diff main -- docs/ROADMAP.md` touches only the Step 4 and Step 7
  blocks.
- `git diff main -- INTENT.md` is empty.

## 7. Read surfaces after the change, per tier

D2 makes tier the deciding dimension. This table states, per tier and
per surface, what changes once the applier and the judge write
supersessions.

| Surface | Agent-tier target, `retire` | Agent-tier target, `keep_both` | Human-tier target |
|---|---|---|---|
| `ct wisdom match` entries (§2.6) | Old fact hidden; replacement delivered. | Both delivered. | Unchanged until a person signs the routed proposal. |
| `ct wisdom match` corrections (S7) | Live in production for the first time: a caller that holds the old id in `exclude` receives the replacement. | No correction. | No correction until signed. |
| `ct wisdom brief` | Old fact hidden. | Both. | Unchanged. |
| MCP recall, `wiki_context`, `wiki_search`, traversal | Old fact hidden. | Both. | Unchanged. |
| `curated_get_wiki_entry` (S1a, S1b), `ct wiki list` (S2) | Old fact hidden. | Both. | Unchanged. |
| `ct wiki get` (S3) | Old fact shown, labeled `superseded`, with `superseded_by`. | Both live. | Unchanged. |
| Confirmation queue (S5) | Old fact leaves the queue. Replacement enters it. | Both in the queue. | Human facts are never in the queue (`db/queue.rs:321`). |
| Signature list (W6) | Holds the replacement when it is a correction note, or a listed kind in flag mode. | Holds an attributed incoming fact. | Holds the routed proposal. |
| Review queue (app `ReviewMode`, `ct proposals`, MCP `curated_proposals_list`) | No new row. | No new row. | One routed proposal per conflict. |
| Synthesis candidates (`synthesis.rs:619`) | Old fact no longer fed to the model. | Both fed. | Unchanged. |
| App entity view (`db/entities.rs:548-556`) | Old fact still shown (excluded surface, history visible). | Both. | Unchanged. |
| Report (W8) | One `retire` row, reversible. | One `keep_both` row. | One `route` row. |

A human-tier incoming fact against an agent-tier target (P4) behaves
like the "retire" column. Human versus human (DD1) behaves like the
"human-tier target" column.

## 8. Test fallout survey

The survey grepped the whole test tree: `src-tauri/src` in-file tests,
`src-tauri/tests/`, `tools/src` in-file tests, `tools/tests/` (these
spawn `ct` child processes), and `src/__tests__/`. Patterns:
`superseded_by`, `superseded_at`, `valid_to`, `propose_supersession`,
`supersessions/`, `fact_update`.

| Test | Cite | Action |
|---|---|---|
| `status_supersession_lane_stays_pending_after_ingested_kick` | `src-tauri/src/wisdom_deposit.rs:1767` | Doc comment changes. Assertion holds for the not-applied case. Re-read at plan time. |
| `fact_update_preserves_existing_okf_type` | `src-tauri/src/db/commit.rs:4046` | Assert on the new row (W2). |
| `fact_update_preserves_existing_area` | `src-tauri/src/db/commit.rs:4078` | Assert on the new row. |
| `fact_update_re_stamps_embed_scheme_with_the_blob` | `src-tauri/src/db/commit.rs:4225` | Assert on the new row. |
| `fact_update_targets_loser_keyed_row_and_rekeys_to_survivor` | `src-tauri/src/db/commit.rs:4671` | The new row carries the survivor; the old row is retired. |
| `fact_update_succeeds_when_source_ref_is_null` | `src-tauri/src/db/commit.rs:6102` | Re-read; the new row gets a token. |
| `reconcile_rewritten_fact_is_unreconciled` | `tools/src/harvest.rs:3006` | **Premise changes (DD4).** The test relies on `fact_update` erasing "fact F original". With keep-and-link the old body stays, and `wiki_bodies` (`harvest.rs:813-822`) reads every body by design. The plan must rewrite the test to pin the new truth and say so in the PR body. This is the #418 harvest, owned by Step 5; the lane changes only this test, not the harvest code. |
| Eligibility goldens | `src-tauri/src/wisdom_match.rs:4793-4817`, `:4885`, `:4968`, `:4999` | New text (W9). |
| Derived-guard golden | `tools/src/queries.rs:1957-1962` | New text (W9). |
| Hand-typed arm twin | `tools/tests/calibrate_two_stage_harness.rs:371-374`, `:468-469` | New text (W9). |
| Arm markers | `src-tauri/src/wiki_graph.rs:2609-2628` | Expected to survive (markers are substrings of the new text). |
| Prompt goldens | `src-tauri/src/librarian/synthesis.rs:2225-2256` | Unchanged (DD5). |
| Byte pin | `src-tauri/src/tool_dispatch.rs:2493` | Unchanged; comment names `awaits_signature` (W7). |
| Tool list | `src-tauri/tests/mcp_integration.rs:559-560` | Unchanged. |
| `fact_update` previews | `src/__tests__/proposalEntityPreview.test.ts:70`, `:87` | Unchanged: the item type and payload keep their shape. |
| Fixture DB | `src-tauri/src/db/testdata/ct-brain-v32-core-8.0.2.db` | Holds `fact_update` rows. No schema change touches it. |
| Exactly-once | `src-tauri/src/pipeline/mod.rs:2813` (named by INTENT step 4 precedent) | Must stay green. |


Owner guardrail 2b (2026-12-03): the DD4 test rewrite above is bounded
to the keep-and-link STORAGE shape (what rows exist after a body
change). This lane makes NO change to `resolve_proposal` item-submission
completeness semantics — omitted-decision recording stays exactly as it
is and belongs to the Step 5 `#423 + #424` lane.

No existing battery covers `ct wisdom propose-supersession` end to end
(grep of `tools/tests/` for `propose`: no hit). W3 adds one.

## 9. Files touched

- New: `src-tauri/src/librarian/precedence.rs`,
  `src-tauri/src/librarian/supersession.rs`,
  `src-tauri/src/db/migrations/0003_contradiction_log.sql`,
  `src-tauri/tests/supersession_apply.rs`,
  `src-tauri/tests/contradiction_report.rs`,
  `tools/tests/ct_supersession_apply.rs`,
  `src/components/timeline/ContradictionReport.tsx`,
  `src/__tests__/ContradictionReport.test.tsx`.
- Changed (Rust): `src-tauri/src/librarian/mod.rs`,
  `src-tauri/src/librarian/synthesis.rs`, `src-tauri/src/db/commit.rs`,
  `src-tauri/src/db/proposals.rs`, `src-tauri/src/db/queue.rs`,
  `src-tauri/src/db/events.rs`, `src-tauri/src/db/connection.rs` (one
  inline `include_str!` line for the DDL, no `schema.rs` constant),
  `src-tauri/src/db/contradiction.rs` (log, report, reversal),
  `src-tauri/src/timeline_api.rs` (Tauri commands),
  `src-tauri/src/wisdom_deposit.rs`,
  `src-tauri/src/wisdom_match.rs`, `src-tauri/src/config/mod.rs`,
  `src-tauri/src/queue_api.rs`, `src-tauri/src/lib.rs` (command
  registration), `src-tauri/src/tool_dispatch.rs` (pin comment),
  `tools/src/bin/ct.rs`, `tools/src/queries.rs` (golden only),
  `tools/src/harvest.rs` (one test).
- Changed (frontend): `src/components/modes/QueueMode.tsx`,
  `src/lib/tauri.ts`, `src/__tests__/QueueMode.test.tsx`.
- Changed (tests): `tools/tests/calibrate_two_stage_harness.rs`,
  `tools/tests/read_surface_eligibility.rs`,
  `tools/tests/ct_wisdom_match.rs`, `tools/tests/ct_wisdom_brief.rs`,
  `tools/tests/ct_recall_eligibility.rs`, `tools/tests/ct_proposals.rs`,
  `src-tauri/tests/mcp_integration.rs`,
  `src-tauri/tests/config_leniency.rs`, `src-tauri/tests/config_write.rs`,
  `src-tauri/tests/timestamp_units.rs`.
- Docs: `docs/ROADMAP.md` (W10). The PR proposes `stated_at`,
  "correction note", "signature list" and "signature-flag mode" for the
  EA glossary.

**Migration ground truth.** `grep -n "MIGRATION_V" src-tauri/src/db/schema.rs
src-tauri/src/db/connection.rs | tail` shows the constants end at
`MIGRATION_V26` (`schema.rs:537`). The stamped ladder runs higher: the
live maximum is `ENGINE9_MIRROR_VERSION = 33`
(`db/connection.rs:1448`). The next slot is V34. This design claims no
slot. It adds no column: `valid_from`, `superseded_by` and
`superseded_at` already exist (§2.3 item 2). The one new table is
CT-owned and uses the ungated `migrations/` file precedent (W8.1). If
the plan finds that a stamped migration is needed, it must take V34,
re-pin the number live at that time, and update the schema-guard pins at
`db/schema_guard.rs:416-428`.

## 10. Gate recipes

The implementation lane runs these. The spec does not run them.

1. Before any cargo command, export
   `CARGO_TARGET_DIR=<absolute repo root>/.cargo-shared-target`. Confirm
   at least 30G free with `df -h "$(dirname "$CARGO_TARGET_DIR")"`
   (AGENTS.md).
2. Cargo work for this lane is serial with every other lane: one cargo
   worktree at a time, two machine-wide at most (AGENTS.md).
3. Re-baseline the lib test count on `8caf8122` when the lane starts.
4. Clippy, from `src-tauri/`:
   `cargo clippy --all-targets --features test-utils -- -D warnings`.
5. Clippy for the tools crate:
   `cargo clippy --manifest-path tools/Cargo.toml --all-targets -- -D warnings`.
6. Library and integration tests, serial, full features (the CI shape,
   `.github/workflows/ci.yml:112`, `:189`):
   `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1`.
7. New batteries first, by name: `--test supersession_apply`,
   `--test contradiction_report`, each with
   `--manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server`.
8. Tools tests:
   `cargo test --manifest-path tools/Cargo.toml -- --test-threads=1`
   (covers `ct_supersession_apply`, `read_surface_eligibility`,
   `ct_wisdom_match`, `ct_proposals`, `calibrate_two_stage_harness`).
9. Frontend: `npx vitest run`.
10. Benchmarks per INTENT step 4: the no-superseded, exactly-once and
    byte-identical tests; the two-machine property through
    `two_brains_one_vault_same_verdict` (W3); LongMemEval, abstention and
    paraphrase per OQ7's ruling.
11. On a linker `Bus error` or `ENOSPC`: stop and report. Never delete a
    cache to continue (AGENTS.md).
12. Post-session: `du -sh .cargo-shared-target` and a sweep for stray
    `target/` directories.

## 11. Rejected alternatives

- **A new `fact_supersede` item type.** We rejected it because the
  `curated_proposal_items` CHECK (`db/okf_ddl.rs:255-256`) cannot change
  without a table rebuild. `fact_update` with keep-and-link expresses
  the same act (W2).
- **Reuse `curated_proposals.status = 'superseded'`.** We rejected it
  because that value already means "a newer pending proposal replaced
  this one" (E1).
- **Report rows in `llm_wiki_events`.** We rejected it because a live
  event row can revive a forgotten fact through the forgotten arm (W8.2
  item 5).
- **File mtime as the file date.** We rejected it because mtime differs
  per machine (DD2).
- **A model label for whole or partial conflict.** We rejected it
  because ruling R3(1) says a model only detects.
- **A repair sweep instead of the SQL guard for #413.** We rejected it
  because a sweep leaves a window between a bad write and the next
  sweep (DD8).
- **A delivery hold for unsigned facts.** We rejected it by ruling D3.

## 12. Non-goals

- **#423 and #424** stay in Step 5 (the commit and harvest-trust lane).
  This PR does not change how omitted decisions are recorded, and does
  not change the harvest code. W4 routes single-item proposals, so the
  #423 gap cannot reach them.
- **#365** stays in Step 6 per D10: sweep pending proposal payloads at
  rename time; the commit step stays config-free. Commit-time vocabulary
  or settings revalidation is not part of this PR. The commit step gains
  no new settings read.
- A fast-model client (OQ4).
- A change to the synthesis prompt (DD5).
- Converting agent-tier `fact_archive` items (DD6).
- Cross-machine sync of the contradiction log.
- Content-derived fact IDs and the machine-of-record column (Step 8).
- Any INTENT.md amendment.

## 13. Bindings carried from the owner

- D2: agent notes never auto-retire human-tier facts. Encoded by P3,
  the W2 backstop, and W4 routing.
- D3: no delivery gating. Encoded by W7 item 5 and by the judge's
  settings-free signature.
- #346 rulings (1)–(6): encoded by W1 (rules 1, 2, 3, 4), W2 (rule 5),
  and W8 (rule 6).
- #346 comment rulings: encoded by W6.
- Scope 2026-12-03: encoded by §12 and W10.
