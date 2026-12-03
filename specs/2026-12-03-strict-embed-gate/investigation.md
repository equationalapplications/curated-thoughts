# #393 lane — investigation dossier: Strict privacy gate governs outbound embedding calls

Lane: CT #393 (spec-first) · kanban card `t_511abc4d` · branch `lane/393-strict-embed`
Authoring date: 2026-12-03 · base: origin/main `196b8845` (PR #434 merge commit)
Controller: Tessera session (thread 1576700037201666129) · this doc is the full context bundle for the Opus spec-authoring run.

---

## 1. The issue (verbatim structure)

Issue #393 (OPEN, `equationalapplications/curated-thoughts`): **"Strict privacy gate should govern outbound embedding calls (spec-first): FTS-only fallback + settings/ct_doctor warning"** — spec-first follow-up split out of #355 (owner ruling 2026-11-26). The UI-copy honesty fix landed separately via #355/#394; THIS issue is the behavior change. Read the issue live with `gh issue view 393` before writing; its three required design surfaces are:

1. Gating external embedding calls under Strict (privacy mode Strict + external/cloud embedder → embedding calls cut).
2. Clean fallback — no broken ingest loops: ingestion still COMPLETES with embeddings gated; nothing wedges or retry-loops; the degraded state is visible, not silent. (Owner amended 2026-12-03: the fallback is the EXISTING non-embedding retrieval paths — NOT FTS; see §3 ruling.)
3. Settings + `ct_doctor` warning when a cloud embedder is configured while Strict is active.

Disposition: covers the embedder item from #363 (closed 2026-12-03 by PR #434); related #355 (closed), INTENT rule 11.

## 2. OWNER RULING — 2026-12-03 (Kurt VanDusen, verbatim, Discord msg 1578027264103157953)

> 1 — cut External embedding calls under Strict, degrade to existing non-embedding paths with clear warnings in Settings and `ct doctor`, and do **not** build FTS in this lane (file FTS fallback separately if still wanted later).
>
> Pin three guardrails for the Opus spec-authoring pass on #393 so we avoid an extra revision cycle:
> 1. **Null-embedding recovery after ingest completes:** When ingest/deposit completes without embeddings because Strict blocked an External embedder, ensure the stored chunks/entries keep a state that the existing null-embedding backfill sweep picks up cleanly if the user later switches to a local embedder or back to `Connected` (no permanent dead-watermark orphan).
> 2. **No silent empty-brain illusion at query time:** Verify what search / `wisdom match` returns when query-time External embedding is blocked under Strict — surface an explicit degraded/privacy-blocked indicator (in addition to Settings + `ct doctor`) rather than looking identical to a genuine 0-result semantic match.
> 3. **D5 Strict-card flip coordination:** Verify on `origin/main` whether PR #434 (`#363` items 1–4) has already merged; per D5, include the Strict card copy flip + full no-egress verification in #393 once #434 is on `main` (never before all Step 2 networking cuts are closed).
>
> Proceed with the #393 spec pass under your announced spend caps.

"Proceed" = standing go for the spec pass. Option 1 selected from the controller menu (degrade to existing non-embedding retrieval; no FTS in this lane).

## 3. Ruling consequences pinned by the controller

- **FTS is OUT OF SCOPE.** Investigation found CT has NO full-text search anywhere (repo-wide grep: no FTS, no keyword index; retrieval = `search::semantic_search` (embeddings) + `search::related_chunks` (chunk adjacency)). The issue's "search degrades to FTS" premise is corrected by the owner's option-1 ruling: degrade to existing non-embedding paths; FTS may be filed separately later — do NOT design it.
- **Scope of the cut:** External embedder profiles under Strict. Local (Ollama) embeds are loopback traffic — RECOMMENDATION (unruled, author decides with this rationale): exempt Local, mirroring the generation gate's Sidecar-loopback exemption (`librarian/synthesis.rs` External-branch comment: "the External branch is the only networked arm here (Sidecar is loopback)"). Cloud profile currently hard-errors "cloud embed not implemented" (`embedder/mod.rs:242`) — author decides whether it keeps that error or joins the privacy refusal path.
- **Ephemeral mode:** issue scope is Strict-only gating; do not extend to Ephemeral.

## 4. Guardrail premise verification (controller, live on `196b8845`)

### G1 — null-embedding recovery: machinery EXISTS, keying verified

`src-tauri/src/embed_sweep.rs:1-20` — the sweep is "the single mechanism behind … Part B's retry path (a write-time embed that failed leaves NULL, and this picks it up)". It SELECTs live entries with `embedding_blob IS NULL` (`pending_null_batch`, line 52) and fills them; failed batches "stay NULL for the next run". **Consequence for the spec:** the Strict-gated embed path must leave `embedding_blob NULL` (identical to a failed embed) and stamp NO watermark/status that would exclude rows from the sweep. A gated embed must never write a vector, a marker column, or a status the sweep filters on. Verify the deposit/commit write path (`db/commit.rs`, write-time parity vs `embed_text_for_entry`) tolerates NULL blobs under gating today — if it does for embed failures, gating rides the same shape.

Document ingest is a different surface: `src-tauri/src/pipeline/mod.rs:2611` test `embed_failure_leaves_prior_state_entirely_for_existing_doc` — an embed failure today keeps the doc's PRIOR index state (stale, not completed-without-embeddings). The issue requires ingestion to COMPLETE with embeddings gated (chunks/index/extract flow; search degrades). The spec must define gated-ingest semantics: chunks/extract/index rows written, embeddings left NULL/absent, a VISIBLE degraded doc state (not silent stale), and sweep/re-embed recovery on profile change — and reconcile that with the existing "leave prior state entirely on embed FAILURE" test (gating is not failure; decide whether the test's semantics split into failure vs gated-refusal paths). No retry-loop: a gated embed is deterministic, not transient — the pipeline must not treat it as retryable.

