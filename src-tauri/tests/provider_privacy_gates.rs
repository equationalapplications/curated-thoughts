use std::sync::Mutex;
use tauri_app_lib::config::BrainConfig;
use tauri_app_lib::inference::config::{GenerationConfig, GenerationProviderKind};
use tauri_app_lib::inference::{
    initialize_provider_headless, update_provider_with_brain_path, GenerationProvider,
    InferenceState,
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
    let err = match initialize_provider_headless(tmp.path(), &external_config()) {
        Err(e) => e,
        Ok(_) => panic!("expected refusal under Strict"),
    };
    assert_eq!(
        err.to_string(),
        "privacy-mode-strict: external generation is disabled"
    );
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
    let err = match result {
        Err(e) => e,
        Ok(_) => panic!("expected fail-closed refusal"),
    };
    assert_eq!(
        err.to_string(),
        "privacy-mode-strict: external generation is disabled"
    );
}

#[test]
fn update_provider_rejects_external_under_strict_round_trip() {
    // spec §6.2: the existing save-time gate still holds after Task 2.
    let tmp = strict_brain();
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let err = update_provider_with_brain_path(tmp.path(), external_config(), &state, None)
        .unwrap_err();
    assert!(err.contains("privacy-mode-strict"));
    // (T4 r1 m9) The refused save must leave the state Unconfigured —
    // the gate fires BEFORE any provider is installed.
    assert!(
        matches!(*state.0.lock().unwrap(), GenerationProvider::Unconfigured),
        "refused save must leave the state Unconfigured (spec §6.2)"
    );
}

// ---------------------------------------------------------------------------
// Task 3 — `apply_privacy_transition` + `set_privacy_mode_inner` (spec §T2)
// ---------------------------------------------------------------------------

use tauri_app_lib::inference::sidecar::SidecarProcess;
use tauri_app_lib::inference::RebuiltProvider;
use tauri_app_lib::retrieval::BrainPaths;

fn brain_paths_for(brain_dir: &std::path::Path) -> BrainPaths {
    BrainPaths {
        brain_dir: brain_dir.to_path_buf(),
        config_path: brain_dir.join("config.json"),
        db_path: brain_dir.join("brain.db"),
    }
}

/// Writes the External generation block on disk (config.json), as the
/// update_provider path does: load lenient, overlay generation, write.
fn write_external_generation(brain_dir: &std::path::Path) {
    let paths = brain_paths_for(brain_dir);
    let mut cfg = BrainConfig::load_lenient(&paths)
        .expect("config loads")
        .config;
    cfg.generation = external_config();
    cfg.write(&paths).expect("write config");
}

