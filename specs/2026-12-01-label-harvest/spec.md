# `label-harvest`: `ct proposals harvest` and the harvested leave-out corpus

**Date:** 2026-12-01
**Status:** Draft
**Branch:** harvest/label-loop
**Priority:** P2 — lane-2 follow-up (IOC verdict r2 §2, §5). Non-gating. No ingest, recall or injection behavior changes.

**Consult basis:** `records/investigations/2026-11-30-lane2-live-gate-ioc/VERDICT.md` ("Vault documents") and `memo-r2.md` §1, §2, §4, §5, step 9 (equational-wiki vault).
**Owner directives:** five directives, 2026-12-01 (Discord msgs 1577276056162017479 + 1577276065800396964). This draft replaces the rejected draft. §2 maps each directive to the section that resolves it.
**Cite base:** every `file:line` below was read on disk on this branch (base `262517a0`).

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
- A rejected item is a fact the Librarian must not have proposed from that source. That is a negative extraction label: a must-not-restate expectation.
- An accepted item on a `partial` proposal is a positive extraction label: a must-keep expectation from the same source.

Two limits apply to these labels:

- The desktop rejection rejects every item of the proposal (`src-tauri/src/proposals_api.rs:213-220`). It records no reason (`proposals_api.rs:227`). A `rejected` proposal therefore gives coarse labels; a `partial` proposal gives per-item labels.
- Only `fact_add` and `fact_update` bodies are scored (`synthesis.rs:6730-6732`). Other item types give no label.

### 1.3 The corpus lacks real-shaped documents

Every leave-out fixture is one or two sentences and cites its record in-text (`deposit-kind-guidance/spec.md:159`; `memo-r2.md` §1). Real deposits are longer, carry several facts, and rarely cite a source. The 40/40 pass says nothing about them (`memo-r2.md` §1).

### 1.4 Source and text storage facts

- A proposal links to N source documents. `curated_proposal_sources` has the key `(proposal_id, doc_id)` and `role IN ('trigger','evidence')` (`okf_ddl.rs:265-270`).
- The trigger source is optional: `trigger_doc_id(sources)` returns an `Option` (`src-tauri/src/db/proposals.rs:331`).
- A deleted document cascades its source row away (`okf_ddl.rs:267`). Only `doc_path`, `doc_hash` and `role` survive, in `curated_proposal_deleted_sources` (`src-tauri/src/db/schema.rs:475-480`).
- `documents` holds `path` and `hash` but no text (`schema.rs:31-40`). Text lives in `chunks.chunk_text`, ordered by `position` (`schema.rs:42-47`). Each chunk has a `content_hash` (`schema.rs:160`).
- `reviewed_by` is a V21 column (`schema.rs:466`).

### 1.5 No harvest tool exists

`ct proposals` has `list`, `show` and `review` only (`tools/src/bin/ct.rs:280-295`, dispatch `:864-868`). Nothing exports a resolved proposal with its source text.

## 2. Owner directives: where each is resolved

| Directive | Resolution |
|---|---|
| 1. Wrong benchmark target | §3: option (a). Harvested fixtures join a new leave-out realism corpus. No retrieval fixture is built. |
| 2. Git privacy boundary | §6: the `--out` path guard, no-commit rule, scrub-before-promotion rule, `HARVESTED.json` key allow-list. |
| 3. 1:N sources | §4.3: `sources: Vec<HarvestedSource>`; §5.2: `doc_hashes: Vec<String>`. |
| 4. Read-only open, CLI ergonomics | §4.1, §4.2: `open_ro` (`SQLITE_OPEN_READ_ONLY`), no migration; `--list` `conflicts_with` `--out`; `--id`, `--since`. |
| 5. Drop `-- --harvested` | §8.3: only standard libtest flags. §8.4 explains the `--lib` filter form. |

## 3. Approach

### 3.1 Decision: option (a) — the extraction realism corpus

Recommendation: directive 1 option (a). The harvest serves only the extraction benchmark.