### G2 — query-time: no silent empty-brain illusion

Verified query-time embed call sites (ALL must surface the privacy refusal as a DISTINCT, typed outcome — never as a plain `[]` result or a generic network error):

- `src-tauri/src/lib.rs:3682` `search_vault` Tauri command → `retrieval::semantic_search_chunks` → `embed_one` (`retrieval/mod.rs:174`).
- `src-tauri/src/tool_dispatch.rs:1227` `embed_query` (spawn_blocking over `embedder::embed_one`) → used by `dispatch_vault_semantic_search` (call site 1336) and the wiki_search/wiki_context query path (§ comment at 3278; call site 1369; scheme-aware query text path 1397).
- `src-tauri/src/wisdom_match.rs:3965` area: the PUB pre-embed precheck (`two_stage_pre_embed_check`) runs BEFORE any `embed_one` and branches on projected cells + coverage probe — the refusal must compose with this precheck, not bypass it.
- `src-tauri/src/db/proposals_review.rs:385` `embed_review_inputs` — verify whether it can be reached under Strict and gate/flag it too.

Current behavior when the embed call fails: the error string propagates (`search_vault` maps `Err` → string). A privacy refusal should be typed and message-stable. Precedent to REUSE: PR #434 introduced `PRIVACY_REFUSAL_MSG` const + `is_privacy_refusal()` + startup emit suppression for generation refusals (see the predecessor spec §T2 rev-3 and `src-tauri/src` grep for `PRIVACY_REFUSAL_MSG`). The embedding refusal should follow the same pattern (stable constant, predicate, distinct UI/CLI surface), with the exact wording authored in the spec.

### G3 — D5 coordination: PR #434 IS on main — the flip is IN this lane

Verified live: PR #434 merged 2026-12-03T04:21Z, merge commit `196b8845` = origin/main HEAD; issue #363 CLOSED 2026-12-03T04:21Z. ROADMAP `docs/ROADMAP.md:121` + ruling D5 (`docs/ROADMAP.md:294`):

> "**#393 / Strict card copy (D5, amended 2026-12-01).** The card copy flips atomically with the pull request that closes the LAST remaining Strict-mode networking path (#393 plus #363 items 1–4) — one pull request or several small ones; it never flips before the last cut."
> ROADMAP Step 2 gate (`docs/ROADMAP.md:124-130`): "The flip pull request must carry a no-egress check — a test or audit showing nothing networks under Strict — keyed to INTENT rule 11's 'cuts all networking', with #393 plus #363 items 1–4 as the known set."

