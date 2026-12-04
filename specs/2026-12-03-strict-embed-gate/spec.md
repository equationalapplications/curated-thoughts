# Spec: Strict privacy gate governs outbound embedding calls — #393

**Date:** 2026-12-03
**Status:** Implemented (2026-12-03 — W1–W11 landed on this branch; rev 9
folds the gate rulings R6: GO on implementation W1–W10; `OLLAMA_BASE_URL` must
resolve loopback under Strict (W11 — the generation residual is
CLOSED, no card asterisk); daemon-mediated Ollama pulls accepted as
disclosed; `DATABASE_URL` not set on deployed `curated_thoughts_mcp`
runs (B1′ exposure is defense-in-depth). Review ladder: T3 (authoring
+ 3 review cycles, APPROVE WITH NITS) → T4 Fable gate cycle 1 REQUEST
CHANGES (rev 6) → fix-verify delta REQUEST CHANGES (rev 7, re-queue
bound) → fix-verify delta #2 APPROVE WITH NITS (rev 8). Owner rulings
R4/R5 in §5.1.
**Issues:** #393 (closes). Carries the deferred #434 companion items
(W10).
**Lane:** kanban `t_511abc4d`, branch `lane/393-strict-embed`, base
`196b8845` (PR #434 merge commit).
**Dossier:** `specs/2026-12-03-strict-embed-gate/investigation.md`.

## Outline

1. Problem
2. Evidence (verified on `196b8845`)
3. Errata against the issue body and the dossier
4. Terms used in this spec
5. Owner rulings, delegated decisions, and open owner questions
6. Work items
   - W1 — `allows_external_embedding` in `privacy/enforce.rs`
   - W2 — The embedding gate at the `embed_batch` chokepoint
   - W3 — The typed embedding refusal
   - W4 — Gated-ingest semantics (write paths)
   - W5 — Query-time privacy-blocked outcome (read paths)
   - W6 — Settings warning and `--doctor` warning
   - W7 — Strict-card copy flip (D5)
   - W8 — No-egress check (D5, BINDING)
   - W9 — ROADMAP updates
   - W10 — Companion items from #434
7. Test fallout survey
8. Files touched
9. Gate recipes
10. Rejected alternatives
11. Non-goals
12. Bindings carried from the owner

## 1. Problem

INTENT rule 11 (`INTENT.md:220`) says: "Strict privacy mode cuts all
networking." PR #434 closed the call-time text-generation paths (#363
items 1–4). One known networking path stays open: outbound embedding
calls. An External embed profile sends vault text and query text to a
remote endpoint under every privacy mode. Strict does not stop it.

The owner ruled the shape on 2026-12-03 (dossier §2, verbatim):

- Cut External embedding calls under Strict.
- Degrade to the existing non-embedding retrieval paths.
- Show clear warnings in Settings and in the doctor report.
- Do not build full-text search (FTS) in this lane.

The owner pinned three guardrails:

1. **G1 — Null-embedding recovery.** Ingest and deposit complete
   without embeddings. The stored rows keep a state that the existing
   recovery paths pick up after the user changes the profile or the
   mode. No permanent orphan.
2. **G2 — No silent empty-brain illusion.** A query that Strict blocks
   must show an explicit privacy-blocked indicator. It must never look
   like a genuine zero-result match.
3. **G3 — D5 flip coordination.** PR #434 is on `main` (merge commit
   `196b8845`). So this PR carries the Strict-card copy flip and the
   no-egress check.

## 2. Evidence (verified 2026-12-03 on `196b8845`)

### 2.1 The enforcement surface

1. `src-tauri/src/privacy/enforce.rs:3-9` has two predicates:
   `allows_cloud_bridge` (Connected only) and
   `allows_external_generation` (Ephemeral or Connected). No embedding
   predicate exists. Repo-wide grep for `allows_external_embedding`
   across `src-tauri/` and `tools/` returns no match.
2. `src-tauri/src/privacy/mod.rs:42-44` — `effective_mode` returns
   `cfg.mode.unwrap_or(PrivacyMode::Strict)`. An unchosen config reads
   as Strict. This is the fail-closed default.
3. `src-tauri/src/privacy/mod.rs:117-138` — `resolve_privacy_state` can
   auto-upgrade an unchosen config to Connected when a pairing token
   exists, and it can write `config.json`.
4. `src-tauri/src/librarian/synthesis.rs:335-350` — the generation
   completer gate. Its NOTE (lines 341-346) says the gate reads the RAW
   configured mode on purpose, never through `resolve_privacy_state`,
   and that the other gates must stay aligned.
5. `src-tauri/src/inference/mod.rs:205-262` — `generate_text_inner`
   uses the same raw-config read
   (`BrainConfig::load_lenient` + `effective_mode`). A load error reads
   as Strict.

### 2.2 The embedding chokepoint

1. `src-tauri/src/embedder/mod.rs:217-245` — `embed_batch` is the single
   dispatch point. The order today:
   - line 218: `count_embed_call` appends the batch size to the file in
     `CURATED_EMBED_COUNT_FILE` (lines 204-215).
   - lines 219-236: `CURATED_EMBED_STUB=constant8` (or
     `constant8_short`) returns stub vectors. No network.
   - line 239-240: the Local arm calls `OllamaEmbedder`.
   - line 242: the Cloud arm returns
     `Err("cloud embed not implemented")`. No network.
   - line 243: the External arm calls `ExternalEmbedProfile::embed`,
     which POSTs to `{base}/v1/embeddings` (lines 82-137).
2. `src-tauri/src/embedder/mod.rs:247-252` — `embed_one` wraps
   `embed_batch`.
3. `src-tauri/src/embedder/mod.rs:82` — `ExternalEmbedProfile::embed`
   is `pub`. A caller can reach the network without `embed_batch`.
   Repo-wide grep (`src-tauri/`, `tools/`) finds one production caller
   (`embedder/mod.rs:243`) and one unit test (`embedder/mod.rs:344`).
4. `src-tauri/src/embedder/ollama.rs:31-44` — the Local arm's base URL
   comes from `OLLAMA_HOST`, with `http://localhost:11434` as the
   default. The URL is loopback unless the user sets `OLLAMA_HOST` to a
   remote host.
5. Repo-wide grep for `/embeddings`, `api/embed`, and `reqwest::` in
   `src-tauri/src/` and `tools/src/` finds no other embedding HTTP
   client. The only other request that targets an embed endpoint is the
   watchdog probe (2.4 item 1).

### 2.3 Brain-path resolution in both process contexts

1. `src-tauri/src/retrieval/mod.rs:33-75` — `resolve_brain_paths` reads
   `CURATED_BRAIN_DIR`, `CURATED_BRAIN_DB`, and `CURATED_BRAIN_CONFIG`.
   It has no process-global state.
2. `tools/src/paths.rs:23-25` — the `ct` CLI re-exports the same
   function. The desktop app's `get_brain_dir_inner`
   (`src-tauri/src/lib.rs:822-830`) also calls it.
3. `src-tauri/src/retrieval/mod.rs:71-72, 84-118` — in test builds
   (`test` or `test-utils`), `resolve_brain_paths` panics when it
   resolves the live `~/.brain`. A test must redirect the brain through
   `CURATED_BRAIN_DIR` (or set `CT_ALLOW_LIVE_BRAIN=1`).

### 2.4 Every caller of the chokepoint

Repo-wide grep for `embed_batch(` and `embed_one(` in `src-tauri/src/`
and `tools/src/` (production code only):

| # | Site | Kind | Today on embed error |
|---|------|------|----------------------|
| 1 | `pipeline/mod.rs:1134` (document ingest swap) | write | existing doc keeps prior state; new doc → `error` |
| 2 | `pipeline/mod.rs:1326` (`repair_embed_key_in_place`) | write | caller resets the row, returns `Ok` (line 1049-1055) |
| 3 | `db/commit.rs:2950` (`precompute_entry_embeddings`) | write | the entry lands with `embedding_blob` NULL |
| 4 | `db/wisdom.rs:317` (`precompute_entry_embedding`) | write | the entry lands with `embedding_blob` NULL |
| 5 | `embed_sweep.rs:153` (`sweep_null_embeddings`) | write | counts `failed`, stops the run |
| 6 | `embed_sweep.rs:357` (`sweep_scheme_embeddings`) | write | counts `failed`, stops the run |
| 7 | `lib.rs:3170` (`run_embedding_sweep`) | write | counts `failed`, stops the run |
| 8 | `tools/src/reindex.rs:251` (`repair_embed_key_stale`) | write | prints a skip line, continues |
| 9 | `tools/src/reindex.rs:660` (`sample_doc`, verify-scratch) | read (audit) | returns an error string |
| 10 | `retrieval/mod.rs:174` (`semantic_search_chunks`) | query | propagates `Err` |
| 11 | `tool_dispatch.rs:1229` (`embed_query`) | query | propagates `Err` |
| 12 | `tools/src/queries.rs:375` (`recall_chunks`) | query | propagates `Err` |
| 13 | `tools/src/queries.rs:1280, 1284, 1374, 1396, 1400, 1404` (`ct wisdom match`) | query | propagates `Err` |
| 14 | `tools/src/bin/curated_thoughts_mcp.rs:204, 331` | query | propagates `Err` — MIXED treatment for `:204` per T4 M4 (see §2.5/W5) |
| 15 | `tools/src/bin/calibrate_two_stage.rs:1081`, `calibrate_wisdom_gate.rs:98`, `semantic_search_bench.rs:153, 324`, `semantic_search_profile.rs:44` | developer tool | propagates `Err` |

`db/proposals_review.rs:385` (`embed_review_inputs`) is not a separate
site. It calls site 3.

### 2.5 Query-time callers of site 11

`tool_dispatch.rs:1227-1230` defines `embed_query`. It has five callers:

- line 694 — `dispatch_curated_recall_context`
- line 898 — `dispatch_curated_search_code`
- line 1331 — `vault_semantic_search`
- line 1361 — `wiki_search`
- line 1401 — `wiki_context`

### 2.6 What the user sees today when an embed fails at query time

- Desktop search: `search_vault` (`lib.rs:3682-3694`) maps the error to
  a string. The frontend hook `useMemoryRead`
  (`src/hooks/useMemoryRead.ts:70, 101-103`) catches every error and
  calls `setResults([])`. **A failed search looks exactly like zero
  results.** This is the G2 illusion, live today for any embed error.
- `ct` CLI: `main` prints `error: {e:#}` and exits 1
  (`tools/src/bin/ct.rs:939-946`). Exit 2 means "no results"
  (`tools/src/queries.rs:513-521`). An embed error is already distinct
  from zero results, but the message is generic.
- MCP tools: the error text goes to the client as a tool error.

## 3. Errata against the issue body and the dossier

- **E1 (issue #393, FTS premise).** The issue title says "FTS-only
  fallback". CT has no full-text search. The 2026-12-03 owner ruling
  (dossier §2, option 1) replaces it: degrade to the existing
  non-embedding paths. The existing non-embedding paths are
  `search::related_chunks` (chunk adjacency, `retrieval/mod.rs:178-184`)
  and `rank_wiki_entries` (term-overlap ranking of wiki entries,
  `tools/src/queries.rs:171-200`). This spec builds no new retrieval.
- **E2 (dossier §4-G2, `embed_review_inputs`).** The dossier lists
  `db/proposals_review.rs:385` as a query-time site. It is a write-time
  site: proposal review computes embeddings for accepted entries
  through `precompute_entry_embeddings` (site 3). W4 covers it.
- **E3 (dossier §4-G2, `wisdom_match.rs:3965`).** Line 3965 is inside
  the test module. The production precheck is
  `two_stage_pre_embed_check` at `wisdom_match.rs:1802`. Its production
  callers are `tools/src/queries.rs:1270` and `:1381`.
- **E4 (dossier §4-G2, tool_dispatch sites).** The dossier names three
  `embed_query` callers. Five exist (§2.5). Lines 694 and 898 were
  missing.
- **E5 (dossier §7, count-file assertion).** `count_embed_call` runs
  first in `embed_batch` (`embedder/mod.rs:218`). A refused call still
  writes one count line. "The count file stays empty" cannot prove
  no-egress. W8 uses a loopback listener instead.
- **E6 (issue wording, `ct doctor`).** The doctor report is the
  `--doctor` flag of the desktop binary
  (`src-tauri/src/main.rs:62` → `doctor::run_doctor`). The `ct` CLI has
  no `doctor` verb. This spec writes "the doctor report".
- **E7 (G1 recovery gap, found in this pass).** Three re-embed writers
  update `embeddings` rows but never insert a missing row:
  - the swap's kept-chunk branch (the UPDATE at
    `pipeline/mod.rs:1224`),
  - `repair_embed_key_in_place` (the UPDATE at `pipeline/mod.rs:1353`),
  - `repair_embed_key_stale` (the UPDATE at `tools/src/reindex.rs:326`;
    it skips the doc when the UPDATE hits 0 rows, lines 330-341).

  Only the new-chunk branch inserts (`pipeline/mod.rs:1256`,
  `insert_embedding`). `search::semantic_search` reads
  `FROM embeddings e JOIN chunks c` (`search/mod.rs:343-344`), so a
  chunk with no `embeddings` row is invisible to semantic search and
  still visible to chunk adjacency.

  A gated ingest that leaves a chunk with no `embeddings` row would
  never get one back from these paths. W4 closes the gap.

