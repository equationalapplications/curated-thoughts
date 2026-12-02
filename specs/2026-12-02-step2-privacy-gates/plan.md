# Step 2 strict-privacy networking cuts — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use
> superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** Cut all external (non-loopback) LLM networking under Strict privacy
mode at every call-time entry point, and make the #397 kick-ledger config
read single-load.

**Architecture:** Four sequential code tasks plus a verification task, each
independently testable. Task 1 refactors the #397 double config read into one
readiness-typed call (spec T1). Task 2 adds the privacy gate where providers
are BUILT (spec T3). Task 3 makes `set_privacy_mode` transition
`InferenceState` in exactly two pinned cases (spec T2). Task 4 adds the
per-call gate on `generate_text`, keyed on the installed provider variant so
the loopback Sidecar route is never blocked (spec T4). Spec labels are shown
in every heading; the spec's T-numbers are authoritative.

**Tech Stack:** Rust / Tauri v2 (src-tauri crate, NOT a cargo workspace),
rusqlite, reqwest. Integration tests in `src-tauri/tests/`.

**Spec:** `specs/2026-12-02-step2-privacy-gates/spec.md` (rev 2, commit
`f19bc081`) — the plan argues from the spec; read both.

## Global Constraints

- Baseline on `c4308c50`: src-tauri lib gate
  `cargo test --manifest-path src-tauri/Cargo.toml --lib --features test-utils -j 2 -- --test-threads=1`
  → **2126 passed / 0 failed / 2 ignored**, exit 0. Never inherit the stale
  `1909/0` baseline.
- ALL cargo runs go through
  `~/.hermes/bin/heavy-build --need-mb 3500 --mem-high 4500 --mem-max 6000`
  (serial-cargo flock; sibling lanes share the machine — never bypass).
  Wrap the whole `cargo test` invocation.
- Stable refusal message, byte-exact, everywhere:
  `privacy-mode-strict: external generation is disabled`
- NO frontend file changes. NO `docs/ROADMAP.md` changes. NO Strict card
  copy changes.
- `RouteInfo::Http` is shared by External AND Sidecar (loopback
  `http://127.0.0.1:<port>/v1/chat/completions`). Gates key on the
  `GenerationProvider` variant, never on `RouteInfo::Http`.
- An active `Sidecar` provider is never torn down or respawned by
  `set_privacy_mode`.
- Privacy refusals are intentional policy: they emit NO `provider-error`
  and NO `provider-ready` on the Strict-eviction path.
- Fail closed: a config-load error or unresolvable privacy state refuses
  the External arm (build and per-call). It never falls open.
- Known race, closed by design: a concurrent `update_provider` that passed
  its save-time check just before the privacy flip can install External
  just after the eviction. Task 4's per-call gate is the closure for that
  window — no additional locking is added in this lane.
- NEVER touch the developer's real `~/.brain`: any test whose code path
  reads `CURATED_BRAIN_DIR` / falls back to the default brain dir MUST pin
  the env (or pass an explicit brain path) into a `TempDir`, following the
  `temp_env::with_var` + env-serialization-mutex pattern used by the
  existing synthesis tests. Functions that accept an explicit brain path
  (`update_provider_with_brain_path`, the headless/inner seams below) are
  preferred for tests for exactly this reason.
- Repo is not a cargo workspace: always `--manifest-path
  src-tauri/Cargo.toml`, never `-p`.
- Conventional commits; each task = at least one commit; tests before the
  code they pin (TDD).

---

### Task 1 (spec T1) — #397: single-load readiness (`LlmGenerationReadiness`)

**Files:**
- Modify: `src-tauri/src/librarian/synthesis.rs` (`build_llm_completer`
  ~line 285, `llm_generation_configured` ~line 1487,
  `llm_generation_privacy_blocked` ~line 1548 — removed)
- Modify: `src-tauri/src/librarian/mod.rs:15` (re-export removed)
- Modify: `src-tauri/src/wisdom_deposit.rs` (callers at ~`:723`, `:865` doc,
  `:1154-1167`, `:1468-1481`)
- Test: in-module `#[cfg(test)]` in `synthesis.rs` AND
  `wisdom_deposit.rs`'s test module

**Interfaces:**
- Produces: `pub(crate) enum LlmGenerationReadiness { Usable, Unconfigured,
  PrivacyBlocked }` (derive `Debug, Clone, Copy, PartialEq, Eq`);
  `pub(crate) enum CompleterOutcome { Built(Box<dyn LlmCompleter>),
  Unconfigured, PrivacyBlocked }` (crate-internal);
  `pub(crate) fn llm_generation_configured() -> LlmGenerationReadiness`;
  `fn kick_error_marker(readiness: LlmGenerationReadiness) -> Option<&'static str>`
  in `wisdom_deposit.rs`.
- Consumed by: Task 1's own seed-lane rewiring only. No later task touches
  these symbols.

**Design (single-load, spec-mandated):** the readiness variant is decided
from the SAME load `build_llm_completer` already made. Split the loader:

- `fn build_llm_completer_with_cause(model: &str) ->
  Result<CompleterOutcome>` — the current body, but the External arm's
  strict-refusal early-return (`synthesis.rs:~327`) returns
  `Ok(CompleterOutcome::PrivacyBlocked)` instead of `Ok(None)`, and the
  `Unconfigured` provider arm returns
  `Ok(CompleterOutcome::Unconfigured)`. The raw-config mode read that
  makes that decision is already inside this function on the SAME
  `report` — no new load.
- `fn build_llm_completer(model: &str) -> Result<Option<Box<dyn
  LlmCompleter>>>` — thin wrapper: `Ok(Some(c))` for `Built`, `Ok(None)`
  otherwise; every existing caller unchanged.

`llm_generation_configured` matches on the outcome. The existing
`Ok(None)`-arm diagnostic re-load (the eprintln forensics block) STAYS but
only PRINTS — it never decides the variant. A `PrivacyBlocked` attribution
can no longer flake on a second read (that second-read misattribution was
review finding B1).

- [ ] **Step 1: Write the failing tests.**

In `synthesis.rs` `#[cfg(test)]` (follow the file's existing `temp_env`
brain-isolation pattern; every test pins `CURATED_BRAIN_DIR` into a
`TempDir` under the existing env-serialization mutex):

```rust
#[test]
fn readiness_unconfigured_when_no_provider() {
    // brain dir with a config whose generation.provider = Unconfigured
    // (write via BrainConfig::write like neighboring tests do)
    assert_eq!(
        llm_generation_configured(),
        LlmGenerationReadiness::Unconfigured
    );
}

#[test]
fn readiness_privacy_blocked_when_external_under_strict() {
    // config with provider = External + a valid https URL;
    // privacy::write_privacy_mode(dir, PrivacyMode::Strict, true)
    assert_eq!(
        llm_generation_configured(),
        LlmGenerationReadiness::PrivacyBlocked
    );
}

#[test]
fn readiness_usable_when_external_under_connected() {
    // spec §6.5: the Connected arm of the same config
    assert_eq!(
        llm_generation_configured(),
        LlmGenerationReadiness::Usable
    );
}
```

In `wisdom_deposit.rs`'s test module (`kick_error_marker` is private to
this file — the assertion lives HERE, not in synthesis.rs):

```rust
#[test]
fn kick_error_marker_outputs() {
    use crate::librarian::LlmGenerationReadiness;
    // spec §6.5: PrivacyBlocked → the marker; Unconfigured/Usable → None.
    assert_eq!(
        kick_error_marker(LlmGenerationReadiness::PrivacyBlocked),
        Some("blocked_by_privacy_mode")
    );
    assert_eq!(kick_error_marker(LlmGenerationReadiness::Unconfigured), None);
    assert_eq!(kick_error_marker(LlmGenerationReadiness::Usable), None);
}
```

- [ ] **Step 2: Run to verify failure.**
      `heavy-build ... cargo test --manifest-path src-tauri/Cargo.toml --lib
      --features test-utils -j 2 -- --test-threads=1 readiness_
      kick_error_marker`
      Expected: FAIL (enum/fn do not exist — compile error is the expected
      red).

- [ ] **Step 3: Implement** the `CompleterOutcome` split, the readiness
      enum, and `llm_generation_configured`:

```rust
pub(crate) fn llm_generation_configured() -> LlmGenerationReadiness {
    match build_llm_completer_with_cause(&active_generation_model("llama3.2:3b")) {
        Ok(CompleterOutcome::Built(_)) => LlmGenerationReadiness::Usable,
        Ok(CompleterOutcome::PrivacyBlocked) => LlmGenerationReadiness::PrivacyBlocked,
        Ok(CompleterOutcome::Unconfigured) => {
            // Diagnostic re-load: PRINT ONLY. The variant is already
            // decided by the same load that built (or refused to build)
            // the completer; this re-read exists for the CI forensics
            // eprintln and must never change the outcome.
            // …existing eprintln diagnostics verbatim…
            LlmGenerationReadiness::Unconfigured
        }
        Err(e) => {
            eprintln!("[llm_generation_configured] completer build failed: {e:#}");
            LlmGenerationReadiness::Unconfigured
        }
    }
}
```

Delete `llm_generation_privacy_blocked` (the whole fn + its doc comment).
Delete `pub(crate) use synthesis::llm_generation_privacy_blocked;` from
`librarian/mod.rs:15`. Re-export what `wisdom_deposit.rs` needs via
`crate::librarian::` (add `pub(crate) use synthesis::LlmGenerationReadiness;`
if not already present).

In `wisdom_deposit.rs`:

```rust
/// Kick-ledger error marker for the initial row. `Some` ONLY for
/// `PrivacyBlocked` — `Unconfigured` leaves `error` NULL (other causes
/// stay `no_ingest_host`-state rows with a NULL error; see
/// `initial_kick_state`).
fn kick_error_marker(readiness: crate::librarian::LlmGenerationReadiness)
    -> Option<&'static str>
{
    match readiness {
        crate::librarian::LlmGenerationReadiness::PrivacyBlocked => {
            Some("blocked_by_privacy_mode")
        }
        _ => None,
    }
}
```

Rewire BOTH seed lanes (`:1154` and `:1468`) identically:

```rust
let readiness = crate::librarian::llm_generation_configured();
let kick_error = kick_error_marker(readiness);
if let Err(e) = audit_and_seed_kick(
    ctx,
    /* operation label unchanged per lane */,
    rel.clone(),
    initial_kick_state(matches!(
        readiness,
        crate::librarian::LlmGenerationReadiness::Usable
    )),
    kick_error,
    /* rest unchanged per lane */,
)
```

Rewire the `:723` gate:

```rust
if completer.is_none()
    && !matches!(
        crate::librarian::llm_generation_configured(),
        crate::librarian::LlmGenerationReadiness::Usable
    )
{
    return Ok("chunked".to_string());
}
```

Update the `:865` doc comment to cite `kick_error_marker` /
`LlmGenerationReadiness::PrivacyBlocked` instead of the removed helper.

- [ ] **Step 4: Run to verify pass.** Same command as Step 2 plus the full
      lib suite; expected: all new tests PASS, suite ≥ baseline counts, no
      regression in `areas_carrier` / deposit tests (their ledger-shape
      assertions are unchanged — states and marker strings did not change).

- [ ] **Step 5: Commit.**
      `git add -A && git commit -m "refactor(#397): single-load LlmGenerationReadiness via CompleterOutcome; kick_error_marker takes readiness"`

---

### Task 2 (spec T3) — #363 items 1+2: build gate in `initialize_provider_inner`

**Files:**
- Modify: `src-tauri/src/inference/mod.rs` (`initialize_provider_inner`,
  ~line 142, External arm; new `pub fn initialize_provider_headless`)
- Test: `src-tauri/tests/provider_privacy_gates.rs` (new; THIS task's
  tests are headless seams only — no `make_test_app`, no AppHandle, no
  `test-utils` feature needed). Task 3 later appends a
  `#[cfg(feature = "test-utils")]`-gated command-seam test to this same
  file; that is expected and does not affect this task's headless tests.

**Interfaces:**
- Consumes: `privacy::resolve_privacy_state`,
  `privacy::allows_external_generation`, `PrivacyMode` (all existing).
- Produces:
  - `pub fn initialize_provider_headless(brain_dir: &Path, config:
    &GenerationConfig) -> Result<GenerationProvider>` — calls
    `initialize_provider_inner(brain_dir, config, None)`. Needed because
    `update_provider_with_brain_path` resolves privacy FIRST and returns
    the load error (`config.json failed to load: …`,
    `inference/mod.rs:~222`) before any inner gate runs, so a corrupt-config
    test asserting the byte-exact refusal must go through the headless
    seam. Sidecar through this seam keeps the existing app-handle error —
    unchanged behavior.
  - The failure contract Task 4 relies on: any External build under
    Strict, or with an unresolvable privacy state, fails with
    `privacy-mode-strict: external generation is disabled`.

- [ ] **Step 1: Write the failing tests** (new file
      `src-tauri/tests/provider_privacy_gates.rs`; explicit brain paths
      throughout — no env, no live brain):

```rust
use std::sync::Mutex;
use tauri_app_lib::inference::config::{GenerationConfig, GenerationProviderKind};
use tauri_app_lib::inference::{
    initialize_provider_headless, update_provider_with_brain_path,
    GenerationProvider, InferenceState,
};
use tauri_app_lib::privacy::{self, PrivacyMode};
use tempfile::TempDir;

fn strict_brain() -> TempDir {
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Strict, true).expect("privacy mode");
    tmp
}

fn external_config() -> GenerationConfig {
    GenerationConfig {
        provider: GenerationProviderKind::External,
        model_path: None,
        model_name: Some("gpt-test".to_string()),
        external_url: Some("https://api.example.com/v1".to_string()),
        api_key: Some("sk-test".to_string()),
        timeout_secs: None,
    }
}

#[test]
fn initialize_provider_refuses_external_under_strict() {
    let tmp = strict_brain();
    let err = initialize_provider_headless(tmp.path(), &external_config())
        .unwrap_err();
    assert_eq!(err.to_string(), "privacy-mode-strict: external generation is disabled");
}

#[test]
fn initialize_provider_builds_external_under_connected() {
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    let provider = initialize_provider_headless(tmp.path(), &external_config())
        .expect("external builds under Connected");
    assert!(matches!(provider, GenerationProvider::External { .. }));
}

#[test]
fn initialize_provider_fails_closed_on_corrupt_config() {
    let tmp = TempDir::new().expect("tempdir");
    std::fs::write(tmp.path().join("config.json"), "{not json").expect("corrupt config");
    // Privacy state is unresolvable → treat as Strict, refuse External.
    // Byte-exact message via the headless seam (update_provider_with_
    // brain_path would surface the load error first).
    let result = initialize_provider_headless(tmp.path(), &external_config());
    assert!(result.is_err());
    assert_eq!(
        result.unwrap_err().to_string(),
        "privacy-mode-strict: external generation is disabled"
    );
}

#[test]
fn update_provider_rejects_external_under_strict_round_trip() {
    // spec §6.2: the existing save-time gate still holds after Task 2.
    let tmp = strict_brain();
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let err = update_provider_with_brain_path(
        tmp.path(), external_config(), &state, None).unwrap_err();
    assert!(err.contains("privacy-mode-strict"));
}
```