So THIS PR carries: (a) the embedder cut, (b) the Strict-card copy flip in `src/components/privacy/PrivacyModeCards.tsx` (current strict summary at lines 8-12 says "Cloud embeddings are not covered yet: if a cloud embedding endpoint is set, vault text can be sent to it." — that sentence must flip to reflect that Strict now cuts cloud embeddings), (c) the no-egress check (see §7), (d) the ROADMAP done-mark (Step 2 gate text + D5 row updated to reflect the last cut closed). INTENT.md:220 is the keyed sentence: "Strict privacy mode cuts all networking."

## 5. Verified enforcement surface (the gate's home)

- `src-tauri/src/privacy/enforce.rs:3-9`: `allows_cloud_bridge` (Connected only), `allows_external_generation` (Ephemeral|Connected). **No `allows_external_embedding` exists** — the spec adds it there, with the same table-driven test block style (tests at lines 15-32).
- `src-tauri/src/privacy/mod.rs`: `PrivacyMode` (Strict|Ephemeral|Connected), `PrivacyConfig` (mode: Option, chosen, disclosure acks), `PrivacyState`, `effective_mode` (line 35: `cfg.mode.unwrap_or(PrivacyMode::Strict)` — UNCHOSEN DEFAULTS TO STRICT, fail-closed), `read_privacy_config`/`write_privacy_config` (read via `resolve_brain_paths` + `BrainConfig::load_lenient`).
- **Raw-config fail-closed alignment (load-bearing precedent):** `librarian/synthesis.rs:344-352` NOTE — the generation gate reads the RAW configured mode deliberately, because `resolve_privacy_state` can auto-upgrade an unchosen config to Connected, and "other gates (`inference/mod.rs`, `classifier`) resolve the same raw-config way; keep them aligned." The embedding gate MUST follow the same raw-config discipline (do not route through `resolve_privacy_state`).
- Chokepoint: `src-tauri/src/embedder/mod.rs:217` `embed_batch(profile, texts)` — single dispatch: Local → OllamaEmbedder (loopback), Cloud → Err("cloud embed not implemented") (line 242), External → `profile.embed(texts)`. `embed_one` (line 247) wraps `embed_batch`. Gate placement decision for the author: a mode check inside `embed_batch` requires resolving brain paths there (embed_batch is called from the desktop app, the ct CLI child processes, and tests via `CURATED_EMBED_STUB` env stub, lines 201-217 + `count_embed_call`); check how the stub/count env plumbing interacts with a config read (tests must still run; a Strict-gate config read in `embed_batch` must be overridable/fakeable in tests the same way). Alternative placements (call-site gating before every `embed_one`/`embed_batch` entry) are acceptable ONLY if the author can show every networked entry is covered — the chokepoint is strongly preferred for auditability (it IS the no-egress story).
- Stub/first: `CURATED_EMBED_STUB=constant8` short-circuits before any network (lines 219-240) — the privacy gate should sit relative to the stub deliberately (stub stays available for tests even under Strict; stub is not networking). `CURATED_EMBED_COUNT_FILE` counting (line 202) is a cross-process counting hook usable by the no-egress audit test.

## 6. Warning surfaces to extend

- `ct doctor`: `src-tauri/src/doctor/mod.rs` `run_doctor_to` (line 27) — structured report with exit codes 0-3 and "never echoes credential material". The spec adds a Strict+cloud/external-embedder warning line (degraded state: semantic search unavailable / stale, what to change) without breaking existing exit-code semantics.
- Settings UI: cloud-embedder-under-Strict warning + degraded indicator. Existing surfaces: `src/components/privacy/PrivacyModeCards.tsx` (mode cards), `src/components/shell/StatusBar.tsx` and `src/components/settings/GenerationPanel.tsx` carry strict/privacy state in tests (`src/__tests__/StatusBar.test.tsx`, `PrivacyPanel.test.tsx`, `GenerationPanel.test.tsx`). Frontend tests use vitest — follow existing patterns in those test files.
- G2 degraded indicator at query time (typed refusal → distinct UI presentation).

## 7. The no-egress check (D5, BINDING)