## 4. Terms used in this spec

- **External arm, Local arm, Cloud arm.** The three match arms of
  `embed_batch` (`embedder/mod.rs:237-244`).
- **Embedding gate.** The check inside `embed_batch` that refuses the
  External arm under Strict (W2).
- **Embedding refusal.** The typed error that the embedding gate
  returns (W3).
- **Gated embed.** An embed call that returned the embedding refusal.
- **Unembedded row.** A `chunks` row with no `embeddings` row, or a
  live `llm_wiki_entries` row with `embedding_blob IS NULL`.
- **Degraded state.** The brain holds unembedded rows, or semantic
  search is unavailable, because Strict blocks the configured embedder.
- **Pure-semantic surface.** A query surface whose only retrieval leg
  needs a query embedding.
- **Mixed surface.** A query surface that also has a non-embedding leg.

## 5. Owner rulings, delegated decisions, and open owner questions

### 5.1 Owner rulings (binding)

- **R1 (2026-12-03).** Cut External embedding calls under Strict.
  Degrade to existing non-embedding paths. Warn in Settings and in the
  doctor report. No FTS. Guardrails G1–G3 (§1).
- **R2 (D5, amended 2026-12-01, `docs/ROADMAP.md:292-295`).** The
  Strict-card copy flips atomically with the pull request that closes
  the last Strict-mode networking path. The flip pull request carries a
  no-egress check keyed to INTENT rule 11, with #393 plus #363 items
  1–4 as the known set (`docs/ROADMAP.md:122-131`).
- **R3 (dossier §3).** No Ephemeral gating. The cut is Strict only.
- **R4 (2026-12-03, answers §5.3 Q1 — verbatim).** "Gate the outbox
  Postgres worker under Strict in this lane (both at startup and live
  when `set_privacy_mode` flips to Strict, keeping pending outbox rows
  intact locally rather than dropping them) so the Strict card copy can
  honestly say Strict cuts all networking without asterisks."
- **R5 (2026-12-03, answers §5.3 Q2 — verbatim).** "Gate all three
  remote downloads under Strict too, so INTENT rule 11 ('Strict privacy
  mode cuts all networking') and the Strict card copy hold literally
  with zero fine-print exceptions: Sidecar binary + model-weights
  downloads: refuse under Strict with a clear message telling the user
  to switch out of Strict to download local runtime/model artifacts
  (already-installed local binaries/weights continue to run normally
  under Strict). FastEmbed model fetch: if the configured FastEmbed
  model is already present in the local cache, load and run it offline
  under Strict with zero network egress; if cache files are missing and
  FastEmbed would attempt a remote fetch, refuse cleanly under Strict
  before any outbound request (do not allow implicit first-use CDN
  fetches under Strict). Ollama loopback pulls: agreed out of scope
  (loopback IPC to the user's external local daemon, same boundary as
  local HTTP/Ollama providers)."

### 5.2 Delegated decisions (controller recommendation, vetoable at the owner spec gate)

- **DD1 — Local arm exemption, AMENDED (M6, T3 cycle 2).** The Local
  arm keys on profile kind AND resolved host: under Strict it is
  gated when the resolved host is NOT loopback (a user with
  `OLLAMA_HOST=http://gpu-box:11434` networks today — `ollama.rs:31-44`
  — and the copy must not claim otherwise). Loopback hosts stay
  exempt. The generation Sidecar arm's same-shaped residual
  (`OLLAMA_BASE_URL`, `synthesis.rs:325`) is PR #434 territory and
  stays as shipped; it is a KNOWN RESIDUAL carried to the owner spec
  gate (W7 item 3). Veto alternative (superseded): kind-only
  exemption.
- **DD2 — Cloud arm keeps its error (W2).** The Cloud arm returns
  `"cloud embed not implemented"` before any privacy read. It never
  networks, so the gate has nothing to cut. This also keeps the gate's
  config read off the Cloud arm, so the Cloud-arm unit tests need no
  brain redirect (§7). Veto alternative: return the embedding refusal
  for Cloud under Strict. When a Cloud backend ships, it must join the
  gate in the same pull request.
- **DD3 — Refusal wording (W3).** The embedding refusal message is
  `privacy-mode-strict: external embedding is disabled`. It mirrors the
  generation message `privacy-mode-strict: external generation is
  disabled` (`inference/mod.rs:56`). The owner may change the text.
  The text is a stable contract once it ships.
- **DD4 — `ct wisdom match` abstains instead of failing (W5).** A
  blocked `ct wisdom match` exits 0 with a privacy-blocked marker.
  Rationale: wisdom match is the automatic fact-delivery surface that
  agent hooks call on every prompt. Its existing uncalibrated
  abstention also exits 0 with an audit line. An exit 1 on every prompt
  would turn each prompt into a hook error. Veto alternative: exit 1,
  like the other pure-semantic CLI surfaces.
- **DD5 — Document re-embed timing, AMENDED (T4 M2).** The heal tick
  re-queues gated docs (`status='indexed' AND embed_key IS NULL`)
  automatically whenever the gate is open — recovery is automatic, not
  user-gated. What is still NOT done: an immediate re-embed triggered
  at the moment `set_privacy_mode` leaves Strict (the next heal tick
  handles it). Wiki entries recover automatically as before (sweep at
  startup and every heal).
- **R6 (owner spec gate, 2026-12-03 — verbatim rulings).**
  1. "Tighten `OLLAMA_BASE_URL` under Strict: Require `OLLAMA_BASE_URL`
     (if set) to resolve to a loopback host (`127.0.0.1`, `::1`,
     `localhost`) when `Strict` is active; refuse non-loopback hosts
     under `Strict` with a clear `privacy-mode-strict` error so a
     LAN/remote Ollama URL can't bypass the external-generation cut and
     no asterisk is needed on the Strict card." → W11.
  2. "Accept local Ollama daemon pulls: confirmed accepted as
     out-of-process loopback IPC to the user's own local daemon
     (consistent with Q2; no Strict card caveat needed)."
  3. "`DATABASE_URL` on deployed `curated_thoughts_mcp`: No — not set
     in active `curated_thoughts_mcp` runs (live exposure is
     defense-in-depth rather than an active leak)." → recorded on row
     13's disposition; the W8.4 gate still covers both entry points.

### 5.3 Resolved owner questions (2026-12-03)

The no-egress survey (W8) found two networked paths outside the D5
known set. Both are now answered; the rulings are **R4** and **R5** in
§5.1 (folded verbatim there). Consequences for this spec:

- Q1 → R4: the outbox Postgres worker joins the gated known set. W8.4
  is UNCONDITIONAL and carries the live stop-on-flip with pending rows
  preserved; the "live restart is a separate change" framing is
  withdrawn.
- Q2 → R5: all three remote downloads join the gated known set. New
  work item W8.5 specifies the download gates (fetch-path-only; the
  run path for already-installed artifacts is untouched). The old W8.1
  rows 14–15 "none (user action)" annotations are superseded.
- W7's copy is written for the no-asterisks state (all networking cut
  except loopback); W1–W10 are all unblocked.

## 6. Work items

The work items land in this order: W1, W3, W2, W4, W5, W6, W8, W7, W9.
W10 may land at any point. W7 lands last among the behavior items,
because R2 forbids a flip before the cut it describes.

### W1 — `allows_external_embedding` in `privacy/enforce.rs`

1. Add `pub fn allows_external_embedding(mode: PrivacyMode) -> bool` in
   `src-tauri/src/privacy/enforce.rs`. It returns true for `Ephemeral`
   and `Connected`. It returns false for `Strict`. Use the same
   `matches!` shape as `allows_external_generation` (line 7-9).
2. Re-export it from `src-tauri/src/privacy/mod.rs:6` next to the two
   existing predicates.
3. Keep the predicate separate from `allows_external_generation`. The
   two answers agree today. A separate name lets a later ruling move
   one without the other.

**Acceptance criteria.**

- AC1.1: Strict → false; Ephemeral → true; Connected → true.
- AC1.2: The three existing tests in `enforce.rs:15-32` each gain one
  assertion for the new predicate. No new test function is needed.

### W2 — The embedding gate at the `embed_batch` chokepoint

The gate lives inside `embed_batch` (`embedder/mod.rs:217`). Every
caller in §2.4 reaches the network only through this function, so one
gate covers the desktop app, the `ct` CLI, the MCP binaries, and the
developer tools.

1. **Order inside `embed_batch`.** Keep this exact order:
   1. `count_embed_call` (unchanged; it counts attempts at the
      chokepoint, including refused attempts).
   2. The `CURATED_EMBED_STUB` short-circuit (unchanged; the stub is not
      networking, so it stays available under every mode).
   3. The profile match:
      - Local arm: HOST-AWARE gate (DD1 amended, T4 M1). Under Strict,
        a loopback-resolved host is exempt; a non-loopback resolved
        host gets the embedding refusal. Loopback = the parsed URL
        host is `localhost`, within `127.0.0.0/8`, or `::1` (string
        rules, no DNS lookups; undecidable → gate, fail-closed).
        Applied to `OllamaEmbedder`'s base (`ollama.rs:31-44`) AND to
        the watchdog's Embedding/Summarizing probes for this arm
        (`watchdog/mod.rs:505,510,529-531`).
      - Cloud arm: unchanged error, no privacy read (DD2).
      - External arm: run the embedding gate FIRST. On refusal, return
        the embedding refusal (W3). Otherwise call the private External
        embed (item 4).
2. **The mode read.** Add a private helper
   `fn external_embedding_allowed() -> bool` in `embedder/mod.rs`. It
   must:
   - resolve the paths with `crate::retrieval::resolve_brain_paths()`
     (the same resolver both process contexts use, §2.3);
   - load with `crate::config::BrainConfig::load_lenient(&paths)`;
   - take the mode with `crate::privacy::effective_mode`;
   - return `crate::privacy::allows_external_embedding(mode)`.

   It must never call `resolve_privacy_state`. Reason: that function
   can read the keyring and write `config.json` (§2.1 item 3), and the
   synthesis NOTE requires the raw-config read
   (`synthesis.rs:341-346`). Copy that NOTE as a comment on the helper,
   and add `embedder/mod.rs` to the NOTE's list of aligned gates.
   **Brain-dir plumbing (T4 m6):** the helper takes `&BrainPaths` as a
   parameter where the caller already holds a brain dir
   (`set_privacy_mode_inner`, `apply_privacy_transition`,
   `generate_text_inner` — `lib.rs:5387-5407`,
   `inference/mod.rs:211`); `resolve_brain_paths()` is called only at
   true process-level entries (`embed_batch`, the doctor, the startup
   sweep). Seam tests that pass a temp dir then never trip the
   live-brain guard (`retrieval/mod.rs:71-72`). W6.1's shared status
   read uses the same `&BrainPaths` core.
3. **Fail-closed, with the cause SPLIT (T4 M2).** The helper returns a
   tri-state, not a bare bool: `GateOpen` / `Gated` (explicit Strict
   mode, or a config with NO `privacy` block — Strict by
   `effective_mode`) / `ReadFailed` (a `load_lenient` error). A
   `ReadFailed` is NOT a refusal: callers route it down the existing
   FAILURE path (retry/error semantics — a fallback-Strict read can be
   SPURIOUS, the CI 2026-11-20/24 shape documented at
   `inference/mod.rs:217-223`). Only `Gated` takes the gated branch.
   The helper reads the config on every External-arm call. It never
   caches. The read costs one small file read per batch of up to 64
   texts, which is small next to the HTTP round-trip it guards.
4. **Close the bypass.** Change `ExternalEmbedProfile::embed`
   (`embedder/mod.rs:82`) from `pub` to private (`fn embed`). After the
   change, the only path to the External HTTP client is the External
   arm of `embed_batch`. The unit test at `embedder/mod.rs:336-346`
   stays in the same module and still compiles.
5. **No test override.** Do not add an environment variable that
   forces the mode. Tests set the mode the production way: write
   `config.json` in a temp brain and point `CURATED_BRAIN_DIR` at it.
   A mode-forcing variable would be a production bypass.