- [ ] **Step 2: Run to verify failure.** Expected: the first and third tests
      FAIL (no gate today — External builds under Strict); the second and
      fourth PASS already (`initialize_provider_headless` missing =
      compile error is also an acceptable red).

- [ ] **Step 3: Implement.** In `initialize_provider_inner`'s
      `GenerationProviderKind::External` arm, BEFORE the URL validation
      (gate ordering keeps the refusal message stable):

```rust
GenerationProviderKind::External => {
    // INTENT rule 11: strict privacy mode cuts all networking. Fail
    // closed: if the privacy state cannot be resolved (corrupt config,
    // unresolvable brain path), treat it as Strict. Same stable refusal
    // message as the save-time gate — callers and tests match on it.
    let mode = match crate::privacy::resolve_privacy_state(
        brain_dir,
        &crate::cloud_bridge::pairing::KeyringPairingTokenStore,
    ) {
        Ok(state) => state.mode,
        Err(_) => crate::privacy::PrivacyMode::Strict,
    };
    if !crate::privacy::allows_external_generation(mode) {
        return Err(anyhow::anyhow!(
            "privacy-mode-strict: external generation is disabled"
        ));
    }
    // …existing URL/model validation and provider build unchanged…
}
```

Add the headless wrapper near `initialize_provider`:

```rust
/// Headless provider build for tests and non-GUI callers: no AppHandle,
/// so no Sidecar support (Sidecar returns the existing app-handle error).
pub fn initialize_provider_headless(
    brain_dir: &Path,
    config: &GenerationConfig,
) -> Result<GenerationProvider> {
    initialize_provider_inner(brain_dir, config, None)
}
```

`update_provider_with_brain_path`'s existing save-time refusal STAYS
(spec §4 T3.2 — defense in depth). Its duplicate resolution is accepted;
do not refactor it in this lane.

- [ ] **Step 4: Run to verify pass.** New tests PASS; full lib suite ≥
      baseline. `update_provider_rejects_external_in_strict_mode`
      (provider_rollback.rs) must still pass unchanged.

- [ ] **Step 5: Commit.**
      `git commit -am "feat(#363): refuse External provider build under strict privacy (fail-closed, headless seam)"`

---

### Task 3 (spec T2) — #363 item 4: `set_privacy_mode` transitions `InferenceState`

**Files:**
- Modify: `src-tauri/src/inference/mod.rs` (new `pub fn
  apply_privacy_transition` + `pub enum RebuiltProvider` beside
  `InferenceState`)
- Modify: `src-tauri/src/lib.rs` (`set_privacy_mode` ~line 5359: extract
  `pub async fn set_privacy_mode_inner<R: tauri::Runtime>`, command
  becomes a thin wrapper)
- Test: `src-tauri/tests/provider_privacy_gates.rs` (append). NOTE: the
  helpers/enums are `pub` — integration tests are an external crate and
  cannot see `pub(crate)` items. The command-seam test at the end of this
  task is `#[cfg(feature = "test-utils")]`-gated (it uses
  `make_test_app`); all other tests in this task are headless.

**Interfaces:**

```rust
// lib.rs — runtime-generic extraction (review r3: the command takes the
// concrete AppHandle<Wry> and is private, so a MockRuntime test can call
// neither; the inner fn fixes both). Review r4 BLOCKER: the pairing
// token store is GLOBAL (keyring service "curated-thoughts-cloud-bridge"
// / account "clanker-pairing-token", pairing.rs:13-14) — it is NOT
// brain-dir-scoped, so a tmp brain does NOT isolate it and the old
// hard-wired KeyringPairingTokenStore would let a Strict transition
// DELETE the developer's real pairing token. The store is therefore an
// injected parameter:
pub async fn set_privacy_mode_inner<R: tauri::Runtime>(
    mode: String,
    brain_dir: &Path,            // caller-resolved (command: get_brain_dir_inner)
    inference: &InferenceState,
    bridge_state: &CloudBridgeState,
    lifecycle: &CloudBridgeLifecycle,
    token_store: &dyn crate::cloud_bridge::pairing::PairingTokenStore,
    app: &tauri::AppHandle<R>,
) -> Result<SetPrivacyModeResult, String>
// ALL logic lives here: parse, set_privacy_mode_config, the
// apply_privacy_transition call, bridge stop/start, the
// provider-ready-on-Rebuilt emit, and the privacy-mode-changed emit.
// The bridge-start helper (start_cloud_bridge_if_configured_unlocked)
// gets the SAME token_store threaded through — CAREFUL (r5 finding 2):
// the helper has THREE callers (lib.rs:512 start_cloud_bridge_if_
// configured, :5380 set_privacy_mode, :5562 the other command — :512
// and :5562 pass &KeyringPairingTokenStore; :5380 sits INSIDE
// set_privacy_mode_inner and forwards the INJECTED token_store —
// CAREFUL (r6 minor: hard-coding the keyring at :5380 would point the
// seam test's Connected leg at Kurt's real keyring)), and the keyring is used
// TWICE inside it (resolve_privacy_state(.., &KeyringPairingTokenStore)
// at :471 AND KeyringPairingTokenStore.get() at :489). BOTH uses take
// the injected store; if only :471 is swapped, the seam test's Connected
// leg still reads the real keyring at :489 and could spawn a live
// bridge. The #[tauri::command] set_privacy_mode is a THIN wrapper:
// resolve brain dir via get_brain_dir_inner(), pass
// &KeyringPairingTokenStore, fetch managed states, delegate.

// lib.rs — visibility (r4 finding 4 + r5 finding 1): SetPrivacyModeResult
// and PrivacyStatePayload become `pub` with `pub` fields, AND the two
// bridge states become nameable/constructible by the external test crate:
//   pub struct CloudBridgeState(pub std::sync::Mutex<Option<cloud_bridge::CloudBridgeHandle>>);
//   pub struct CloudBridgeLifecycle(pub tokio::sync::Mutex<()>);
// (currently private with private tuple fields, lib.rs:331-332 — the test
// would hit E0603/E0451 otherwise, and pub fn set_privacy_mode_inner
// would carry private types in its signature = private_interfaces lint).

// inference/mod.rs — unchanged from rev 2:
pub enum RebuiltProvider { EvictedToUnconfigured, Rebuilt, RebuildFailed, Untouched }
pub fn apply_privacy_transition(
    state: &InferenceState,
    new_mode: PrivacyMode,
    brain_dir: &Path,
) -> RebuiltProvider
```

