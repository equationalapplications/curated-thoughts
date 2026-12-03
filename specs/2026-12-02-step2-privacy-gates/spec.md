# Spec: Step 2 strict-privacy networking cuts — #363 items 1–4 + #397

**Date:** 2026-12-02
**Status:** Implemented (owner-approved conditional rev 2 → rev 3
amendment: §T2 startup refusal emit suppressed per T4 Fable r1 M1).
Code verified through the code-fold commit `4a8b85db` (the commit
immediately preceding this status re-stamp): lib serial
`--features test-utils,mcp-server` **2133/0/2** (the +1 vs the pre-T4
ledger is the new emit-suppression unit test), integration battery
**35/0** (areas_carrier 12, provider_privacy_gates 15, provider_rollback
4, panel_api_key 4 — count attribution corrected vs the transposed
handoff row) plus the seam test via `--features test-utils`
(provider_privacy_gates **16/0**), clippy `--all-targets --features
test-utils -D warnings` clean. CI re-verified on the pushed head before
the merge ask. 3-3 review cycle: T3 r1/r2/r3 + T4 Fable r1
(approve-lineage; fixes down-ladder verified). Per the owner's scope
ruling, the Step-2 `docs/ROADMAP.md` done-mark and the strict-card copy
flip land atomically with the LAST cut (#393), not in this PR.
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
2. Change `llm_generation_configured` to return `LlmGenerationReadiness`
   from ONE config load. The existing `build_llm_completer` call decides
   the variant: `Ok(Some(_))` → `Usable`; `Ok(None)` with the privacy
   cause → `PrivacyBlocked`; otherwise `Unconfigured`. Keep the existing
   eprintln diagnostics. The one caller that consumes the old `bool`
   (`wisdom_deposit.rs:723`) uses
   `!matches!(readiness, LlmGenerationReadiness::Usable)`.
3. Remove `llm_generation_privacy_blocked` (`synthesis.rs:1548`) and its
   re-export (`librarian/mod.rs:15`). Verified dead after step 2: its
   only live callers are the two seed lanes this task rewires, plus the
   re-export. Update the doc comments that cite it
   (`wisdom_deposit.rs:865` and the removed fn's own doc).
4. Add `fn kick_error_marker(readiness: LlmGenerationReadiness) ->
   Option<&'static str>` in `src-tauri/src/wisdom_deposit.rs`. It returns
   `Some("blocked_by_privacy_mode")` only for `PrivacyBlocked`; the
   readiness variant already carries the cause, so NO second config
   read. Both seed lanes (`wisdom_deposit.rs:1154` and
   `wisdom_deposit.rs:1468`) call `llm_generation_configured` ONCE,
   pass `matches!(readiness, LlmGenerationReadiness::Usable)` to
   `initial_kick_state`, and pass `readiness` to `kick_error_marker`.
5. Refactor only. Ledger states, schema, and re-drive semantics do not
   change.

### T2 — #363 item 4: `set_privacy_mode` resets `InferenceState`

After `set_privacy_mode_config` succeeds, `set_privacy_mode`
(`src-tauri/src/lib.rs:5359`) transitions `InferenceState` in EXACTLY two
cases. It never touches the state otherwise:

1. Entering Strict while the installed provider is
   `GenerationProvider::External`: replace it with `Unconfigured`. Do not
   rebuild through `initialize_provider`; do not attempt a substitute
   provider.
2. Leaving Strict while the installed provider is `Unconfigured` AND the
   on-disk config resolves to External: rebuild through
   `initialize_provider` so the External provider returns. A rebuild
   failure leaves `Unconfigured`.

In both directions an active `Sidecar` provider is NEVER torn down or
respawned — `set_privacy_mode` leaves a Sidecar installation untouched
(matching §7's rejected alternative; a Sidecar is loopback-only and needs
no reset).

Event UX (owner condition 2, verified from code): `provider-error` has no
toast consumer — its listeners set error badges/state
(`useProviderHealth` → StatusBar, BrainMode, ConnectionsPanel,
SearchResults; `GenerationPanel` status; `StepModel`). And
`provider-ready` makes the UI re-read `get_provider_config`
(`inference/mod.rs:348`), which reads the ON-DISK config, not
`InferenceState` — it would report the still-configured External provider
as "ok". A privacy refusal is the user's intentional policy, not a
failure, so:

- The Strict eviction in case 1 emits NO `provider-ready` and NO
  `provider-error`. The mode UI already refreshes through the existing
  `privacy-mode-changed` emit.
- The case-2 rebuild emits `provider-ready` on success as usual.
- The startup path still emits `provider-error` on genuine build
  failures, but NOT on the privacy refusal. (Rev 3 amendment, T4
  Fable r1 M1: this revision verified nothing in the app matches the
  refusal message — the earlier "distinction rides the stable refusal
  message" wording had no implementing consumer, so a refusal at
  startup emitted `provider-error` and flipped health badges to
  "error" on the user's intentional policy. The refusal is now
  startup-silent via `is_privacy_refusal`, matching case 1's eviction
  silence; `PRIVACY_REFUSAL_MSG` remains the stable string for logs
  and future consumers.)

Known limitation, accepted: provider-health badges keep reflecting the
on-disk config ("configured"), not callability, so an on-disk External
provider under Strict still shows as configured until config changes or
restart. This badge semantics is pre-existing and unchanged; an honest
"privacy-gated" health state is frontend work that belongs with the
Strict-card copy flip (#355/#393, D5 amendment) — NOT this lane.

Additional accepted limitation (T4 r1 m1): a Strict→Connected rebuild
(case 2) re-reads credentials from disk/keyring, not the panel — a
panel-entered API key is dropped by the eviction and the rebuilt
provider announces `provider-ready` while calls fail with 401 until
the key is re-entered. This matches restart behavior, and case 2
mandates the rebuild; listed here so it is on record.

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
4. Fail-closed (owner condition 3): if `resolve_privacy_state` errors —
   corrupt or unreadable `config.json`, unresolvable brain path — the
   provider build refuses the External arm (install ends `Unconfigured`,
   never a networked provider). Verified agreement on malformed config:
   the `synthesis.rs` raw-config check fails closed the same way — a hard
   `load_lenient` error fails the completer build (`Err` → no
   generation), and a missing privacy block falls to `effective_mode`'s
   Strict default (`privacy/mod.rs:42-44`) on BOTH paths. The two
   resolvers may transiently disagree only on the unchosen-config
   auto-upgrade (pairing token), already documented in the synthesis
   gate's NOTE — that posture stays.

### T4 — #363 item 3: `generate_text` call-time gate

1. `generate_text` (`src-tauri/src/inference/mod.rs:89`) must resolve the
   brain dir through the canonical resolver
   (`crate::retrieval::resolve_brain_paths()`, the resolver
   `get_provider_config` uses) and check the CURRENT mode before any
   POST.
2. Gate on the INSTALLED PROVIDER VARIANT, not on `RouteInfo::Http`.
   Verified: `RouteInfo` has exactly `Unconfigured` and `Http` variants
   (`inference/mod.rs:38-45`), and `Sidecar` maps to `Http` on the
   loopback URL `http://127.0.0.1:<port>/v1/chat/completions`
   (`inference/mod.rs:51-53`). A naive HTTP-route gate would block the
   local Sidecar. Rule: under Strict, refuse ONLY when the installed
   provider is `GenerationProvider::External`; a `Sidecar` route
   proceeds under any mode (loopback, same posture as the synthesis
   gate's ungated Sidecar arm).
3. For a refused call it must return
   `Err("privacy-mode-strict: external generation is disabled")` and make
   no network call.
4. Fail-closed (owner condition 3): if the config load fails (corrupt or
   unreadable `config.json`, unresolvable brain path), the gate refuses
   the External route — it never falls open. A load failure does not
   block a `Sidecar` route (the Sidecar posture needs no mode
   resolution).
5. The check happens per call, from live config. It is the last line of
   defense against a stale `InferenceState` (item 4's failure window).

## 5. Files touched

- `src-tauri/src/librarian/synthesis.rs` — readiness enum, single-load
  refactor; `llm_generation_privacy_blocked` removed.
- `src-tauri/src/librarian/mod.rs` — drop the
  `llm_generation_privacy_blocked` re-export.
- `src-tauri/src/wisdom_deposit.rs` — `kick_error_marker(readiness)`,
  both seed lanes, the `:723` caller, doc comments citing the removed
  helper.
- `src-tauri/src/inference/mod.rs` — build gate, call-time gate.
- `src-tauri/src/lib.rs` — `set_privacy_mode` state transitions.
- Tests in `src-tauri/tests/` (new file `provider_privacy_gates.rs` or
  alongside the precedents `provider_rollback.rs` / `panel_api_key.rs`)
  and in-module unit tests.
- No frontend files. The event-UX ruling (T2) requires zero frontend
  changes.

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
   it rebuilds (MockRuntime pattern per `make_test_app`). Add: with a
   Sidecar provider installed, the same toggle leaves the Sidecar
   process untouched (no teardown, no respawn — assert the state still
   serves the Sidecar route). Add: the Strict eviction emits no
   `provider-error` and no `provider-ready` event.
5. #397: unit tests pin the readiness variants from one config load
   (block under Strict → `PrivacyBlocked`; no config → `Unconfigured`;
   valid External under Connected → `Usable`) and pin
   `kick_error_marker` outputs for both seed lanes' inputs
   (`PrivacyBlocked` → the marker; `Unconfigured`/`Usable` → `None`).
6. Fail-closed: with a corrupt `config.json`, `initialize_provider`
   refuses the External arm (never installs a networked provider) and
   `generate_text` refuses an installed External route; a Sidecar route
   still proceeds.
7. Re-baseline `cargo test` lib counts at lane start on `c4308c50`.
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

- #363 item 5 (External embedder) → #393. Verified 2026-12-02 (owner
  condition 4): the #393 issue body carries item 5's requirements
  self-contained — Strict gating of external embedders, ingest-completes
  with FTS-only degradation, and the settings + `ct doctor` warning — so
  closing #363 loses nothing.
- The #393 spec and its search-only fallback.
- #396 (D11: ruled a bug; needs the two-machine benchmark).
- #327 item 2 (D12: PTY spec work).
- The Strict card copy flip and the no-egress check (flip-PR duties).
- Any Step-2 done-mark in `docs/ROADMAP.md` — Step 2 is NOT complete
  after this lane.
- Aborting an already in-flight socket POST mid-request. The T2/T4 gates
  apply to all SUBSEQUENT `generate_text` calls immediately; a request
  already on the wire when the user flips to Strict runs to completion.
- A "privacy-gated" provider-health badge state (frontend) — deferred to
  the Strict-card copy flip lane (#355/#393); see T2's known-limitation
  note.

## 9. Bindings carried from the owner

- Every PR merge is HELD for Kurt.
- GLM implementers stand for the epic; reviews run the current ladder
  (T1.5 Haiku/Sonnet → Opus T3 → Fable T4; Tier 2 suspended).
- #363 closes with items 1–4 only; the PR body must say item 5 lives in
  #393.
- Announce spend caps before every delegating step.
