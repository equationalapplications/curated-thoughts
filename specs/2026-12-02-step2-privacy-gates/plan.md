# Step 2 strict-privacy networking cuts — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use
> superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** Cut all external (non-loopback) LLM networking under Strict privacy
mode at every call-time entry point, and make the #397 kick-ledger config
read single-load.

**Architecture:** Four sequential tasks, each independently testable. T1
refactors the #397 double config read into one readiness-typed call. T3 adds
the privacy gate where providers are BUILT. T2 makes `set_privacy_mode`
transition `InferenceState` in exactly two pinned cases. T4 adds the per-call
gate on `generate_text`, keyed on the installed provider variant so the
loopback Sidecar route is never blocked.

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
- Repo is not a cargo workspace: always `--manifest-path
  src-tauri/Cargo.toml`, never `-p`.
- Conventional commits; each task = at least one commit; tests before the
  code they pin (TDD).

---

### Task 1: #397 — single-load readiness (`LlmGenerationReadiness`)

**Files:**
- Modify: `src-tauri/src/librarian/synthesis.rs` (`llm_generation_configured`
  ~line 1487, `llm_generation_privacy_blocked` ~line 1548 — removed)
- Modify: `src-tauri/src/librarian/mod.rs:15` (re-export removed)
- Modify: `src-tauri/src/wisdom_deposit.rs` (callers at ~`:723`, `:865` doc,
  `:1154-1167`, `:1468-1481`)
- Test: in-module `#[cfg(test)]` in `synthesis.rs`

**Interfaces:**
- Produces: `pub(crate) enum LlmGenerationReadiness { Usable, Unconfigured,
  PrivacyBlocked }` (derive `Debug, Clone, Copy, PartialEq, Eq`);
  `pub(crate) fn llm_generation_configured() -> LlmGenerationReadiness`;
  `fn kick_error_marker(readiness: LlmGenerationReadiness) -> Option<&'static str>`
  in `wisdom_deposit.rs`.
- Consumed by: Task 1's own seed-lane rewiring only. No later task touches
  these symbols.

Key design fact (verified from code): `build_llm_completer`'s External arm
returns `Ok(None)` under Strict — the SAME shape as Unconfigured. The
readiness attribution therefore happens INSIDE `llm_generation_configured`'s
`Ok(None)` arm with one raw-config re-read (the diagnostic re-load site that
already exists there). From the callers' perspective this is ONE call = ONE
decision instant, which is the #397 fix; the old race was two separate fn
calls at two instants.