Contract (byte-exact):
- PRECONDITION: the caller invokes this only AFTER the new mode is
  persisted to disk (production: `set_privacy_mode_config` writes before
  returning, `privacy/mod.rs:109-113`). The helper reads disk to decide
  rebuilds — a test that leaves Strict on disk while passing Connected
  would contradict Task 2's build gate (review finding B3).
- Gate key: `!privacy::allows_external_generation(new_mode)` — NOT a
  `== Strict` comparison, so the transition follows `enforce.rs` if the
  helper ever changes.
- Case 1: new mode refuses external AND installed provider is
  `GenerationProvider::External` → replace with `Unconfigured`, return
  `EvictedToUnconfigured`. Do not rebuild through
  `initialize_provider_inner`; do not attempt a substitute provider.
- Case 2: new mode ALLOWS external AND installed provider is
  `Unconfigured` AND on-disk `generation.provider == External` → rebuild
  through `initialize_provider_inner(brain_dir, cfg, None)`; success →
  `Rebuilt`; failure → leave `Unconfigured`, return `RebuildFailed`.
- EVERYTHING ELSE → `Untouched`. A `Sidecar` provider is NEVER torn down
  or respawned. An `External` provider under a mode that allows it is
  never touched. `Unconfigured` under a refusing mode is never touched.
- A corrupt config on the leave path leaves the state `Unconfigured`
  (fail closed; no rebuild attempt from an unreadable config) →
  `RebuildFailed`.

- [ ] **Step 1: Write the failing tests** (append to
      `provider_privacy_gates.rs`; construct `InferenceState` directly like
      `provider_rollback.rs` does; the Sidecar test builds a real
      `SidecarProcess` — `pub struct SidecarProcess { pub port: u16, pub
      child: std::process::Child }`, `src-tauri/src/inference/sidecar.rs:5`
      — from a trivial spawned child, no llama-server):

```rust
use tauri_app_lib::inference::sidecar::SidecarProcess; // confirm re-export path
use tauri_app_lib::inference::RebuiltProvider;
use std::process::Command;

fn trivial_sidecar() -> GenerationProvider {
    let child = Command::new("sleep").arg("60").spawn().expect("spawn sleep");
    GenerationProvider::Sidecar {
        process: SidecarProcess { port: 45999, child },
        model: "local.gguf".to_string(),
    }
}

#[test]
fn privacy_transition_evicts_external_on_refusing_mode() {
    let tmp = strict_brain();
    let provider = GenerationProvider::External {
        base_url: "https://api.example.com/v1".into(),
        api_key: Some("sk-test".into()),
        model_name: "gpt-test".into(),
    };
    let state = InferenceState(Mutex::new(provider));
    let outcome = tauri_app_lib::inference::apply_privacy_transition(
        &state, PrivacyMode::Strict, tmp.path());
    assert!(matches!(
        *state.0.lock().unwrap(),
        GenerationProvider::Unconfigured
    ));
    assert!(matches!(outcome, RebuiltProvider::EvictedToUnconfigured));
}

#[test]
fn privacy_transition_leaves_sidecar_untouched_under_strict() {
    // spec §6.4 core regression guard: the active Sidecar is never torn
    // down or respawned. Same port after the transition = same process,
    // no respawn.
    let tmp = strict_brain();
    let state = InferenceState(Mutex::new(trivial_sidecar()));
    let outcome = tauri_app_lib::inference::apply_privacy_transition(
        &state, PrivacyMode::Strict, tmp.path());
    let guard = state.0.lock().unwrap();
    match &*guard {
        GenerationProvider::Sidecar { process, .. } => {
            assert_eq!(process.port, 45999, "same port = same process, no respawn");
        }
        // NOTE: GenerationProvider derives NO Debug (deliberate — it
        // carries api_key; adding Debug would leak keys into logs). Use a
        // plain panic message; never add #[derive(Debug)] in this lane.
        _ => panic!("sidecar must survive the privacy transition"),
    }
    drop(guard);
    assert!(matches!(outcome, RebuiltProvider::Untouched));
}

#[test]
fn privacy_transition_rebuilds_external_when_leaving_refusing_mode() {
    let tmp = TempDir::new().expect("tempdir");
    // On-disk generation = External with a valid URL, and the mode on
    // disk must ALREADY be the NEW mode (Connected) — the precondition
    // mirrors production, where set_privacy_mode_config persists before
    // the helper runs.
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true)
        .expect("privacy mode");
    // …write the External generation block via BrainConfig::write as
    // provider_rollback.rs does…
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let outcome = tauri_app_lib::inference::apply_privacy_transition(
        &state, PrivacyMode::Connected, tmp.path());
    assert!(matches!(
        *state.0.lock().unwrap(),
        GenerationProvider::External { .. }
    ));
    assert!(matches!(outcome, RebuiltProvider::Rebuilt));
}

#[test]
fn privacy_transition_leaves_unconfigured_alone_under_strict() {
    let tmp = strict_brain();
    // on-disk generation = Unconfigured
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let outcome = tauri_app_lib::inference::apply_privacy_transition(
        &state, PrivacyMode::Strict, tmp.path());
    assert!(matches!(
        *state.0.lock().unwrap(),
        GenerationProvider::Unconfigured
    ));
    assert!(matches!(outcome, RebuiltProvider::Untouched));
}

#[test]
fn privacy_transition_rebuild_failure_is_rebuild_failed() {
    // On-disk External config with an EMPTY external_url →
    // initialize_provider_inner fails → state stays Unconfigured, outcome
    // is RebuildFailed (distinct from Untouched).
}
```

