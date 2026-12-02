# Spec: Step 2 strict-privacy networking cuts — #363 items 1–4 + #397

**Date:** 2026-12-02
**Status:** Draft
**Issues:** #363 (items 1–4 only; item 5 lives in #393), #397 (refactor-only).
**Lane:** kanban `t_2c9dbddc`, branch `lane/step2-privacy-363-397`, base `c4308c50`.

## 1. Problem

INTENT rule 11 says: Strict privacy mode cuts all networking. Today the
call-time text-generation path breaks that rule in four places. The gates
that exist are save-time gates only. An External provider config already on
disk bypasses them.

## 2. Evidence (verified 2026-12-02 on `c4308c50`)

1. `src-tauri/src/inference/mod.rs:142-176` — `initialize_provider_inner`
   builds `GenerationProvider::External` from on-disk config with no
   privacy check.
2. `src-tauri/src/inference/mod.rs:202` — `initialize_provider` runs that
   build at startup (`lib.rs` setup hook) and installs it into
   `InferenceState`. No privacy check.
3. `src-tauri/src/inference/mod.rs:89-131` — the `generate_text` Tauri
   command takes `RouteInfo::Http` and POSTs to the External URL. No
   privacy check at call time. The frontend reaches it through
   `llmProvider.generateText` (`src/lib/wiki.ts:361`).
4. `src-tauri/src/lib.rs:5359` — `set_privacy_mode` writes the new mode and
   stops or starts the cloud bridge. It never touches `InferenceState`. A
   Connected-built External provider keeps serving after the user switches
   to Strict, until app restart.

The working precedents this spec reuses:

- Save-time gate: `src-tauri/src/inference/mod.rs:216-228`
  (`update_provider_with_brain_path`) refuses External under Strict with
  the message `"privacy-mode-strict: external generation is disabled"`.
- Completer gate: `src-tauri/src/librarian/synthesis.rs:324-329`
  (`build_llm_completer` External arm) resolves the mode through the
  raw-config read and `crate::privacy::allows_external_generation`. Its
  comment says the other gates must stay aligned.
- Helper: `src-tauri/src/privacy/enforce.rs:7-9`
  (`allows_external_generation`) returns false only for `Strict`.

#397 refactor targets:

- `src-tauri/src/librarian/synthesis.rs:1486` (`llm_generation_configured`)
  builds a completer from one config load.
  `src-tauri/src/librarian/synthesis.rs:1548` (`llm_generation_privacy_blocked`)
  loads config.json again. Two loads. A transient flake between them can
  stamp `blocked_by_privacy_mode` on a row whose kick would have run.
- `src-tauri/src/wisdom_deposit.rs:1154-1167` and
  `src-tauri/src/wisdom_deposit.rs:1468-1481` — the two seed lanes compute
  the same `kick_error` expression verbatim. Duplicated logic can drift.

## 3. Open question from #363 — answered from code

Question: does the wiki engine invoke `llmProvider.generateText`
autonomously, or only on user action?

Answer: **user action only, today.** Code trail:

- The engine calls `provider.generateText` only inside `callLlm`
  (core-llm-wiki dist, `callLlm` helper). Its call sites carry operation
  labels: `ingest`, `librarian`, `heal`, `ontologyBackfill`.
- The CT frontend wires `generateText` to the `generate_text` command at
  `src/lib/wiki.ts:361`. The frontend engine calls that reach generative
  backfill live in `applyOntologyChange` (`src/lib/wiki.ts:162`, `:196`)
  and `typeUntypedFacts` (`src/lib/wiki.ts:267`). Their only callers are
  the Settings Ontology panel, the Settings Health Report panel, and the
  setup wizard (`src/components/settings/OntologyPanel.tsx:31`,
  `src/components/settings/HealthReportPanel.tsx:43`,
  `src/components/setup/OntologyChoice.tsx:37`). All are user actions.