- [ ] **Step 1: Write the failing tests** (in `synthesis.rs` `#[cfg(test)]`,
      following the file's existing `temp_env` brain-isolation pattern; every
      test pins `CURATED_BRAIN_DIR` into a `TempDir` via `temp_env::with_var`
      and the existing env-serialization mutex):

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
fn readiness_unusable_marker_none_for_unconfigured() {
    // wisdom_deposit::kick_error_marker must NOT blame privacy for
    // Unconfigured — this is the #397 race fix pinned at the marker level.
    assert_eq!(
        crate::wisdom_deposit::kick_error_marker(LlmGenerationReadiness::Unconfigured),
        None
    );
}
```

(If the in-module placement cannot see `wisdom_deposit::kick_error_marker`,
put that assertion in `wisdom_deposit.rs`'s test module instead — same
assertion, same pin.)

- [ ] **Step 2: Run to verify failure.**
      `heavy-build ... cargo test --manifest-path src-tauri/Cargo.toml --lib
      --features test-utils -j 2 -- --test-threads=1 readiness_`
      Expected: FAIL (enum/fn do not exist — compile error is the expected
      red).

- [ ] **Step 3: Implement.** In `synthesis.rs`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LlmGenerationReadiness {
    Usable,
    Unconfigured,
    PrivacyBlocked,
}

pub(crate) fn llm_generation_configured() -> LlmGenerationReadiness {
    match build_llm_completer(&active_generation_model("llama3.2:3b")) {
        Ok(Some(_)) => LlmGenerationReadiness::Usable,
        Ok(None) => {
            // ONE re-read attributes the cause (this is the diagnostic
            // re-load site that already existed; it now decides the
            // variant instead of only printing). No caller needs a second
            // call, so the #397 two-instant race is closed.
            let brain_dir_str = crate::get_brain_dir_inner();
            let brain_path = std::path::Path::new(&brain_dir_str);
            let paths = crate::retrieval::BrainPaths {
                brain_dir: brain_path.to_path_buf(),
                config_path: crate::inference::config::config_path(brain_path),
                db_path: brain_path.join("brain.db"),
            };
            let privacy_blocked = match crate::config::BrainConfig::load_lenient(&paths) {
                Ok(report) => matches!(&report.config.generation.provider,
                    GenerationProviderKind::External)
                    && !crate::privacy::allows_external_generation(
                        crate::privacy::effective_mode(&report.config.privacy)),
                // A config that fails to load blocks generation for a
                // NON-privacy reason — never blame privacy mode.
                Err(_) => false,
            };
            // …keep the existing eprintln diagnostics verbatim…
            if privacy_blocked {
                LlmGenerationReadiness::PrivacyBlocked
            } else {
                LlmGenerationReadiness::Unconfigured
            }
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
`librarian/mod.rs:15`.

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
`LlmGenerationReadiness` must be re-exported from `librarian/mod.rs`
(`pub(crate) use synthesis::LlmGenerationReadiness;`) since
`wisdom_deposit.rs` reaches it via `crate::librarian::`.

- [ ] **Step 4: Run to verify pass.** Same command as Step 2 plus the full
      lib suite; expected: all new tests PASS, suite ≥ baseline counts, no
      regression in `areas_carrier` / deposit tests (their ledger-shape
      assertions are unchanged — states and marker strings did not change).

- [ ] **Step 5: Commit.**
      `git add -A && git commit -m "refactor(#397): single-load LlmGenerationReadiness; kick_error_marker takes readiness"`

---

### Task 2: #363 items 1+2 — build gate in `initialize_provider_inner`

**Files:**
- Modify: `src-tauri/src/inference/mod.rs` (`initialize_provider_inner`,
  ~line 142; External arm)
- Test: `src-tauri/tests/provider_privacy_gates.rs` (new; follow
  `provider_rollback.rs`'s real-brain-dir + `InferenceState(Mutex::new(...))`
  pattern; mark privacy `chosen=true` so headless CI skips keyring)

**Interfaces:**
- Consumes: `privacy::resolve_privacy_state`,
  `privacy::allows_external_generation`, `PrivacyMode` (all existing).
- Produces: the failure contract Task 3/4 rely on — `initialize_provider`
  returns `Err` whose message is byte-exact
  `privacy-mode-strict: external generation is disabled` for an External
  config under Strict, and for any privacy-state resolution failure.

- [ ] **Step 1: Write the failing tests** (new file
      `src-tauri/tests/provider_privacy_gates.rs`):

```rust
use std::sync::Mutex;
use tauri_app_lib::inference::config::{GenerationConfig, GenerationProviderKind};
use tauri_app_lib::inference::{initialize_provider, GenerationProvider, InferenceState};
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
    // make_test_app (tauri_app_lib::make_test_app) supplies the AppHandle;
    // see its use in existing tests for the exact call shape.
    let app = tauri_app_lib::make_test_app(tmp.path());
    let err = initialize_provider(tmp.path(), &external_config(), app.handle())
        .unwrap_err();
    assert_eq!(err.to_string(), "privacy-mode-strict: external generation is disabled");
}

#[test]
fn initialize_provider_builds_external_under_connected() {
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    let app = tauri_app_lib::make_test_app(tmp.path());
    let provider = initialize_provider(tmp.path(), &external_config(), app.handle())
        .expect("external builds under Connected");
    assert!(matches!(provider, GenerationProvider::External { .. }));
}