Command-seam + event pin (spec §6.4 — REQUIRED, this is the test that
covers the `set_privacy_mode_inner` wiring the variant assertions above
cannot see). Gated `#[cfg(feature = "test-utils")]` (uses
`make_test_app`, which is behind that feature):

```rust
#[cfg(feature = "test-utils")]
#[test]
fn set_privacy_mode_seam_transitions_state_and_pins_events() {
    use tauri::Listener; // app.listen_any
    use tauri_app_lib::set_privacy_mode_inner;

    // Start state: Connected on disk with an External generation config,
    // and an External provider installed in the local InferenceState —
    // otherwise the Strict leg has nothing to evict (r4 nit).
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    // …write the External generation block via BrainConfig::write…
    let inference = InferenceState(Mutex::new(GenerationProvider::External {
        base_url: "https://api.example.com/v1".into(),
        api_key: Some("sk-test".into()),
        model_name: "gpt-test".into(),
    }));
    // Bridge/lifecycle states built as LOCALS (r4 finding 3 + r5 finding
    // 1: make_test_app manages only DbState/VaultConfigState/
    // EmbedProfileState/PipelineHolder, and the two bridge structs are
    // only constructible after the visibility widening above). The inner
    // fn takes plain references, so the app is needed only for its
    // handle (emit + listen_any).
    let bridge_state = CloudBridgeState(std::sync::Mutex::new(None));
    let lifecycle = CloudBridgeLifecycle(tokio::sync::Mutex::new(()));

    // r4 BLOCKER: the keyring pairing store is GLOBAL, not brain-scoped —
    // a tmp brain does NOT isolate it, and a Strict transition calls
    // token_store.delete(). NEVER pass KeyringPairingTokenStore here.
    // Define a minimal in-memory fake implementing PairingTokenStore
    // (the trait is pub in cloud_bridge/pairing.rs; in-repo fakes to
    // copy: InMemoryPairingTokenStore / NoTokenStore). The fake starts
    // with NO token.
    let tokens = FakeTokenStore::empty();

    // Isolation for the brain-dir side (get_brain_dir_inner falls back
    // to ~/.brain — pin it). temp-env 0.3 has NO async feature, so the
    // guard is SYNC and the async body runs via block_on (r4 finding 2:
    // `|| async {}` would return an unawaited future — a test that never
    // runs its assertions).
    temp_env::with_var("CURATED_BRAIN_DIR", Some(tmp.path()), || {
        let app = tauri_app_lib::make_test_app(tmp.path()); // handle only
        // Event counters: two Arc<AtomicUsize>, registered via
        // app.listen_any("provider-ready"/"provider-error") BEFORE the
        // calls.
        tauri::async_runtime::block_on(async {
            // Leg 1 — Strict via the INNER seam (fake store):
            let res = set_privacy_mode_inner(
                "strict".to_string(), tmp.path(),
                &inference, &bridge_state, &lifecycle,
                &tokens, app.handle(),
            ).await.expect("strict set");
            assert!(res.state.chosen);
            // mode is &'static str on PrivacyStatePayload (lib.rs:5309);
            // r6 confirmed privacy_state_payload produces "strict" for
            // Strict (privacy_mode_label, lib.rs:5317):
            assert_eq!(res.state.mode, "strict");
            assert!(matches!(*inference.0.lock().unwrap(),
                             GenerationProvider::Unconfigured));
            assert_eq!(ready_count.load(Relaxed), 0, "eviction emits NOTHING");
            assert_eq!(error_count.load(Relaxed), 0, "eviction is NOT an error");
            //
            // Leg 2 — Connected via the same seam (rebuild path):
            // assert inference serves External again AND
            // ready_count incremented by EXACTLY 1.
        });
    });
}
```

