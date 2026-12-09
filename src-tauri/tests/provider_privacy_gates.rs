use std::sync::Mutex;
use tauri_app_lib::config::BrainConfig;
use tauri_app_lib::inference::config::{GenerationConfig, GenerationProviderKind};
use tauri_app_lib::inference::{
    initialize_provider_headless, update_provider_with_brain_path, GenerationProvider,
    InferenceState,
};
use tauri_app_lib::privacy::{self, PrivacyMode};
use tempfile::TempDir;

mod helpers;
use helpers::strict_brain;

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
    let err =
        update_provider_with_brain_path(tmp.path(), external_config(), &state, None).unwrap_err();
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
use tauri_app_lib::inference::PrivacyTransitionOutcome;
use tauri_app_lib::retrieval::brain_paths_for;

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
        process: SidecarProcess { port, child },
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
    let outcome =
        tauri_app_lib::inference::apply_privacy_transition(&state, PrivacyMode::Strict, tmp.path());
    assert!(matches!(
        *state.0.lock().unwrap(),
        GenerationProvider::Unconfigured
    ));
    assert!(matches!(
        outcome,
        PrivacyTransitionOutcome::EvictedToUnconfigured
    ));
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
    let outcome =
        tauri_app_lib::inference::apply_privacy_transition(&state, PrivacyMode::Strict, tmp.path());
    let guard = state.0.lock().unwrap();
    match &*guard {
        GenerationProvider::Sidecar { process, .. } => {
            assert_eq!(
                process.port, initial_port,
                "same port = same process, no respawn"
            );
        }
        // NOTE: GenerationProvider derives NO Debug (deliberate — it
        // carries api_key; adding Debug would leak keys into logs). Use a
        // plain panic message; never add #[derive(Debug)] in this lane.
        _ => panic!("sidecar must survive the privacy transition"),
    }
    drop(guard);
    assert!(matches!(outcome, PrivacyTransitionOutcome::Untouched));
}

#[test]
fn privacy_transition_rebuilds_external_when_leaving_refusing_mode() {
    let tmp = TempDir::new().expect("tempdir");
    // On-disk generation = External with a valid URL, and the mode on
    // disk must ALREADY be the NEW mode (Connected) — the precondition
    // mirrors production, where set_privacy_mode_config persists before
    // the helper runs. The phase-3 re-check reads the resolved brain, so
    // the resolution must point at THIS tmp brain.
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    write_external_generation(tmp.path());
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(tmp.path().as_os_str())),
            ("CURATED_BRAIN_CONFIG", None),
            ("CURATED_BRAIN_DB", None),
        ],
        || {
            let outcome = tauri_app_lib::inference::apply_privacy_transition(
                &state,
                PrivacyMode::Connected,
                tmp.path(),
            );
            assert!(matches!(
                *state.0.lock().unwrap(),
                GenerationProvider::External { .. }
            ));
            assert!(matches!(outcome, PrivacyTransitionOutcome::Rebuilt));
        },
    );
}

#[test]
fn privacy_transition_leaves_unconfigured_alone_under_strict() {
    let tmp = strict_brain();
    let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let outcome =
        tauri_app_lib::inference::apply_privacy_transition(&state, PrivacyMode::Strict, tmp.path());
    assert!(matches!(
        *state.0.lock().unwrap(),
        GenerationProvider::Unconfigured
    ));
    assert!(matches!(outcome, PrivacyTransitionOutcome::Untouched));
}