- The autonomous paths do not generate text. `startAutoHeal`
  (`src/lib/wiki.ts:632`) invokes the Rust `run_wiki_heal`
  (`src-tauri/src/lib.rs:3213`), which repairs librarian rows and runs the
  null-embedding sweep. `startAutoMaintenance` (`src/lib/wiki.ts:663`)
  invokes `run_wiki_prune` (`src-tauri/src/lib.rs:3252`), which prunes.
  Neither generates text. The vault watcher emits events only; it does not
  ingest or generate. Rust-side librarian synthesis uses its own completer
  path, gated by the kick-ledger privacy marker (#362, merged PR #392).
- `ingestDocumentByPath` (`src/lib/wiki.ts:317`) has no callers.

Exposure verdict for the PR body: the item-3 gate is defense-in-depth, not
a live background leak. The command is still the app's generic text
generation entry point, and item 4 makes a stale provider a real hazard,
so the call-time gate must ship.

## 4. Proposed change

### T1 — #397 refactor (lands first)

1. Add `pub(crate) enum LlmGenerationReadiness { Usable, Unconfigured,
   PrivacyBlocked }` in `src-tauri/src/librarian/synthesis.rs`.
2. Change `llm_generation_configured` to return
   `LlmGenerationReadiness` from ONE config load. The existing
   `build_llm_completer` call decides the variant: `Ok(Some(_))` →
   `Usable`; `Ok(None)` with the privacy cause → `PrivacyBlocked`;
   otherwise `Unconfigured`. Keep the existing eprintln diagnostics.
3. Derive the marker from the readiness value. `llm_generation_privacy_blocked`
   keeps its `bool` signature for any remaining callers and reads the same
   single load (or is derived); no second config.json read.
4. Add `fn kick_error_marker(generation_configured: bool) -> Option<&'static str>`
   in `src-tauri/src/wisdom_deposit.rs`. Both seed lanes
   (`wisdom_deposit.rs:1154` and `wisdom_deposit.rs:1468`) call it. The
   marker text stays `"blocked_by_privacy_mode"`.
5. Refactor only. Ledger states, schema, and re-drive semantics do not
   change.

### T2 — #363 item 4: `set_privacy_mode` resets `InferenceState`

After `set_privacy_mode_config` succeeds and before the event emit,
`set_privacy_mode` (`src-tauri/src/lib.rs:5359`) rebuilds `InferenceState`
through `initialize_provider` with the current brain config:

- The rebuild result replaces the state contents (provider or
  `Unconfigured` on failure).
- A privacy refusal (T3's gate) lands as `Unconfigured`, so the frontend
  sees `provider-not-ready` semantics, not a stale External provider.
- Emit the existing `provider-ready` / `provider-error` events the setup
  hook already uses, so the UI refreshes.

### T3 — #363 items 1+2: call-time gate on provider build

1. `initialize_provider_inner`
   (`src-tauri/src/inference/mod.rs:142`) resolves the privacy state the
   same way `update_provider_with_brain_path` does
   (`privacy::resolve_privacy_state`). For an External config under
   Strict, it must refuse. It returns the same
   `"privacy-mode-strict: external generation is disabled"` message.
2. `initialize_provider` (`src-tauri/src/inference/mod.rs:202`) must not
   install an External provider built under Strict. The gate inside
   `initialize_provider_inner` covers every caller, including the startup
   hook and `update_provider_with_brain_path`. The existing save-time
   refusal in `update_provider_with_brain_path` stays (defense in depth).
3. Gate ordering: check privacy before any URL validation that could
   early-return a different error, so the refusal message stays stable.

### T4 — #363 item 3: `generate_text` call-time gate

1. `generate_text` (`src-tauri/src/inference/mod.rs:89`) must resolve the
   brain dir through the canonical resolver
   (`crate::retrieval::resolve_brain_paths()`, the path `get_privacy_mode`
   uses) and check the CURRENT mode before any POST.
2. For an HTTP route under Strict, it must return
   `Err("privacy-mode-strict: external generation is disabled")` and make
   no network call.
3. The check happens per call, from live config. It is the last line of
   defense against a stale `InferenceState` (item 4's failure window).

## 5. Files touched

- `src-tauri/src/librarian/synthesis.rs` — readiness enum, single-load
  refactor.
- `src-tauri/src/wisdom_deposit.rs` — `kick_error_marker`, both seed
  lanes, callers of the readiness API.
- `src-tauri/src/inference/mod.rs` — build gate, call-time gate.
- `src-tauri/src/lib.rs` — `set_privacy_mode` state rebuild.
- Tests in `src-tauri/tests/` (new file `provider_privacy_gates.rs` or
  alongside the precedents `provider_rollback.rs` / `panel_api_key.rs`)
  and in-module unit tests.

## 6. Test plan

Every gate site must show block-under-Strict AND work-under-Connected:

1. Build gate: External config + Strict → `initialize_provider` fails
   with the privacy message; External + Connected → provider builds
   (follow `provider_rollback.rs`'s real-brain-dir pattern).
2. Startup path: covered by the same fn-level tests plus a
   `update_provider_with_brain_path` round trip asserting the installed
   state never holds an External provider under Strict.
3. Call gate: `generate_text` with an installed HTTP route + Strict →
   Err, no request issued; Connected → the request path proceeds (assert
   via the existing local test-server pattern used by
   `cloud_bridge_integration.rs`, or a bound `TcpListener` stub).
4. State reset: install an External provider, call `set_privacy_mode`
   with Strict through the command seam, assert `InferenceState` no
   longer serves the External route; switch back to Connected and assert
   it rebuilds (MockRuntime pattern per `make_test_app`).
5. #397: unit tests pin the readiness variants from one config load
   (block under Strict → `PrivacyBlocked`; no config → `Unconfigured`;
   valid External under Connected → `Usable`) and pin
   `kick_error_marker` outputs for both seed lanes' inputs.
6. Re-baseline `cargo test` lib counts at lane start on `c4308c50`.
   The stale `1909/0` baseline (2026-11-28) must not be inherited.

## 7. Rejected alternatives

- Gate only in the frontend (`wiki.ts`): rejected — the Rust command is
  the trust boundary; a frontend gate is bypassable and leaves the
  command open to any caller.
- Reset `InferenceState` to `Unconfigured` unconditionally on any mode
  change: rejected — a Sidecar provider needs no reset, and tearing down
  a working provider on an unrelated config write is a regression.
- Fold the External embedder gate (item 5) into this lane: rejected —
  the roadmap moves it to #393 with the search-only fallback design.
- Flip the Strict card copy in this PR: rejected — D5 amendment
  (2026-12-01): the copy flips atomically with the LAST networking cut
  (#393 + these items), never before.
- New ledger state value for privacy-blocked kicks: rejected — the
  parent ruling (2026-11-26) keeps `state = 'no_ingest_host'` and uses
  the error column only.

## 8. Out of scope (do not absorb)

- #363 item 5 (External embedder) → #393.
- The #393 spec and its search-only fallback.
- #396 (D11: ruled a bug; needs the two-machine benchmark).
- #327 item 2 (D12: PTY spec work).
- The Strict card copy flip and the no-egress check (flip-PR duties).
- Any Step-2 done-mark in `docs/ROADMAP.md` — Step 2 is NOT complete
  after this lane.

## 9. Bindings carried from the owner

- Every PR merge is HELD for Kurt.
- GLM implementers stand for the epic; reviews run the current ladder
  (T1.5 Haiku/Sonnet → Opus T3 → Fable T4; Tier 2 suspended).
- #363 closes with items 1–4 only; the PR body must say item 5 lives in
  #393.
- Announce spend caps before every delegating step.
