# Spec: label-harvesting loop (`ct proposals harvest`)

Status: Proposed
Date: 2026-12-01
Owner lane: tessera security-lane session (kanban t_77ef0f6e)
Consult basis: records/investigations/2026-11-30-lane2-live-gate-ioc/VERDICT.md (r2 §2, §5)

## Problem

The wisdom-gate benchmark scores retrieval against 100 synthetic facts. Every
test document is one or two sentences. Real deposits are longer, cover several
facts, and rarely cite sources. The 40/40 pass says nothing about real-shaped
deposits. Kurt's review time is the only source of real ground truth, and that
work evaporates after each rejection.

## Root cause with evidence

Rejected proposals already carry everything a fixture needs, but nothing
harvests them:

- `curated_proposals.status = 'rejected'` plus `reject_reason` and
  `reviewed_by` record the verdict (src-tauri/src/db/commit.rs:2757-2759).
- `curated_proposal_items.status = 'rejected'` keeps every rejected fact body
  (commit.rs:3231, 3311-3314).
- `curated_proposal_sources` keeps the document link as `(proposal_id, doc_id,
  role)` with `role IN ('trigger','evidence')`
  (src-tauri/src/db/okf_ddl.rs:265-271). Document text lives in `documents`.
- The freeze convention exists: `calibrate_wisdom_gate.rs --facts --probes
  --embed-profile --freeze <DIR>` writes `vectors.json.gz` + `expected.json`
  and pins `facts_sha256` / `probes_sha256`
  (src-tauri/tests/wisdom_gate_bench.rs:415-427 verify the hashes).

No harvest/export utility exists on main. The `source` provenance and
manifest live only in the consult sketch, not in code.

## Proposed change

Deliver three pieces. One command. One index schema. One opt-in replay test.

### 1. `ct proposals harvest` (tools crate)

New read-only subcommand under the existing `ct proposals` group.

- `ct proposals harvest --out <DIR>` scans the brain database and stages one
  pack per rejected proposal.
- Pack = JSON file: `proposal_id`, `resolved_at`, `reviewed_by`,
  `reject_reason` (may be empty — the desktop shim passes none,
  proposals_api.rs:227), `role`, `doc_id`, `doc_path`, `doc_hash`, and the
  full document text plus each rejected item body.
- The command must never write the brain. It must refuse to run without
  `--out`.
- `ct proposals harvest --list` prints a one-line summary per rejected
  proposal (id, resolved_at, reason present y/n, doc count). No `--out`.

### 2. Harvested fixture authoring path

A harvested fixture extends the existing freeze convention:

- Facts: one row per accepted-for-benchmark fact in `facts.jsonl` shape
  (`id`, `title`, `body`, `source_type`). The harvester drafts the rows from
  the pack; the author edits before freeze. Harvested ids use prefix
  `fact_hv_`.
- Probes: one paraphrase probe per fact with `expect: [<that fact id>]`, plus
  at least one irrelevant probe with `expect: []`, in `probes.jsonl` shape.
  Probe drafting may use a model. Probe authoring is offline. The gate itself
  still never uses a model judge.
- Freeze: reuse `calibrate_wisdom_gate.rs --freeze`. The resulting snapshot
  lands in `src-tauri/tests/fixtures/wisdom_gate_harvested/<name>/`.
- Provenance: each harvested fixture dir carries `HARVESTED.json` with
  `name`, `proposal_id`, `doc_hash`, `harvested_at`, and `source` =
  `harvested:<proposal_id>`. This file is the manifest the consult sketch
  called for, scoped to the harvested corpus.

### 3. Opt-in replay test (non-gating)

- New integration test
  `src-tauri/tests/wisdom_gate_harvested_replay.rs`. It discovers every dir
  under `wisdom_gate_harvested/` with a `HARVESTED.json`, verifies
  `facts_sha256` / `probes_sha256` against `expected.json`, and replays hit@2
  and FP exactly like `replay()` in wisdom_gate_bench.rs.
- The test must be `#[ignore]`d by default. CI must stay green with zero
  harvested fixtures present. Running it requires
  `--ignored -- --harvested`-style explicit invocation.
- Rationale: the consult ruled harvested documents are a growing realism
  corpus, not the go/no-go gate. Making it gating now would tie releases to
  an empty corpus.

## Files touched

- `tools/src/bin/ct.rs` — register `proposals harvest`.
- `tools/src/proposals.rs` (or the module hosting `proposals list/show/review`)
  — the harvest implementation.
- `src-tauri/tests/wisdom_gate_harvested_replay.rs` — new test.
- `src-tauri/tests/fixtures/wisdom_gate_harvested/README.md` — new, documents
  the authoring path.
- No changes to `proposals_api.rs`, `reconcile.rs`, `commit.rs`, or any
  schema. Rejection recording stays untouched.

## Test plan

- Unit tests in the tools crate: pack assembly from a seeded in-memory DB
  (rejected proposal, mixed decisions, missing doc, empty reason), `--list`
  output, refusal without `--out`, no-write guarantee (DB byte-identical
  before/after).
- Integration: replay test against one committed synthetic-harvest fixture
  built by the authoring path end-to-end (marked ignored, run explicitly in
  this PR's verification).
- Suite gates: `cargo --manifest-path tools/Cargo.toml test` and
  `cargo --manifest-path src-tauri/Cargo.toml test --lib --features
  test-utils`. The new replay test runs under `cargo --manifest-path
  src-tauri/Cargo.toml test --test wisdom_gate_harvested_replay -- --ignored`.
- Durable measurement home: none needed; no benchmark numbers promised.

## Privacy

Document text leaves the machine only at freeze time, through the existing
embed-profile call — the same flow normal ingest already uses. The consult
flagged this for an owner ruling (r2 §4). This spec assumes the existing
acceptance covers it; the errata will record Kurt's word.

## Rejected alternatives

- Harvest into the gating corpus (`wisdom_gate/`): rejected — the consult
  ruled real documents are not the go/no-go gate, and an empty corpus would
  break the 40/40 check.
- Model-judged scoring on real documents: rejected — spec.md:174 forbids it.
- Harvest at rejection time inside `resolve_proposal`: rejected — it would
  put a fixture-authoring concern inside the commit transaction and change
  the desktop shim; a read-only sweep is simpler and covers historical
  rejections.
- Phrase-based scoring: rejected — hits on main are fact-id membership in
  top-2 of the embedding gate; inventing a second scorer would fork the
  benchmark.
- A top-level `fixtures/leave_out/MANIFEST.json` spanning all corpora:
  rejected for now — the loader on main pins hashes per snapshot inside
  `expected.json`; one harvested-corpus index file delivers the provenance
  without touching the existing loader.