6. **The watchdog probe.** `probe_endpoint_for`
   (`pipeline/watchdog/mod.rs:502-525`) sends a GET to the External
   `base_url` when the embedding stage stalls. Under Strict, the
   External arm of `probe_endpoint_for` must return `true` without a
   request, the same answer the Cloud arm gives ("not ours to probe").
   It must use the same helper from item 2. Make the helper
   `pub(crate)` for this one caller. In practice a gated embed returns
   at once and never stalls; this item makes the no-egress claim hold
   without that assumption. `embed_endpoint_for` (lines 536-544) only
   records a string and needs no change.

**Per profile kind and per scheme (self-check).**

| Profile | Strict | Ephemeral / Connected |
|---------|--------|-----------------------|
| Local | Ollama call, host-gated (DD1 amended: non-loopback refused, loopback exempt — §11) | unchanged |
| Cloud | `cloud embed not implemented`, unchanged (DD2) | unchanged |
| External | embedding refusal, no socket | unchanged |
| any + `CURATED_EMBED_STUB` | stub vectors, no socket | stub vectors |

The gate sits below every scheme decision. `raw` and `instr1` differ
only in the text that callers build (`embed_scheme.rs`,
`embed_sweep::embed_text_for_entry`). Both schemes reach the same
`embed_batch` call. Under `instr1`, `ct wisdom match` can issue two
embeds per query (`tools/src/queries.rs:1280-1285`, `:1396-1406`). The
first refusal returns through `?`, so the second embed never runs.

**Acceptance criteria.**

- AC2.1: Strict + External + stub unset → `embed_batch` returns the
  embedding refusal, and a loopback listener at `base_url` accepts zero
  connections.
- AC2.2: Connected + External (profile carrying an `api_key`, so
  `resolved_api_key` at `embedder/mod.rs:83` runs before any socket —
  T4 m9) → the request reaches the loopback
  listener (the gate does not block allowed modes).
- AC2.3: Ephemeral + External (same `api_key` setup) → the request
  reaches the listener (R3).
- AC2.4: Strict + Local with a loopback `OLLAMA_HOST` → unchanged
  behavior (request reaches the loopback listener). Strict + Local
  with a NON-loopback `OLLAMA_HOST` → the embedding refusal, zero
  connections, and the watchdog probes for this arm idle under Strict
  (DD1 amended; T4 M1).
- AC2.5: Strict + External + `CURATED_EMBED_STUB=constant8` → stub
  vectors, zero connections.
- AC2.6: Corrupt `config.json` + External → the FAILURE path (the
  embed error propagates and existing retry/error semantics apply —
  NOT the gated branch; T4 M2). Missing `privacy` block + External →
  embedding refusal (`Gated`).
- AC2.7: Strict + External → `count_embed_call` still writes one line
  per call (the count semantics do not change).
- AC2.8: `ExternalEmbedProfile::embed` is not reachable from outside
  `embedder/mod.rs` (a compile check: the item is private).
- AC2.9: Strict + External → `probe_endpoint_for(Stage::Embedding, …)`
  returns `true` and the listener accepts zero connections.

**Tests.** Unit tests in `embedder/mod.rs` for AC2.1–AC2.7. Each test
uses `temp_env::with_vars` with `CURATED_BRAIN_DIR` set to a temp brain
and `CURATED_EMBED_STUB` unset. The listener is a bound
`std::net::TcpListener` on `127.0.0.1:0` in non-blocking mode; the
test asserts `accept()` returns `WouldBlock` after the call. For AC2.2
and AC2.3 (allowed modes), a helper thread accepts one connection and
closes it at once. The embed then returns a transport error, and the
test asserts exactly one accepted connection. Never leave an allowed
request unanswered: the client timeout is 120 seconds
(`EXTERNAL_EMBED_TIMEOUT_SECS`, `embedder/mod.rs:143`). AC2.9 is a
unit test in `pipeline/watchdog/mod.rs`.

### W3 — The typed embedding refusal

Reuse the PR #434 pattern (`inference/mod.rs:50-62`): one stable
string constant and one predicate.

1. In `src-tauri/src/embedder/mod.rs` add:
   - `pub const EMBED_PRIVACY_REFUSAL_MSG: &str =
     "privacy-mode-strict: external embedding is disabled";` (DD3).
   - `#[derive(Debug)] pub struct EmbedPrivacyRefused;` with `Display`
     that writes exactly `EMBED_PRIVACY_REFUSAL_MSG`, and
     `impl std::error::Error`. This mirrors the `IngestRefused` shape
     (`pipeline/mod.rs:798-809`).
   - `pub fn is_embed_privacy_refusal(err: &anyhow::Error) -> bool`. It
     returns true when any link of `err.chain()` downcasts to
     `EmbedPrivacyRefused`. A chain walk is required because callers
     add context (`tools/src/queries.rs:375` adds "failed to embed
     query").
   - `pub fn is_embed_privacy_refusal_msg(s: &str) -> bool`. It returns
     `s == EMBED_PRIVACY_REFUSAL_MSG`. String boundaries (Tauri
     `Err(String)`, MCP error text) use this predicate.
2. The External arm returns
   `Err(anyhow::Error::new(EmbedPrivacyRefused))`.
3. **Boundary rule.** Every surface that crosses a string boundary must
   send the bare constant, never a wrapped message. A surface that sees
   `is_embed_privacy_refusal(&e)` sends
   `EMBED_PRIVACY_REFUSAL_MSG.to_string()`. Then the receiver can use
   string equality, like `is_privacy_refusal` (`inference/mod.rs:60-62`).
4. Mirror the constant in the frontend as
   `export const EMBED_PRIVACY_REFUSAL_MSG` in `src/lib/tauri.ts`. A
   Rust unit test and a vitest test pin both copies to the same literal.
5. Extend `retrieval::mcp_error_hint` (`retrieval/mod.rs:188-217`). For
   the refusal text it adds the hint: "Strict privacy mode blocks the
   external embedder. Switch to a local embed profile, or choose
   Ephemeral or Connected mode." The hint must come before the generic
   `error sending request` arm (ordering is belt-and-braces: the
   refusal text matches no existing arm — T4 nit).
6. The generation constant `PRIVACY_REFUSAL_MSG` and its startup
   suppression (`lib.rs:5000-5001`) do not change (§11).
7. **MCP surface text shape (M3, T3 cycle 2).** Every MCP dispatch
   error flows through `mcp_error_hint` (`retrieval/mod.rs:189,216`),
   which appends `"\n\nHint: …"` to the error text. So the MCP tool
   error for a refusal is `EMBED_PRIVACY_REFUSAL_MSG` + hint suffix,
   never the bare constant. Assertions on THAT surface are
   prefix-based (`starts_with`); the exact-string predicates (AC3.3)
   apply to the raw Rust error, not to the MCP hint-suffixed text.

**Acceptance criteria.**

- AC3.1: `EmbedPrivacyRefused.to_string() == EMBED_PRIVACY_REFUSAL_MSG`.
- AC3.2: `is_embed_privacy_refusal` is true for the bare error and for
  the error under two `.context(...)` layers. It is false for
  `anyhow!("cloud embed not implemented")` and for an `IngestRefused`.
- AC3.3: `is_embed_privacy_refusal_msg` matches only the exact
  constant (same three cases as `inference/mod.rs:820-823`).
- AC3.4: The frontend constant equals the Rust constant (one vitest
  test reads the literal; one Rust test pins the literal).
- AC3.5: `mcp_error_hint` on the refusal returns the Strict hint, not
  the generic network hint.

### W4 — Gated-ingest semantics (write paths)

**The rule.** A gated embed for an EXPLICIT Strict mode (or a genuinely
missing `privacy` block) is deterministic. It is not a failure and
it is not transient. Every write path must complete its non-embedding
writes, leave the embedding absent, write no marker that hides the row
from a recovery path, and never retry inside the same run.

**The difference from an embed failure.** An embed failure (network
error, 401, length mismatch) keeps today's behavior. A gated embed
takes the new gated branch. Each write path tells them apart with
`is_embed_privacy_refusal(&e)`.

#### W4.1 Document ingest — `ingest_file_virtual` (site 1)

At `pipeline/mod.rs:1134-1150`, add a branch BEFORE the failure branch:
when `is_embed_privacy_refusal(&e)`, take the gated branch.

The gated branch must:

1. Continue to the swap with zero vectors. The swap writes the chunks
   exactly as it does today (removed chunks deleted, kept chunks'
   metadata refreshed, new chunks inserted).
2. Insert no `embeddings` row for any chunk in `need_embed`. Kept
   chunks keep any existing `embeddings` row unchanged.
3. Write `documents.embed_key = NULL` inside the swap, in place of the
   current key (`pipeline/mod.rs:1278-1282`). Reason: a NULL key is
   "stale" to every key-currency check (`pipeline/mod.rs:1097-1110`,
   `tools/src/reindex.rs:138`). So every recovery path selects the doc.
   A current key would mark the doc complete and orphan its unembedded
   chunks.
4. Call `mark_document_indexed` as today (status `indexed`,
   `last_indexed_hash` = the hash of the bytes chunked). The doc is
   reachable through chunk adjacency.
5. Clear watchdog strikes as today.
6. Write one stderr line: `[pipeline] embeddings gated (strict
   privacy): {virtual_path}`. Do not call `write_error_log`.
7. Return `Ok(())`. The worker loop then records no error
   (`pipeline/mod.rs:388-398`), and the pending sweep has no `pending`
   or `error` row to re-queue. This is the no-retry-loop guarantee.

The swap's length guard (`pipeline/mod.rs:1152-1163`) must not run on
the gated branch, because zero vectors is the intended count. On the
gated branch `vector_of` must stay EMPTY: the insert loop at
`pipeline/mod.rs:1210-1212` indexes `vectors[pos]` and PANICS (index
out of bounds) when `need_embed` is non-empty and `vectors` is empty —
the gated branch skips that loop (or builds `vector_of` from a zip that
cannot mis-pair), so the kept-chunk and new-chunk arms both write no
vector (M2, T3 cycle 2).

**Reconciliation with the existing failure test.** The test
`embed_failure_leaves_prior_state_entirely_for_existing_doc`
(`pipeline/mod.rs:2611`) pins the FAILURE path. It stays unchanged and
must still pass. Its stub (`constant8_short`) produces a length
mismatch, not a refusal, so it never enters the gated branch. The two
semantics now split:

| Cause | Existing doc | New doc | Returns |
|-------|--------------|---------|---------|
| Embed failure | prior state kept entirely | status `error` | `Err` |
| Gated embed | swap completes, `embed_key` NULL, status `indexed` | swap completes, `embed_key` NULL, status `indexed` | `Ok(())` |

#### W4.2 Key-currency repair — `repair_embed_key_in_place` (site 2)

1. Today the caller (`pipeline/mod.rs:1049-1055`) resets the row and
   returns `Ok` on any repair error. A gated embed takes the same
   route. No change to the caller.
2. Change the write at `pipeline/mod.rs:1353` from UPDATE-only to an
   upsert: UPDATE the row; when the UPDATE changes 0 rows, call
   `insert_embedding` for that chunk. This closes E7 for this path.

#### W4.3 The swap's kept-chunk branch

Change the kept-chunk write at `pipeline/mod.rs:1220-1227` to the same
upsert (UPDATE, then `insert_embedding` on 0 rows). Then a later
un-gated forced re-embed (`run_wiki_reembed`, `lib.rs:3378`) gives every
kept chunk a vector, including chunks that a gated ingest left bare.
The duplicate-row cleanup at `pipeline/mod.rs:1261-1276` stays.

#### W4.4 `ct reindex repair-embed-key --stale` (site 8)

1. At `tools/src/reindex.rs:251-269`, add a gated branch before the
   generic skip. It prints `[{i}/{n}] skip (strict privacy blocks the
   external embedder): {path}` and continues. It never prints the
   error chain (the CodeQL rule at lines 255-260 stays).
2. When any doc took the gated branch, stop the pass after the first
   gated doc. Every later doc would be gated the same way. Print one
   summary line naming the count of remaining candidates. Exit 0, as
   the skip contract requires.
3. Change the write at `tools/src/reindex.rs:326` to the upsert. A
   0-row UPDATE inserts the row instead of skipping the doc. Keep the
   "more than 1 row" skip.

#### W4.5 Wiki-entry writes (sites 3 and 4)

`precompute_entry_embeddings` (`db/commit.rs:2950-2985`) and
`precompute_entry_embedding` (`db/wisdom.rs:303-345`) already commit
the entry with `embedding_blob` NULL on any embed error. The sweep
selects on `embedding_blob IS NULL AND deleted_at IS NULL` only
(`embed_sweep.rs:51-63`). No other column filters it. The
`embed_scheme` stamp on a NULL-blob row (`db/commit.rs:1993`) does not
filter the null sweep. So the gated case already satisfies G1 here.

Change only the log text: on `is_embed_privacy_refusal(&e)`, print
`entry embedding gated (strict privacy), leaving NULL for the sweep`
in place of "provider failed". Proposal review
(`db/proposals_review.rs:385`, E2) inherits this through site 3.

#### W4.6 The null and scheme sweeps (sites 5, 6, 7)

1. Add `pub privacy_gated: bool` to `SweepReport`
   (`embed_sweep.rs:21`) and to `SchemeSweepReport`
   (`embed_sweep.rs:223`). Both derive `Default`.
2. On `is_embed_privacy_refusal(&e)`, the sweep sets
   `privacy_gated = true`, does NOT add the batch to `failed`, and
   stops the run. Rows stay NULL.
3. `run_embedding_sweep` (`lib.rs:3141-3200`) follows the same rule.
   The startup log (`lib.rs:5023-5030`) prints
   `startup embedding sweep: gated by strict privacy, {n} still null`
   when `privacy_gated` is true.
4. The heal tick runs the sweep each time. A gated run costs one config
   read and one refused call. It is bounded and makes no network
   request.

#### W4.7 Recovery after the user changes the profile or the mode (G1)

| Row kind | Marker left by a gated write | Recovery path |
|----------|------------------------------|---------------|
| Wiki entry | `embedding_blob IS NULL` | the null sweep at startup and on every heal (`lib.rs:3134-3141`) — automatic |
| Document chunk | no `embeddings` row; `documents.embed_key` NULL | (a) AUTOMATIC (T4 M2): the heal tick re-queues docs with `status='indexed' AND embed_key IS NULL` whenever the gate is open — see below; (b) the re-embed action `run_wiki_reembed` (`lib.rs:3378`); (c) `ct reindex repair-embed-key --stale` |

**Automatic document recovery (T4 M2; bounded per the fix-verify
delta).** The heal tick gains one statement: when the embedding gate is
OPEN (non-Strict, or the profile is local/loopback), re-queue docs with
`status='indexed' AND embed_key IS NULL` for a normal ingest pass —
**at most `SWEEP_BATCH_SIZE` (64) docs per heal tick, ordered by id**
(the same bounded-batch discipline as the null sweep,
`embed_sweep.rs:9-14`). Rationale and loop property: NULL keys on
indexed docs can come from ANY embed failure (`pipeline/mod.rs:2664` —
"embed_key never written on failure"), not only from gating, so an
unbounded re-queue would retry a persistently failing document every
tick forever. With the cap, a failing doc gets at most one attempt per
heal tick — identical to how the null sweep retries failed wiki
entries — and a legacy brain carrying pre-`embed_key`-column NULLs
re-embeds progressively across ticks instead of all at once (the
implementer greps for legacy NULL keys and records the finding in the
PR). This makes a gated write self-healing — including the
SPURIOUS-gating case (a transient `ReadFailed` that took the gated
branch before the cause split) — and it retires the cycle-2 n5 caveat.
Cost: one indexed SELECT plus at most 64 re-embed candidates per heal
tick. **KNOWN LIMIT (T4 fix-verify nit):** id-ordering can STARVE — 64+
permanently failing low-id docs fill every tick's slots, blocking
higher-id docs' automatic recovery (the null sweep shares this
property). The manual actions (b) and (c) remain the escape hatch;
documented here deliberately rather than solved with attempt-ordering
in this lane. **AC (T4 fix-verify):** a persistently failing document
is re-queued at most once per heal tick — asserted via the
`CURATED_EMBED_COUNT_FILE` count (exactly one attempt per tick per
doc) across three consecutive ticks.