#[test]
fn initialize_provider_fails_closed_on_corrupt_config() {
    let tmp = TempDir::new().expect("tempdir");
    std::fs::write(tmp.path().join("config.json"), "{not json").expect("corrupt config");
    // NOTE: with a corrupt config the privacy resolution itself fails —
    // the External arm must refuse, not fall open.
    let app = tauri_app_lib::make_test_app(tmp.path());
    let result = initialize_provider(tmp.path(), &external_config(), app.handle());
    assert!(result.is_err());
    assert_eq!(
        result.unwrap_err().to_string(),
        "privacy-mode-strict: external generation is disabled"
    );
}
```

(Adapt the `make_test_app` call shape to its actual signature at
`src-tauri/src/lib.rs:4472`; if it does not fit, follow whatever AppHandle
seam `provider_rollback.rs`'s neighbors use — the assertions above are the
contract.)

- [ ] **Step 2: Run to verify failure.** Expected: the first and third tests
      FAIL (no gate today — External builds under Strict), the second PASSES
      already.

- [ ] **Step 3: Implement.** In `initialize_provider_inner`'s
      `GenerationProviderKind::External` arm, BEFORE the URL validation
      (spec §4 T3.3 — gate ordering keeps the refusal message stable):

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

Note: `update_provider_with_brain_path`'s existing save-time refusal STAYS
(spec §4 T3.2 — defense in depth). Its duplicate resolution is accepted;
do not refactor it in this lane.

- [ ] **Step 4: Run to verify pass.** New tests PASS; full lib suite ≥
      baseline. `update_provider_rejects_external_in_strict_mode`
      (provider_rollback.rs) must still pass unchanged.

- [ ] **Step 5: Commit.**
      `git commit -am "feat(#363): refuse External provider build under strict privacy (fail-closed)"`

---

### Task 3: #363 item 4 — `set_privacy_mode` transitions `InferenceState`

**Files:**
- Modify: `src-tauri/src/lib.rs` (`set_privacy_mode` ~line 5359; new
  helper beside it)
- Modify: `src-tauri/src/inference/mod.rs` (expose a `pub(crate)` transition
  helper OR keep the logic in `lib.rs` using
  `initialize_provider_inner` made `pub(crate)`)
- Test: `src-tauri/tests/provider_privacy_gates.rs` (append)

**Interfaces:**
- Produces (testable seam — REQUIRED for the integration tests; do not
  bury the logic in the async command):

```rust
// inference/mod.rs
pub(crate) fn apply_privacy_transition(
    state: &InferenceState,
    new_mode: PrivacyMode,
    brain_dir: &Path,
) -> RebuiltProvider
// where RebuiltProvider is an enum the caller uses for events:
//   EvictedToUnconfigured | Rebuilt | Untouched
```

Behavior (spec §4 T2, byte-exact contract):
- `new_mode == Strict` AND installed provider is `External` → replace with
  `Unconfigured`, return `EvictedToUnconfigured`.
- `new_mode != Strict` AND installed provider is `Unconfigured` AND on-disk
  `generation.provider == External` → rebuild through
  `initialize_provider_inner` (External rebuild needs no AppHandle);
  success → `Rebuilt`, failure → leave `Unconfigured`, return
  `EvictedToUnconfigured` (it stays unconfigured — reuse the same variant
  or add `RebuildFailed`; pick one, document it here).
- EVERYTHING ELSE → `Untouched`. A `Sidecar` provider is NEVER torn down
  or respawned. An `External` provider under a mode that allows it is
  never touched. `Unconfigured` under Strict is never touched.

- [ ] **Step 1: Write the failing tests** (append to
      `provider_privacy_gates.rs`; construct `InferenceState` directly like
      `provider_rollback.rs` does):

```rust
#[test]
fn privacy_transition_evicts_external_on_strict() {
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
    assert!(matches!(outcome, /* EvictedToUnconfigured */));
}

