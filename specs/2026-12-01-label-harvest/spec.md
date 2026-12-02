# `label-harvest`: `ct proposals harvest` and the harvested leave-out corpus

**Date:** 2026-12-01
**Status:** Implemented
**Branch:** harvest/label-loop
**Priority:** P2 — lane-2 follow-up (IOC verdict r2 §2, §5). Non-gating. No ingest, recall or injection behavior changes.

**Consult basis:** `records/investigations/2026-11-30-lane2-live-gate-ioc/VERDICT.md` ("Vault documents") and `memo-r2.md` §1, §2, §4, §5, step 9 (equational-wiki vault).
**Owner directives:** five directives, 2026-12-01 (Discord msgs 1577276056162017479 + 1577276065800396964). This draft replaces the rejected draft. §2 maps each directive to the section that resolves it.
**Cite base:** every `file:line` below was read on disk on this branch (base `262517a0`).

## Revision history

- **Rev 1 (2026-12-01, cycle 1).** Full rewrite after the owner rejected the first draft. Resolves owner directives 1-5.
- **Rev 2 (2026-12-01, cycle 2).** Folds the Opus r2 verdict (REQUEST CHANGES):
  - **r2-B1** — scope is `reviewed_by IS NOT NULL` (§1.2, §4.1). The pack marks commit-side rejections `system_duplicate` or `system_unanchored` with `label_class = None` (§4.3). §1.2 states that `partial` covers commit-side rejections. New OQ-5 (agent-tier reviewers). New tests §8.1 #15-#18.
  - **r2-M1** — the replay builds the completer and calls every `run_one` inside `with_scratch_brain` (§5.5). New test §8.2 #21.
  - **r2-M2** — the pack records per-item evidence resolution to source and chunk (§4.3). `promotable` requires a labelled item whose evidence resolves into the live trigger source (§4.3, §5.4). New tests §8.1 #19-#20.
  - **r2-m1** — the harvest sets a 5 s busy timeout after `open_ro` (§4.2, §7).
  - **r2-m2** — the optional-trigger cite moves to the DDL default (§1.4).
  - **r2-m3** — the schema gate checks `sqlite_master` and `pragma_table_info`, not `user_version` (§4.2).
  - **r2-m4** — the path guard states the dotfiles-home effect and the workaround (§6.2).
  - **r2-m5** — an empty `content_hash` never counts as a match (§4.3).
  - **r2-m6** — §2 marks directive 5 "resolved pending OQ-2".
- **Rev 3 (2026-12-01, cycle 3, final fold).** Folds the Opus r3 verdict (REQUEST CHANGES; APPROVE WITH NITS once MAJOR-1 is folded):
  - **r3-MAJOR-1** — the harvest reconciles its `system_flag` counts against the commit's resolution event (§4.3 "Reconciliation"). An unreconciled pack loses every leave-out candidate and gets `promotable: false`, `unreconciled_commit_rejects`. New tests §8.1 #28-#31. §11 states the remaining risk.
  - **r3-MINOR-1** — the §1.2 table adds the desktop `resolve_proposal_cmd` per-item row. OQ-5 notes that it depends on that row.
  - **r3-MINOR-2** — new flag `system_unanchored_unverifiable` for evidence whose hashes are all empty, with a `--list` count (§4.3, §4.4). New test §8.1 #32.
  - **r3-MINOR-3** — the schema gate adds `llm_wiki_entries` and `llm_wiki_events` (§4.2).
  - **r3-MINOR-4** — test §8.2 #21 sets the sentinel through `temp_env` and asserts that the resolved path differs from the sentinel.
  - **r3-MINOR-5** — `system_duplicate` compares the effective body: `edited_payload.body`, else `payload.body` (§4.3).
- **Rev 4 (2026-12-01, owner rulings fold, Discord msg 1577310892637556788).** All five open questions are resolved (§12):
  - **r12-OQ1** — option (a) confirmed; option (b) stays deferred.
  - **r12-OQ2** — in-crate replay form confirmed; synthesis visibility must not widen (§8.4).
  - **r12-OQ3** — committed `source` is exactly `"harvested"`; no `proposal_id` in any committed file (§5.2, §6.4).
  - **r12-OQ4** — agent-authored scrubbed drafts approved, gated on the owner's diff review (§5.4, §6.4).
  - **r12-OQ5** — human surfaces only by default (`reviewed_by = 'desktop-ui'`); new opt-in flag `--include-agent-reviews` (§1.2, §4.1, §4.4). New test §8.1 #33.
- **Rev 5 (2026-12-01, implementation fold of the owner rulings, Discord msg 1577406439193059392).**
  - The plan escalations E1-E3 are ratified as implemented and now live in the spec text: E1 and E2 in the §4.1 exit contract; E3, with the corrupt-config refinement, in §6.2 step 5.
  - `agent_tier_review` is the fifth `not_promotable_reason` (§4.3), matching OQ-5.
  - §6.4 records the `doc_hashes` confirmation-oracle trade-off.
  - The `--out` refusal of an existing pack stays (§4.4): a silent overwrite could clobber manual scrubbing in progress in an `--out` pack.
- **Rev 6 (2026-12-01, post-Implementation hardening from the T3 and T4 review folds).** The status stays Implemented. The body sections below now describe the landed code:
  - **Path guard (§6.2).** Step 3 fails closed: when the nearest existing ancestor (target side) or the configured vault root (vault side) does not canonicalize, the guard refuses with rule `canonical-ancestor` instead of comparing a raw path. Any vault-config read error refuses (`load_lenient` treats only a missing file as absent), refining the owner-ratified E3 reading.
  - **Publish (§4.4, §6.3).** Each pack is written to a sibling temp file (0600) and published with a hard link, which never replaces an existing file. A failed run removes the packs it wrote and names them. A filesystem without hard links (FAT/exFAT, some network mounts) or a cross-device link fails closed with that cause named.
  - **Loader (§5.3).** New rules 8-13: banned committed keys (`proposal_id`, `doc_path`, `reject_reason`) at any depth in `labels.json` and `HARVESTED.json`; `harvested_at` is `YYYY-MM-DD`; each `doc_hashes` entry is 64 lowercase sha256 hex chars (the `documents.hash` shape); `name` equals the directory; `decision` is `rejected` or `partial`; only `hv_*` directories and `README.md` may sit in the corpus; empty or whitespace-only key phrases and duplicate label ids are refused.
  - **Replay journal (§5.5).** `CT_HARVEST_JOURNAL` must be an absolute path and must not resolve to the gate journal. The journal is truncated before the completer is built.
  - **Classification precedence (§4.3).** It mirrors the commit, verified in the tree: the duplicate check runs before the anchor check (`commit.rs:1653-1676` returns `Duplicate` before `:1693-1697` returns `SkippedUnanchored`). T4-1 proposed anchor-first; that premise did not hold, so the precedence is unchanged.
  - **Reconciliation (§4.3).** It pairs events on every id of the stored `entity_id`'s `entity_redirects` chain, because the commit writes the event under the redirect survivor.
  - **OWNER QUESTIONS (both resolved in Rev 7):**
    - **T4-2:** a vault root configured only through the `CURATED_VAULT_ROOT` environment variable is invisible to guard step 5, which reads `config.json` only. Resolved in Rev 7.
    - **T4-3:** should `deny_unknown_fields` extend to the label structs (`labels.json`)? The run-2 ruling kept it on `HARVESTED.json` only; the banned-key lint now covers the privacy keys. Resolved in Rev 7.