#[test]
fn privacy_transition_rebuild_failure_is_rebuild_failed() {
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    // On-disk External config with an EMPTY external_url →
    // initialize_provider_inner fails → state stays Unconfigured, outcome
    // is RebuildFailed (distinct from Untouched).
    let paths = brain_paths_for(tmp.path());
    let mut cfg = BrainConfig::load_lenient(&paths)
        .expect("config loads")
        .config;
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
    assert!(matches!(outcome, PrivacyTransitionOutcome::RebuildFailed));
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
    assert!(matches!(outcome, PrivacyTransitionOutcome::RebuildFailed));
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
    // No worker running in this seam test (#393 W8.4 added the parameter).
    let outbox = tauri_app_lib::OutboxWorkerState(Mutex::new(None));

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
                &outbox,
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
                &outbox,
                &tokens,
                app.handle(),
            )
            .await
            .expect("connected set");
            assert!(res.state.chosen);
            assert_eq!(res.state.mode, "connected");
            assert!(
                matches!(
                    *inference.0.lock().unwrap(),
                    GenerationProvider::External { .. }
                ),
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

/// #393 AC8.5 — flipping to Strict stops a running outbox worker, leaves its
/// pending rows untouched, and does NOT emit `outbox-worker-stopped` (the
/// frontend would read that as "stop queuing").
#[cfg(feature = "test-utils")]
#[test]
fn set_privacy_mode_strict_stops_the_outbox_worker_and_keeps_pending_rows() {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    use tauri::Listener;
    use tauri_app_lib::cloud_bridge::pairing::PairingTokenStore;
    use tauri_app_lib::outbox::postgres::spawn_postgres_worker;
    use tauri_app_lib::outbox::OutboxConfig;
    use tauri_app_lib::{set_privacy_mode_inner, OutboxWorkerState};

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

    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    let sqlite = tmp.path().join("outbox.db");
    let rows = |path: &std::path::Path| -> Vec<(String, String, i64)> {
        let conn = rusqlite::Connection::open(path).expect("open");
        let mut stmt = conn
            .prepare("SELECT id, payload, created_at FROM outbox ORDER BY id")
            .expect("prepare");
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .expect("query")
            .map(|r| r.expect("row"))
            .collect()
    };
    rusqlite::Connection::open(&sqlite)
        .expect("open")
        .execute_batch(
            "CREATE TABLE outbox (
                id TEXT PRIMARY KEY, entity_id TEXT NOT NULL, table_name TEXT NOT NULL,
                record_id TEXT NOT NULL, operation TEXT NOT NULL, payload TEXT NOT NULL,
                created_at INTEGER NOT NULL);
             INSERT INTO outbox VALUES ('e1','tier_fact','entries','r1','INSERT','{}',1);",
        )
        .expect("seed");
    let before = rows(&sqlite);

    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(tmp.path().as_os_str())),
            ("CURATED_BRAIN_CONFIG", None),
            ("CURATED_BRAIN_DB", None),
        ],
        || {
            let app = tauri_app_lib::make_test_app(tmp.path());
            let stopped = std::sync::Arc::new(AtomicUsize::new(0));
            {
                let stopped = stopped.clone();
                app.listen_any("outbox-worker-stopped", move |_| {
                    stopped.fetch_add(1, Relaxed);
                });
            }
            // A closed port: the worker stays alive in its retry loop.
            let handle = spawn_postgres_worker(
                OutboxConfig {
                    sqlite_path: sqlite.clone(),
                    db_url: "postgres://u:p@127.0.0.1:9/db".into(),
                    poll_interval_ms: 100,
                    ..OutboxConfig::default()
                },
                None,
            )
            .expect("spawns under Connected");
            assert!(!handle.is_finished());
            let outbox = OutboxWorkerState(Mutex::new(Some(handle)));
            let inference = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
            let bridge_state = tauri_app_lib::CloudBridgeState(Mutex::new(None));
            let lifecycle = tauri_app_lib::CloudBridgeLifecycle(tokio::sync::Mutex::new(()));

            tauri::async_runtime::block_on(set_privacy_mode_inner(
                "strict".to_string(),
                tmp.path(),
                &inference,
                &bridge_state,
                &lifecycle,
                &outbox,
                &FakeTokenStore,
                app.handle(),
            ))
            .expect("strict set");

            assert!(
                outbox.0.lock().unwrap().is_none(),
                "the running worker was stopped and removed"
            );
            assert_eq!(stopped.load(Relaxed), 0, "no outbox-worker-stopped");
        },
    );
    assert_eq!(rows(&sqlite), before, "pending rows survive unchanged");
}

/// #393 W8.4 (T4 gate-review MAJOR 2, spec §11 non-goal) — flipping BACK
/// to a non-Strict mode does NOT live-start the worker: R4 rules only the
/// live stop; the worker starts when the app next starts. The rows queued
/// during Strict stay pending (never dropped, never failed) and
/// `outbox_is_configured` reads false until that restart. Live-start is an
/// owner spec amendment if ever wanted — this test pins the §11 behavior.
#[cfg(feature = "test-utils")]
#[test]
fn set_privacy_mode_does_not_live_start_the_outbox_worker_when_leaving_strict() {
    use std::sync::Mutex;
    use tauri_app_lib::cloud_bridge::pairing::PairingTokenStore;
    use tauri_app_lib::inference::GenerationProvider;
    use tauri_app_lib::inference::InferenceState;
    use tauri_app_lib::outbox::OutboxWorkerState;
    use tauri_app_lib::privacy::PrivacyMode;
    use tauri_app_lib::{outbox_is_configured_inner, set_privacy_mode_inner};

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

    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Strict, true).expect("privacy mode");
    let inference = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
    let bridge_state = tauri_app_lib::CloudBridgeState(Mutex::new(None));
    let lifecycle = tauri_app_lib::CloudBridgeLifecycle(tokio::sync::Mutex::new(()));
    let outbox = OutboxWorkerState(Mutex::new(None));

    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(tmp.path().as_os_str())),
            ("CURATED_BRAIN_CONFIG", None),
            ("CURATED_BRAIN_DB", None),
            // DATABASE_URL configured: even with the env present, the flip
            // away from Strict must NOT spawn (spec §11 non-goal).
            (
                "DATABASE_URL",
                Some(std::ffi::OsStr::new("postgres://u:***@127.0.0.1:9/db")),
            ),
        ],
        || {
            let app = tauri_app_lib::make_test_app(tmp.path());

            tauri::async_runtime::block_on(set_privacy_mode_inner(
                "connected".to_string(),
                tmp.path(),
                &inference,
                &bridge_state,
                &lifecycle,
                &outbox,
                &FakeTokenStore,
                app.handle(),
            ))
            .expect("connected set");

            let live = {
                let guard = outbox.0.lock().unwrap();
                guard.as_ref().map(|h| !h.is_finished())
            };
            assert_eq!(
                live, None,
                "no live worker spawned on a flip away from Strict (spec §11)"
            );
            assert!(
                !outbox_is_configured_inner(&outbox),
                "no handle and not Strict -> configured reads false; restart required"
            );
        },
    );
}