#[test]
fn privacy_transition_leaves_sidecar_untouched() {
    // If constructing a live Sidecar provider in a test is impractical
    // (it owns a spawned process), pin the UNTouched contract at the
    // variant level instead: a Sidecar-typed state under Strict must hit
    // the Untouched arm. Use whatever construction the codebase's
    // existing sidecar tests use; if none exists, assert via a
    // unit-testable classification (state-variant match) and note it.
    // The NEVER-respawn rule is the pin: no initialize_provider call on
    // this path.
}

#[test]
fn privacy_transition_rebuilds_external_when_leaving_strict() {
    let tmp = TempDir::new().expect("tempdir");
    // On-disk config: provider = External, valid URL; privacy currently
    // Strict (so the state was legitimately evicted), then transition to
    // Connected:
    // write config with External generation block
    // privacy::write_privacy_mode(tmp.path(), PrivacyMode::Strict, true)
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let outcome = tauri_app_lib::inference::apply_privacy_transition(
        &state, PrivacyMode::Connected, tmp.path());
    assert!(matches!(
        *state.0.lock().unwrap(),
        GenerationProvider::External { .. }
    ));
    assert!(matches!(outcome, /* Rebuilt */));
}

#[test]
fn privacy_transition_leaves_unconfigured_alone_under_strict_without_disk_external() {
    let tmp = strict_brain();
    // on-disk generation = Unconfigured
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let _ = tauri_app_lib::inference::apply_privacy_transition(
        &state, PrivacyMode::Strict, tmp.path());
    assert!(matches!(
        *state.0.lock().unwrap(),
        GenerationProvider::Unconfigured
    ));
}
```

- [ ] **Step 2: Run to verify failure.** Expected: compile error / FAIL —
      `apply_privacy_transition` does not exist.

- [ ] **Step 3: Implement.** `apply_privacy_transition` per the contract
      above. On-disk read inside the helper:
      `BrainConfig::load_lenient(&brain_paths_for(brain_dir))` →
      `report.config.generation.provider`. A corrupt config on the
      leave-Strict path leaves the state `Unconfigured` (fail closed; no
      rebuild attempt from an unreadable config).

      Rewire `set_privacy_mode` (`lib.rs:5359`): add
      `inference: tauri::State<'_, InferenceState>` to the signature. After
      `set_privacy_mode_config` succeeds:

```rust
let outcome = tauri_app_lib::inference::apply_privacy_transition(
    &inference, privacy_state.mode, &brain_dir);
// Event rule (spec §4 T2): EvictedToUnconfigured emits NOTHING extra —
// the mode UI refreshes via the existing privacy-mode-changed emit
// below. Rebuilt emits provider-ready so the UI re-reads config:
if matches!(outcome, Rebuilt) {
    let _ = app.emit("provider-ready", ());
}
```

Keep the existing bridge stop/start and `privacy-mode-changed` emit
EXACTLY as they are.

- [ ] **Step 4: Run to verify pass.** New tests PASS; full lib suite ≥
      baseline.

- [ ] **Step 5: Commit.**
      `git commit -am "feat(#363): set_privacy_mode transitions InferenceState (sidecar-safe, silent eviction)"`

---

### Task 4: #363 item 3 — `generate_text` per-call gate

**Files:**
- Modify: `src-tauri/src/inference/mod.rs` (`generate_text` ~line 89)
- Test: `src-tauri/tests/provider_privacy_gates.rs` (append) + a pure
  unit test for the gate decision

**Interfaces:**
- Consumes: Task 2's failure contract (same refusal message).
- Produces: nothing new — `generate_text`'s existing signature and
  `provider-not-ready` semantics unchanged.

Design note (verified): `RouteInfo::Http` is shared by External and
Sidecar. Extract the decision into a pure function so both halves are
unit-testable without a live Sidecar process:

```rust
/// True when THIS call must be refused under the given mode. Only an
/// External (non-loopback by contract) route is ever privacy-gated; a
/// Sidecar route is loopback and proceeds under any mode.
fn call_refused(provider: &GenerationProvider, mode: PrivacyMode) -> bool {
    matches!(provider, GenerationProvider::External { .. })
        && !crate::privacy::allows_external_generation(mode)
}
```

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
    // Construct or classify per the codebase's existing sidecar test
    // seam; if a live process is impractical, construct the variant the
    // same way production does and drop the process via a test-only
    // constructor — the pin is: matches!(.., Sidecar) => false under
    // Strict.
    // assert!(!call_refused(&sidecar, PrivacyMode::Strict));
}
```

Integration (append to `provider_privacy_gates.rs`):

```rust
#[test]
fn generate_text_refuses_external_under_strict_without_network_call() {
    let tmp = strict_brain();
    let state = InferenceState(Mutex::new(GenerationProvider::External {
        base_url: "http://127.0.0.1:1/v1".into(), // unroutable port proves no call needed
        api_key: None,
        model_name: "m".into(),
    }));
    // Call the command through its plain-fn seam (tauri commands are
    // plain async fns; see how existing tests invoke commands directly).
    let err = tauri::async_runtime::block_on(
        tauri_app_lib::inference::generate_text("sys".into(), "usr".into(), state_into(&state)),
    )
    .unwrap_err();
    assert_eq!(err, "privacy-mode-strict: external generation is disabled");
}
```

(If the `State<'_, InferenceState>` extract needs the tauri test harness,
use `make_test_app` + `app.state::<InferenceState>()` after installing the
provider into the managed state — mirror whatever the existing command-level
tests do. The assertion contract above is the deliverable.)

- [ ] **Step 2: Run to verify failure.** The strict-refusal test FAILS
      (today the call POSTs).

- [ ] **Step 3: Implement.** In `generate_text`, resolve the mode BEFORE
      building the request, only when the installed provider is External:

```rust
let external_route = {
    let guard = state.0.lock().unwrap();
    match &*guard {
        GenerationProvider::Unconfigured => return Err("provider-not-ready".to_string()),
        GenerationProvider::Sidecar { .. } => None, // loopback: never gated
        GenerationProvider::External { base_url, api_key, model_name } => {
            Some((base_url.clone(), api_key.clone(), model_name.clone()))
        }
    }
};
if external_route.is_some() {
    let paths = crate::retrieval::resolve_brain_paths();
    let mode = match crate::privacy::resolve_privacy_state(
        &paths.brain_dir,
        &crate::cloud_bridge::pairing::KeyringPairingTokenStore,
    ) {
        Ok(s) => s.mode,
        Err(_) => crate::privacy::PrivacyMode::Strict, // fail closed
    };
    if !crate::privacy::allows_external_generation(mode) {
        return Err("privacy-mode-strict: external generation is disabled".to_string());
    }
}
// …existing route/request build continues; use the cloned External triple
// or re-take route_info() as today…
```

Keep the lock scope exactly as today (clone under lock, network outside
the lock).

- [ ] **Step 4: Run to verify pass.** New tests PASS; full lib suite ≥
      baseline.

- [ ] **Step 5: Commit.**
      `git commit -am "feat(#363): per-call privacy gate on generate_text (external-only, fail-closed)"`

---

### Task 5: Lane verification (no new code)

- [ ] Full src-tauri lib gate through heavy-build, serial:
      `cargo test --manifest-path src-tauri/Cargo.toml --lib --features
      test-utils -j 2 -- --test-threads=1` — record real counts vs the
      2126/0/2 baseline in the ledger.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml --test
      provider_privacy_gates --test provider_rollback --test panel_api_key
      --test areas_carrier` — all pass.
- [ ] `git status --short` clean (no uncommitted remnants).
- [ ] Sweep: `grep -rn "llm_generation_privacy_blocked" src-tauri/` → zero
      hits; `grep -rn "privacy-mode-strict: external generation is
      disabled" src-tauri/src` → all sites byte-identical.
- [ ] Ledger updated; hand the branch to the independent reviewer.