Paths (b) and (c) remain available as faster manual actions. The
automatic recovery is the heal-tick re-queue above (T4 M2); DD5's
"no automatic document re-embed" is AMENDED accordingly — the heal
tick re-queues gated docs when the gate opens, but the lane does not
trigger an immediate re-embed at the moment of the mode flip itself.

No new column, status value, or watermark is written. `documents.status`
has a CHECK constraint (`db/schema.rs:323`), so a new status
value would need a migration; this design does not need one (§11).

**Acceptance criteria (W4).**

- AC4.1: Strict + External, new doc → `Ok(())`; status `indexed`;
  chunks present; zero `embeddings` rows for the doc; `embed_key` NULL.
- AC4.2: Strict + External, existing indexed doc, edited bytes → the
  swap completes; new chunks have no `embeddings` row; kept chunks keep
  their rows; `embed_key` NULL; `last_indexed_hash` = new hash.
- AC4.3: The failure test at `pipeline/mod.rs:2611` and
  `new_doc_embed_failure_marks_error_pending` (line 2649) pass
  unchanged.
- AC4.4: After AC4.1, switch to Connected (stub on) and run a forced
  re-embed of the doc → every chunk has exactly one `embeddings` row;
  `embed_key` = current key.
- AC4.5: After AC4.1, switch to Connected and run
  `repair_embed_key_in_place` → every chunk has exactly one row.
- AC4.6: After AC4.1, `ct reindex repair-embed-key --stale` under
  Connected (stub on) → the doc is repaired, not skipped.
- AC4.7: Strict + External, `ct reindex repair-embed-key --stale` →
  the gated skip line; exit 0; no secret in the output; `embed_key`
  stays NULL.
- AC4.8: Strict + External, a `fact_add` commit → the entry commits
  with `embedding_blob` NULL; then Connected + stub + the null sweep →
  the blob is filled.
- AC4.9: Strict + External, `sweep_null_embeddings` →
  `privacy_gated == true`, `failed == 0`, `remaining_null` unchanged.
- AC4.10: A gated ingest writes nothing to the vault `errors.log`.

**Tests.** AC4.1–AC4.5 and AC4.10 are new unit tests in the
`pipeline/mod.rs` test module, next to the line-2611 test. AC4.6 and
AC4.7 are new cases in `tools/tests/cli_reindex_repair.rs`. AC4.8 is a
new unit test in `db/commit.rs`. AC4.9 is a new unit test in
`embed_sweep.rs`. Every Strict test writes a temp `config.json` with
`"privacy": {"mode": "strict", "chosen": true}` and an External
profile at a closed loopback port.

### W5 — Query-time privacy-blocked outcome (read paths)

**The rule (G2).** A query that hits the embedding refusal must return
a distinct, typed privacy-blocked outcome. It must never return a plain
empty result. It must never present the refusal as a generic network
error.

- A pure-semantic surface returns the refusal as its error, as the
  bare constant (W3 boundary rule).
- A mixed surface runs its non-embedding leg, leaves the semantic leg
  empty, and marks the output privacy-blocked (owner ruling R1:
  degrade to the existing non-embedding paths).
- The precheck composes, it is not bypassed. `ct wisdom match` calls
  `two_stage_pre_embed_check` (`wisdom_match.rs:1802`) first, as
  today. When the precheck plans zero embeds (uncalibrated, `--max 0`,
  empty text), no embed runs, no refusal occurs, and the output is
  today's output. The refusal path applies only when an embed was
  planned and refused.

**Surface table.**

| Surface | Site | Kind | Blocked outcome |
|---------|------|------|-----------------|
| Desktop search `search_vault` | `lib.rs:3682` → `retrieval/mod.rs:174` | pure | `Err(EMBED_PRIVACY_REFUSAL_MSG)`; frontend privacy-blocked state (W5.2) |
| `ct search`, `ct code` | `tools/src/queries.rs:483` → `:375` | pure | exit 1; stderr `error: privacy-mode-strict: external embedding is disabled` plus one hint line |
| `ct recall` | `tools/src/queries.rs:513-547` | mixed | wiki leg runs; chunk leg skipped; marker (W5.3) |
| `ct wisdom match` | `tools/src/queries.rs:1270-1410` | DD4 | exit 0; `gate = "privacy_blocked"`; no entries (W5.4) |
| MCP `vault_semantic_search` | `tool_dispatch.rs:1331` | pure | tool error, text = the constant |
| MCP `wiki_search` | `tool_dispatch.rs:1361` | pure | tool error, text = the constant |
| MCP `wiki_context` | `tool_dispatch.rs:1401` | pure | tool error, text = the constant |
| MCP `curated_search_code` | `tool_dispatch.rs:898` | pure | tool error, text = the constant |
| MCP `curated_recall_context` | `tool_dispatch.rs:694` | mixed | `wiki_entries` leg runs; `code_chunks: []`; `"privacy_blocked": true` |
| `curated_thoughts_mcp` binary — `curated_recall_context` | `tools/src/bin/curated_thoughts_mcp.rs:204` | MIXED (T4 M4 — mis-described as pure before) | wiki leg runs; `code_chunks: []`; `privacy_blocked: true` — same shape as its `tool_dispatch` twin |
| `curated_thoughts_mcp` binary — `curated_search_code` | `tools/src/bin/curated_thoughts_mcp.rs:331` | pure (T4 M4) | tool error routed through `mcp_error_hint` (W3 item 7 — today it is a raw `format!("failed to embed query: {e}")`) |
| `ct reindex verify-scratch` sample | `tools/src/reindex.rs:660` | audit | error string names the refusal; the verify pass fails closed (it cannot verify) |
| Developer tools (§2.4 row 15) | — | dev | unchanged; the refusal propagates |

`wiki_context` seeds its graph walk from semantic hits only, so it has
no non-embedding leg. The desktop structural-neighbor step
(`useMemoryRead.ts:74-82`) seeds from semantic hits only, so desktop
search is pure as well.

#### W5.1 Rust surfaces

1. `search_vault` (`lib.rs:3682-3694`): map the error with
   `is_embed_privacy_refusal`. A refusal returns
   `Err(EMBED_PRIVACY_REFUSAL_MSG.to_string())`. Other errors keep
   `e.to_string()`.
2. `embed_query` (`tool_dispatch.rs:1227-1230`): on a refusal, return
   `Err(anyhow::Error::new(EmbedPrivacyRefused))` unchanged (no
   context), so the four pure MCP tools surface the bare constant.
3. `dispatch_curated_recall_context` (`tool_dispatch.rs:687-750`): on a
   refusal from `embed_query` at line 694, skip the code-chunk leg. Run
   the `rank_wiki_entries` leg as today. Return `code_chunks: []` and
   add the key `"privacy_blocked": true`. Add the key ONLY when
   blocked, so unblocked output stays byte-identical (GROUND-TRUTHS
   §5).
4. `ct search` / `ct code`: `main` already prints `error: {e:#}` and
   exits 1 (`tools/src/bin/ct.rs:939-946`). In `run_query`
   (`tools/src/queries.rs:483`), map a refusal to the bare
   `EmbedPrivacyRefused` error (drop the "failed to embed query"
   context), and print one stderr hint line before returning:
   `hint: Strict privacy mode blocks the external embedder; use a local
   embed profile or choose Ephemeral or Connected.` The output never
   uses exit 2 for a refusal, because exit 2 means "no results".

#### W5.2 Desktop frontend

1. `src/hooks/useMemoryRead.ts`: add a `privacyBlocked: boolean` state
   to the hook's return value. In the `catch` at lines 101-103, read
   the error message. When it equals `EMBED_PRIVACY_REFUSAL_MSG`, set
   `privacyBlocked = true` and `results = []`. Clear `privacyBlocked`
   before each new search runs. Never write a blocked search to the
   cache. Other errors keep today's behavior.
2. `src/components/modes/LibraryMode.tsx` (the `useSearch` consumer,
   `src/hooks/useSearch.ts:3-5`): when `privacyBlocked` is true, show a
   notice with `role="status"` in place of the empty-results view. The
   notice text (updated in-PR, T4 M3 + CodeRabbit round 2: the fix must
   not assume an External profile — a Local profile with a non-loopback
   OLLAMA_HOST is refused too, AND an External profile is refused even
   when its endpoint is loopback): "Search is unavailable. Strict
   privacy mode blocks non-loopback and external embedding endpoints.
   To search, switch to a local (on-device) embed profile, point a
   local Ollama profile at a loopback host, or change the privacy mode
   in Settings."
3. The notice must not render for a genuine zero-result search.

#### W5.3 `ct recall` (mixed)

In `recall_cmd` (`tools/src/queries.rs:513-547`):

1. On a refusal from the chunk leg, skip that leg. Run
   `rank_wiki_entries` as today.
2. Print one stderr line:
   `privacy-blocked: semantic chunk search skipped (strict privacy blocks the external embedder)`.
3. In `--json` mode, add `"privacy_blocked": true` to the object. Add
   it ONLY when blocked.
4. Exit 0 when the wiki leg has hits. Exit 1 with the bare refusal
   when the wiki leg is empty. Never exit 2 on a blocked run.

#### W5.4 `ct wisdom match` (DD4)

1. Add `pub const GATE_PRIVACY_BLOCKED: &str = "privacy_blocked";` in
   `src-tauri/src/wisdom_match.rs`, next to `GATE_UNCALIBRATED`
   (line 33).