- `ct proposals harvest` exports resolved proposals with status `rejected` or `partial`.
- A rejected fact item becomes a candidate **leave-out label** (must not restate).
- An accepted fact item on a `partial` proposal becomes a candidate **keep label** (must keep).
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
    /// Only proposals with resolved_at at or after 00:00 UTC on this date.
    #[arg(long, value_name = "YYYY-MM-DD", conflicts_with = "ids")]
    since: Option<String>,
},
```

Rules:

- The user must give exactly one of `--list` and `--out`. Clap rejects both or neither.
- `--id` and `--since` filter both modes. They conflict with each other, so each filter has one reading.
- Scope is `curated_proposals.status IN ('rejected','partial')`. Other statuses are never exported.
- Order is `resolved_at` ascending, then `id` ascending.

Exit codes follow the `ct` contract (`tools/src/write.rs:44-45`):

| Case | Exit |
|---|---|
| Success | 0 |
| No proposal in scope matches the filters | 2, nothing written |
| `--id` names an unknown proposal | 2 |
| `--id` names a proposal with another status | 1, message names the status |
| `--out` path guard refuses (§6.2) | 1, before the database opens |
| A pack file already exists in `--out` | 1, nothing written |
| Schema too old (§4.2) | 1 |

### 4.2 Read-only open

- The command must open the database with `cli_common::open_ro`. That calls `open_brain_readonly` with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX` (`tools/src/write.rs:48-50`; `src-tauri/src/retrieval/mod.rs:156-165`).
- The command must never call `migrate_brain_db` or any schema function. Precedent: the dry-run path of `areas rename` (`tools/src/cmds.rs:2615-2627`).
- All reads run inside one `BEGIN DEFERRED` snapshot. Precedent: `tools/src/bin/export_okf_bundle.rs:81`.
- The command needs V21 (`reviewed_by`), the deleted-sources table (`schema.rs:475`) and `chunks.content_hash` (`schema.rs:160`). If one is absent, the command exits 1. The message tells the user to open the app once. The command never migrates to fix it.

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
    promotable: bool,
    not_promotable_reason: Option<String>, // "no_live_trigger" | "no_fact_items"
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
    evidence: serde_json::Value,
    label_class: Option<String>,       // "leave_out" | "keep" | None
    evidence_current: Option<bool>,
}
```

Field rules:

- **Source order.** Live trigger sources come first, then live evidence sources, each by `doc_id` ascending. Deleted sources come last, by `deleted_at` ascending.
- **Live sources** come from `curated_proposal_sources` joined to `documents`. Chunks come from `chunks` by `position` ascending.
- **Deleted sources** come from `curated_proposal_deleted_sources`. They carry no chunks.
- **`label_class`** is the harvester's suggestion. A rejected `fact_add` or `fact_update` item gets `leave_out`. An accepted `fact_add` or `fact_update` item gets `keep`. Every other item gets `None`.
- **`evidence_current`** warns the author that the source changed after review. It is `true` when each evidence entry with a non-empty `content_hash` matches a chunk of a live source. It is `false` when one entry does not match. It is `None` when no entry has a `content_hash`.
- **`promotable`** is `false` when no live trigger source exists (`no_live_trigger`). It is also `false` when no item has a `label_class` (`no_fact_items`).

### 4.4 Output

- `--list` prints one tab-separated line per proposal: `id`, `status`, `resolved_at` (RFC 3339 UTC), reason present (`y`/`n`), live sources, deleted sources, leave-out candidates, keep candidates, `promotable` (`y`/`n`).
- `--list` prints no document path, no text and no reason text. Agent transcripts capture terminal output.
- `--out` prints one line per pack: `id`, the pack file name, `promotable`.
- `--out` creates `DIR` when it is absent. On Unix, `DIR` gets mode `0700` and each pack gets mode `0600`.
- Before it writes, `--out` checks every target file. If one exists, the command writes nothing and exits 1.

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

`labels.json`:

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
  "source": "harvested:<proposal_id>",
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
- `source` follows the consult's `harvested:<review-ref>` form (`memo-r2.md` "Fixture manifest"). A proposal id is a brain-local random id.

### 5.3 Label rules

The loader enforces each rule. A violation fails loud and names the fixture and the label.

1. Each label has a `class` of `keep` or `leave_out`.
2. Each label has 1 to 4 key phrases. The phrases are distinct after normalization.
3. Each key phrase is a substring of `doc.md` after normalization. This rule matches the leave-out gate rule (`synthesis.rs:7665-7677`).
4. A fixture has at least one `leave_out` label.
5. No keep phrase contains a leave-out phrase, and no leave-out phrase contains a keep phrase, after normalization. Otherwise a keep hit forces a leave-out hit.
6. The sha256 of `doc.md` and `labels.json` match `doc_sha256` and `labels_sha256`.
7. `redacted` is `true`, and `doc_hashes` is not empty.

### 5.4 Authoring path

The **author** is the person or agent who builds a harvested fixture. The owner approves each promotion PR.

1. Run `ct proposals harvest --list`. Choose proposals with `promotable` = `y`.
2. Run `ct proposals harvest --out <DIR> --id <PROPOSAL_ID>`. `DIR` must be outside every git working tree (§6.2).
3. Read the pack. Build `doc.md` from the chunks of the first live trigger source, in `position` order.
4. Scrub `doc.md`. Remove names, emails, paths, account names and any content the owner marks private.
5. Write the labels. Start from `label_class`. For a leave-out label, choose phrases from `doc.md` that the rejected item body restates.
6. Drop a candidate when no phrase survives the scrub. Drop a candidate when `evidence_current` is `false` and the text changed.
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
- It scores each label with `phrases_hit` over that fixture's fact bodies (`synthesis.rs:6524-6527`).
- It reports, per fixture and in total: keep hits / keep labels, leave-out restatements / leave-out labels, and errors.
- It asserts no rate. It never gates a release.

It reuses the gate's retry wrapper. A final failure is the result `error`, never a panic.

It writes one journal line per label to `CT_HARVEST_JOURNAL` (absolute path), or to `<temp>/ct-harvest-journal.jsonl`. The `fixture` field is `<name>#<label id>`. The replay must never write to the gate journal (`CT_GATE_JOURNAL`, `synthesis.rs:6956-6964`). A shared journal would mix harvested lines into the gate's report. This cycle adds no resume and no reuse for the harvest journal.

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
3. Find the nearest existing ancestor of `DIR`. Canonicalize it, which resolves symlinks.
4. Walk from that ancestor to the filesystem root. Refuse when any directory on the walk holds an entry named `.git`. The entry may be a directory or a file; a worktree uses a file.
5. Read the configured vault path (`VaultConfig::get_vault_path`, `src-tauri/src/vault/config.rs:78`). Refuse when `DIR` is inside the canonical vault root. A pack inside the vault would be ingested as a new document.