- **Rev 7 (2026-12-02, owner ruling on T4-2 and T4-3, Discord msg 1577453749121712200, issue #420).** The status stays Implemented. The owner ruled both open questions as fixes:
  - **T4-2 — guard step 5 (§6.2).** Step 5 also reads the `CURATED_VAULT_ROOT` environment variable, because `ct watch` takes its vault root from it. The guard refuses `DIR` inside the config vault root or the environment vault root. An environment vault root that is relative or does not canonicalize refuses. An empty or unset variable adds no root.
  - **T4-3 — strict label parsing (§5.2, §5.3).** The loader parses `labels.json` with `deny_unknown_fields` on the file object and on each label. New rule 14: every committed JSON file rejects unknown keys at load.
  - **Scope note.** The fold also corrected the stale `ct watch` error text at `cmds.rs:1898` ("or pass --vault"): the command has no `--vault` flag. Both review rungs flagged it; §6.2 cites the env read at `cmds.rs:1896`.
  - **Decision record (§6.2).** A relative vault path in `config.json` still resolves against the harvest process's working directory. Only the environment root refuses relative values. Rev 7 records this asymmetry; it does not fix it.
  - **Decision record (§6.2, T4 cycle 2).** The env-root check reads the harvest process's own environment, so a `ct watch` started elsewhere (another shell, a systemd unit) with `CURATED_VAULT_ROOT` set is invisible to it. Rev 7 records this limit; cross-process environment discovery is out of scope.

## 1. Problem

The label-harvesting loop turns the owner's review decisions into benchmark fixtures with prepared answers. The rejected draft fed those decisions into the wrong benchmark. This section states which benchmark the decisions measure.

### 1.1 Two different gates exist

**The leave-out gate** measures extraction. It asks: "did the Librarian propose a fact it must leave out, and did it keep the facts it must keep?"

- It is the in-crate test module `leave_out_extraction` (`src-tauri/src/librarian/synthesis.rs:6184`).
- Its corpus is `src-tauri/tests/fixtures/leave_out/`: 40 `keep_NN` and 40 `leave_out_NN` fixtures. Each fixture is a `.md` body plus a `.json` sidecar `{class, key_phrases}`.
- `MANIFEST.json` pins each body and sidecar by sha256. The loader fails loud on a mismatch (`synthesis.rs:6556-6621`).
- The loader asserts exactly 80 fixtures, 40 per class (`synthesis.rs:6622-6628`).
- A unit runs the real synthesis call on one fixture in a fresh database (`synthesis.rs:6752-6783`). Scoring reads only the `fact_add`/`fact_update` bodies linked to that fixture's document (`synthesis.rs:6709-6744`).
- Matching is case- and whitespace-normalized any-of containment of the key phrases (`synthesis.rs:6513-6527`). No model judges the result (`specs/2026-11-28-deposit-kind-guidance/spec.md:174`).
- A keep hit is good. A leave-out hit is a restatement, which is bad (`deposit-kind-guidance/spec.md:178-180`).
- The 40/40 pass in the IOC verdict is this gate.

**The retrieval gate** measures recall. It is `src-tauri/tests/wisdom_gate_bench.rs`: a cosine floor per embedding model over 100 synthetic facts and their probes. Freeze directories are per model key (`wisdom_gate_bench.rs:59`), and the check is fail-closed (`wisdom_gate_bench.rs:72`). A review decision says nothing about retrieval quality.

### 1.2 Review decisions are extraction labels

- An item's status is `pending`, `accepted` or `rejected` (`src-tauri/src/db/okf_ddl.rs:260-261`).
- `resolve_proposal` writes `rejected` per item (`src-tauri/src/db/commit.rs:3241`, `:3250`, `:3322`). It writes `accepted` per item (`commit.rs:3312-3315`).
- The proposal status is `rejected` when no item is accepted, and `partial` when the decisions are mixed (`commit.rs:2857-2865`). The same update stores `resolved_at`, `reject_reason` and `reviewed_by` (`commit.rs:2767-2769`).
- A rejected item that a reviewer rejected is a fact the Librarian must not have proposed from that source. That is a negative extraction label: a must-not-restate expectation.
- An item that a reviewer accepted on a `partial` proposal is a positive extraction label: a must-keep expectation from the same source.

**Item status is not always a reviewer decision.** `resolve_proposal` also writes `rejected` when the commit itself drops an item (`commit.rs:3319-3324`):

- `fact_add` whose normalized body equals a live fact body in the entity's redirect cluster: `FactAddOutcome::Duplicate` (`commit.rs:1649-1677`, `:3267-3270`).
- `fact_add` whose evidence anchors no live chunk: `FactAddOutcome::SkippedUnanchored` (`commit.rs:1693-1698`, `:3271-3275`).
- `summary_update` with `Conflict` or `SkippedSilent` (`commit.rs:3283-3290`).
- `edge_add` dropped by the vocabulary gate (`commit.rs:3294-3300`).
- An item absent from the decision set (`commit.rs:3238-3244`). The reviewing surface sent no decision for it.

`fact_update` is never rejected by the commit; it is applied or the transaction fails (`commit.rs:3278-3279`). So a **`partial` proposal covers commit-side rejections as well as reviewer choices.** A reviewer who accepts every item still gets `partial` when one item is a duplicate (`commit.rs:2857-2865`). The CLI accept-all path loads every item as Accept (`src-tauri/src/db/proposals_review.rs:157-160`), so every rejected item there is a commit-side rejection.

**Auto-approval has no reviewer.** Synthesis auto-approves its own proposals: it accepts every item with `auto_approve: true` and no `reviewed_by` (`src-tauri/src/librarian/synthesis.rs:1392-1425`). Its commit-side rejections still produce `partial` or `rejected` statuses. No person is involved.

**Who sets `reviewed_by`:**

| Surface | `reviewed_by` | `human_surface` |
|---|---|---|
| Desktop desk approve and reject | `desktop-ui` (`proposals_api.rs:21`, `:173`, `:237`) | `true` (`proposals_api.rs:169`, `:233`) |
| Desktop `resolve_proposal_cmd`, per-item decisions (`auto_approve` false) | `desktop-ui` (`proposals_api.rs:85-96`) | `true` (`proposals_api.rs:90`) |
| Desktop `resolve_proposal_cmd`, explicit auto-approve | `NULL` (`proposals_api.rs:90-96`) | `false` |
| Desktop legacy review shim (no production caller; see note) | `desktop-ui` (`src-tauri/src/db/review_shim.rs:223`, `:258`) | `false` |
| CLI `ct proposals review` | OS account, else `cli-operator` (`tools/src/cmds.rs:2355-2357`) | `false` (`proposals_review.rs:168-172`) |
| Librarian auto-approval | `NULL` (`synthesis.rs:1411-1424`) | `false` |

No MCP tool calls the review functions on this branch. A search of `tools/src` finds `review_approve_with_profile` and `review_reject` only in `cmds.rs`. The brain stores no `human_surface` flag for a rejection. The harvest can see only the `reviewed_by` string. The legacy shim also writes `desktop-ui`, but on this branch no production code calls its approve or reject functions: only its own tests do (`review_shim.rs:382`, `:400`), and `proposals_api.rs:11-13` imports only its list and lookup helpers. A rejection the shim wrote earlier cannot be told apart from a desk decision.

**Scope note (owner OQ-5).** The default export keeps only `reviewed_by = 'desktop-ui'`, the human-surface desk rows. The CLI row and every other agent-tier stamp are excluded unless the user passes `--include-agent-reviews` (§4.1).

Two more limits apply to labels:

- The desktop rejection rejects every item of the proposal (`src-tauri/src/proposals_api.rs:213-220`). It records no reason (`proposals_api.rs:227`). The CLI rejection records the fixed text "Rejected during review" (`proposals_review.rs:37`). A `rejected` proposal therefore gives coarse labels; a `partial` proposal gives per-item labels.
- Only `fact_add` and `fact_update` bodies are scored (`synthesis.rs:6730-6732`). Other item types give no label.

### 1.3 The corpus lacks real-shaped documents

Every leave-out fixture is one or two sentences and cites its record in-text (`deposit-kind-guidance/spec.md:159`; `memo-r2.md` §1). Real deposits are longer, carry several facts, and rarely cite a source. The 40/40 pass says nothing about them (`memo-r2.md` §1).

### 1.4 Source and text storage facts

- A proposal links to N source documents. `curated_proposal_sources` has the key `(proposal_id, doc_id)` and `role IN ('trigger','evidence')` (`okf_ddl.rs:265-270`).
- A trigger row is optional. The `role` column defaults to `'evidence'` (`okf_ddl.rs:268`), so a stored proposal can have no trigger source.
- Item evidence is a JSON array of `StoredEvidenceChunk` entries: `chunk_id`, `content_hash`, `quote`, line range (`src-tauri/src/db/proposals.rs:53-64`).
- A deleted document cascades its source row away (`okf_ddl.rs:267`). Only `doc_path`, `doc_hash` and `role` survive, in `curated_proposal_deleted_sources` (`src-tauri/src/db/schema.rs:475-480`).
- `documents` holds `path` and `hash` but no text (`schema.rs:31-40`). Text lives in `chunks.chunk_text`, ordered by `position` (`schema.rs:42-47`). Each chunk has a `content_hash` (`schema.rs:160`).
- `reviewed_by` is a V21 column (`schema.rs:466`).

### 1.5 No harvest tool exists

`ct proposals` has `list`, `show` and `review` only (`tools/src/bin/ct.rs:280-295`, dispatch `:864-868`). Nothing exports a resolved proposal with its source text.

## 2. Owner directives: where each is resolved

| Directive | Resolution |
|---|---|
| 1. Wrong benchmark target | §3: option (a). Harvested fixtures join a new leave-out realism corpus. No retrieval fixture is built. Only reviewer decisions become labels (§1.2, §4.3). |
| 2. Git privacy boundary | §6: the `--out` path guard, no-commit rule, scrub-before-promotion rule, strict key parsing of `HARVESTED.json` and `labels.json`. |
| 3. 1:N sources | §4.3: `sources: Vec<HarvestedSource>`; §5.2: `doc_hashes: Vec<String>`. |
| 4. Read-only open, CLI ergonomics | §4.1, §4.2: `open_ro` (`SQLITE_OPEN_READ_ONLY`), no migration; `--list` `conflicts_with` `--out`; `--id`, `--since`. |
| 5. Drop `-- --harvested` | Resolved; owner confirmed the in-crate form (§12, OQ-2). §8.3: only standard libtest flags. §8.4 explains why the form is `--lib` with a filter, not `--test`. |

## 3. Approach

### 3.1 Decision: option (a) — the extraction realism corpus

Recommendation: directive 1 option (a). The harvest serves only the extraction benchmark.

- `ct proposals harvest` exports resolved proposals with status `rejected` or `partial` and a non-null `reviewed_by`.
- A reviewer-rejected fact item becomes a candidate **leave-out label** (must not restate).
- A reviewer-accepted fact item on a `partial` proposal becomes a candidate **keep label** (must keep).
- A commit-side rejection never becomes a label (§4.3).
- The author scrubs the source text and promotes a fixture into a new corpus, `src-tauri/tests/fixtures/leave_out_harvested/`.
- An opt-in live replay scores that corpus with the leave-out gate's own matcher. The replay never gates.

Option (a) uses each label for the question it answers. The owner's reject decision is an extraction verdict. The leave-out matcher scores extraction verdicts mechanically.

### 3.2 Rejected alternative: option (b) — retrieval fixtures from accepted items

We reject option (b) for this cycle, for four reasons:

1. A review decision gives no retrieval answer. A retrieval fixture needs probes with expected fact ids. The author would invent every probe. Those labels would not come from the owner's review.
2. The loop's main signal is the reject decision. Option (b) must discard every rejected item. It uses only accepted items, which carry the weaker signal.
3. A retrieval fixture needs vectors per model key (`wisdom_gate_bench.rs:59`, `:72`). Freezing them sends fixture text to each embedding profile. That adds an egress path this cycle does not need.
4. The retrieval gate already has a 100-fact calibrated corpus. The IOC verdict names no realism gap there.

Option (b) stays open as a future spec. Any such spec must keep rejected items out of positive retrieval ground truth (directive 1(b)).

### 3.3 Other rejected alternatives

- **Rejected items as positive `facts.jsonl` rows in `wisdom_gate`.** This was the rejected draft. It scores rejected content as desired recall.
- **Add harvested fixtures to `leave_out/` with `source: harvested`.** The loader asserts exactly 80 fixtures (`synthesis.rs:6622-6628`). The gate criteria are computed over that set. A harvested fixture would break the gate or shift it. The consult ruled real-shaped documents non-gating (`memo-r2.md` §5).
- **A `tests/` integration test for the replay.** The `synthesis` module is private (`src-tauri/src/librarian/mod.rs:6`). `run_synthesis_with_completer` and `LlmCompleter` are `pub(crate)` (`synthesis.rs:1577`, `:131`). `build_llm_completer` is private (`synthesis.rs:285`). An integration test needs those items public in production code. The lane-2 spec made the same choice for the same reason (`deposit-kind-guidance/spec.md:161`).
- **Harvest at rejection time inside `resolve_proposal`.** That puts fixture work inside the commit transaction and changes the desktop path. A read-only sweep is simpler and covers past rejections.
- **Model-drafted key phrases or model scoring.** The gate forbids model judges (`deposit-kind-guidance/spec.md:174`). A drafting model would also receive raw private text.
- **Automatic scrubbing.** No mechanical check proves that private content is gone. The author scrubs by hand. A lint in §8.2 is only a backstop.
- **Rely on `.gitignore` for packs.** `git add -f` bypasses it. The vault is also a git repository. The path guard in §6.2 is stronger.
- **Harvest `approved` proposals as keep-only fixtures.** They carry no reject signal. They would fill the corpus with keep labels only.

## 4. Design: `ct proposals harvest` (tools crate)

### 4.1 Command surface

A new variant `ProposalsCmd::Harvest` joins `List`, `Show` and `Review` (`ct.rs:280-295`).

```rust
/// Export resolved proposals (status rejected or partial) as label packs.
/// Read-only: opens brain.db with SQLITE_OPEN_READ_ONLY, never migrates.
#[command(group(ArgGroup::new("mode").required(true).args(["list", "out"])))]
Harvest {
    /// Print one summary line per proposal. No paths, no text.
    #[arg(long, conflicts_with = "out")]
    list: bool,
    /// Write one pack per proposal into DIR. DIR must be outside every
    /// git working tree and outside the vault (spec §6.2).
    #[arg(long, value_name = "DIR", conflicts_with = "list")]
    out: Option<PathBuf>,
    /// Only this proposal. Repeatable.
    #[arg(long = "id", value_name = "PROPOSAL_ID", conflicts_with = "since")]
    ids: Vec<String>,
    /// Also export agent-tier reviews (any non-null reviewed_by other than
    /// desktop-ui). For inspection only; never the default (owner OQ-5).
    #[arg(long)]
    include_agent_reviews: bool,
    /// Only proposals with resolved_at at or after 00:00 UTC on this date.
    #[arg(long, value_name = "YYYY-MM-DD", conflicts_with = "ids")]
    since: Option<String>,
},
```

Rules:

- The user must give exactly one of `--list` and `--out`. Clap rejects both or neither.
- `--id` and `--since` filter both modes. They conflict with each other, so each filter has one reading.
- Default scope is `curated_proposals.status IN ('rejected','partial') AND reviewed_by = 'desktop-ui'`. This keeps human surfaces only (owner OQ-5): ground truth is strictly human-labeled, which avoids model-on-model circularity. It excludes Librarian auto-approval, explicit desktop auto-approval and every agent-tier reviewer (§1.2).
- With `--include-agent-reviews`, the filter widens to `reviewed_by IS NOT NULL`. The flag serves inspection. A fixture built from an agent-tier review must not be promoted.
- `--include-agent-reviews` combines with `--list`, `--out`, `--id` and `--since`.
- Order is `resolved_at` ascending, then `id` ascending.

Exit codes follow the `ct` contract (`tools/src/write.rs:44-45`):

| Case | Exit |
|---|---|
| Success | 0 |
| No proposal in scope matches the filters | 2, nothing written |
| `--id` names an unknown proposal | 2 |
| `--id` names a proposal with another status | 1, message names the status |
| `--id` names a proposal with a null `reviewed_by` | 1, message says "auto-approved, no reviewer" |
| `--id` names an agent-tier review without `--include-agent-reviews` | 1, message names the flag |
| `--out` path guard refuses (§6.2) | 1, before the database opens |
| A pack file already exists in `--out` | 1, nothing written |
| A required schema object is missing (§4.2) | 1, message names the object |
| `--since` is not a valid `YYYY-MM-DD` date | 1, message names the value and the `YYYY-MM-DD` form; checked before the database opens |

Several `--id` values are all checked before any output. The first failing id, in argument order, sets the exit code and the message.

### 4.2 Read-only open

- The command must open the database with `cli_common::open_ro`. That calls `open_brain_readonly` with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX` (`tools/src/write.rs:48-50`; `src-tauri/src/retrieval/mod.rs:156-165`).
- The command must never call `migrate_brain_db` or any schema function. Precedent: the dry-run path of `areas rename` (`tools/src/cmds.rs:2615-2627`).
- `open_ro` sets no busy timeout (`retrieval/mod.rs:156-165`). Only `open_rw` sets one (`tools/src/write.rs:63-72`). The harvest must call `conn.busy_timeout(5 s)` right after `open_ro`. Precedent: `tools/src/bin/export_okf_bundle.rs:76`.
- All reads run inside one `BEGIN DEFERRED` snapshot. Precedent: `tools/src/bin/export_okf_bundle.rs:81`.

**Schema gate.** The command checks each object it reads by name. It never reads `user_version` or `schema_version` for this check:

- The table `curated_proposal_deleted_sources` must exist in `sqlite_master`. Its DDL is idempotent and runs on every `migrate()`; V23 is only a stamp (`schema.rs:469-474`). A version number can therefore disagree with the table's presence.
- `pragma_table_info('curated_proposals')` must list `reviewed_by` (V21, `schema.rs:466`).
- `pragma_table_info('chunks')` must list `content_hash` (V9, `schema.rs:159-160`).
- The tables `llm_wiki_entries` (read by the `system_duplicate` check) and `llm_wiki_events` (read by the reconciliation, §4.3) must exist in `sqlite_master`.

If one check fails, the command exits 1 and names the missing object. The message tells the user to open the app once. The command never migrates to fix it.

### 4.3 Pack format

A **pack** is the raw export of one proposal. It is one JSON file, `<DIR>/<proposal_id>.json`. A pack contains private text and must never enter git (§6).

```rust
struct Pack {
    pack_version: u32,                 // 1
    proposal_id: String,
    status: String,                    // "rejected" | "partial"
    created_at: i64,
    resolved_at: Option<i64>,
    reviewed_by: Option<String>,       // local pack only; never promoted
    reject_reason: Option<String>,     // None when absent or empty
    sources: Vec<HarvestedSource>,     // directive 3: 1:N, never flat
    doc_hashes: Vec<String>,           // one per source, same order
    items: Vec<HarvestedItem>,
    reconciliation: Reconciliation,
    promotable: bool,
    not_promotable_reason: Option<String>,
    // "agent_tier_review" | "unreconciled_commit_rejects" | "no_live_trigger" | "no_fact_items" | "no_trigger_evidence"
}

struct Reconciliation {
    event: String,                     // "paired" | "none_by_design" | "missing" | "ambiguous"
    event_duplicates: Option<u32>,     // parsed from the paired event; None otherwise
    event_unanchored: Option<u32>,
    flagged_duplicates: u32,           // items with system_duplicate
    flagged_unanchored: u32,           // system_unanchored + system_unanchored_unverifiable
    reconciled: bool,
}

struct HarvestedSource {
    role: String,                      // "trigger" | "evidence"
    doc_id: Option<i64>,               // None when deleted
    doc_path: String,                  // local pack only; never promoted
    doc_hash: String,                  // documents.hash or deleted_sources.doc_hash
    deleted: bool,
    deleted_at: Option<i64>,
    chunks: Vec<HarvestedChunk>,       // empty when deleted
}

struct HarvestedChunk { position: i64, content_hash: String, text: String }

struct HarvestedItem {
    id: String,
    item_type: String,
    status: String,                    // "accepted" | "rejected" | "pending"
    payload: serde_json::Value,
    edited_payload: Option<serde_json::Value>,
    evidence: serde_json::Value,       // stored array, verbatim
    system_flag: Option<String>,
    // "system_duplicate" | "system_unanchored" | "system_unanchored_unverifiable" | None
    label_class: Option<String>,       // "leave_out" | "keep" | None
    evidence_resolution: Vec<EvidenceResolution>, // one per evidence entry, same order
    evidence_current: Option<bool>,
}

struct EvidenceResolution {
    content_hash: String,              // copied from the entry; may be ""
    source_index: Option<usize>,       // index into Pack.sources; None = unresolved
    role: Option<String>,              // role of that source
    chunk_position: Option<i64>,       // position of the matched chunk
}
```

Field rules:

- **Source order.** Live trigger sources come first, then live evidence sources, each by `doc_id` ascending. Deleted sources come last, by `deleted_at` ascending.
- **Live sources** come from `curated_proposal_sources` joined to `documents`. Chunks come from `chunks` by `position` ascending.
- **Deleted sources** come from `curated_proposal_deleted_sources`. They carry no chunks. That row exists only for a source deleted while the proposal was pending (`queries.rs:135-144`). A source deleted after the resolution leaves no row, so the pack omits both the source and its tombstone. This is accepted behavior: the pack lists fewer sources, and a deleted trigger shows as `no_live_trigger`.
- **Hash matching.** An empty `content_hash` never counts as a match, on either side. `chunks.content_hash` defaults to `''`, and the unique index excludes `''` (`schema.rs:160`, `:165-166`). Many chunks can carry `''`, so an empty match would pair unrelated text.
- **`evidence_resolution`** records where each evidence entry points. The harvest compares the entry's non-empty `content_hash` with the chunks of the proposal's live sources, in source order. The first match sets `source_index`, `role` and `chunk_position`. An entry with an empty hash, or no match, stays unresolved. The harvest never resolves by `chunk_id`: a rowid can be reused after a re-chunk (`commit.rs:683-688`).
- **`system_flag`** marks a commit-side rejection (§1.2). It applies only to a `rejected` `fact_add` item. The checks run in the commit's order: duplicate first, then the anchor (Rev 6):
  - `system_duplicate`: the item's effective body, normalized, equals the normalized body of any `llm_wiki_entries` row in the brain. The effective body is `edited_payload.body` when present, else `payload.body`. The commit dedupes on the same effective payload (`commit.rs:3261`). Normalization trims and collapses whitespace, as `normalize_fact_body` does (`commit.rs:2165-2169`). The harvest re-implements that one-line rule, because the function is private.
  - `system_unanchored`: the item has at least one evidence entry with a non-empty `content_hash`, and no such hash matches any chunk in the brain. This mirrors the hash path of `evidence_has_live_chunk` (`commit.rs:680-700`).
  - `system_unanchored_unverifiable`: every evidence entry of the item has an empty `content_hash`, or the item has no evidence. The commit falls back to `chunk_id` for such entries (`commit.rs:717-725`). The harvest never resolves by `chunk_id`, so it cannot verify the anchor. It drops the label and counts the item, so the loss stays visible (§4.4). Empty hashes occur only in legacy or edge rows: synthesis copies `content_hash` from the live chunk row (`synthesis.rs:376-389`, `:423-444`, `:961`), real ingest always writes a non-empty chunk hash (`schema.rs:163-164`), and the test seed helper backfills the hash the same way (`synthesis.rs:2368`).
- The `system_duplicate` check is deliberately wider than the commit check. The commit scopes to the entity cluster and to live rows (`commit.rs:1660-1671`). The harvest matches every row in the brain, deleted or not. A wider match only drops a candidate label; it never invents one. A side effect: a reviewer-rejected item that restates an existing fact also gets the flag and is dropped.
- The brain stores no marker for an item absent from the decision set (`commit.rs:3238-3244`). The harvest cannot tell it apart from a Reject. It counts as a reviewer decision.
- Other commit-side rejections (`summary_update`, `edge_add`) need no flag. Their item types never get a `label_class`.
- **Reconciliation (r3-MAJOR-1).** The harvest-time flags can miss a commit-side rejection: the matched fact was rewritten later, the reviewer edited the item into a duplicate (the commit saves `edited_payload` only for an applied item, `commit.rs:3312-3316`), or the content was re-anchored later. The commit's resolution event closes most of that gap:
  - **What the event holds.** `write_resolution_event` writes one `llm_wiki_events` row with `event_type` `approved` or `rejected`. Its summary carries "N duplicate fact(s) skipped" and "N unanchored fact(s) skipped" when N > 0 (`commit.rs:2784-2855`, counts `:2807-2818`, insert `:2849-2852`). The row stores no `proposal_id`.
  - **When the event exists.** The commit writes it only when the proposal has an `entity_id` at the end of the resolution (`commit.rs:3364-3365`). A resolution that created an entity and landed nothing deletes the entity and clears `entity_id` (`commit.rs:3345-3360`).
  - **Redirects.** The commit resolves a merged-away `entity_id` to its survivor before it writes the event, but the stored `entity_id` keeps the old id. The pairing therefore matches every id on the stored id's `entity_redirects` chain (Rev 6).
  - **Pairing rule.** `resolved_at` (seconds) and the event's `created_at` (milliseconds) come from one `now_timestamps()` call (`commit.rs:3076`, `:731-736`; event `:2852`; status `:3375-3379`). The harvest pairs a proposal with every event row whose `entity_id` is on the proposal's `entity_id` redirect chain (the id itself first), `event_type IN ('approved','rejected')`, and `created_at BETWEEN resolved_at * 1000 AND resolved_at * 1000 + 999`. The `event_type` filter excludes `approved_at_agent_tier` rows, which share the timestamp (`commit.rs:2880-2886`).
  - **Outcomes** (`Reconciliation.event`):
    - `paired` — exactly one row matches. The harvest reads both counts from its summary. An absent phrase means 0. A phrase that occurs more than once makes the pack unreconciled.
    - `ambiguous` — more than one row matches: the same entity resolved twice in the same second. The pack is unreconciled.
    - `missing` — the proposal has an `entity_id` but no row matches. The pack is unreconciled.
    - `none_by_design` — the proposal's `entity_id` is NULL, so the commit wrote no event. The pack counts as reconciled (residual risk, §11).
  - **Count check.** A `paired` pack is unreconciled when `flagged_duplicates < event_duplicates` or `flagged_unanchored < event_unanchored`. Then the commit rejected more items than the harvest found.
  - **Effect.** In an unreconciled pack, every rejected `fact_add` and `fact_update` item gets `label_class = None`. The pack gets `promotable: false` with `unreconciled_commit_rejects`.
- **`label_class`** is the harvester's suggestion. It is `None` when `system_flag` is set, or when the item is a rejected fact item in an unreconciled pack. Otherwise a rejected `fact_add` or `fact_update` item gets `leave_out`. An accepted `fact_add` or `fact_update` item gets `keep`. Every other item gets `None`.
- **`evidence_current`** warns the author that the source changed after review. It is `true` when every entry with a non-empty `content_hash` resolved. It is `false` when one such entry did not resolve. It is `None` when no entry has a non-empty `content_hash`.
- **`promotable`** is `false` with `agent_tier_review` for a pack from an agent-tier review: any `reviewed_by` other than `desktop-ui`, which only `--include-agent-reviews` exports (§4.1, owner OQ-5). This is checked first. For a desktop review, `promotable` is `true` only when all four conditions hold. The first failed condition, in this order, sets `not_promotable_reason`:
  1. `reconciliation.reconciled` is `true` (`unreconciled_commit_rejects`).
  2. A live trigger source exists (`no_live_trigger`).
  3. At least one item has a `label_class` (`no_fact_items`).
  4. At least one item with a `label_class` has an evidence entry that resolves into a live trigger source (`no_trigger_evidence`). The fixture body comes from the trigger source (§5.4), so only those labels can have phrases in it.

### 4.4 Output

- `--list` prints one tab-separated line per proposal: `id`, `status`, `resolved_at` (RFC 3339 UTC), reviewer kind, reason present (`y`/`n`), live sources, deleted sources, leave-out candidates, keep candidates, system-flagged items, unverifiable items (`system_unanchored_unverifiable`), reconciliation outcome (`Reconciliation.event`), `promotable` (`y`/`n`).
- Reviewer kind is `desktop` when `reviewed_by = 'desktop-ui'` and `other` otherwise. The `other` value appears only with `--include-agent-reviews`. The column never prints an account name.
- `--list` prints no document path, no text, no reason text and no `reviewed_by` value. Agent transcripts capture terminal output.
- `--out` prints one line per pack: `id`, the pack file name, `promotable`.
- `--out` creates `DIR` when it is absent. On Unix, `DIR` gets mode `0700` and each pack gets mode `0600`.
- Before it writes, `--out` checks every target file. If one exists, the command writes nothing and exits 1.
- Each pack is written to a sibling temp file and published with a hard link, which never replaces a file that appeared after the check (exit 1). A failed run removes the packs it wrote and names them. A filesystem without hard links fails closed with that cause named (Rev 6).

## 5. Design: the harvested leave-out corpus

### 5.1 Layout

```
src-tauri/tests/fixtures/leave_out_harvested/
  README.md                 # authoring path and privacy rules (§5.4)
  hv_001/
    doc.md                  # scrubbed fixture body
    labels.json             # keep and leave-out labels
    HARVESTED.json          # provenance + pins; allow-listed keys only
  hv_002/
  ...
```

- A **harvested fixture** is one `hv_NNN/` directory. `NNN` is a sequence number. It never derives from a path or a title.
- The corpus may hold zero fixtures. Every deterministic test must pass with zero fixtures.
- The corpus is separate from `leave_out/`. The leave-out gate, its loader and its `MANIFEST.json` stay unchanged.

### 5.2 Files

`labels.json`. The loader parses the file object and each label with `#[serde(deny_unknown_fields)]`, so any other key fails the load (Rev 7):

```json
{
  "labels": [
    { "id": "L1", "class": "leave_out", "key_phrases": ["phrase restated by the rejected item"] },
    { "id": "L2", "class": "keep", "key_phrases": ["phrase a", "phrase b", "phrase c"] }
  ]
}
```

`HARVESTED.json`. The loader parses it with `#[serde(deny_unknown_fields)]`, so any other key fails the load:

```json
{
  "name": "hv_001",
  "source": "harvested",
  "decision": "partial",
  "doc_hashes": ["<doc_hash of each pack source, pack order>"],
  "redacted": true,
  "harvested_at": "2026-12-01",
  "doc_sha256": "<sha256 of doc.md>",
  "labels_sha256": "<sha256 of labels.json>"
}
```

- `doc_hashes` is a `Vec<String>` with one entry per pack source (directive 3).
- `redacted: true` is the author's attestation: "I scrubbed `doc.md` and `labels.json` by hand."
- `HARVESTED.json` carries no `doc_path`, no `reviewed_by`, no `reject_reason` and no text (directive 2(c)).
- `source` must be exactly `"harvested"` (owner OQ-3). No committed file may carry a `proposal_id`. The `proposal_id` stays only in the untracked `--out` pack. The loader rejects any other `source` value.

### 5.3 Label rules

The loader enforces each rule. A violation fails loud and names the fixture and the label.

1. Each label has a `class` of `keep` or `leave_out`.
2. Each label has 1 to 4 key phrases. The phrases are distinct after normalization.
3. Each key phrase is a substring of `doc.md` after normalization. This rule matches the leave-out gate rule (`synthesis.rs:7665-7677`).
4. A fixture has at least one `leave_out` label.
5. No keep phrase contains a leave-out phrase, and no leave-out phrase contains a keep phrase, after normalization. Otherwise a keep hit forces a leave-out hit.
6. The sha256 of `doc.md` and `labels.json` match `doc_sha256` and `labels_sha256`.
7. `redacted` is `true`, and `doc_hashes` is not empty.
8. No committed file carries the key `proposal_id`, `doc_path` or `reject_reason`, at any depth (privacy lint, owner OQ-3).
9. `harvested_at` is a `YYYY-MM-DD` date. Each `doc_hashes` entry is 64 lowercase sha256 hex chars (the `documents.hash` shape).
10. `name` equals the fixture directory name. `decision` is `rejected` or `partial`.
11. Only `hv_*` directories and `README.md` sit in the corpus directory.
12. No key phrase is empty or whitespace-only after normalization.
13. Label ids are unique within a fixture.
14. Each committed JSON file parses strictly: `labels.json` and `HARVESTED.json` must reject unknown keys at load. The failure names the fixture, the file and the key (Rev 7). We rejected the banned-key lint (rule 8) as the only check. It names known keys only, so a typo or a new unredacted key would load clean.

### 5.4 Authoring path

The **author** is the person or agent who builds a harvested fixture. An agent may author a scrubbed draft (owner OQ-4). The owner reviews the diff and approves each promotion PR before any fixture commits to git. The author works only from packs harvested without `--include-agent-reviews` (owner OQ-5).

1. Run `ct proposals harvest --list`. Choose proposals with `promotable` = `y`.
2. Run `ct proposals harvest --out <DIR> --id <PROPOSAL_ID>`. `DIR` must be outside every git working tree (§6.2). `--list` and `--out` read separate snapshots: if the trigger could have changed since the listing, check the pack's own `promotable` and `not_promotable_reason` (for example `no_live_trigger`), or re-run `--out`, before drafting.
3. Read the pack. Build `doc.md` from the chunks of the first live trigger source, in `position` order.
4. Scrub `doc.md`. Remove names, emails, paths, account names and any content the owner marks private.
5. Write the labels. Use only items with a `label_class` and no `system_flag`. Prefer items with an `evidence_resolution` entry whose `role` is `trigger`. For a leave-out label, choose phrases from `doc.md` that the rejected item body restates.
6. Drop a candidate when no phrase survives the scrub. Drop a candidate whose evidence resolves only into evidence sources and whose phrases are absent from `doc.md`. Drop a candidate when `evidence_current` is `false` and the text changed. Never invent a phrase that `doc.md` does not hold.
7. Write `HARVESTED.json`. Copy `doc_hashes` from the pack. Compute both sha256 values.
8. Copy the `hv_NNN/` directory into the corpus. Run the deterministic tests (§8.2).
9. Open a promotion PR. The owner reviews the full diff of `doc.md` and `labels.json` before merge.

The pack never moves into the repository. Only the three scrubbed files do.

### 5.5 Opt-in replay

The **replay** is a new `#[ignore]` test, `leave_out_harvested_live_replay`, inside `mod leave_out_extraction`. It runs the harvested corpus through the real synthesis call.

- It runs only with `CT_LIVE_LLM=1`. Without it, it skips and never fails. This matches the gate (`synthesis.rs:7421-7432`).
- With zero fixtures, it prints "no harvested fixtures" and returns.
- It uses the pinned gate model (`synthesis.rs:6207`) and the arm (b) prompt, `Arm::NewRules`: the shipped prompt without host guidance.
- It runs once per invocation. It does not run arms (a) or (c).
- Each fixture runs in its own fresh in-memory database through `run_one` (`synthesis.rs:6752-6783`). The seeded document path is `harvested/<name>.md`.
- **Scratch brain (issue #178).** The replay must build the completer and call every `run_one` inside one `with_scratch_brain` closure (`synthesis.rs:6230-6256`), as the gate does (`synthesis.rs:7437-7444`). Reasons:
  - `build_llm_completer` reads the brain config.
  - `run_one` passes `auto_approve = true` (`synthesis.rs:6775`). The auto-approve path resolves brain paths for the embed profile and the deposit tier (`synthesis.rs:1408-1410`, `:1422`).
  - Outside the closure those paths resolve to the live `~/.brain`.
- The closure sets `CURATED_BRAIN_DIR` to a scratch directory and asserts that resolution lands there (`synthesis.rs:6238-6252`). The replay must never set `CT_ALLOW_LIVE_BRAIN`. The test-build guard then stays armed (`src-tauri/src/retrieval/mod.rs:64-72`, `:84-98`).
- It scores each label with `phrases_hit` over that fixture's fact bodies (`synthesis.rs:6524-6527`).
- It reports, per fixture and in total: keep hits / keep labels, leave-out restatements / leave-out labels, and errors.
- It asserts no rate. It never gates a release.

It reuses the gate's retry wrapper. A final failure is the result `error`, never a panic.

It writes one journal line per label to `CT_HARVEST_JOURNAL` (absolute path), or to `<temp>/ct-harvest-journal.jsonl`. A relative value, or one that resolves to the gate journal, is refused before anything is written. The `fixture` field is `<name>#<label id>`. The replay must never write to the gate journal (`CT_GATE_JOURNAL`, `synthesis.rs:6956-6964`). A shared journal would mix harvested lines into the gate's report. This cycle adds no resume and no reuse for the harvest journal.

## 6. Privacy

### 6.1 Egress paths

| Path | Rule |
|---|---|
| Git / GitHub (the primary risk) | Packs never enter git (§6.2, §6.3). Only scrubbed fixtures enter git (§6.4). |
| Harvest | Zero network calls. Output is local files only. |
| Replay | It sends committed `doc.md` text to the pinned external provider. That text is already scrubbed and already public in git. Strict privacy mode blocks the call (`synthesis.rs:7444-7449`). Raw packs never reach a provider. |
| Embedding API | This cycle builds no retrieval fixture and makes no embedding call. |
| Terminal / transcripts | `--list` prints no path, no text and no reason text. |

### 6.2 The `--out` path guard

The guard runs before the database opens:

1. Make `DIR` absolute against the current directory.
2. Refuse `DIR` when its not-yet-existing tail contains a `..` component.
3. Find the nearest existing ancestor of `DIR`. Canonicalize it, which resolves symlinks. If it does not canonicalize (it vanished, or a symlink loops), refuse.
4. Walk from that ancestor to the filesystem root. Refuse when any directory on the walk holds an entry named `.git`. The entry may be a directory or a file; a worktree uses a file.
5. Collect the vault roots from two sources (Rev 7):
   - The configured vault path (`VaultConfig::get_vault_path`, `src-tauri/src/vault/config.rs:78`).
   - The `CURATED_VAULT_ROOT` environment variable. `ct watch` takes its vault root from this variable (`tools/src/cmds.rs:1896`). The value must be an absolute path. A relative value refuses with rule `canonical-ancestor`, because the guard cannot resolve it against the current directory of `ct watch`. The guard reads and resolves this value up front with the config read, before steps 1-5. A bad value therefore refuses with rule `canonical-ancestor` before any other step runs, and the message names `CURATED_VAULT_ROOT`. The guard reads this value from the harvest process's own environment, so a `ct watch` started elsewhere (another shell, a systemd unit) with the variable set is invisible to this check.

   Refuse with rule `outside-vault` when `DIR` is inside the canonical form of either root. `ct watch` would ingest a pack inside a watched vault as a new document. When both sources give a root, the guard checks both. When no vault path is configured (no config file, or none set in it), the config adds no root. An empty or unset `CURATED_VAULT_ROOT` adds no root. When neither source gives a root, this step has nothing to refuse, and steps 1-4 still run. When the config read fails with any error other than a missing file, the guard refuses. The guard then cannot verify that `DIR` is outside the vault. When either root does not canonicalize, the guard refuses with rule `canonical-ancestor` (Rev 6, Rev 7). We rejected a config-only check (Rev 6 behavior). A headless setup that sets only `CURATED_VAULT_ROOT` would get no refusal.

The refusal message names the rule and the offending ancestor. The guard applies to every git working tree, not only this repository. The vault is a git repository too.

**Dotfiles home (intended).** Some users keep their home directory as a dotfiles git repository. For them, step 4 refuses every path under `$HOME`. This effect is intended: a pack under such a home is one `git add` away from a commit. The refusal message names the workaround: choose a directory outside every git tree, for example under `/tmp` or on another volume. The command has no flag that disables the guard.

### 6.3 No-commit rule

- Packs must never be committed to any repository.
- The path guard (§6.2) enforces the rule at write time.
- The corpus `README.md` states the rule.
- File modes `0700`/`0600` limit local readers on Unix.

### 6.4 Promotion rule

- A fixture enters `src-tauri/tests/fixtures/` only after the author scrubs it by hand (§5.4 step 4).
- `HARVESTED.json` uses the allow-list in §5.2. It holds `doc_hashes` and `redacted: true`, never a raw path or personal data.
- The deterministic lint (§8.2) is a backstop. It does not prove that a scrub is complete.
- The owner reviews every promotion diff before merge.
- An agent may author a scrubbed fixture draft (owner OQ-4). No fixture commits to git before the owner has reviewed its diff.
- No committed file carries a `proposal_id`. `HARVESTED.json` `source` is exactly `"harvested"` (owner OQ-3). The `proposal_id` lives only in the untracked `--out` pack.
- `doc_hashes` reveal no text but act as a confirmation oracle: anyone who holds a candidate document can hash it and confirm that it was a fixture's source; the owner accepts this trade-off for provenance pinning (ruling 2026-12-01).

## 7. Data flow and error handling

```
brain.db (read-only snapshot)
   │  ct proposals harvest --out DIR [--id ID | --since DATE]
   ▼
DIR/<proposal_id>.json   (raw pack; private; outside every git tree; never committed)
   │  author: build doc.md from trigger chunks, scrub, write labels, HARVESTED.json
   ▼
src-tauri/tests/fixtures/leave_out_harvested/hv_NNN/   (scrubbed; promotion PR; owner review)
   │  normal suite: load + validate (no provider, $0)
   │  CT_LIVE_LLM=1 ... -- --ignored: replay arm (b), report only
   ▼
report + CT_HARVEST_JOURNAL   (no gate decision)
```

| Failure | Behavior |
|---|---|
| `--out` inside a git tree or the vault | Exit 1 before the database opens. Nothing written. |
| A schema object is missing (§4.2) | Exit 1, names the object, says "open the app once to migrate". No migration. |
| Database busy | The harvest sets a 5 s busy timeout after `open_ro` (§4.2). After 5 s, exit 1. |
| Rejected `fact_add` is a commit-side rejection | `system_flag` set, `label_class = None`. |
| No labelled item resolves into the trigger source | Pack written, `promotable: false`, `no_trigger_evidence`. |
| Flags fall short of the event counts, or the event is `missing` or `ambiguous` | Every rejected fact item gets `label_class = None`. Pack written, `promotable: false`, `unreconciled_commit_rejects`. |
| Every evidence hash of a rejected `fact_add` is empty | `system_unanchored_unverifiable`, `label_class = None`, counted in `--list`. |
| Proposal with zero sources | Pack written, `promotable: false`, `no_live_trigger`. |
| Trigger document deleted | Source has `deleted: true` and no chunks. `promotable: false`. |
| Item payload is not valid JSON | Exit 1, message names the item id. |
| A pack file exists | Exit 1. Nothing written. |
| Corpus integrity fails | The loader panics and names the fixture. The normal suite fails. |
| Provider error during replay | The label result is `error`. The run continues. |

## 8. Testing

All cargo commands follow the AGENTS.md disk rules: absolute `CARGO_TARGET_DIR`, at least 30G free, serial runs.

### 8.1 Tools crate (`tools/src/harvest.rs` unit tests)

Each test seeds a scratch database through `migrate_brain_db` on a temp file. No test touches the live brain.

1. A `rejected` proposal with one trigger and two evidence sources gives `sources.len() == 3` and `doc_hashes.len() == 3`, in the §4.3 order.
2. A deleted source from `curated_proposal_deleted_sources` gives `deleted: true` and no chunks. A deleted trigger gives `promotable: false`.
3. A `partial` proposal with a non-null `reviewed_by` gives `keep` for accepted fact items, `leave_out` for reviewer-rejected fact items with no `system_flag`, and `None` for an `edge_add` item.
4. Proposals with status `approved`, `pending` or `superseded` are never exported.
5. An empty `reject_reason` becomes `None`.
6. `--id` with an unknown id exits 2. `--id` with an `approved` proposal exits 1.
7. `--since` keeps proposals resolved at or after 00:00 UTC of the date and drops earlier ones.
8. Clap refuses `--list --out`, neither flag, and `--id` with `--since`.
9. The path guard refuses: a `.git` directory ancestor, a `.git` file ancestor, a symlink into such a tree, a path inside the vault root, and a `..` tail. It accepts a plain temp directory. With `CURATED_VAULT_ROOT` set, it refuses a path inside that root, with or without a config vault. It refuses an environment vault root that is relative or does not canonicalize (Rev 7).
10. Read-only proof: the database file bytes and `PRAGMA user_version` are identical before and after `--list` and `--out`. The harvest connection reports `PRAGMA busy_timeout` = 5000.
11. Schema gate: a database without `curated_proposals.reviewed_by` exits 1 and names the column. A database without `curated_proposal_deleted_sources` exits 1 and names the table. Both checks use `sqlite_master` and `pragma_table_info`. A `user_version` stamp that disagrees with the objects does not change the outcome. The file bytes stay identical in each case.
12. An existing pack file exits 1 and writes no pack.
13. `--list` output holds no source path, no chunk text and no `reviewed_by` value.
14. A changed chunk `content_hash` gives `evidence_current: false`.
15. **Duplicate-rejected item (r2-B1).** A `partial` proposal, reviewed by `desktop-ui`, holds a rejected `fact_add` whose body equals an existing `llm_wiki_entries` body up to whitespace. The pack gives it `system_flag = system_duplicate` and `label_class = None`. A reviewer-rejected sibling with a new body keeps `leave_out`.
16. **Auto-approved proposal (r2-B1).** A `partial` proposal and a `rejected` proposal, both with `reviewed_by` NULL, never appear in `--list` or `--out`. `--id` on either exits 1.
17. **Unanchored item (r2-B1).** A rejected `fact_add` whose evidence hashes match no chunk gives `system_flag = system_unanchored` and `label_class = None`.
18. **Accept-all partial (r2-B1).** A proposal resolved through `review_approve` with every item accepted, where one `fact_add` is a duplicate, harvests with zero `leave_out` candidates.
19. **Evidence resolution (r2-M2).** An item with one entry hashed to a trigger chunk, one to an evidence-source chunk, one with an empty hash and one with no match gives four `EvidenceResolution` rows: `trigger`, `evidence`, unresolved, unresolved. A source chunk whose `content_hash` is `''` never matches an entry whose hash is `''`.
20. **Promotable rule (r2-M2).** A proposal whose only labelled item resolves into an evidence source gives `promotable: false` with `no_trigger_evidence`. Adding one labelled item that resolves into the trigger gives `promotable: true`.

Tests #28-#32 continue the §8.1 list. They are numbered after §8.2 so that earlier references stay stable. Each seeds the proposal through the real `resolve_proposal`, so the real resolution event exists.

28. **Rewritten fact (r3-MAJOR-1).** A reviewer accepts every item. One `fact_add` duplicates fact F, so the proposal ends `partial`. A later `fact_update` rewrites F's body. The harvest flags 0 duplicates against an event count of 1. The pack is unreconciled: every rejected fact item has `label_class = None`, and `promotable: false` with `unreconciled_commit_rejects`.
29. **Edited into a duplicate (r3-MAJOR-1).** A reviewer edits a `fact_add` body to equal an existing fact. The commit rejects it as a duplicate and saves no `edited_payload`. The harvest compares `payload.body`, flags 0, and reconciles to unreconciled as in #28.
30. **Re-anchored (r3-MAJOR-1).** A `fact_add` is skipped as unanchored at commit. A later chunk with the same `content_hash` is ingested. The harvest flags 0 unanchored against an event count of 1. The pack is unreconciled as in #28.
31. **Pairing (r3-MAJOR-1).** One event in the matching second gives `paired` with the parsed counts. Two events for the same entity in that second give `ambiguous`. A proposal with an `entity_id` and no event gives `missing`. A proposal with a NULL `entity_id` gives `none_by_design` and `reconciled: true`. An `approved_at_agent_tier` row in the same second never pairs.
32. **Unverifiable evidence (r3-MINOR-2).** A rejected `fact_add` whose evidence entries all have `content_hash = ""` gets `system_unanchored_unverifiable` and `label_class = None`. `--list` shows it in the unverifiable count. It counts toward `flagged_unanchored`.
33. **Human surfaces only (r12-OQ5).** Three `rejected` proposals carry `reviewed_by` = `desktop-ui`, `alice` (CLI) and `tessera`. The default `--list` shows only the `desktop-ui` proposal. With `--include-agent-reviews`, it shows all three, and the reviewer kind is `other` for the last two. `--id` on the CLI proposal without the flag exits 1 and names the flag.

### 8.2 Lib crate (`mod leave_out_extraction`, normal suite, no provider)

21. **Live brain untouched (r2-M1, r3-MINOR-4).** The test points `CURATED_BRAIN_DIR` at a sentinel directory holding a sentinel `config.json` and `brain.db`. It must set that variable with `temp_env::with_vars`, the same mechanism `with_scratch_brain` uses (`synthesis.rs:6238-6243`). `temp_env` serializes every such override under one lock, so the test cannot race other env-mutating tests in a parallel libtest run. Inside the run, the test asserts that `resolve_brain_paths()` returns a path that differs from the sentinel and lies in the scratch directory. It runs the replay core with the stub completer on one temp fixture. The sentinel files stay byte-identical. `CT_ALLOW_LIVE_BRAIN` stays unset.
22. `leave_out_harvested_fixtures_are_well_formed` loads the committed corpus and enforces §5.3. It passes with zero fixtures.
23. Loader rejection tests on temp corpora: a sha256 mismatch, an unknown `HARVESTED.json` key (`doc_path`), an unknown `labels.json` key at the top level or inside a label (Rev 7), a `source` other than `"harvested"` (for example `harvested:prop_1`), `redacted: false`, a phrase not in the body, cross-class phrase containment, and zero leave-out labels.
24. The lint rejects an absolute home path (`/home/`, `/Users/`, `C:\Users\`) and an email address in `doc.md` or `labels.json`.
25. The replay core with the deterministic stub completer scores each label correctly. The test proves that the gate journal path stays untouched.
26. `leave_out_harvested_live_replay` skips without `CT_LIVE_LLM`.
27. The existing gate tests pass unchanged. `load_fixtures` (`synthesis.rs:6556-6630`) stays byte-identical.

### 8.3 Commands

```bash
export CARGO_TARGET_DIR=/absolute/path/to/repo/.cargo-shared-target
cargo test --manifest-path tools/Cargo.toml harvest
cargo test --manifest-path tools/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils leave_out_harvested
cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils
```

Opt-in live replay (controller-executed, not CI, not in a documented suite):

```bash
CT_LIVE_LLM=1 cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils \
  leave_out_harvested_live_replay -- --ignored --nocapture
```

After `--`, only the standard libtest flags `--ignored` and `--nocapture` appear (directive 5). No custom flag appears. The gate uses the same form (`deposit-kind-guidance/spec.md:165`).

### 8.4 Note on directive 5's `--test` form

Directive 5 quotes `cargo ... test --test <test_name> -- --ignored`. The `--test` selector names a `tests/` integration-test file. The replay cannot live there without making synthesis items public (§3.3). This spec therefore uses `--lib` with a test-name filter. The flags after `--` stay exactly the standard set the directive asks for. The owner confirmed the in-crate form (§12, OQ-2): synthesis visibility must not be widened for a `--test` target.

### 8.5 Benchmark gates (INTENT step 4)

This change alters no ingest, reconcile, recall or injection behavior. No INTENT step 4 gate applies. The leave-out gate stays unchanged. The replay produces no number that gates anything. No measurement home is needed.

## 9. INTENT check

- **Rule 1.** Harvest reads only. The replay writes only to its own in-memory database.
- **Rule 6.** Phrase matching scores the replay. No model judges.
- **Step 5 (live brain).** Harvest opens the live brain read-only, as `ct proposals list` and `show` do (`ct.rs:1185-1215`). It never migrates and never writes. The replay runs every brain-path resolution inside `with_scratch_brain` (§5.5), and test #21 proves it. Every test uses a scratch database.
- **Rule 11.** A pack is a copy of memory outside the brain. The command names it, writes it with restricted modes, and keeps it out of git. Erase does not chase it, the same as OKF exports.

## 10. Files touched

- `tools/src/harvest.rs` — new. Query, pack build, path guard, `--list` rendering, unit tests §8.1.
- `tools/src/lib.rs` — add `pub mod harvest;`.
- `tools/src/bin/ct.rs` — add `ProposalsCmd::Harvest` and its dispatch.
- `src-tauri/src/librarian/synthesis.rs` — in `mod leave_out_extraction` only: the harvested loader, the lint, the replay core, the replay test, tests §8.2. `load_fixtures` and the gate tests stay unchanged.
- `src-tauri/tests/fixtures/leave_out_harvested/README.md` — new. The authoring path (§5.4) and privacy rules (§6).

No change to the schema, `commit.rs`, `proposals_api.rs`, `leave_out/`, or any `wisdom_gate*` fixture.

## 11. Out of scope

- Retrieval fixtures from accepted items (option (b), §3.2).
- The first real harvested fixture. It needs a separate owner-approved promotion PR. The wisdom layer was just cleared, so few rejections exist yet (`memo-r2.md` §1).
- Evidence-source text in the fixture body. The body uses the trigger source only.
- Replay arms (a) and (c), repeat runs, and journal resume or reuse.
- A reason field in the desktop rejection (`proposals_api.rs:227` passes `None`).
- Keep labels from a reason such as "lost a needed fact". No item carries the missing fact.
- A stored `human_surface` flag on proposals. It needs a schema change. Owner OQ-5 uses `reviewed_by = 'desktop-ui'` instead (§4.1).
- Exact recovery of commit-side rejections. The brain keeps no per-item rejection cause. The `system_flag` rules and the reconciliation (§4.3) close the known gaps: a rewritten fact, an item edited into a duplicate, re-anchored evidence, and a purged fact. Each makes the flags fall short of the event counts, so the pack becomes unreconciled. Residual risks remain, and the owner's promotion review is the last check:
  - **Count masking.** The check compares counts, not items. The wider `system_duplicate` rule can flag a reviewer-rejected restatement while it misses the real commit-side duplicate. The counts then match, and the missed item keeps a leave-out label.
  - **No event by design.** When `entity_id` is NULL, no event exists (`none_by_design`). One inversion path stays open: the resolution created a new entity, every accepted fact item was unanchored at commit, and the content was re-anchored later.
  - **Pairing.** The pairing rule depends on the event and the status update sharing one timestamp (`commit.rs:3076`). A deleted or edited event row gives `missing`, which is safe. A future change to that timestamp source would break the pairing, and test #31 would catch it.

## 12. Owner rulings (2026-12-01)

The owner ruled on all five open questions (Discord msg 1577310892637556788).

- **OQ-1 — RESOLVED: option (a) confirmed.** The harvest serves only the extraction realism corpus (§3.1). Option (b) retrieval fixtures stay deferred (§3.2).
- **OQ-2 — RESOLVED: in-crate form confirmed.** The replay runs as `--lib … leave_out_harvested_live_replay -- --ignored --nocapture` (§5.5, §8.3, §8.4). Synthesis visibility must not be widened for a `--test` target.
- **OQ-3 — RESOLVED: strip to bare `"harvested"`.** Committed `HARVESTED.json` `source` is exactly `"harvested"`. No committed file carries a `proposal_id`. The `proposal_id` stays only in the untracked `--out` packs (§5.2, §6.4).
- **OQ-4 — RESOLVED: yes.** Agent-authored, scrubbed fixture drafts are approved. They are gated on the owner's diff review before any fixture commits to git (§5.4, §6.4).
- **OQ-5 — RESOLVED: human surfaces only.** The default export excludes agent-tier reviewer stamps. Ground truth is strictly human-labeled, which avoids model-on-model circularity. The filter is `reviewed_by = 'desktop-ui'`, which matches the desk rows with `human_surface: true` (`proposals_api.rs:85-96`, `:169-173`, `:233-237`; §1.2, §4.1). The opt-in flag `--include-agent-reviews` exports agent-tier reviews for inspection only (§4.1). A stored `human_surface` flag stays out of scope (§11).