This seam test is the owner-ruled §6.4 requirement — the variant-level
tests above are necessary but not sufficient; do not skip it. If the
exact harness shape fights the MockRuntime API (state `.inner()` vs
`State<'_, _>` borrowing), adapt the call mechanics — the ASSERTION
contract (silent eviction, single ready on rebuild, state transitions
both ways) is the deliverable and must not be weakened.

- [ ] **Step 2: Run to verify failure.** Expected: compile error —
      `apply_privacy_transition` does not exist.

- [ ] **Step 3: Implement.** `apply_privacy_transition` per the contract
      above. On-disk read inside the helper:
      `BrainConfig::load_lenient(&brain_paths_for(brain_dir))` →
      `report.config.generation.provider`; load `Err` → `RebuildFailed`
      (fail closed).

      Rewire `set_privacy_mode` (`lib.rs:5359`): extract
      `set_privacy_mode_inner<R: tauri::Runtime>` carrying ALL current
      logic (parse, `set_privacy_mode_config`, transition, bridge
      stop/start, `privacy-mode-changed` emit) plus the new
      `InferenceState` access and the INJECTED `token_store: &dyn
      PairingTokenStore` param (threaded through to the bridge-start
      helper — review r4 blocker: the keyring store is global and must be
      fake-isolatable in tests); the `#[tauri::command]` becomes a thin
      wrapper that resolves the brain dir via `get_brain_dir_inner()`,
      passes `&KeyringPairingTokenStore`, and delegates. Inside the inner
      fn, after `set_privacy_mode_config` succeeds (mode already
      persisted):

```rust
let outcome = apply_privacy_transition(
    inference, privacy_state.mode, brain_dir);
if matches!(outcome, crate::inference::RebuiltProvider::Rebuilt) {
    let _ = app.emit("provider-ready", ());
}
// EvictedToUnconfigured / RebuildFailed / Untouched: emit NOTHING —
// the mode UI refreshes via the existing privacy-mode-changed emit below.
```

Keep the existing bridge stop/start and `privacy-mode-changed` emit
EXACTLY as they are.

- [ ] **Step 4: Run to verify pass.** New tests PASS; full lib suite ≥
      baseline. No leaked `sleep` children — `SidecarProcess`'s `Drop`
      kills the child (`sidecar.rs:10-13`).

- [ ] **Step 5: Commit.**
      `git commit -am "feat(#363): set_privacy_mode transitions InferenceState (sidecar-safe, silent eviction)"`

---

### Task 4 (spec T4) — #363 item 3: `generate_text` per-call gate

**Files:**
- Modify: `src-tauri/src/inference/mod.rs` (`generate_text` ~line 89; new
  `generate_text_inner`; pure `call_refused`)
- Test: `src-tauri/tests/provider_privacy_gates.rs` (append) + in-module
  unit test for `call_refused`

**Interfaces:**
- Produces: `pub async fn generate_text_inner(system_prompt: String,
  user_prompt: String, state: &InferenceState, brain_dir: &Path) ->
  Result<String, String>` — explicit brain dir: testable, no env reads, no
  live-brain risk. The `#[tauri::command] generate_text` delegates:
  `generate_text_inner(system_prompt, user_prompt, &state,
  &crate::retrieval::resolve_brain_paths().brain_dir)` — the CANONICAL
  resolver, never `get_brain_dir_inner` (spec §4 T4.1; keeps the gate on
  the same config `get_provider_config` reads). `resolve_brain_paths()`
  is infallible, so the delegation cannot block the Sidecar route. The
  command's existing signature and `provider-not-ready` semantics
  unchanged.
- Consumes: Task 2's failure contract (same refusal message).

**Design (verified + review-folded):**
- The EXISTING `route_info()` pipeline is untouched — it is what
  normalizes the External URL (`resolve_chat_completions_url`), applies
  the `"default"` model-name fallback, and builds the Sidecar loopback
  URL (`inference/mod.rs:47-74`). The gate ADDS a mode check before the
  existing `match route`; it does NOT re-derive the route. (Plan rev 2's
  sketch re-derived the route and broke all three — regression caught in
  review round 2, finding 1.)
- Gate keys on the INSTALLED PROVIDER VARIANT via the pure
  `call_refused(provider, mode)`: true only for
  `GenerationProvider::External` under a refusing mode. A `Sidecar` route
  is loopback and proceeds under any mode.
- Mode resolution inside the inner fn uses the RAW-CONFIG read
  (`BrainConfig::load_lenient` + `privacy::effective_mode`), NOT
  `resolve_privacy_state`: the latter hits the keyring and can WRITE
  config.json on an unchosen mode (`privacy/mod.rs:121-137`) —
  unacceptable per-call side effects (review m4). Raw read is the same
  posture as the synthesis gate's documented NOTE: unchosen/unreadable
  reads as Strict (fail-closed direction), and a hard load `Err` refuses
  the External route.
- The per-call gate closes the `update_provider` race window (a provider
  installed between the eviction and the flip is refused at call time).

- [ ] **Step 1: Write the failing tests.**

Unit (in `inference/mod.rs` `#[cfg(test)]`):