The refusal message names the rule and the offending ancestor. The guard applies to every git working tree, not only this repository. The vault is a git repository too.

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
| Schema older than required | Exit 1 with "open the app once to migrate". No migration. |
| Database busy | 5 s busy timeout. Then exit 1. |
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
3. A `partial` proposal gives `keep` for accepted fact items, `leave_out` for rejected fact items, and `None` for an `edge_add` item.
4. Proposals with status `approved`, `pending` or `superseded` are never exported.
5. An empty `reject_reason` becomes `None`.
6. `--id` with an unknown id exits 2. `--id` with an `approved` proposal exits 1.
7. `--since` keeps proposals resolved at or after 00:00 UTC of the date and drops earlier ones.
8. Clap refuses `--list --out`, neither flag, and `--id` with `--since`.
9. The path guard refuses: a `.git` directory ancestor, a `.git` file ancestor, a symlink into such a tree, a path inside the vault root, and a `..` tail. It accepts a plain temp directory.
10. Read-only proof: the database file bytes and `PRAGMA user_version` are identical before and after `--list` and `--out`.
11. A pre-V21 schema exits 1, and the file bytes stay identical.
12. An existing pack file exits 1 and writes no pack.
13. `--list` output holds no source path and no chunk text.
14. A changed chunk `content_hash` gives `evidence_current: false`.

### 8.2 Lib crate (`mod leave_out_extraction`, normal suite, no provider)

15. `leave_out_harvested_fixtures_are_well_formed` loads the committed corpus and enforces §5.3. It passes with zero fixtures.
16. Loader rejection tests on temp corpora: a sha256 mismatch, an unknown `HARVESTED.json` key (`doc_path`), `redacted: false`, a phrase not in the body, cross-class phrase containment, and zero leave-out labels.
17. The lint rejects an absolute home path (`/home/`, `/Users/`, `C:\Users\`) and an email address in `doc.md` or `labels.json`.
18. The replay core with the deterministic stub completer scores each label correctly. The test proves that the gate journal path stays untouched.
19. `leave_out_harvested_live_replay` skips without `CT_LIVE_LLM`.
20. The existing gate tests pass unchanged. `load_fixtures` (`synthesis.rs:6556-6630`) stays byte-identical.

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

Directive 5 quotes `cargo ... test --test <test_name> -- --ignored`. The `--test` selector names a `tests/` integration-test file. The replay cannot live there without making synthesis items public (§3.3). This spec therefore uses `--lib` with a test-name filter. The flags after `--` stay exactly the standard set the directive asks for. Open question OQ-2 asks the owner to confirm this form.

### 8.5 Benchmark gates (INTENT step 4)

This change alters no ingest, reconcile, recall or injection behavior. No INTENT step 4 gate applies. The leave-out gate stays unchanged. The replay produces no number that gates anything. No measurement home is needed.

## 9. INTENT check

- **Rule 1.** Harvest reads only. The replay writes only to its own in-memory database.
- **Rule 6.** Phrase matching scores the replay. No model judges.
- **Step 5 (live brain).** Harvest opens the live brain read-only, as `ct proposals list` and `show` do (`ct.rs:1185-1215`). It never migrates and never writes. Every test uses a scratch database.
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

## 12. Open questions for the owner

- **OQ-1.** Confirm option (a) (§3.1) and the deferral of option (b) (§3.2).
- **OQ-2.** Confirm the `--lib … leave_out_harvested_live_replay -- --ignored --nocapture` form (§8.4). The alternative widens synthesis visibility for a `--test` target.
- **OQ-3.** Confirm that `source: harvested:<proposal_id>` may enter git. A proposal id is a brain-local random id. The alternative is `source: harvested` with no reference.
- **OQ-4.** Confirm that an agent may author a fixture (§5.4) when the owner reviews the promotion diff. The alternative is owner-only authoring.