2. In `wisdom_match_cmd` (`tools/src/queries.rs:1147`), catch a refusal
   from any planned embed (activity path lines 1280-1285, message path
   lines 1374, 1396-1406). On a refusal, print a `WisdomMatch` with
   `schema = SCHEMA_VERSION`, `gate = GATE_PRIVACY_BLOCKED`, and empty
   `entries` and `corrections`, through the existing
   `print_wisdom_match` (line 1697). Print one stderr line:
   `privacy-blocked: wisdom match abstained (strict privacy blocks the external embedder)`.
   Exit 0.
3. The blocked result takes the same delivery-log handling as the
   uncalibrated abstention. It writes no `prompt_drop` match file.
4. The `WisdomMatch` struct (`wisdom_match.rs:163-168`) does not
   change. Only the `gate` string carries the new state, so no
   serialized shape changes.

**Acceptance criteria (W5).**

- AC5.1: Strict + External: `search_vault` returns exactly
  `Err(EMBED_PRIVACY_REFUSAL_MSG)`.
- AC5.2: Strict + External: each of the four pure MCP tools returns a
  tool error whose text STARTS WITH the constant (the MCP surface
  appends a remediation hint via `mcp_error_hint` — W3 item 7).
- AC5.3: Strict + External: `curated_recall_context` returns its
  `wiki_entries`, `code_chunks: []`, and `privacy_blocked: true`.
  Connected: the output has no `privacy_blocked` key.
- AC5.4: Strict + External: `ct search q` exits 1; stderr contains the
  constant and the hint; stdout is empty.
- AC5.5: Strict + External + a seeded wiki entry that matches: `ct
  recall` exits 0, prints the wiki hit, and prints the
  privacy-blocked stderr line. With no wiki match: exit 1, never 2.
- AC5.6: Strict + an External profile whose model has a calibrated
  floor (`qwen/qwen3-embedding-4b`, `wisdom_match.rs:96`) + stub unset
  + a closed loopback `base_url`: `ct wisdom match --json -- q` exits 0
  and prints `"gate": "privacy_blocked"`. Run it once per read scheme
  (`raw` and `instr1`, floor at `wisdom_match.rs:100`).
- AC5.7: Strict + External + an uncalibrated profile key: `ct wisdom
  match` output is byte-identical to today (`gate = "uncalibrated"`),
  because the precheck plans zero embeds.
- AC5.8: Frontend: a mocked `search_vault` rejection with the constant
  sets `privacyBlocked`, renders the notice, and caches nothing. A
  mocked `[]` result renders no notice. A mocked other error renders no
  notice.
- AC5.10 (T4 M4): the standalone MCP binary — Strict + External:
  `curated_recall_context` (`:204`) returns the MIXED shape (wiki leg
  runs, `code_chunks: []`, `privacy_blocked: true` — same as its
  `tool_dispatch` twin); `curated_search_code` (`:331`) returns a tool
  error whose text starts with the constant (routed through
  `mcp_error_hint`, not the raw `format!("failed to embed query: …")`).
- AC5.9: Under `instr1` with `--two-stage` on a cell-4 brain, a
  blocked `ct wisdom match` records exactly one count-file line (the
  second embed never runs). If the fixture cannot reach cell 4, the
  test pins the message path's `RawAndSchemed` arm
  (`tools/src/queries.rs:1395-1406`) instead.

**Tests.** AC5.1 is a unit test in `lib.rs` tests (or a `test-utils`
integration test, matching where `search_vault` is reachable). AC5.2–
AC5.3 are new cases in the `tool_dispatch.rs` test module. AC5.4–AC5.7
and AC5.9 are new cases in `tools/tests/` (`cli_wisdom_two_stage.rs`
for AC5.6, AC5.7, AC5.9; a new file `tools/tests/cli_strict_embed.rs`
for AC5.4, AC5.5, AC5.10). AC5.8 extends `src/__tests__/useMemoryRead.test.ts`
and `src/__tests__/LibraryMode.test.tsx`.

### W6 — Settings warning and `--doctor` warning

Both surfaces show the same fact: Strict blocks the configured
external embedder, so search runs degraded. Both name the fix. Neither
prints credential material or the `base_url`.

#### W6.1 One shared status read

Add `pub fn embedding_gate_status(paths: &BrainPaths) -> EmbeddingGateStatus`
in `src-tauri/src/embedder/mod.rs`. It uses the W2 raw-config read
(never `resolve_privacy_state`). Factor the W2 helper so its core takes
a `&BrainPaths`; the no-argument form that `embed_batch` calls passes
`resolve_brain_paths()`. It returns:

```rust
pub struct EmbeddingGateStatus {
    pub profile_kind: &'static str, // "local" | "cloud" | "external" | "unknown"
    pub gated: bool,                // the gate refuses the CURRENT profile
    pub fastembed_gated: bool,      // Local profile, Strict, FastEmbed cache cold
}
```

(In-PR update, T4 M3 + W8.5: `fastembed_gated` added; `gated` follows the
actual gate for the current profile — a Local profile with a non-loopback
OLLAMA_HOST is refused under Strict (DD1 amended) exactly like External;
only Cloud never networks (DD2).)

The profile comes from `report.config.embed_profile`, with
`EmbedProfile::default()` (Local) when absent — the same default the
doctor uses (`doctor/mod.rs:163-167`). On a config load error, the
function returns `profile_kind = "unknown"` and `gated = false`,
because it cannot read the profile. The doctor never reaches this
block on a load error (it exits 2 at `doctor/mod.rs:48-57`). The
embedding gate itself still fails closed on the same error (W2 item 3).

Add `pub fn count_unembedded_chunks(conn: &Connection) -> Result<usize>`
in `src-tauri/src/embed_sweep.rs`, next to `count_null_entries`
(line 113). The query must be:

```sql
SELECT COUNT(*) FROM chunks WHERE id NOT IN (SELECT chunk_id FROM embeddings)
```

`embeddings.chunk_id` has no index. The `NOT IN` form builds one
temporary set, so the count stays linear.

#### W6.2 Settings

1. Add a Tauri command `get_embedding_privacy_status` in
   `src-tauri/src/lib.rs`. It returns
   `{ profile_kind, gated, unembedded_chunks, unembedded_entries }`.
   It reads counts under the `DbState` lock with two `SELECT COUNT(*)`
   queries. It returns no URL, model name, or key.
2. Add `getEmbeddingPrivacyStatus` in `src/lib/tauri.ts`.
3. `src/components/settings/EmbeddingPanel.tsx`: read the status on
   mount and on the `privacy-mode-changed` event. When `gated` is
   true, render a warning with `role="alert"`:
   "Search is running degraded. Strict privacy mode blocks the
   external embedding service in your configuration. {chunks}
   document chunks and {entries} facts have no embedding. To restore
   semantic search, choose a local embedding model or change the
   privacy mode. Then run Maintenance → Re-embed — or simply keep
   using the app: once the block is removed, the next heal tick
   re-queues every affected document and the sweeps backfill every
   fact automatically."
4. When `gated` is false, render nothing new.

#### W6.3 The doctor report

In `run_doctor_to` (`src-tauri/src/doctor/mod.rs:27`), after the
wisdom floor block (line 209) and before `Ok(0)`:

1. Call `embedding_gate_status(&paths)`.
2. When `gated` is true, print:
   `WARNING: strict privacy mode blocks the external embedder — semantic search and wisdom match run degraded.`
3. When `brain.db` opens read-only, print one more line:
   `  {chunks} document chunks and {entries} facts have no embedding.`
4. Print:
   `Remediation: set a local embed_profile, or choose Ephemeral or Connected mode; then run Maintenance → Re-embed or \`ct reindex repair-embed-key --stale\`.`
5. The exit code stays 0. Exit codes 1–3 return before this block, as
   today (`doctor/mod.rs:38-74`).

**Acceptance criteria (W6).**

- AC6.1: Strict + External → the doctor prints the warning and the
  remediation; exit 0.
- AC6.2: Connected + External, and Strict + Local → no new line.
- AC6.3: Missing `privacy` block + External → the warning prints
  (fail-closed Strict).
- AC6.4: The doctor output under Strict + External with
  `api_key: "sk-test-secret-embed-42"` contains neither the key nor the
  `base_url` (extends `doctor_floor_warning_carries_no_credential_material`,
  `src-tauri/tests/cli_doctor.rs:255`).
- AC6.5: `get_embedding_privacy_status` returns `gated: true` and the
  two counts for a seeded Strict + External brain; its JSON has no
  `base_url`, `model`, or `api_key` key.
- AC6.6: Frontend: the EmbeddingPanel renders the alert when `gated`
  is true and renders no alert when it is false; it re-reads on
  `privacy-mode-changed`.

**Tests.** AC6.1–AC6.4 are new cases in `src-tauri/tests/cli_doctor.rs`
(they use its `with_temp_brain_dir` helper, line 22). AC6.5 is a unit
test in `lib.rs`. AC6.6 is a new `src/__tests__/EmbeddingPanel.test.tsx`.

### W7 — Strict-card copy flip (D5)

**Precondition.** W2–W6 and W8 are on the branch and green. (Q1 and Q2
are answered — R4/R5, 2026-12-03; §5.3.)

1. Change the Strict `summary` in
   `src/components/privacy/PrivacyModeCards.tsx:11-12`. Remove the
   sentence "Cloud embeddings are not covered yet: if a cloud embedding
   endpoint is set, vault text can be sent to it."
2. The new summary (R4/R5 state: every remote path gated, loopback
   exempt):
   "Nothing leaves this device. Chat, agent generation, and
   embeddings stay on-device; Cloud Bridge, sync, and direct model
   downloads are blocked while Strict is on."
3. The copy must not claim more than the W8 survey proves. With
   R4/R5 gated, every remote row in W8.1 has a Strict gate; loopback
   sites (rows 9–12) remain open and are annotated "loopback by
   default (configurable host)". RESIDUALS CLOSED AT THE OWNER
   GATE (R6, 2026-12-03): (i) `OLLAMA_BASE_URL` is now host-gated
   under Strict (W11) — the card needs no asterisk; (ii) Ollama
   model PULLS (`ModelPanel.tsx:56` → `setup/ollama.rs:146`) are
   loopback IPC to the user's daemon, which itself fetches remotely
   — R6.2 accepts this as disclosed out-of-process behavior, so the
   copy says "DIRECT model downloads". The owner has ruled: no
   caveat text is needed.
4. No test pins the current copy. Repo-wide grep of `src/` for "not
   covered yet", "on-device", "Strict (default)", and "vault text can
   be sent" finds only the component itself. So no existing test
   changes. Add a new test (AC7.1).

**Acceptance criteria (W7).**

- AC7.1: A new `src/__tests__/PrivacyModeCards.test.tsx` renders the
  cards and asserts the Strict summary equals the new text. It asserts
  that the old sentence is absent.
- AC7.2: The flip commit is in the same pull request as W2 and W8.

### W8 — No-egress check (D5, BINDING)

The check has three parts: a survey table (the audit), a test battery
(the proof), and a tripwire test (the guard against drift).

#### W8.1 The survey table

Repo-wide grep of `src-tauri/src/` and `tools/src/` for `reqwest::`,
`connect_async`, and `sqlx` connect calls; and of `src/` for `fetch(`
(no match). Every networked site and its Strict gate:

| # | Site | Target | Strict gate | Known set |
|---|------|--------|-------------|-----------|
| 1 | `ExternalEmbedProfile::embed`, `embedder/mod.rs:82-137` | remote | W2 embedding gate | #393 |
| 2 | watchdog `probe_endpoint_for`, `pipeline/watchdog/mod.rs:502-525` (External arm) | remote | W2 item 6 | #393 |
| 3 | `generate_text_inner` HTTP, `inference/mod.rs:205-262` (client at line 280) | remote or loopback | `call_refused`, `inference/mod.rs:189-192` | #363 item 3 |
| 4 | provider build, `inference/mod.rs:345` | none (build only) | refusal before install | #363 items 1–2 |
| 5 | `set_privacy_mode` transition, `inference/mod.rs:84-133` | none | evicts External | #363 item 4 |
| 6 | `HttpLlmCompleter`, `librarian/synthesis.rs:173` | remote or loopback | completer gate, `synthesis.rs:347-349` + W11 host-aware Sidecar check (R6.1) | prior work (#362) + #393 |
| 7 | classifier `classify_with`, `inference/classifier.rs:410-420` | remote | `is_available`, `classifier.rs:256-257` | prior work |
| 8 | cloud bridge `connect_async`, `cloud_bridge/mod.rs:365` | remote | `cloud_bridge_permitted`, `privacy/mod.rs:82-91` | prior work |
| 9 | `OllamaEmbedder::embed`, `embedder/ollama.rs:219-253` | `OLLAMA_HOST` — loopback BY DEFAULT, configurable to a remote host | host-aware gate (DD1 amended, T4 M1): loopback exempt, non-loopback gated under Strict | #393 |
| 10 | watchdog Local probe, `pipeline/watchdog/mod.rs:529-531` | same host as row 9 | host-aware gate (DD1 amended) | #393 |
| 11 | sidecar health, `inference/sidecar.rs:42-45` | `127.0.0.1` | exempt (loopback) | — |
| 12 | Ollama setup, `setup/ollama.rs:102, 124, 146` | `localhost:11434` | exempt (loopback) | — |
| 13 | outbox Postgres worker — FOUR spawn paths: startup `lib.rs:4858-4867`, `switch_vault` → `spawn_outbox_worker_if_configured` `lib.rs:2532,2554`, `start_outbox_worker` command `lib.rs:5239-5302`, standalone MCP binary `curated_thoughts_mcp.rs:623-629` (discarded handle) → `outbox/postgres.rs:15-16` | `DATABASE_URL` host | W8.4: spawn gate + per-poll raw-mode check in the worker loop (R4; T4 B1′) | #393 |
| 14 | `stream_download`, `inference/mod.rs:597` (callers 660, 690) | remote | W8.5 download gate (R5) | #393 |
| 15 | FastEmbed model fetch, `embedder/mod.rs:12-21` | remote (model hub) | W8.5 FastEmbed cache gate (R5) | #393 |
| 16 | `StepOllama.tsx:62,88,118` shell-open of external URLs (`plugin-shell open`) | user-action URL open, no vault text | disclosed user action; annotated per T4 m7 — owner may revisit | — |

#### W8.2 The no-egress battery

Add `src-tauri/tests/strict_no_egress.rs` (runs with
`--features test-utils`). Each test:

- builds a temp brain with `"privacy": {"mode": "strict", "chosen": true}`;
- binds a non-blocking `TcpListener` on `127.0.0.1:0` per remote
  target, and points the config at it;
- sets `CURATED_BRAIN_DIR` to the temp brain and unsets
  `CURATED_EMBED_STUB`;
- exercises one row of the survey table through its public entry
  point;
- asserts the typed refusal (or the documented "not available"
  outcome), and asserts zero accepted connections on every listener.

Required tests (one per gated row):

1. Row 1: `embed_batch` and `embed_one` with an External profile →
   `is_embed_privacy_refusal`; zero connections; the count file holds
   one line per call (proof the chokepoint was reached, E5).
2. Row 1 through a write path: `sweep_null_embeddings` on a seeded
   NULL entry → `privacy_gated`; zero connections.
3. Rows 3–4: `initialize_provider` with an External config →
   `PRIVACY_REFUSAL_MSG`; `generate_text_inner` with an installed
   External provider → `PRIVACY_REFUSAL_MSG`; zero connections.
4. Row 5: `apply_privacy_transition` to Strict evicts an External
   provider (a re-assertion; `provider_privacy_gates.rs:131` is the
   primary test).
5. Row 7: `classify_with` under Strict → the `NOT_AVAILABLE` error;
   zero connections.
6. Row 8: `cloud_bridge_permitted` under Strict → `false`.
7. Row 13: W8.4's gate → no connection attempt. Cases: the STARTUP
   spawn path (`lib.rs:4858-4867`) with a Strict brain → nothing
   spawns (B1); the PER-POLL check (B1′) → a worker that spawned
   before a flip (including in the standalone MCP binary) idles
   without touching rows; a live flip to Strict stops the desktop
   worker and leaves pending rows intact (AC8.5).
8. Row 14: `download_sidecar_engine` under Strict → the typed download
   refusal (W8.5); zero connections; the refusal fires even when the
   release URL is unconfigured (the gate precedes
   `llama_server_release_url`). `download_model_weights` → same. The
   commands take a concrete `AppHandle` (T4 m8), so the battery tests
   the extracted `AppHandle`-free helper (`_inner`) directly; the
   "called FIRST in each command" property is proven by construction —
   the command body's first statement is the helper call, asserted by
   a source-level check in the test.
9. Row 15: FastEmbed with a WARM cache under Strict → init and embed
   succeed fully offline; zero connections. FastEmbed with a COLD
   cache → the typed refusal fires BEFORE `TextEmbedding::try_new` is
   called (that call-order is the proof — the model hub host is not
   pointed at any listener, so a listener-based assertion proves
   nothing here); zero connections.
10. Row 13's MCP-binary path: the `curated_thoughts_mcp` binary
    started with a Strict brain + `DATABASE_URL` → serves its tools
    with the W5 refusals AND the outbox worker loop idles (no
    `wiki_outbox_events` pushed for the test window).

Row 2 is pinned by the W2 unit test (AC2.9), because
`probe_endpoint_for` is private. Row 6 is pinned by the existing
completer-gate tests. The battery's module comment names INTENT rule 11
and lists the known set: #393 plus #363 items 1–4.

#### W8.3 The tripwire

Add a test `networked_sites_are_audited` in the same file. It walks
`src-tauri/src/` and `tools/src/` from `CARGO_MANIFEST_DIR`, and lists
every `.rs` file that contains `reqwest::`, `connect_async`,
`PgPoolOptions`, `sqlx::`, `fastembed::`, `TextEmbedding::`,
`spawn_postgres_worker`, `Embedder::new`, `tokio_tungstenite`, or
`TcpStream` (T4 m7: symbol patterns catch indirect callers such as the
MCP binary's outbox spawn and the tools bins' embedder init that a
reqwest-only list misses; T3 cycle 2 n3 covered the fastembed/sqlx
swaps). It asserts the list equals a pinned list of the files
in the W8.1 table. A new networked file fails CI until a pull request
adds it to the table and to the pinned list. The pinned list today:

```
src-tauri/src/cloud_bridge/mod.rs
src-tauri/src/embedder/mod.rs
src-tauri/src/embedder/ollama.rs
src-tauri/src/inference/classifier.rs
src-tauri/src/inference/mod.rs
src-tauri/src/inference/sidecar.rs
src-tauri/src/librarian/synthesis.rs
src-tauri/src/outbox/postgres.rs
src-tauri/src/pipeline/watchdog/mod.rs
src-tauri/src/setup/ollama.rs
src-tauri/src/tool_dispatch.rs
```

`tool_dispatch.rs` matches only in a doc comment
(`tool_dispatch.rs:1226`, "`reqwest::blocking` client"); its network
access goes through `embed_query` → `embed_batch` (row 1). No file in
`tools/src/` matches. The implementer must re-run the grep at
implementation time and pin the real list. A comment-only match stays
in the list with a note.

#### W8.4 The outbox gate (R4 — unconditional)

1. **The gate lives in `spawn_postgres_worker` itself** — the single
   chokepoint ALL FOUR spawn paths share (B1, T3 cycle 2; B1′, T4
   gate):
   - the app-startup block (`lib.rs:4858-4867`), which spawns the
     worker DIRECTLY and never calls `spawn_outbox_worker_if_configured`;
   - `switch_vault` → `spawn_outbox_worker_if_configured`
     (`lib.rs:2532`, `:2554`);
   - the `start_outbox_worker` Tauri command (`lib.rs:5239-5302`),
     which also calls `spawn_postgres_worker` directly and is covered
     by the same gate;
   - **the standalone MCP binary** `tools/src/bin/curated_thoughts_mcp.rs:623-629`,
     which spawns with a DISCARDED handle (`let _ =`) — a separate
     long-lived process the desktop's `set_privacy_mode` stop can
     never reach.
   **Primary gate — per-poll raw-mode check INSIDE the worker loop
   (B1′ fix):** both the connect-retry loop (`outbox/postgres.rs:157-195`)
   and `OutboxWorker::run` check the raw mode each poll; under Strict
   the worker IDLES (sleeps) without touching rows or opening a
   connection. This is live in EVERY process that spawned a worker,
   including the MCP binary, and it closes the `start_outbox_worker`
   spawn/flip race (`lib.rs:5291-5295`: a spawn that read Connected
   before a flip now stops on its next poll).
   **Fast path — spawn gate (signature change):** `spawn_postgres_worker`
   returns a plain `OutboxWorkerHandle` today (`outbox/postgres.rs:130-133`)
   — it changes to return `Option<OutboxWorkerHandle>`. Under Strict it
   returns `None` WITHOUT spawning a task and WITHOUT emitting
   `outbox-worker-started` or `outbox-worker-stopped` (the gate
   precedes task spawn, so the task's own error path — which emits at
   `outbox/postgres.rs:235` — never runs; the started-event emitters
   `lib.rs:587` and `lib.rs:5299` are named so a gated spawn emits
   nothing). Caller updates: the startup block stores `None` in
   `OutboxWorkerState`; the `switch_vault` paths skip the store; the
   `start_outbox_worker` command returns a DEFINED gated result to the
   UI (a typed "outbox gated by privacy mode" response — not silent
   success). Survey row 13 names all FOUR sites.
2. Live stop-on-flip (R4, verbatim: "live when `set_privacy_mode` flips
   to Strict"): the mode-flip handler (`set_privacy_mode`) stops a
   running worker as part of the transition to Strict — this is a FAST
   PATH only; the per-poll check (item 1) is what makes the stop live
   in every process, including the MCP binary whose handle the desktop
   cannot reach. Pending outbox rows are left INTACT locally — never
   dropped, never marked failed; they are processed when the worker
   next runs in a non-Strict mode.
3. **A privacy stop must NOT emit `outbox-worker-stopped`, and the
   "configured" signal must stop keying on the worker handle (M1, T3
   cycle 2; T3 cycle 3, finding 1).** The frontend treats
   `outbox-worker-stopped` as "outbox disabled" and stops queuing
   (`wiki.ts:553-556`), which would silently strand every fact written
   during the Strict session. Two code facts shape the fix:
   - `outbox_is_configured` (`lib.rs:5321-5330`) returns true only
     while a live handle exists (`Some(handle) => !handle.is_finished()`);
     it NEVER reads `DATABASE_URL`. Under the gate as specced it would
     return false at startup and after a flip — the exact stranding M1
     forbids.
   - The existing stop paths emit `outbox-worker-stopped`
     unconditionally (`lib.rs:2564`, `:5315`).
   The spec therefore REQUIRES this semantic change (formula refined by
   T4 m5): `outbox_is_configured` returns **env_configured AND (mode ==
   Strict OR a live handle)** — where env_configured means the process
   env has a `DATABASE_URL` (read via `configured_database_url()`,
   `lib.rs:425-429` — environment, NOT vault config). Effects: under
   Strict with a configured URL it returns TRUE (writes keep queuing as
   pending rows; only the network worker is stopped — R4's "pending
   rows intact"); after a flip AWAY from Strict (no worker until next
   start) it STAYS true, so a webview reload cannot silently stop
   queuing; in Ephemeral/Connected a crashed/finished handle still
   returns false (the T3 cycle-4 concern — a dead worker never reports
   "configured"). This is the state R4 means by "keeping pending outbox
   rows intact".
   (In-PR refinement, T4/CodeRabbit round: a worker started via
   `start_outbox_worker` with an EXPLICIT `database_url` parameter while
   `DATABASE_URL` is unset is live yet this formula answers false,
   disabling frontend queuing for a supported configuration. Refined:
   under Strict `env_configured`; outside Strict a LIVE handle answers
   true (explicit-URL workers included) and a finished or missing handle
   answers false. Combined with the §11 non-goal (no live start on a
   flip away), leaving Strict sets queuing OFF until restart — the
   W8.4-item-3/AC8.6 conflict the predecessor flagged is resolved the
   §11 way; live-start remains an owner amendment if wanted. NOTE
   (CodeRabbit round 2): item 3's earlier prose ("STAYS true, so a
   webview reload cannot silently stop queuing") conflicts with §11 as
   written — under the refined formula, leaving Strict with a live
   worker sets queuing OFF until restart. That contradiction is an
   owner ruling, not a controller choice; flagged on the owner menu.)
4. **The live stop-on-flip does not reuse an emitting stop path (T3
   cycle 3, nit).** The flip's stop cancels the handle directly (take
   the guard, `handle.stop()`) WITHOUT the `outbox-worker-stopped`
   emit — it must not route through the `lib.rs:2564`/`:5315` paths.
5. CI sets `DATABASE_URL` for the test job (`.github/workflows/ci.yml:112`).
   NO existing test calls `spawn_postgres_worker` (repo grep, T4 m2);
   the gate tests (AC8.5/AC8.7) are new, and the implementer confirms
   no test reaches the startup spawn path with a Strict or unchosen
   brain.
6. A mode change to Ephemeral or Connected does not start the worker in
   this lane. The worker starts when the app next starts. (Live start
   on flip-away is out of scope; R4 rules only the live stop. T4 m5
   resolves the staleness question in item 3's formula; under that
   formula a Connected-mode worker CRASH still returns false — only the
   Strict-gated state reports configured without a live handle.)
7. `set_privacy_mode_inner` (`lib.rs:5387`) has no `OutboxWorkerState`
   parameter today; the live stop adds one, and the seam-test calls at
   `provider_privacy_gates.rs:450,472` update with it (W10.2 scope —
   this is more than the rename alone; it is IN scope per R4).

#### W8.5 The download gates (R5)

1. **Refusal contract (M5, T3 cycle 2).** The download refusal gets its
   own stable constant + predicate, same pattern as W3 (NOT invented at
   implementation time). Wording: `privacy-mode-strict: downloads are
   disabled` — switch out of Strict to download local runtime/model
   artifacts. The predicate is prefix-based (`starts_with`), same
   reason as W3 item 7: surfaces that append hints keep working.
2. **Gate placement (M5).** `download_sidecar_engine`
   (`inference/mod.rs:660`) and `download_model_weights`
   (`inference/mod.rs:690`) take a concrete `AppHandle`, and the
   sidecar path fails in `llama_server_release_url()` (`:663`,
   "not configured") BEFORE reaching `stream_download`
   (`inference/mod.rs:597`). So the gate is an `AppHandle`-free helper
   (raw-mode read per W2's helper shape) called FIRST in each command,
   before the URL check — under Strict it returns the typed download
   refusal before any request and before any config-missing error.
   Already-installed local binaries and weights keep running under
   Strict — the gate touches the FETCH path only, never the run path.
3. **FastEmbed (M4, T3 cycle 2; rewritten T4 M3).** There is no
   "configured FastEmbed model": `Embedder::new` hard-codes
   `AllMiniLML6V2` with default `InitOptions`
   (`embedder/mod.rs:260-263`), and the default cache directory follows
   the current working directory. Five sub-items:
   - **(e) Placement.** The gate lives in `Embedder::new` — that covers
     `get_or_init_local_embedder` (`lib.rs:4885`) AND the two tools
     bins that call it directly (`embed_bench_fixture.rs:91`,
     `embed_scifact.rs:210` — offline fixture generators; under Strict
     they refuse like everything else).
   - **(a) Legacy-cache migration.** Pinning the cache under the brain
     dir would make every existing user's cache cold on upgrade — and
     unchosen reads as Strict, so init would refuse on next launch. On
     init (ANY mode), before the warm/cold verdict: if the pinned cache
     lacks the model and a LEGACY cache directory (the old
     working-directory-relative `.fastembed_cache`) contains it, MOVE
     the legacy files into the pinned location (local filesystem
     operation, zero network), then re-evaluate.
   - **(d) Warm verdict = exact file set.** `try_new` needs several
     files (model + tokenizer + config). Probe and loader SHARE one
     required-file list constant; "warm" means every file in the list
     exists in the pinned cache — a partial cache is COLD. The
     implementer pins the exact list from the fastembed 4 source at
     implementation time (RESEARCH item, see §7). Alternative if the
     file set is awkward: load from local bytes through fastembed's
     user-defined-model path so no fetch path exists at all.
   - **(b) First-run wizard.** Step order is Privacy → Fastembed →
     Model (`SetupWizard.tsx:26-28`). Under Strict with a cold cache:
     StepFastembed shows the typed refusal with the switch-out-of-Strict
     instruction; StepModel's `downloadSidecarEngine`/`downloadModelWeights`
     buttons show the download refusal. The wizard stays NAVIGABLE —
     refusals are shown inline, they do not dead-end the wizard, and
     the user can complete setup and flip the mode later.
     `SetupWizard.tsx`, `StepFastembed.tsx`, `StepModel.tsx` join §8.
   - **(c) Status + fact-write behavior.** `EmbeddingGateStatus`
     (W6.1) gains a `fastembed_gated` field — "Local profile, Strict,
     cache cold" — because the existing `gated` field only means
     "External profile refused", and a Local user with a cold cache
     would otherwise see NO warning. When `llmProvider.embed` rejects,
     FACT WRITES STILL COMPLETE: the entry lands with
     `embedding_blob` NULL (evidence rows 3–4) and the null sweep
     backfills it on recovery; wisdom match loses its embedding leg
     and follows the existing two-stage floors. The W6 warnings name
     this state.
   Under Strict: model present in the pinned cache → init proceeds
   fully offline (zero egress); cache missing (after migration) → the
   typed refusal fires BEFORE `TextEmbedding::try_new` is called (that
   call order is the proof — AC8.4) — no implicit first-use CDN fetch
   under Strict. Init runs on every desktop launch (`lib.rs:4883-4895`)
   and backs `embed_text` (`wiki.ts:377`); a cold-cache refusal
   surfaces through the existing `embed-init-error` emit and the W5/G2
   degraded surfaces, and the W6 warnings name it.
4. Ollama model pulls (`setup/ollama.rs:146-150`) stay out of scope —
   loopback IPC to the user's external local daemon (R5, verbatim).

**Acceptance criteria (W8).**

- AC8.1: Every gated row in W8.1 has a test that asserts zero
  connections under Strict.
- AC8.2: The tripwire passes on the branch head and fails when a test
  file adds a `reqwest::` line to a new source file (verified by hand
  once, recorded in the PR body).
- AC8.3: The PR body carries the W8.1 table and the owner's Q1/Q2
  answers (R4/R5).
- AC8.4: The download-refusal tests (W8.2 items 8–9) assert zero
  connections AND, for FastEmbed cold-cache, that the refusal precedes
  `TextEmbedding::try_new`; the warm-cache test additionally asserts a
  successful offline init under Strict.
- AC8.5: The live stop-on-flip test (in
  `src-tauri/tests/provider_privacy_gates.rs`): a running worker stops
  when `set_privacy_mode` flips to Strict, and its pending rows survive
  the flip unchanged.
- AC8.6: A fact written while Strict is active (worker gated) still
  becomes a pending outbox row — `outbox_is_configured` returns true
  under Strict with a process-env `DATABASE_URL` (W8.4 item 3
  formula). After a flip away from Strict it remains true until the
  worker starts again (T4 m5). In Ephemeral/Connected a finished
  handle returns false.
- AC8.7: `spawn_postgres_worker` under Strict returns `None` without
  spawning and without emitting `outbox-worker-stopped`; under
  non-Strict it returns `Some(handle)` exactly as today; the
  `start_outbox_worker` gated response is a typed value asserted by a
  test (W8.4 item 1).

### W9 — ROADMAP updates

Step 2 does NOT complete with this pull request. #396 and #327 item 2
are still open (`docs/ROADMAP.md:131-140`). So no step done mark is
written. In the cleanup commit of this pull request:

1. Under Step 2, add a dated per-issue line, as the "How status works"
   rules allow (`docs/ROADMAP.md:40-50`):
   `#393 — Done — merged YYYY-MM-DD, PR #N, spec specs/2026-12-03-strict-embed-gate/spec.md`.
   Use the expected merge day (Eastern). Correct it in the next pull
   request if the day turns out wrong.
2. In the Step 2 gate paragraph (`docs/ROADMAP.md:121-131`), replace
   the forward-looking clauses about #393 and the flip with past-tense
   facts: the embedding cut shipped; the Strict-card copy flipped in
   PR #N; the no-egress check is `src-tauri/tests/strict_no_egress.rs`.
   Keep the #396 and #327 clauses as they are.
3. Under ruling 4 (D5, `docs/ROADMAP.md:292-295`), append one dated
   sentence: "Flipped in PR #N (merged YYYY-MM-DD), the last
   Strict-mode networking cut, with the no-egress check
   `src-tauri/tests/strict_no_egress.rs`." Do not change the ruling's
   own text.
4. In the same cleanup commit, delete `plan.md` and `LEDGER.md` and set
   this spec's status line to `Implemented` (AGENTS.md lifecycle).

**Acceptance criteria (W9).** AC9.1: the three ROADMAP edits and the
status line land in the cleanup commit of this pull request, not in a
separate pull request.

### W11 — Generation Sidecar `OLLAMA_BASE_URL` host-aware check (R6.1)

**The residual this closes.** PR #434's generation gate exempts the
Sidecar arm as loopback (`synthesis.rs:336-339`), but its base URL
comes from `OLLAMA_BASE_URL` (`synthesis.rs:325`) — configurable to a
LAN/remote host, which would bypass the external-generation cut under
Strict.

1. In `build_llm_completer_with_cause` (`synthesis.rs:306-371`), the
   Sidecar arm gains the same host-aware check as W2's Local arm
   (same loopback definition: `localhost`, `127.0.0.0/8`, `::1`;
   string rules, no DNS lookups; undecidable → refuse). Under Strict,
   a non-loopback `OLLAMA_BASE_URL` returns `CompleterOutcome::
   PrivacyBlocked` — the same typed refusal the External arm uses, so
   no new message surface is needed (the generation refusal text
   already covers it).
2. The check reads the raw configured mode, aligned with the NOTE
   (`synthesis.rs:341-352`) — add this arm to that NOTE's list.
3. Unset/loopback `OLLAMA_BASE_URL` → unchanged Sidecar behavior in
   every mode.
4. AC11.1: Strict + non-loopback `OLLAMA_BASE_URL` → generation is
   privacy-blocked (the Sidecar base never receives a request; assert
   via the test-utils seam used by `provider_privacy_gates.rs`).
   AC11.2: Strict + loopback/unset → Sidecar generation works exactly
   as PR #434 shipped. AC11.3: Ephemeral/Connected + remote URL →
   unchanged (out of Strict's scope, R3).

### W10 — Companion items from #434

These items are small. They do not change any privacy decision. Every
existing `provider_privacy_gates` test must pass with only the W10.2
rename applied.

#### W10.1 `apply_privacy_transition` releases the mutex across I/O

Today the function holds `state.0` (a `std::sync::Mutex`) across
`BrainConfig::load_lenient` and `initialize_provider_inner`
(`inference/mod.rs:89-132`). The rebuild reads `config.json` and the
keyring (comment at lines 114-122). `generate_text_inner` waits on the
same mutex (`inference/mod.rs:240-247`). The call site runs on the
async runtime (`lib.rs:5403-5407`).

Change the function to three phases:

1. Lock. If the mode refuses External: evict an External provider and
   return, as today (no I/O). If the state is not `Unconfigured`:
   return `Untouched`. Unlock.
2. Without the lock: `load_lenient`, the provider-kind check, and
   `initialize_provider_inner`.
3. Lock again. If the state is still `Unconfigured`, install the built
   provider and return `Rebuilt`. Otherwise drop the built provider and
   return `Untouched` (another writer won the window).

The outcomes and the "never touch a Sidecar" rule do not change. Do
not change the async call site in this lane.

#### W10.2 Rename `RebuiltProvider`

Rename `RebuiltProvider` (`inference/mod.rs:38`) to
`PrivacyTransitionOutcome`. The variants keep their names. Update the
doc reference at line 37, the call site at `lib.rs:5408`, and the
imports and matches in `src-tauri/tests/provider_privacy_gates.rs`
(line 89 and lines 148-268).

#### W10.3 Test-helper dedupe

1. `allow_external_generation` exists twice:
   `src-tauri/tests/provider_rollback.rs:11` and
   `src-tauri/tests/panel_api_key.rs:22`. Move it to
   `src-tauri/tests/helpers/mod.rs` and use `mod helpers;` in both
   files (the existing pattern, e.g.
   `src-tauri/tests/areas_write_path.rs:15`).
2. `src-tauri/tests/provider_privacy_gates.rs:92` defines a local
   `brain_paths_for`. Replace it with the library function
   `tauri_app_lib::retrieval::brain_paths_for` (`retrieval/mod.rs:127`).
3. Move `strict_brain` (`provider_privacy_gates.rs:11`) to the same
   helpers module, and add a `write_privacy_mode(dir, mode)` helper.
   The new `strict_no_egress.rs` battery uses both.

#### W10.4 `lib.rs` public-surface gating

`set_privacy_mode_inner` (`lib.rs:5387`) and `SetPrivacyModeResult`
(`lib.rs:5378`) are `pub` only for the seam test. Make them
`pub(crate)`, and re-export them under `#[cfg(feature = "test-utils")]`
with the pattern at `lib.rs:69-76`. (In-PR adaptation note, T4 m7: that
exact pattern does not compile — `pub use` cannot re-export a
`pub(crate)` item, E0364/E0365 — so the items stay `pub` per the
existing `PipelineJob` pattern at `lib.rs:69-76`, with the crate-root
re-exports gated under `test-utils` where the item is not otherwise
publicly reachable. Recorded here because the adaptation is load-bearing.)
Apply the same ADAPTATION in
`inference/mod.rs` to `apply_privacy_transition`,
`PrivacyTransitionOutcome`, and `generate_text_inner` (CodeRabbit round
2 alignment: the `pub(crate)` + re-export instruction in this sentence
does not compile for the same E0364/E0365 reason; the items remain
`pub` with gated crate-root re-exports). The CI `Clippy (tools)` step
lints the library without `test-utils`. The T4 m3 scope addition:
`OutboxWorkerState` (`lib.rs:330`, private) and a test-only dummy
outbox handle (today `#[cfg(test)]` at `outbox/postgres.rs:69`) get
`test-utils` re-exports so AC8.5/AC8.7 are buildable from the
integration tests.
(`.github/workflows/ci.yml:105-109`), so every item must keep a
production use or it fails as dead code. All five items have a
production caller today.

**Acceptance criteria (W10).**

- AC10.1: The 15 (16 with the seam test) `provider_privacy_gates`
  tests pass after the rename, with no other edit to their assertions.
- AC10.2: A new unit test drives phase 3 directly: with a `Sidecar`
  installed between phase 2 and phase 3, the install declines and
  returns `Untouched`. The implementer extracts phase 3 as a private
  fn to make this test possible.
- AC10.3: `cargo clippy --manifest-path tools/Cargo.toml --all-targets
  -- -D warnings` is clean (no dead-code finding from W10.4).
- AC10.4: `grep -rn "RebuiltProvider" src-tauri/ tools/` returns no
  match outside the spec folder.

## 7. Test fallout survey

Method: repo-wide grep of `src-tauri/src/`, `src-tauri/tests/`,
`tools/tests/`, and `src/` for every test that can reach the External
arm without the stub. The search terms were `EmbedProfile::External`,
`"type": "external"`, `ExternalEmbedProfile`,
`("CURATED_EMBED_STUB", None`, `("CURATED_EMBED_STUB", "")`, and
`env_remove("CURATED_EMBED_STUB")`. Child-process tests count: a `ct`
child reaches `embed_batch` with no matching symbol in the test file.

**Tests that break and must change in this pull request:**

| Test | Why it breaks | Required change |
|------|---------------|-----------------|
| `embedder/mod.rs:297` `external_profile_requires_api_key` | External arm, stub unset, no `CURATED_BRAIN_DIR`: the W2 read hits the test-build live-brain guard (`retrieval/mod.rs:84-118`) and panics | set `CURATED_BRAIN_DIR` to a temp brain with Connected mode, so the test still pins the missing-key error |
| `tools/tests/cli_reindex_repair.rs:331` `embed_error_skip_line_never_prints_secret_material` | its config (lines 335-347) has an External profile and no `privacy` block, so the child now reads Strict and prints the gated skip line, not `skip (embed error` | add `"privacy": {"mode": "connected", "chosen": true}` to the config, so it still pins the failure path; AC4.7 adds the Strict sibling |

**Tests checked and unaffected:**

| Test | Why it is safe |
|------|----------------|
| `embedder/mod.rs:281` `embed_cloud_errors` | Cloud arm; no privacy read (DD2) |
| `embedder/mod.rs:336` `external_embed_strips_v1_suffix` | calls the private `ExternalEmbedProfile::embed` in the same module; no gate in that path |
| `embed_sweep.rs:575` `a_failing_provider_leaves_rows_null_and_reports_them` | Cloud profile; `failed` still counts (only a refusal sets `privacy_gated`) |
| `db/commit.rs:7983` `fact_add_commits_with_null_embedding_when_the_provider_fails` | Cloud profile (lines 8012-8024) |
| `pipeline/mod.rs:2611`, `:2649` failure tests | stub `constant8_short`; the stub runs before the gate |
| `tools/tests/cli_wisdom_two_stage.rs:258`, `:359` | default Local profile (DD1) |
| `tools/tests/ct_status.rs:79, 147, 190, 216` | default Local profile |
| `src-tauri/tests/cli_doctor.rs:155, 255` (External + `"privacy": {}`) | assertions use `contains` and exit 0; the new warning adds lines only; AC6.4 extends 255 |
| `tools/tests/calibrate_two_stage_harness.rs:1011` | builds an External profile for `gate_model_key` only; no embed |
| `wisdom_match.rs:3222, 3291, 3336` | External profile for key derivation only |
| every test with `CURATED_EMBED_STUB=constant8` | the stub runs before the gate (W2 item 1) |
| `src/__tests__/useMemoryRead.test.ts`, `LibraryMode.test.tsx` | the new `privacyBlocked` field is additive |
| `src/__tests__/SettingsScreen.test.tsx` | renders `EmbeddingPanel`; the invoke mock returns `null` for unknown commands (`src/test-setup.ts:189`); the panel must treat `null` as "not gated" |

Add a `get_embedding_privacy_status` case to `src/test-setup.ts` that
returns `{ profile_kind: "local", gated: false, unembedded_chunks: 0,
unembedded_entries: 0 }`.

**Repo-wide fallout note.** Any developer or CI run that uses a real
External profile with no `privacy` block now reads Strict and is
refused. This is the fail-closed design, not a regression. The PR body
must say so.

**Upgrade impact (for the owner).** A user who never chose a privacy
mode and runs an External embed profile reads Strict
(`privacy/mod.rs:42-44`). After upgrade, that user's embeddings stop.
Two cases differ:

- A desktop user with a pairing token: `resolve_privacy_state` writes
  Connected on first resolve (`privacy/mod.rs:122-133`), so the gate
  then allows.
- A CLI-only user with no `privacy` block stays Strict until a mode is
  chosen.

The doctor warning (W6.3) and the Settings warning (W6.2) make this
state visible. The generation gate (PR #434) already behaves the same
way for External generation.

## 8. Files touched

- `src-tauri/src/privacy/enforce.rs`, `privacy/mod.rs` — W1.
- `src-tauri/src/embedder/mod.rs` — W2, W3, W6.1, W8.5.
- `src-tauri/src/pipeline/watchdog/mod.rs` — W2 item 6.
- `src-tauri/src/pipeline/mod.rs` — W4.1–W4.3.
- `src-tauri/src/db/commit.rs`, `db/wisdom.rs` — W4.5 (log text only).
- `src-tauri/src/embed_sweep.rs` — W4.6, W6.1.
- `src-tauri/src/lib.rs` — W4.6, W5.1, W6.2, W8.4, W10.2,
  W10.4.
- `src-tauri/src/retrieval/mod.rs` — W3 item 5.
- `src-tauri/src/tool_dispatch.rs` — W5.1.
- `src-tauri/src/wisdom_match.rs` — W5.4 (one constant).
- `src-tauri/src/doctor/mod.rs` — W6.3.
- `src-tauri/src/librarian/synthesis.rs` — W2 item 2 (the NOTE's list of
  aligned gates; comment only).
- `src-tauri/src/inference/mod.rs` — W8.5, W10.1, W10.2, W10.4.
- `tools/src/queries.rs` — W5.1, W5.3, W5.4.
- `tools/src/reindex.rs` — W4.4.
- `tools/src/bin/curated_thoughts_mcp.rs` — W5 (T4 M4: `:204` mixed
  treatment + `:331` hint routing), W8.4 (outbox spawn site).
- `src/components/setup/SetupWizard.tsx`, `setup/StepFastembed.tsx`,
  `setup/StepModel.tsx` — W8.5 item 3(b) wizard refusals (T4 M3b).
- `src/lib/tauri.ts`, `src/hooks/useMemoryRead.ts`,
  `src/components/modes/LibraryMode.tsx`,
  `src/components/settings/EmbeddingPanel.tsx`,
  `src/components/privacy/PrivacyModeCards.tsx`, `src/test-setup.ts` —
  W3, W5.2, W6.2, W7.
- Tests: `src-tauri/tests/strict_no_egress.rs` (new),
  `src-tauri/tests/helpers/mod.rs`, `provider_privacy_gates.rs`,
  `provider_rollback.rs`, `panel_api_key.rs`, `cli_doctor.rs`;
  `tools/tests/cli_strict_embed.rs` (new), `cli_reindex_repair.rs`,
  `cli_wisdom_two_stage.rs`; `src/__tests__/PrivacyModeCards.test.tsx`
  (new), `EmbeddingPanel.test.tsx` (new), `useMemoryRead.test.ts`,
  `LibraryMode.test.tsx`; in-module unit tests listed per work item.
- `docs/ROADMAP.md` — W9 (cleanup commit).
- No schema file. No migration (§11).

## 9. Gate recipes

The implementation lane runs these. The spec does not run them.

1. Before any cargo command, export
   `CARGO_TARGET_DIR=<absolute repo root>/.cargo-shared-target`, and
   confirm at least 30G free on that filesystem (AGENTS.md).
2. Re-baseline the lib test count on `196b8845` when the lane starts. Do not
   inherit the predecessor's `2133/0/2`.
3. Clippy, from `src-tauri/`:
   `cargo clippy --all-targets --features test-utils -- -D warnings`.
4. Clippy for the tools crate (lints the library WITHOUT `test-utils`):
   `cargo clippy --manifest-path tools/Cargo.toml --all-targets -- -D warnings`.
5. Library and integration tests, serial, full features (the CI shape,
   `.github/workflows/ci.yml:112, 189`):
   `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1`.
6. Batteries that gain cases: `provider_privacy_gates` (rename only),
   `cli_doctor`, and the new `strict_no_egress`. Run each by name with
   `--test <name> --features test-utils` before the full run.
7. Tools tests: `cargo test --manifest-path tools/Cargo.toml -- --test-threads=1`
   (covers `cli_reindex_repair`, `cli_wisdom_two_stage`, and the new
   `cli_strict_embed`).
8. Frontend: `npx vitest run` (suites under `src/__tests__/` and
   `src/components/settings/__tests__/`).
9. Post-session: `du -sh .cargo-shared-target` and a sweep for stray
   `target/` directories (AGENTS.md).

## 10. Rejected alternatives

- **Gate at every call site instead of the chokepoint.** Rejected. Fifteen
  caller rows exist (§2.4), across two crates. One gate in
  `embed_batch` covers all of them, and the no-egress audit needs one
  place to point at.
- **Read the mode through `resolve_privacy_state`.** Rejected. It can
  read the keyring and write `config.json`, and it can auto-upgrade to
  Connected. The synthesis NOTE requires the raw read.
- **An environment variable that forces the mode in tests.** Rejected.
  It would be a production bypass. Tests write a temp `config.json`.
- **Put the gate before the stub.** Rejected. The stub never networks,
  and many tests run under the default Strict brain with the stub on.
- **Move `count_embed_call` after the gate.** Rejected. The embed-skip
  tests count stub calls, and a refused attempt is evidence that the
  chokepoint was reached (E5).
- **A new `documents.status` value for gated docs.** Rejected. The
  status column has a CHECK constraint (`db/schema.rs:323`), so the
  value needs a migration. A NULL `embed_key` plus the missing
  `embeddings` rows already mark the doc for every recovery path.
- **Keep the gated doc's prior state, like a failure.** Rejected. The
  issue requires ingest to complete with embeddings gated. Keeping the
  prior state would leave edited documents stale and invisible to
  chunk adjacency.
- **Return `[]` with a flag from pure-semantic surfaces.** Rejected. A
  consumer that reads only the results sees an empty brain, which is
  the G2 illusion.
- **Build FTS or a keyword index.** Rejected by owner ruling R1.
- **Gate Ephemeral too.** Rejected by R3.

## 11. Non-goals

- No FTS and no keyword index (R1). The fallback is the existing
  non-embedding paths only (E1).
- No Ephemeral gating (R3).
- No KIND-ONLY exemption for the Local arm: the host-aware gate (DD1
  amended) applies; a loopback host is exempt, a non-loopback host is
  gated under Strict (T4 M1).
- No behavior change for the Cloud arm (DD2).
- No change to the startup generation-refusal semantics
  (`PRIVACY_REFUSAL_MSG`, `is_privacy_refusal`, the startup suppression
  at `lib.rs:5000-5001`; predecessor spec §T2 rev 3).
- No schema migration. NULL `embedding_blob` and a missing
  `embeddings` row already mean "no embedding". Live pin per
  GROUND-TRUTHS §1: `grep -n "MIGRATION_V" src-tauri/src/db/schema.rs
  src-tauri/src/db/connection.rs | tail` was not needed, because no
  work item adds a column, a table, or a CHECK value.
- No new credential or config schema. The warnings read existing
  fields.
- No automatic document re-embed on a mode change (DD5).
- No live START of the outbox worker on a flip away from Strict — the
  worker starts when the app next starts (R4 rules only the live stop;
  W8.4 item 2 is the live stop, which IS in scope).
- No change to the provider-health badges. The predecessor's known
  limitation (on-disk config shows as "configured") stays.

## 12. Bindings carried from the owner

- Every pull request merge is HELD for Kurt.
- The Strict-card copy flip (W7) lands in the same pull request as the
  embedding cut and the no-egress check (R2). Q1 and Q2 are ANSWERED
  (R4/R5, 2026-12-03); W7 is unblocked.
- The delegated decisions DD1–DD5 stand unless the owner vetoes them
  at the spec gate.
- Reviews run the current ladder (T1.5 Haiku/Sonnet → Opus T3 → Fable
  T4).
- Announce spend caps before every delegating step.
- `#393` closes with this pull request. The PR body states that the FTS
  premise was replaced by owner ruling R1, and lists the W8.1 table.
