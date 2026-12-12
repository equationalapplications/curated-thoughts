# Contributing to Curated Thoughts

This file is contributor-facing, for people and agents. Five of its
sections — **§Change process**, **§Review ladder**, **§Benchmark
gates**, **§Standing exceptions** and **§Mechanics by rule** — are part
of `INTENT.md` by reference. They rank with INTENT, above every spec,
plan and prompt; a spec that contradicts them is wrong until this file
is amended. Those five sections change only by an owner-approved pull
request.

Like INTENT, this file describes the target system and is static:
unless a line says otherwise, it states what CT must do, it carries no
status lines or delivery progress, and it has no single-PR waivers.
Where the code does not yet match, the gap is tracked in issues and
specs. Implementation status lives in the spec's status line and
LEDGER while work is in flight, and in the delivery records after
merge. Agent-specific process — the spec-folder lifecycle and
build-disk rules — lives in `AGENTS.md`.

---

## §Change process

1. **Spec first.** Write a spec under `specs/<name>/` (older specs
   remain in `docs/superpowers/specs/`), based on an investigation that
   reads the real code. Spec, plan and implementation go in one pull
   request (lifecycle: `AGENTS.md`).
2. **Review, then merge** (§Review ladder).
3. **Benchmarks gate behavior changes** (§Benchmark gates).
4. **Never touch the live brain** outside the app and its tools; tests
   use scratch profiles (INTENT rule 13).

## §Review ladder

- Two independent AI reviews and green CI, then merge. Unresolved
  questions hold the pull request.
- The default pair is GLM and Opus. *Owner ruling 2026-11-27:* the GLM
  rung may be replaced by a second Claude review (a Fable design and code
  review plus `/code-review`). The substitution is recorded in the spec
  and the PR body.

## §Benchmark gates

**G1 — Recall and injection changes** must pass all of:
- no superseded fact is ever injected;
- LongMemEval hit rate and abstention precision;
- paraphrase tests across models (at least 200);
- exactly-once delivery tests;
- tests that cached output stays byte-identical.

**G2 — Ingest and reconcile changes** must pass the two-machine test:
only the ingesting machine retires a fact, and ingesting the same file
twice creates no duplicates.

**G3 — `ct wisdom brief`** (a query-less session-start surface; owner
ruling 2026-11-27) is gated by fixture tests — drop order, budget,
determinism, no superseded fact — and a scratch-brain p95 ≤ 250 ms at
10,000 facts, *instead of* the LongMemEval, abstention and paraphrase
runs, which measure query matching.

**G4 — Environment.** Benchmarks run on scratch brains with real
embeddings. Fake embeddings are only for unit tests.

**G5 — Strict no-egress.** Any change that adds or alters a networked
path keeps `src-tauri/tests/strict_no_egress.rs` green: no remote
networking under Strict, with loopback exempt per INTENT rule 11.2.

## §Standing exceptions

Only owner rulings that apply to a whole class of change live here. A
waiver for a single PR never enters this file; it lives in that spec's
Errata and the PR body, and any follow-up obligation it leaves becomes
an issue.

**E1 — Matcher-unchanged compliance fixes (owner ruling 2026-11-27).**
A compliance or eligibility fix whose matcher SQL stays byte-identical
may waive the LongMemEval, abstention and paraphrase runs, by owner
ruling recorded in the spec and PR body. The no-superseded, exactly-once
and byte-identical tests still apply.

**E2 — Scheduled-supersession writer (merge-gate D3, 2026-12-04, owner
message 1578462202308993221).** The supersession writer refuses only a
supersession that is in effect; a scheduled link may be overwritten.
Its schedule is captured in the log row's reason JSON (`scheduled`) and
reinstated by Reverse. This is an approved divergence from rule 12's
refusal of a scheduled link, covered by rule 12's standing-exceptions
carve-out and the INTENT preamble.

**E3 — Opt-out exception to rule 4 (contradiction-precedence
spec §W3, errata m5; owner merge-gate rulings dated 2026-12-04).**
In opted-out ingests
(`index`, `chunks-only`, `wisdom: false`) supersession deposits are
not applied, and their deposit status reads `pending` while the
opt-out stands; the facts themselves keep their ingested state
(rule 3). This is an approved divergence from rule 4's "Fixed,
published rules decide it at once".