#[cfg(feature = "test-utils")]
#[test]
fn acknowledge_ephemeral_seam_persists_and_emits_privacy_mode_changed() {
    use tauri::Listener;
    use tauri_app_lib::cloud_bridge::pairing::PairingTokenStore;
    use tauri_app_lib::make_test_app;

    // The keyring pairing store is GLOBAL (see the set_privacy_mode seam
    // note) — inject a fake so the seam test never touches the keyring.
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

    // Start state: Connected, chosen, ephemeral disclosure NOT acknowledged.
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, true).expect("privacy mode");
    let before = privacy::read_privacy_config(tmp.path()).expect("read config");
    assert!(!before.ephemeral_disclosure_acknowledged);

    let app = make_test_app(tmp.path());
    let events = std::sync::Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
    {
        let events = events.clone();
        app.listen_any("privacy-mode-changed", move |e| {
            // Event::payload() is &str on this tauri version (E0308 on
            // macOS CI when this was from_slice).
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(e.payload()) {
                events.lock().unwrap().push(v);
            }
        });
    }

    tauri_app_lib::acknowledge_ephemeral_disclosure_inner(
        tmp.path(),
        &FakeTokenStore,
        app.handle(),
    )
    .expect("ack seam");

    // Persisted: the ack flag is true on disk after the call.
    let after = privacy::read_privacy_config(tmp.path()).expect("read config");
    assert!(after.ephemeral_disclosure_acknowledged);

    // Emitted: exactly one privacy-mode-changed, and its payload carries
    // the refreshed ack flag (#463 — mounted usePrivacyMode consumers
    // refresh only via this event).
    let got = events.lock().unwrap().clone();
    assert_eq!(
        got.len(),
        1,
        "exactly one privacy-mode-changed on ack, got {got:?}"
    );
    assert_eq!(
        got[0]["ephemeral_disclosure_acknowledged"],
        serde_json::json!(true)
    );
    assert_eq!(got[0]["mode"], serde_json::json!("connected"));
    assert_eq!(got[0]["chosen"], serde_json::json!(true));
}

#[cfg(feature = "test-utils")]
#[test]
fn acknowledge_ephemeral_seam_swallows_resolve_failure_and_stays_ok() {
    use tauri::Listener;
    use tauri_app_lib::cloud_bridge::pairing::PairingTokenStore;
    use tauri_app_lib::make_test_app;

    // The best-effort resolve contract (T1.5 r1 minor 3, pinned per T3
    // cycle-1 minor 6): a keyring read failure on the resolve path (the
    // !chosen upgrade path's shape — resolve_privacy_state calls get()
    // exactly there) must NOT fail the command, because the ack is already
    // on disk once the write lands. The seam logs and returns Ok WITHOUT
    // the refresh emit.
    struct FailingTokenStore;
    impl PairingTokenStore for FailingTokenStore {
        fn get(&self) -> anyhow::Result<Option<String>> {
            Err(anyhow::anyhow!("keyring unavailable"))
        }
        fn set(&self, _token: &str) -> anyhow::Result<()> {
            Ok(())
        }
        fn delete(&self) -> anyhow::Result<()> {
            Ok(())
        }
    }

    // Start state: Connected reported but chosen=false, so the resolve
    // path consults the token store and hits the injected failure.
    let tmp = TempDir::new().expect("tempdir");
    privacy::write_privacy_mode(tmp.path(), PrivacyMode::Connected, false).expect("privacy mode");

    let app = make_test_app(tmp.path());
    let events = std::sync::Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
    {
        let events = events.clone();
        app.listen_any("privacy-mode-changed", move |e| {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(e.payload()) {
                events.lock().unwrap().push(v);
            }
        });
    }

    let result = tauri_app_lib::acknowledge_ephemeral_disclosure_inner(
        tmp.path(),
        &FailingTokenStore,
        app.handle(),
    );

    // Command contract fulfilled: the ack write landed, so the result is Ok.
    assert!(
        result.is_ok(),
        "resolve failure must not fail the command: {result:?}"
    );
    let after = privacy::read_privacy_config(tmp.path()).expect("read config");
    assert!(after.ephemeral_disclosure_acknowledged);
    // Best-effort resolve: no refresh emit on a resolve failure.
    let got = events.lock().unwrap().clone();
    assert!(
        got.is_empty(),
        "no privacy-mode-changed on resolve failure, got {got:?}"
    );
}