fn trivial_sidecar() -> GenerationProvider {
    // impl review r1 minor 4: never assume a hard-coded port is unbound —
    // pick one that IS free so the route test cannot hang on a listener.
    let port = portpicker::pick_unused_port().expect("no free TCP port for test sidecar");
    // (T4 r1 m8) `sleep` is a Unix binary; CI runs rust on ubuntu/macOS
    // only, and the shipped Windows app does not build test targets.
    let child = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("spawn sleep");
    GenerationProvider::Sidecar {
        process: SidecarProcess {
            port,
            child,
        },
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
        &state,
        PrivacyMode::Strict,
        tmp.path(),
    );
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
    let initial_port = match &*state.0.lock().unwrap() {
        GenerationProvider::Sidecar { process, .. } => process.port,
        _ => panic!("trivial_sidecar must build a Sidecar"),
    };
    let outcome = tauri_app_lib::inference::apply_privacy_transition(
        &state,
        PrivacyMode::Strict,
        tmp.path(),
    );
    let guard = state.0.lock().unwrap();
    match &*guard {
        GenerationProvider::Sidecar { process, .. } => {
            assert_eq!(process.port, initial_port, "same port = same process, no respawn");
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
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    write_external_generation(tmp.path());
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let outcome = tauri_app_lib::inference::apply_privacy_transition(
        &state,
        PrivacyMode::Connected,
        tmp.path(),
    );
    assert!(matches!(
        *state.0.lock().unwrap(),
        GenerationProvider::External { .. }
    ));
    assert!(matches!(outcome, RebuiltProvider::Rebuilt));
}

#[test]
fn privacy_transition_leaves_unconfigured_alone_under_strict() {
    let tmp = strict_brain();
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let outcome = tauri_app_lib::inference::apply_privacy_transition(
        &state,
        PrivacyMode::Strict,
        tmp.path(),
    );
    assert!(matches!(
        *state.0.lock().unwrap(),
        GenerationProvider::Unconfigured
    ));
    assert!(matches!(outcome, RebuiltProvider::Untouched));
}

#[test]
fn privacy_transition_rebuild_failure_is_rebuild_failed() {
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    // On-disk External config with an EMPTY external_url →
    // initialize_provider_inner fails → state stays Unconfigured, outcome
    // is RebuildFailed (distinct from Untouched).
    let paths = brain_paths_for(tmp.path());
    let mut cfg = BrainConfig::load_lenient(&paths).expect("config loads").config;
    cfg.generation = GenerationConfig {
        provider: GenerationProviderKind::External,
        model_path: None,
        model_name: Some("gpt-test".to_string()),
        external_url: Some(String::new()),
        api_key: Some("sk-test".to_string()),
        timeout_secs: None,
    };
    cfg.write(&paths).expect("write config");
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let outcome = tauri_app_lib::inference::apply_privacy_transition(
        &state,
        PrivacyMode::Connected,
        tmp.path(),
    );
    assert!(matches!(
        *state.0.lock().unwrap(),
        GenerationProvider::Unconfigured
    ));
    assert!(matches!(outcome, RebuiltProvider::RebuildFailed));
}

#[test]
fn privacy_transition_corrupt_config_on_leave_fails_closed() {
    // A corrupt config on the leave path leaves the state Unconfigured
    // (fail closed; no rebuild attempt from an unreadable config) →
    // RebuildFailed.
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    std::fs::write(tmp.path().join("config.json"), "{not json").expect("corrupt config");
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let outcome = tauri_app_lib::inference::apply_privacy_transition(
        &state,
        PrivacyMode::Connected,
        tmp.path(),
    );
    assert!(matches!(
        *state.0.lock().unwrap(),
        GenerationProvider::Unconfigured
    ));
    assert!(matches!(outcome, RebuiltProvider::RebuildFailed));
}

// ---------------------------------------------------------------------------
// Task 4 — `generate_text` per-call gate: `generate_text_inner` (spec §T4)
// ---------------------------------------------------------------------------

use tauri_app_lib::inference::generate_text_inner;

#[tokio::test]
async fn generate_text_refuses_external_under_strict_without_network_call() {
    let tmp = strict_brain();
    let state = InferenceState(Mutex::new(GenerationProvider::External {
        base_url: "http://127.0.0.1:1/v1".into(), // unroutable port proves no call needed
        api_key: None,
        model_name: "m".into(),
    }));
    let err = generate_text_inner("sys".into(), "usr".into(), &state, tmp.path())
        .await
        .unwrap_err();
    assert_eq!(err, "privacy-mode-strict: external generation is disabled");
}

#[tokio::test]
async fn generate_text_proceeds_external_under_connected() {
    // spec §6.3: TcpListener stub bound on 127.0.0.1, base_url pointed at
    // it; the pin is the REQUEST is made under a mode that allows external
    // (listener accepts one connection; the returned error for a stub body
    // is fine).
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let port = listener.local_addr().expect("addr").port();
    let accepted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let accepted_clone = accepted.clone();
    let handle = std::thread::spawn(move || {
        if listener.accept().is_ok() {
            accepted_clone.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
    let state = InferenceState(Mutex::new(GenerationProvider::External {
        base_url: format!("http://127.0.0.1:{port}/v1"),
        api_key: None,
        model_name: "m".into(),
    }));
    // The stub never answers with a valid body, so the call errors — that
    // is fine; the pin is that the connection was attempted and accepted.
    let _ = generate_text_inner("sys".into(), "usr".into(), &state, tmp.path()).await;
    // (T4 r1 m2) Poll with a deadline instead of joining blind: if the
    // gate ever wrongly refuses, nothing accepts and a bare join would
    // HANG the serial CI runner to its job timeout instead of failing.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !accepted.load(std::sync::atomic::Ordering::Relaxed)
        && std::time::Instant::now() < deadline
    {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    handle.join().expect("stub thread");
    assert!(
        accepted.load(std::sync::atomic::Ordering::Relaxed),
        "request must reach the stub under Connected (gate must not refuse)"
    );
}

#[tokio::test]
async fn generate_text_refuses_on_corrupt_config_fail_closed() {
    let tmp = TempDir::new().expect("tempdir");
    std::fs::write(tmp.path().join("config.json"), "{not json").expect("corrupt config");
    let state = InferenceState(Mutex::new(GenerationProvider::External {
        base_url: "https://api.example.com/v1".into(),
        api_key: None,
        model_name: "m".into(),
    }));
    let err = generate_text_inner("sys".into(), "usr".into(), &state, tmp.path())
        .await
        .unwrap_err();
    assert_eq!(err, "privacy-mode-strict: external generation is disabled");
}

#[tokio::test]
async fn generate_text_refuses_when_privacy_block_missing_fail_closed() {
    // (impl review r3 minor 6) The parseable-but-privacy-less config is the
    // exact case the fallback trace was added for: load_lenient SUCCEEDS
    // with `privacy_missing=true`, the unchosen mode reads as Strict
    // (fail-closed), and an installed External provider must be refused
    // without any network call (unroutable port proves none is made).
    let tmp = TempDir::new().expect("tempdir");
    std::fs::write(
        tmp.path().join("config.json"),
        r#"{"generation": {"provider": "external", "external_url": "https://api.example.com/v1", "model_name": "m"}}"#,
    )
    .expect("write config");
    let state = InferenceState(Mutex::new(GenerationProvider::External {
        base_url: "http://127.0.0.1:1/v1".into(),
        api_key: None,
        model_name: "m".into(),
    }));
    let err = generate_text_inner("sys".into(), "usr".into(), &state, tmp.path())
        .await
        .unwrap_err();
    assert_eq!(err, "privacy-mode-strict: external generation is disabled");
}

#[tokio::test]
async fn generate_text_sidecar_route_proceeds_under_strict() {
    // spec §6.6: Sidecar provider installed, Strict on disk. The sidecar
    // port is UNBOUND so the route attempt fails with connection refused —
    // the pin is the error is NOT the privacy refusal message (Sidecar is
    // loopback and proceeds under any mode).
    let tmp = strict_brain();
    let state = InferenceState(Mutex::new(trivial_sidecar()));
    let err = generate_text_inner("sys".into(), "usr".into(), &state, tmp.path())
        .await
        .unwrap_err();
    assert_ne!(
        err, "privacy-mode-strict: external generation is disabled",
        "Sidecar must NOT be privacy-refused under Strict"
    );
}

#[cfg(feature = "test-utils")]
#[test]
fn set_privacy_mode_seam_transitions_state_and_pins_events() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    use tauri::Listener;

    use tauri_app_lib::cloud_bridge::pairing::PairingTokenStore;
    use tauri_app_lib::set_privacy_mode_inner;

    // r4 BLOCKER: the keyring pairing store is GLOBAL, not brain-scoped —
    // a tmp brain does NOT isolate it, and a Strict transition calls
    // token_store.delete(). NEVER construct KeyringPairingTokenStore here.
    struct FakeTokenStore;
    impl PairingTokenStore for FakeTokenStore {
        fn get(&self) -> anyhow::Result<Option<String>> {
            Ok(None)
        }
        fn set(&self, _token: &str) -> anyhow::Result<()> {
            Ok(())
        }
        fn delete(&self) -> anyhow::Result<()> {
            Ok(())
        }
    }

    // Start state: Connected on disk with an External generation config,
    // and an External provider installed in the local InferenceState —
    // otherwise the Strict leg has nothing to evict (r4 nit).
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    write_external_generation(tmp.path());
    let inference = InferenceState(Mutex::new(GenerationProvider::External {
        base_url: "https://api.example.com/v1".into(),
        api_key: Some("sk-test".into()),
        model_name: "gpt-test".into(),
    }));
    let bridge_state = tauri_app_lib::CloudBridgeState(std::sync::Mutex::new(None));
    let lifecycle = tauri_app_lib::CloudBridgeLifecycle(tokio::sync::Mutex::new(()));
    let tokens = FakeTokenStore;

    // Isolation for the brain-dir side (get_brain_dir_inner falls back
    // to ~/.brain — pin it). temp-env 0.3 has NO async feature, so the
    // guard is SYNC and the async body runs via block_on.
    temp_env::with_var("CURATED_BRAIN_DIR", Some(tmp.path()), || {
        let app = tauri_app_lib::make_test_app(tmp.path());
        let ready_count = std::sync::Arc::new(AtomicUsize::new(0));
        let error_count = std::sync::Arc::new(AtomicUsize::new(0));
        {
            let ready = ready_count.clone();
            app.listen_any("provider-ready", move |_| {
                ready.fetch_add(1, Relaxed);
            });
        }
        {
            let errors = error_count.clone();
            app.listen_any("provider-error", move |_| {
                errors.fetch_add(1, Relaxed);
            });
        }
        tauri::async_runtime::block_on(async {
            // Leg 1 — Strict via the INNER seam (fake store): eviction is
            // SILENT (no provider-ready, no provider-error).
            let res = set_privacy_mode_inner(
                "strict".to_string(),
                tmp.path(),
                &inference,
                &bridge_state,
                &lifecycle,
                &tokens,
                app.handle(),
            )
            .await
            .expect("strict set");
            assert!(res.state.chosen);
            assert_eq!(res.state.mode, "strict");
            assert!(matches!(
                *inference.0.lock().unwrap(),
                GenerationProvider::Unconfigured
            ));
            assert_eq!(ready_count.load(Relaxed), 0, "eviction emits NOTHING");
            assert_eq!(error_count.load(Relaxed), 0, "eviction is NOT an error");

            // Leg 2 — Connected via the same seam (rebuild path): inference
            // serves External again and provider-ready fired EXACTLY once.
            let res = set_privacy_mode_inner(
                "connected".to_string(),
                tmp.path(),
                &inference,
                &bridge_state,
                &lifecycle,
                &tokens,
                app.handle(),
            )
            .await
            .expect("connected set");
            assert!(res.state.chosen);
            assert_eq!(res.state.mode, "connected");
            assert!(
                matches!(*inference.0.lock().unwrap(), GenerationProvider::External { .. }),
                "provider rebuilt to External after leaving Strict"
            );
            assert_eq!(
                ready_count.load(Relaxed),
                1,
                "exactly one provider-ready on rebuild"
            );
            assert_eq!(error_count.load(Relaxed), 0);
        });
    });
}