**E4 — Shared cargo build cache for worktree lanes (owner ruling
2026-12-12; promoted from PR #492 spec §9 E7).** Any lane working in a
git worktree of this repo builds Rust with
`CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts` (the
shared warm cache) instead of a per-worktree `target/`; per-worktree
`target/` directories are forbidden (the #410 lane grew one to 66G).
Every cargo run is gated on `/mnt/kv-work` free space above a
30720 MiB floor, and concurrent lane builds coordinate through the
`heavy-build.owner` resource file.

---

## §Mechanics by rule

Engineering detail behind each INTENT rule. Cite it as "INTENT rule N
(mechanics)".

### Glossary for engineers
- **Tier (trust)** versus the database `tier` column: the column
  (`fact` / `wisdom` / none) is used for ranking, not trust.
- **Provenance values:** `librarian_inferred` (agent), `user_stated` and
  `user_confirmed` (human), `immutable_document` (document-derived,
  unassigned).
- **Attestation of record:** the `stated_attestations` row for a
  `stated/` file, mirrored to the vault.
- **ISF:** `immutable-source-files/`, the vault folder for source files.
  Agent deposits go in `immutable-source-files/agents/`.
- **CTI:** delivers wisdom into agent sessions using `ct wisdom match`.
- **Migration 13:** the wiki-engine change that added fact-history
  columns (`valid_from`, `valid_to`, `superseded_by`); CT's copy is
  schema migration V24.

### Rule 1 — Agents never write facts directly
- Deposit tool: `wisdom_deposit`. The agent tools are the MCP connection
  (`curated-thoughts --mcp` and the `curated_thoughts_mcp` sidecar) and
  the `ct` CLI.
- Removed tools that must not return: `curated_add_wisdom`,
  `curated_update_wisdom`, `curated_proposal_decide`,
  `curated_archive_wisdom`.

### Rule 2 — Human trust
- Durable records: `stated/.attestations.jsonl` and
  `.confirmations.jsonl`.
- A confirmation stamps provenance `user_confirmed` on the fact and
  records who and when on the fact itself.
- The app has no direct `user_stated` write.
- No CLI path may stamp `user_confirmed` or write attestations.
  `ct proposals review` refuses piped or redirected stdin; its approvals
  land at agent tier. Routed corrections (human-tier targets) are
  decided — approved *or* rejected — only in the desktop app.
- One-time migration: human files that predate attestation are attested
  once in bulk; facts wrongly stamped `user_stated` are re-ingested as
  agent facts and superseded.

### Rule 3 — Pending
- `wisdom_deposit` kicks an ingest. `wisdom_deposit_status` reports
  `pending`, or that there is no ingest host on this machine.
- `wisdom_pending` is the one read-only list of unprocessed deposits and
  is never mixed into recall.
- Processed facts carry per-hit `source_type` and `verified` labels.

### Rule 4 — Replacement
- Agent replacement requests use `wisdom_propose_supersession`.
- "Superseded" means the engine's `supersede` / `expire`. It never means
  `deleted_at`, which is the engine's forgotten state.
- The contradiction rules are INTENT rule 4, restated there in full;
  the #346 owner rulings that produced them are decision history,
  recorded in `specs/2026-12-03-contradiction-precedence/spec.md` §5.1
  (R3, R4) and the merge-gate rulings D1–D3 (2026-12-04). Replacements
  are reversible ("Reverse").

### Rule 5 — Machines
- Fact IDs are computed from the file's path, its content, and the
  fact's position in it.
- Each fact records its ingesting machine.
- Sync transport: the outbox worker pushes change events to the
  Postgres database named by `DATABASE_URL` (table
  `wiki_outbox_events`). It is gated off under Strict; pending outbox
  rows are kept locally.

### Rule 6 — Triage models
- System One models: Jev, and Laya (open-weight). Every judgment is
  logged for evaluation.

### Rule 7 — Abstention
- The cutoff is per-model wisdom-gate floors from calibration
  (`tools/src/bin/calibrate_wisdom_gate.rs`; operator contract in
  `docs/config-reference.md`, "Wisdom gate floors").
- Question embeddings are computed at ingest; recall uses a fact's
  best-matching embedding.

### Rule 8 — Projects and statements
- Project folders: `works/<project>/`.
- App statements are captured under `stated/<author>/<year>/`, with
  frontmatter recording speaker, capture method and attestation.
- Agent relays carry an attribution naming the speaker.
- Owner ruling 2026-12-05 (PR #443): the agent read views
  `curated_queue_list`, `curated_contradictions` and
  `curated_signature_list` — and their `ct` CLI twins
  (`ct wisdom contradictions`, `ct wisdom signatures`) — deliberately
  span all projects.

### Rule 9 — Vault areas
- Agents add to `immutable-source-files/agents/` only. Human areas are
  versioned by git.

### Rule 10 — Confirmation and noise
- `confirmations.enabled` turns the confirmation surface off. The
  pending-signature list follows the same setting; routed proposals
  still show in the review queue when it is off.
- The `contradiction` config block: `{ "mode": "auto" | "flag_unsigned",
  "signature_kinds": [...] }`. An absent block means `auto` with an
  empty list; a malformed block fails closed.

### Rule 11 — Privacy
- Config: `privacy.mode` = `strict` | `ephemeral` | `connected`; flags
  `chosen`, `ephemeral_disclosure_acknowledged`,
  `migration_disclosure_acknowledged`. Code:
  `src-tauri/src/privacy/{mod,enforce}.rs`.
- Permission functions: `allows_cloud_bridge` (Connected only);
  `allows_external_generation` and `allows_external_embedding`
  (Ephemeral and Connected). The two are kept separate on purpose so a
  later ruling can move one without the other.
- Loopback test: `is_loopback_url` — host is `localhost`, inside
  `127.0.0.0/8`, or `::1`. String rules only, never DNS; anything
  undecidable fails closed.
- Network gates read the raw configured mode on every call and never
  cache it. An unreadable `config.json` means no networking.
- Strict refusals include: `privacy-mode-strict: external generation
  is disabled`, `privacy-mode-strict: external embedding is disabled`,
  `privacy-mode-strict: downloads are disabled`, `privacy-mode-strict:
  synthesis aborted mid-flight — the configured endpoint is not
  loopback`. FastEmbed runs from a warm local cache and refuses to
  fetch.
- Accepted boundary: CT may ask a local Ollama daemon to pull a model
  (`setup/ollama.rs`), which is loopback traffic to the user's own
  daemon.
- Leaving Connected deletes the pairing token (`set_privacy_mode_config`).
- Read audit: rows go to `curated_agent_log` and surface in the Timeline
  as `agent_access`.
- Copies: erasure writes its report outside the brain. `brain.db.bak`
  is the recovery snapshot.

### Rule 12 — Engine words (relocated rule body; full INTENT authority)
The Rust side writes the engine's tables only with the engine's own
states and verbs, and goes through the engine wherever the engine
exposes the operation.
- Exception: the kind-tagging verb (`ct wisdom kind set`) writes
  `llm_wiki_entries.okf_type` DIRECTLY — one `UPDATE` in the same
  transaction as the outbox and audit rows — performing all three
  operations (set, retype, clear) under the strict `KIND_VOCAB` bound,
  because the engine exposes exactly ONE `okf_type` write
  (`updateOkfType`, additive-only: `WHERE okf_type IS NULL`) and has NO
  retype or clear operation, and the `ct` CLI is a Rust binary with no
  route to the TypeScript engine package (traced 2026-12-06; spec Errata,
  `updateOkfType` trace result); ruled by the owner (Q3,
  `specs/2026-12-06-lane5-kind-tagging/spec.md` Owner decisions).

### Rule 13 — Live brain
- Tests pin `CURATED_BRAIN_CONFIG`, `CURATED_BRAIN_DB` or
  `CURATED_BRAIN_DIR` to a temporary directory.
- The app and the agent tools (MCP and `ct` CLI) are the only supported
  entry points; agents and scripts never touch vault deposit folders or
  `brain.db` out of band.

### Rule 14 — Degrade
- A blocked `ct wisdom match` exits 0 with a privacy-blocked marker
  (strict-embed-gate DD4), the same way uncalibrated abstention does.
- Fail-closed exceptions: the privacy gates (rule 11.6) and the read
  audit (rule 11.8).

### Identity (INTENT Part 4)
- One brain per vault (#213).
- Proposal approvals record `reviewed_by` (`desktop-ui` for the app;
  the operator's OS account via `os_account()` for the CLI review loop).
- Fact verifications record `last_verified_by` (by convention prefixed
  `human:`) and `last_verified_at`.

### Librarian naming and scale (INTENT Part 5)
- "Heal" is the legacy name for part of reconcile (the database heal
  pass and the app's "Heal Database" button) and is to be retired. The
  Librarian database sweep belongs to `ct reconcile`; `ct heal` is a
  deprecated alias for it; ontology repair has its own explicitly
  named subcommand (ruled D14, 2026-12-01).
- Approximate nearest-neighbor search can wait until about 100,000
  facts.

### Decision history
- The wisdom-deposit design history lives in the equational-wiki vault:
  `immutable-source-files/agents/memories/wisdom-deposit-file-first-intent-2026-10-01.md`
  and its 2026-10-01 review. That vault is separate from this repo.