```rust
#[test]
fn call_refused_keys_on_provider_variant_not_route_shape() {
    let external = GenerationProvider::External {
        base_url: "https://api.example.com/v1".into(),
        api_key: None,
        model_name: "m".into(),
    };
    assert!(call_refused(&external, PrivacyMode::Strict));
    assert!(!call_refused(&external, PrivacyMode::Connected));
    assert!(!call_refused(&external, PrivacyMode::Ephemeral));
    // A Sidecar route under Strict must NOT be refused (loopback).
    // Construct the Sidecar variant with a trivial SidecarProcess child
    // (same shape as the integration test's trivial_sidecar helper) —
    // the pin: call_refused(&sidecar, Strict) == false.
}
```

Integration (append to `provider_privacy_gates.rs`; async tests via the
async test macro the neighboring integration tests use, else
`tauri::async_runtime::block_on`):

```rust
#[tokio::test]
async fn generate_text_refuses_external_under_strict_without_network_call() {
    let tmp = strict_brain();
    let state = InferenceState(Mutex::new(GenerationProvider::External {
        base_url: "http://127.0.0.1:1/v1".into(), // unroutable port proves no call needed
        api_key: None,
        model_name: "m".into(),
    }));
    let err = tauri_app_lib::inference::generate_text_inner(
        "sys".into(), "usr".into(), &state, tmp.path()).await
        .unwrap_err();
    assert_eq!(err, "privacy-mode-strict: external generation is disabled");
}

#[tokio::test]
async fn generate_text_proceeds_external_under_connected() {
    // spec §6.3: TcpListener stub bound on 127.0.0.1, base_url pointed
    // at it; the pin is the REQUEST is made under a mode that allows
    // external (listener accepts one connection; the returned error for
    // a stub body is fine).
}

#[tokio::test]
async fn generate_text_refuses_on_corrupt_config_fail_closed() {
    // TempDir with "{not json" config.json; installed External provider;
    // generate_text_inner → byte-exact refusal.
}

#[tokio::test]
async fn generate_text_sidecar_route_proceeds_under_strict() {
    // spec §6.6: Sidecar provider installed, Strict on disk. Use an
    // UNBOUND loopback port so the route attempt fails with connection
    // refused — the pin is the error is NOT the privacy refusal message.
}
```

- [ ] **Step 2: Run to verify failure.** The strict-refusal test FAILS
      (today the call POSTs).

- [ ] **Step 3: Implement.** In `generate_text_inner`, resolve the mode
      BEFORE building the request, only when the installed provider is
      External:

```rust
let (is_external, route) = {
    let guard = state.0.lock().unwrap();
    (
        matches!(*guard, GenerationProvider::External { .. }),
        guard.route_info(), // EXISTING pipeline: URL normalization,
                            // "default" model fallback, Sidecar loopback URL
    )
};
if is_external {
    let paths = crate::retrieval::brain_paths_for(brain_dir);
    // RAW-config read (fail-closed posture, no per-call side effects —
    // same NOTE as the synthesis gate). NOT resolve_privacy_state.
    let mode = match crate::config::BrainConfig::load_lenient(&paths) {
        Ok(report) => crate::privacy::effective_mode(&report.config.privacy),
        Err(_) => crate::privacy::PrivacyMode::Strict,
    };
    if !crate::privacy::allows_external_generation(mode) {
        return Err("privacy-mode-strict: external generation is disabled".to_string());
    }
}
// EXISTING match route continues UNCHANGED below (Unconfigured →
// provider-not-ready; Http → the request build). Do not move it inside
// the External branch — Sidecar must keep its request path.
```

Keep the lock scope exactly as today (clone under lock, network outside
the lock). `generate_text` (the command) delegates to the inner fn with
`crate::retrieval::resolve_brain_paths().brain_dir` — the canonical
resolver per the Interfaces section, NEVER `get_brain_dir_inner` (spec
§4 T4.1).

- [ ] **Step 4: Run to verify pass.** New tests PASS; full lib suite ≥
      baseline.

- [ ] **Step 5: Commit.**
      `git commit -am "feat(#363): per-call privacy gate on generate_text (external-only, raw-config fail-closed)"`

---

### Task 5: Lane verification (no new code)

All commands through the heavy-build wrapper (serial-cargo flock):

- [ ] Full src-tauri lib gate, serial, WITH the feature flag:
      `~/.hermes/bin/heavy-build --need-mb 3500 --mem-high 4500
      --mem-max 6000 -- cargo test --manifest-path src-tauri/Cargo.toml
      --lib --features test-utils -j 2 -- --test-threads=1` — record real
      counts vs the 2126/0/2 baseline in the ledger.
- [ ] Integration tests, same wrapper:
      `heavy-build ... -- cargo test --manifest-path
      src-tauri/Cargo.toml --features test-utils --test
      provider_privacy_gates --test provider_rollback --test
      panel_api_key --test areas_carrier` — all pass.
- [ ] `git status --short` clean (no uncommitted remnants).
- [ ] Sweep: `grep -rn "llm_generation_privacy_blocked" src-tauri/` → zero
      hits; `grep -rn "privacy-mode-strict: external generation is
      disabled" src-tauri/src` → all sites byte-identical.
- [ ] Ledger updated; hand the branch to the independent reviewer.