"A test or audit showing nothing networks under Strict — keyed to INTENT rule 11's 'cuts all networking', with #393 plus #363 items 1–4 as the known set." Known set after this PR: generation (inference/mod.rs, classifier.rs, synthesis.rs completer), cloud bridge (allows_cloud_bridge, pairing), embeddings (this PR). The author designs the concrete form (recommendation: an integration test that sets Strict + an External profile and asserts the embed-count file stays empty AND the typed refusal surfaces — plus a survey/audit section in the spec enumerating every networked call site and its gate). Test-utils seams from the #434 lane exist (`provider_privacy_gates` integration battery, 15 tests; `tests/` with `--features test-utils,mcp-server`; CI runs integration tests WITH those features — `ci.yml:112,189`).

## 8. Deferred #434 items riding this lane (last-cut territory, from the #434 closeout record)

1. `apply_privacy_transition` mutex-across-I/O (Fable m2 / T3 n1): `src-tauri/src/inference/mod.rs:84-131` — the rebuild holds/releases state across a blocking I/O window; spec the mutex discipline (compare `lib.rs:5403` call site).
2. `RebuiltProvider` rename (m9c): same file, enum at line 38.
3. Test-helper dedupe (n4/m9-adjacent): helpers duplicated by the #434 fold tree.
4. `lib.rs` public-surface gating (m9d): gating coverage at the public command surface.
The author scopes these as companion work items in the same spec (small, but reviewable); they MUST NOT expand the privacy-cut semantics.

## 9. Non-goals (owner-ruled or lane-fenced)

- No FTS / keyword index (owner ruling §2-3).
- No Ephemeral-mode embed gating (issue scope: Strict only).
- No behavior change for Local (Ollama) embedders under any mode (loopback exemption, subject to author recommendation §3).
- No new credential/config schema beyond what the warning surfaces need.
- The startup generation-refusal semantics (PRIVACY_REFUSAL_MSG suppression, spec §T2 rev-3 of the predecessor) are SHIPPED and stay as-is.

## 10. Authoring mechanics (controller-pinned)

- **Spec location:** `specs/2026-12-03-strict-embed-gate/spec.md` (repo convention: one `spec.md` per dated dir; see `specs/2026-12-02-step2-privacy-gates/spec.md` — the immediate predecessor — for structure, §T2 refusal semantics, gate recipes, and the errata/status conventions).
- **Language:** EA-Simplified (staged: `EA-SIMPLIFIED.md` next to this dossier). Verifiable acceptance criteria per work item; every load-bearing cite is file:line; absence claims need repo-wide greps (`src-tauri/` AND `tools/`).
- **Ground-truth checks:** re-verify every cite in §4-§7 by reading the ranges before trusting them (they were grepped, not exhaustively read). Pin migration numbers live if the design touches schema (`grep -n "MIGRATION_V" src-tauri/src/db/schema.rs src-tauri/src/db/connection.rs | tail`) — the design SHOULD NOT need a migration (NULL blobs already represent "no embedding"), and if it does, that's a red flag to re-examine.
- **Delegate rulings flagged in §3:** Local-loopback exemption and Cloud-profile treatment are controller recommendations, not owner rulings — mark them explicitly in the spec as delegated/vetoable decisions for the owner's spec gate.
- **Spend cap for the authoring run:** $12 hard cap (controller-announced). If the run hits the cap without a complete draft, it stops and reports state — no silent truncation.
- **Output:** the complete spec.md ON DISK in the worktree; no chat-length summary substitutes for the file.

## 11. Gate recipes (from the #434 closeout — cost time to rediscover)

- Clippy: `cargo clippy --all-targets --features test-utils -D warnings` FROM `src-tauri/`.
- Lib test count parity: serial, full features `--features test-utils,mcp-server`.
- Integration batteries: `provider_privacy_gates` (15), `areas_carrier` (12), `provider_rollback` (4), `panel_api_key` (4), seam battery 16 with `test-utils`; CI runs integration WITH `--features test-utils,mcp-server` (`ci.yml:112,189`).
- Frontend: vitest suites under `src/__tests__/`.
- The spec does not run gates; the IMPLEMENTATION lane will. The spec should still name which existing batteries gain cases and which new tests each work item adds.
