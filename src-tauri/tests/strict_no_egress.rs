//! #393 W8 — the no-egress battery and tripwire (INTENT rule 11: under Strict
//! nothing leaves the machine).
//!
//! Known set covered by the spec's survey table (W8.1): #393 plus #363
//! items 1–4 (provider build refusal, startup refusal, call refusal, and
//! eviction on a mode flip).
//!
//! Each remote target is a non-blocking `TcpListener` on `127.0.0.1:0`; the
//! proof is the typed refusal AND zero accepted connections. Survey rows not
//! exercised here: row 2 (`probe_endpoint_for` is private; pinned by AC2.9)
//! and row 6 (the existing completer-gate tests). Row 13's real MCP-binary
//! case lives in `tools/tests/strict_no_egress_mcp.rs`, because only the
//! tools crate can launch that binary.

mod helpers;

use helpers::{strict_brain, write_privacy_mode};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri_app_lib::embedder::{self, EmbedProfile, ExternalEmbedProfile};
use tauri_app_lib::inference::config::{GenerationConfig, GenerationProviderKind};
use tauri_app_lib::inference::{self, GenerationProvider, InferenceState};
use tauri_app_lib::outbox::postgres::spawn_postgres_worker;
use tauri_app_lib::outbox::{OutboxConfig, OutboxEvent, OutboxWorker, Sink};
use tauri_app_lib::privacy::PrivacyMode;
use tauri_app_lib::{outbox_is_configured_inner, start_outbox_worker_inner};
use tauri_app_lib::{OutboxWorkerState, StartOutboxWorkerResult};
use tempfile::TempDir;

// ── harness ─────────────────────────────────────────────────────────────

/// A "remote target": any accepted connection is egress.
struct Trap(TcpListener);

impl Trap {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        Trap(listener)
    }

    fn port(&self) -> u16 {
        self.0.local_addr().expect("addr").port()
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port())
    }

    fn db_url(&self) -> String {
        format!("postgres://u:p@127.0.0.1:{}/db", self.port())
    }

    /// Drain and count pending connections (each is dropped, i.e. closed).
    fn accepted(&self) -> usize {
        std::iter::from_fn(|| self.0.accept().ok()).count()
    }
}

/// Restores the process cwd on drop.
struct Cwd(PathBuf);

impl Cwd {
    fn enter(dir: &Path) -> Self {
        let previous = std::env::current_dir().expect("cwd");
        std::env::set_current_dir(dir).expect("chdir");
        Cwd(previous)
    }
}

impl Drop for Cwd {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.0);
    }
}

/// Run `f` against `brain`: `CURATED_BRAIN_DIR` points at it, the embed stub
/// and every redirect are unset, and the cwd is inside the temp brain so the
/// FastEmbed legacy-cache migration can never move a developer's real
/// `src-tauri/.fastembed_cache`. `temp_env`'s global lock serializes tests.
fn in_brain<T>(brain: &Path, extra: &[(&str, Option<String>)], f: impl FnOnce() -> T) -> T {
    let mut vars: Vec<(String, Option<String>)> = [
        "CURATED_BRAIN_CONFIG",
        "CURATED_BRAIN_DB",
        "CURATED_EMBED_STUB",
        "CURATED_EMBED_COUNT_FILE",
        "DATABASE_URL",
        "HF_HOME",
        "HF_ENDPOINT",
        "OLLAMA_HOST",
    ]
    .iter()
    .map(|k| (k.to_string(), None))
    .collect();
    vars.push((
        "CURATED_BRAIN_DIR".into(),
        Some(brain.to_string_lossy().into_owned()),
    ));
    for (key, value) in extra {
        vars.retain(|(k, _)| k != key);
        vars.push((key.to_string(), value.clone()));
    }
    temp_env::with_vars(vars, || {
        let cwd = brain.join("cwd");
        std::fs::create_dir_all(&cwd).expect("cwd dir");
        let _cwd = Cwd::enter(&cwd);
        f()
    })
}

fn external_profile(trap: &Trap) -> EmbedProfile {
    EmbedProfile::External {
        profile: ExternalEmbedProfile {
            base_url: format!("{}/api/v1", trap.url()),
            model: "m".into(),
            api_key: Some("k".into()),
        },
    }
}

const OUTBOX_DDL: &str = "CREATE TABLE outbox (
    id TEXT PRIMARY KEY, entity_id TEXT NOT NULL, table_name TEXT NOT NULL,
    record_id TEXT NOT NULL, operation TEXT NOT NULL, payload TEXT NOT NULL,
    created_at INTEGER NOT NULL);
 INSERT INTO outbox VALUES ('e1','tier_fact','entries','r1','INSERT','{}',1);
 INSERT INTO outbox VALUES ('e2','tier_fact','entries','r2','INSERT','{}',2);";

fn seed_outbox(dir: &Path) -> PathBuf {
    let path = dir.join("outbox.db");
    rusqlite::Connection::open(&path)
        .expect("open")
        .execute_batch(OUTBOX_DDL)
        .expect("seed");
    path
}

fn outbox_rows(path: &Path) -> i64 {
    rusqlite::Connection::open(path)
        .expect("open")
        .query_row("SELECT COUNT(*) FROM outbox", [], |r| r.get(0))
        .expect("count")
}

fn outbox_config(sqlite_path: PathBuf, db_url: String) -> OutboxConfig {
    OutboxConfig {
        sqlite_path,
        db_url,
        poll_interval_ms: 100,
        ..OutboxConfig::default()
    }
}

struct CountingSink(Arc<AtomicUsize>);

impl Sink for CountingSink {
    async fn insert_event(&self, _event: &OutboxEvent) -> anyhow::Result<()> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

// ── rows 1, 9: embedding ────────────────────────────────────────────────

#[test]
fn row1_external_embed_batch_and_embed_one_refuse_without_connecting() {
    let brain = strict_brain();
    let trap = Trap::new();
    let count = brain.path().join("embed-count");
    let count_var = Some(count.to_string_lossy().into_owned());
    in_brain(
        brain.path(),
        &[("CURATED_EMBED_COUNT_FILE", count_var)],
        || {
            let profile = external_profile(&trap);
            let err = embedder::embed_batch(&profile, vec!["a".into()]).unwrap_err();
            assert!(embedder::is_embed_privacy_refusal(&err), "{err:#}");
            let err = embedder::embed_one(&profile, "a".into()).unwrap_err();
            assert!(embedder::is_embed_privacy_refusal(&err), "{err:#}");
        },
    );
    // One line per call: the chokepoint was reached (E5).
    assert_eq!(std::fs::read_to_string(count).unwrap().lines().count(), 2);
    assert_eq!(trap.accepted(), 0);
}

#[test]
fn row1_null_sweep_is_privacy_gated_without_connecting() {
    let brain = strict_brain();
    let trap = Trap::new();
    in_brain(brain.path(), &[], || {
        let db = tauri_app_lib::db::AppDb::open_with_config(
            &brain.path().join("brain.db"),
            brain.path().join("config.json"),
        )
        .expect("db");
        db.0.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embedding
             ) VALUES ('f1', 'ent-1', 'T', 'Body.', '[]', 'inferred',
                       'librarian_inferred', NULL, NULL, 100, 100, NULL, 0, NULL, NULL, NULL)",
            [],
        )
        .expect("seed null entry");
        let report =
            tauri_app_lib::embed_sweep::sweep_null_embeddings(&db.0, &external_profile(&trap), 4)
                .expect("sweep");
        assert!(report.privacy_gated);
        assert_eq!(report.filled, 0);
    });
    assert_eq!(trap.accepted(), 0);
}

#[test]
fn row9_non_loopback_ollama_refuses_without_connecting() {
    let brain = strict_brain();
    let trap = Trap::new();
    // 0.0.0.0 is not a loopback host by the gate's rules, yet connecting to
    // it on Linux would reach the trap — so the zero is meaningful.
    let host = Some(format!("http://0.0.0.0:{}", trap.port()));
    in_brain(brain.path(), &[("OLLAMA_HOST", host)], || {
        let err = embedder::embed_batch(&EmbedProfile::default(), vec!["a".into()]).unwrap_err();
        assert!(embedder::is_embed_privacy_refusal(&err), "{err:#}");
    });
    assert_eq!(trap.accepted(), 0);
}

// ── rows 3–5: generation ────────────────────────────────────────────────

fn external_provider(trap: &Trap) -> GenerationProvider {
    GenerationProvider::External {
        base_url: format!("{}/v1", trap.url()),
        api_key: Some("sk-test".into()),
        model_name: "m".into(),
    }
}

#[test]
fn rows3_4_generation_build_and_call_refuse_without_connecting() {
    let brain = strict_brain();
    let trap = Trap::new();
    in_brain(brain.path(), &[], || {
        let config = GenerationConfig {
            provider: GenerationProviderKind::External,
            model_path: None,
            model_name: Some("m".into()),
            external_url: Some(format!("{}/v1", trap.url())),
            api_key: Some("sk-test".into()),
            timeout_secs: None,
        };
        let err = match inference::initialize_provider_headless(brain.path(), &config) {
            Err(e) => e.to_string(),
            Ok(_) => panic!("expected refusal"),
        };
        assert_eq!(err, inference::PRIVACY_REFUSAL_MSG);

        let state = InferenceState(Mutex::new(external_provider(&trap)));
        let err = tauri::async_runtime::block_on(inference::generate_text_inner(
            "s".into(),
            "u".into(),
            &state,
            brain.path(),
        ))
        .unwrap_err();
        assert_eq!(err, inference::PRIVACY_REFUSAL_MSG);
    });
    assert_eq!(trap.accepted(), 0);
}

/// T4 M1 — proxy env must never route the loopback generation IPC. The
/// loopback-exempt clients (synthesis completer, `generate_text_inner`,
/// sidecar health, Ollama pull) now pin `.no_proxy()` like the embedder
/// clients; without it, `HTTP_PROXY`/`ALL_PROXY` would carry even
/// loopback-bound requests (and their prompts) to a proxy host. Proof:
/// an Ephemeral brain (generation allowed) with the provider pointed at a
/// REAL loopback server and both proxy vars pointed at the trap — the call
/// succeeds via loopback and the trap sees zero connections.
#[test]
fn proxy_env_never_routes_loopback_generation() {
    let tmp = TempDir::new().expect("tempdir");
    write_privacy_mode(tmp.path(), PrivacyMode::Ephemeral);
    let trap = Trap::new();
    let state = InferenceState(Mutex::new(GenerationProvider::External {
        base_url: String::new(), // replaced below once the mock is bound
        api_key: Some("sk-test".into()),
        model_name: "m".into(),
    }));

    let mock = TcpListener::bind("127.0.0.1:0").expect("bind mock");
    let mock_url = format!("http://127.0.0.1:{}", mock.local_addr().unwrap().port());
    {
        let mut guard = state.0.lock().unwrap();
        if let GenerationProvider::External { base_url, .. } = &mut *guard {
            *base_url = mock_url.clone();
        }
    }
    let server = std::thread::spawn(move || {
        let (mut stream, _) = mock.accept().expect("accept loopback call");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("read timeout");
        let mut buf = [0u8; 4096];
        let _ = std::io::Read::read(&mut stream, &mut buf);
        let body = serde_json::json!({
            "choices": [{ "message": { "content": "loopback-ok" } }]
        })
        .to_string();
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        std::io::Write::write_all(&mut stream, resp.as_bytes()).expect("write response");
    });

    in_brain(
        tmp.path(),
        &[
            ("HTTP_PROXY", Some(trap.url())),
            ("HTTPS_PROXY", Some(trap.url())),
            ("ALL_PROXY", Some(trap.url())),
        ],
        || {
            let out = tauri::async_runtime::block_on(inference::generate_text_inner(
                "s".into(),
                "u".into(),
                &state,
                tmp.path(),
            ))
            .expect("loopback generation must succeed directly, not via a proxy");
            assert_eq!(out, "loopback-ok");
        },
    );
    server.join().expect("mock server thread");
    assert_eq!(
        trap.accepted(),
        0,
        "the proxy trap must see zero connections"
    );
}

#[test]
fn row5_strict_transition_evicts_an_external_provider() {
    let brain = strict_brain();
    let trap = Trap::new();
    in_brain(brain.path(), &[], || {
        let state = InferenceState(Mutex::new(external_provider(&trap)));
        let outcome =
            tauri_app_lib::apply_privacy_transition(&state, PrivacyMode::Strict, brain.path());
        assert!(matches!(
            outcome,
            tauri_app_lib::PrivacyTransitionOutcome::EvictedToUnconfigured
        ));
    });
    assert_eq!(trap.accepted(), 0);
}

// ── rows 7, 8: classifier and cloud bridge ──────────────────────────────

#[test]
fn row7_classifier_is_not_available_without_connecting() {
    use tauri_app_lib::inference::classifier as c;
    let brain = strict_brain();
    let trap = Trap::new();
    in_brain(brain.path(), &[], || {
        let cfg = c::ClassifierConfig {
            provider: c::ClassifierProviderKind::JevHttp,
            url: Some(format!("{}/v1", trap.url())),
            api_key: Some("k".into()),
            has_api_key: true,
            ..Default::default()
        };
        // Precondition: only the mode may make it unavailable.
        assert!(c::is_available(&cfg, PrivacyMode::Connected));
        let request = c::ClassifyRequest {
            state: "s".into(),
            questions: Default::default(),
        };
        let err =
            tauri::async_runtime::block_on(c::classify_with(&cfg, PrivacyMode::Strict, &request))
                .unwrap_err();
        assert_eq!(err.to_string(), c::NOT_AVAILABLE);
    });
    assert_eq!(trap.accepted(), 0);
}

#[test]
fn row8_cloud_bridge_is_not_permitted() {
    struct NoToken;
    impl tauri_app_lib::cloud_bridge::pairing::PairingTokenStore for NoToken {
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
    let brain = strict_brain();
    in_brain(brain.path(), &[], || {
        assert!(
            !tauri_app_lib::privacy::cloud_bridge_permitted(brain.path(), &NoToken).expect("state")
        );
    });
}

// ── row 13: outbox worker ───────────────────────────────────────────────

/// AC8.7 / B1 — the startup block, `switch_vault`, and the command all spawn
/// through this one function.
#[test]
fn row13_spawn_is_refused_under_strict() {
    let brain = strict_brain();
    let trap = Trap::new();
    let sqlite = seed_outbox(brain.path());
    in_brain(brain.path(), &[], || {
        let handle = spawn_postgres_worker(outbox_config(sqlite.clone(), trap.db_url()), None);
        assert!(handle.is_none(), "Strict must not spawn a worker");
        std::thread::sleep(Duration::from_millis(500));
    });
    assert_eq!(trap.accepted(), 0);
    assert_eq!(outbox_rows(&sqlite), 2);
}

/// AC8.7 — outside Strict the worker spawns exactly as before.
#[test]
fn row13_spawn_returns_a_handle_outside_strict() {
    let brain = strict_brain();
    write_privacy_mode(brain.path(), PrivacyMode::Ephemeral);
    let trap = Trap::new();
    let sqlite = seed_outbox(brain.path());
    in_brain(brain.path(), &[], || {
        let handle = spawn_postgres_worker(outbox_config(sqlite.clone(), trap.db_url()), None)
            .expect("spawns outside Strict");
        tauri::async_runtime::block_on(handle.stop());
    });
}

/// B1′ — a worker that spawned before the flip stops connecting (retry loop).
/// This is the only stop a separate process (the MCP binary) ever gets.
#[test]
fn row13_connect_retry_loop_idles_after_a_flip_to_strict() {
    let brain = strict_brain();
    write_privacy_mode(brain.path(), PrivacyMode::Connected);
    let trap = Trap::new();
    let sqlite = seed_outbox(brain.path());
    in_brain(brain.path(), &[], || {
        let handle = spawn_postgres_worker(outbox_config(sqlite.clone(), trap.db_url()), None)
            .expect("spawns under Connected");
        // Prove the worker really targets the trap; dropping the accepted
        // socket fails the attempt and arms the retry backoff.
        let mut first = 0;
        for _ in 0..100 {
            first += trap.accepted();
            if first > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(first > 0, "control: the worker connects outside Strict");

        write_privacy_mode(brain.path(), PrivacyMode::Strict);
        std::thread::sleep(Duration::from_millis(300));
        trap.accepted(); // drain anything already in flight at the flip
        std::thread::sleep(Duration::from_millis(3500)); // spans the 1s + 2s backoff
        assert_eq!(trap.accepted(), 0, "no connection attempt under Strict");
        assert!(!handle.is_finished(), "the worker idles; it does not exit");
        tauri::async_runtime::block_on(handle.stop());
    });
    assert_eq!(outbox_rows(&sqlite), 2);
}

/// B1′ — the drain loop reads the raw mode each poll and EXITS under
/// Strict (T4 c3: exit closes the sink and the remote session; §11's
/// "the worker starts when the app next starts" covers the respawn, so
/// there is deliberately NO in-process resume).
#[test]
fn row13_sync_loop_exits_under_strict_and_does_not_resume() {
    let brain = strict_brain();
    let sqlite = seed_outbox(brain.path());
    let pushed = Arc::new(AtomicUsize::new(0));
    in_brain(brain.path(), &[], || {
        let cancel = Arc::new(AtomicBool::new(false));
        let config = outbox_config(sqlite.clone(), String::new());
        let worker = OutboxWorker::open(&sqlite).expect("open");
        let task = tauri::async_runtime::spawn(worker.run(
            CountingSink(pushed.clone()),
            config,
            |e| panic!("poll error: {e}"),
            cancel.clone(),
        ));
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(pushed.load(Ordering::SeqCst), 0, "idle under Strict");
        assert_eq!(outbox_rows(&sqlite), 2, "no row touched");
        // The sync loop EXITS under Strict (T4 c3): the task joins and the
        // sink drops — no open session survives the gate.
        tauri::async_runtime::block_on(task).expect("run loop exits under Strict");
        assert_eq!(pushed.load(Ordering::SeqCst), 0, "still nothing pushed");

        // Flipping back does NOT resume in-process (§11): rows stay pending
        // until the next app start.
        write_privacy_mode(brain.path(), PrivacyMode::Connected);
        std::thread::sleep(Duration::from_millis(900));
        assert_eq!(pushed.load(Ordering::SeqCst), 0, "no resume in-process");
        assert_eq!(outbox_rows(&sqlite), 2, "rows still pending, untouched");
    });
    assert_eq!(pushed.load(Ordering::SeqCst), 0);
    assert_eq!(outbox_rows(&sqlite), 2);
}

/// AC8.7 — the command's gated response is a typed value.
#[test]
fn row13_start_command_reports_privacy_gated() {
    let brain = strict_brain();
    let trap = Trap::new();
    let sqlite = seed_outbox(brain.path());
    in_brain(brain.path(), &[], || {
        let state = OutboxWorkerState(Mutex::new(None));
        let result = tauri::async_runtime::block_on(start_outbox_worker_inner(
            &state,
            outbox_config(sqlite.clone(), trap.db_url()),
            None,
        ));
        assert_eq!(result, StartOutboxWorkerResult::PrivacyGated);
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::json!({ "status": "privacy_gated" })
        );
        assert!(state.0.lock().unwrap().is_none());
    });
    assert_eq!(trap.accepted(), 0);
}

/// AC8.6 — `env_configured AND (mode == Strict OR a live handle)`.
#[test]
fn row13_outbox_is_configured_formula() {
    let brain = strict_brain();
    let trap = Trap::new();
    let sqlite = seed_outbox(brain.path());
    let url = trap.db_url();
    let state = OutboxWorkerState(Mutex::new(None));

    in_brain(brain.path(), &[], || {
        assert!(!outbox_is_configured_inner(&state), "no DATABASE_URL");
    });
    in_brain(brain.path(), &[("DATABASE_URL", Some(url.clone()))], || {
        assert!(
            outbox_is_configured_inner(&state),
            "Strict keeps writes queuing without a worker"
        );
        // NOT PINNED: "after a flip away, with no worker yet". W8.4 item 3's
        // formula and AC8.6 disagree there (spec conflict, awaiting owner).
        write_privacy_mode(brain.path(), PrivacyMode::Connected);

        let handle =
            spawn_postgres_worker(outbox_config(sqlite.clone(), url.clone()), None).expect("spawn");
        *state.0.lock().unwrap() = Some(handle);
        assert!(outbox_is_configured_inner(&state), "live handle");

        let handle = state.0.lock().unwrap().take().expect("handle");
        handle.cancel();
        for _ in 0..600 {
            if handle.is_finished() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(handle.is_finished());
        *state.0.lock().unwrap() = Some(handle);
        assert!(!outbox_is_configured_inner(&state), "finished handle");
    });
}

// ── row 14: downloads ───────────────────────────────────────────────────

#[test]
fn row14_download_gate_refuses_before_any_request_or_config_check() {
    let brain = strict_brain();
    let trap = Trap::new();
    let release = [
        ("LLAMA_SERVER_RELEASE_URL", Some(trap.url())),
        ("LLAMA_SERVER_RELEASE_SHA256", Some("0".into())),
    ];
    in_brain(brain.path(), &release, || {
        let err = inference::download_privacy_gate_inner().unwrap_err();
        assert_eq!(err, inference::DOWNLOAD_PRIVACY_REFUSAL_MSG);
        assert_eq!(err, "privacy-mode-strict: downloads are disabled");
        assert!(inference::is_download_privacy_refusal(&format!(
            "{err} (hint)"
        )));
    });
    assert_eq!(trap.accepted(), 0);

    write_privacy_mode(brain.path(), PrivacyMode::Ephemeral);
    in_brain(brain.path(), &[], || {
        inference::download_privacy_gate_inner().expect("allowed outside Strict");
    });
}

#[test]
fn row14_download_gate_fails_closed_on_an_unreadable_config() {
    let brain = TempDir::new().unwrap();
    std::fs::write(brain.path().join("config.json"), "{not json").unwrap();
    in_brain(brain.path(), &[], || {
        let err = inference::download_privacy_gate_inner().unwrap_err();
        // Not the typed refusal (a read failure is not a decision).
        assert!(!inference::is_download_privacy_refusal(&err), "{err}");
    });
}

/// The commands take a concrete `AppHandle`, so "the gate is called FIRST"
/// is proven at the source level: it is each body's first statement. That
/// also puts it before `llama_server_release_url`.
#[test]
fn row14_both_download_commands_call_the_gate_first() {
    let src =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/inference/mod.rs"))
            .unwrap();
    for name in ["download_sidecar_engine", "download_model_weights"] {
        let start = src.find(&format!("pub fn {name}(")).expect(name);
        let rest = &src[start..];
        let body = &rest[rest.find("{\n").expect("body") + 2..];
        assert!(
            body.trim_start()
                .starts_with("download_privacy_gate_inner()?;"),
            "{name}: the privacy gate must be the first statement"
        );
    }
}

// ── row 15: FastEmbed ───────────────────────────────────────────────────

/// Fabricate every required file in hf-hub's cache layout.
fn fake_fastembed_cache(cache: &Path, files: &[&str]) {
    let model = cache.join(embedder::FASTEMBED_MODEL_DIR);
    std::fs::create_dir_all(model.join("refs")).unwrap();
    std::fs::create_dir_all(model.join("snapshots/abc")).unwrap();
    std::fs::write(model.join("refs/main"), "abc").unwrap();
    for file in files {
        std::fs::write(model.join("snapshots/abc").join(file), "x").unwrap();
    }
}

fn pinned(brain: &Path) -> PathBuf {
    brain.join(embedder::FASTEMBED_CACHE_DIR_NAME)
}

/// AC8.4 — cold cache under Strict: the typed refusal comes from the gate,
/// BEFORE `TextEmbedding::try_new` (which would return its own error, and
/// would call `HF_ENDPOINT`).
#[test]
fn row15_cold_cache_refuses_before_try_new() {
    let brain = strict_brain();
    let trap = Trap::new();
    in_brain(brain.path(), &[("HF_ENDPOINT", Some(trap.url()))], || {
        let err = match embedder::Embedder::new() {
            Err(e) => e,
            Ok(_) => panic!("cold cache must refuse under Strict"),
        };
        assert!(embedder::is_download_privacy_refusal_err(&err), "{err:#}");
        assert_eq!(err.to_string(), inference::DOWNLOAD_PRIVACY_REFUSAL_MSG);
        assert!(
            embedder::embedding_gate_status(&tauri_app_lib::retrieval::resolve_brain_paths())
                .fastembed_gated
        );
    });
    assert_eq!(trap.accepted(), 0);

    // And the call order in the source: gate, then try_new.
    let src =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/embedder/mod.rs"))
            .unwrap();
    let body = &src[src.find("impl Embedder {").expect("impl")..];
    let gate = body.find("prepare_fastembed_cache(").expect("gate call");
    let load = body.find("TextEmbedding::try_new(").expect("load call");
    assert!(gate < load);
}

/// A partial cache is COLD; a full one is warm.
#[test]
fn row15_warm_means_every_required_file() {
    let brain = strict_brain();
    in_brain(brain.path(), &[], || {
        let paths = tauri_app_lib::retrieval::resolve_brain_paths();
        let all = embedder::FASTEMBED_REQUIRED_FILES;
        for missing in all {
            let _ = std::fs::remove_dir_all(pinned(brain.path()));
            let rest: Vec<&str> = all.iter().copied().filter(|f| f != missing).collect();
            fake_fastembed_cache(&pinned(brain.path()), &rest);
            let err = embedder::prepare_fastembed_cache(&paths, Path::new(".fastembed_cache"))
                .unwrap_err();
            assert!(
                embedder::is_download_privacy_refusal_err(&err),
                "{missing}: {err:#}"
            );
        }
        fake_fastembed_cache(&pinned(brain.path()), all);
        let cache =
            embedder::prepare_fastembed_cache(&paths, Path::new(".fastembed_cache")).expect("warm");
        assert_eq!(cache, pinned(brain.path()));
        assert!(!embedder::embedding_gate_status(&paths).fastembed_gated);
    });
}

/// W8.5 (a) — a legacy cwd-relative cache is COPIED into the pinned
/// location before the verdict (T4 m3 + CodeRabbit: never consume a
/// possibly-shared cache), so an upgrade does not turn a warm cache cold.
#[test]
fn row15_legacy_cache_is_copied_into_the_pinned_location() {
    let brain = strict_brain();
    in_brain(brain.path(), &[], || {
        let paths = tauri_app_lib::retrieval::resolve_brain_paths();
        let legacy = Path::new(".fastembed_cache");
        fake_fastembed_cache(legacy, embedder::FASTEMBED_REQUIRED_FILES);
        assert!(
            !embedder::embedding_gate_status(&paths).fastembed_gated,
            "a migratable legacy cache is not reported as gated"
        );
        embedder::prepare_fastembed_cache(&paths, legacy).expect("warm after migration");
        // Copy, not move: the legacy cache stays for other brains/processes.
        assert!(legacy.join(embedder::FASTEMBED_MODEL_DIR).exists());
        assert!(pinned(brain.path())
            .join(embedder::FASTEMBED_MODEL_DIR)
            .join("snapshots/abc/model.onnx")
            .exists());
    });
}

/// fastembed lets `HF_HOME` override the cache dir it is given, so the
/// verdict must look where `try_new` will actually look.
#[test]
fn row15_verdict_follows_hf_home() {
    let brain = strict_brain();
    let hf_home = TempDir::new().unwrap();
    fake_fastembed_cache(&pinned(brain.path()), embedder::FASTEMBED_REQUIRED_FILES);
    let var = Some(hf_home.path().to_string_lossy().into_owned());
    in_brain(brain.path(), &[("HF_HOME", var)], || {
        let paths = tauri_app_lib::retrieval::resolve_brain_paths();
        let err =
            embedder::prepare_fastembed_cache(&paths, Path::new(".fastembed_cache")).unwrap_err();
        assert!(embedder::is_download_privacy_refusal_err(&err), "{err:#}");
    });
}

/// AC8.4 warm leg — real model files, offline init + embed under Strict.
///
/// Needs a real cache: `CT_FASTEMBED_TEST_CACHE`, else
/// `src-tauri/.fastembed_cache`. Without one it SKIPS (printed, not silent):
/// the battery never downloads a model.
#[test]
fn row15_warm_cache_initializes_and_embeds_offline_under_strict() {
    let source = std::env::var_os("CT_FASTEMBED_TEST_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join(".fastembed_cache"));
    let model = source.join(embedder::FASTEMBED_MODEL_DIR);
    let Ok(hash) = std::fs::read_to_string(model.join("refs/main")) else {
        eprintln!(
            "SKIP row15 warm cache: no model cache at {}",
            source.display()
        );
        return;
    };
    let brain = strict_brain();
    let dest = pinned(brain.path()).join(embedder::FASTEMBED_MODEL_DIR);
    std::fs::create_dir_all(dest.join("refs")).unwrap();
    std::fs::create_dir_all(dest.join("snapshots").join(&hash)).unwrap();
    std::fs::write(dest.join("refs/main"), &hash).unwrap();
    for file in embedder::FASTEMBED_REQUIRED_FILES {
        std::fs::copy(
            model.join("snapshots").join(&hash).join(file),
            dest.join("snapshots").join(&hash).join(file),
        )
        .expect("copy model file");
    }
    let trap = Trap::new();
    in_brain(brain.path(), &[("HF_ENDPOINT", Some(trap.url()))], || {
        let model = embedder::Embedder::new().expect("offline init under Strict");
        let out = model.embed(vec!["hello".into()]).expect("embed");
        assert_eq!(out[0].len(), embedder::Embedder::dimensions());
    });
    assert_eq!(trap.accepted(), 0);
}

// ── W8.3 tripwire ───────────────────────────────────────────────────────

const NETWORK_SYMBOLS: &[&str] = &[
    "reqwest::",
    "connect_async",
    "PgPoolOptions",
    "sqlx::",
    "fastembed::",
    "TextEmbedding::",
    "spawn_postgres_worker",
    "Embedder::new",
    "tokio_tungstenite",
    "TcpStream",
];

/// Every source file naming a network symbol, with its pinned occurrence
/// count (T4 c2 m7: the audit is per-OCCURRENCE, not per-file — a new
/// ungated call in an already-listed file trips the wire). A new entry
/// means: add the site to the spec's W8.1 survey table, give it a Strict
/// gate and a battery case, and only then pin it here. Update a count only
/// in the same commit as the audited change.
const AUDITED_OCCURRENCES: &[(&str, usize)] = &[
    ("src-tauri/src/cloud_bridge/mod.rs", 13),      // row 8
    ("src-tauri/src/embedder/mod.rs", 6),           // rows 1, 15
    ("src-tauri/src/embedder/ollama.rs", 8),        // row 9
    ("src-tauri/src/inference/classifier.rs", 1),   // row 7
    ("src-tauri/src/inference/mod.rs", 4),          // rows 3–5, 14
    ("src-tauri/src/inference/sidecar.rs", 2),      // row 11 (loopback)
    ("src-tauri/src/lib.rs", 4),                    // row 13 spawn sites
    ("src-tauri/src/librarian/synthesis.rs", 2),    // row 6
    ("src-tauri/src/outbox/postgres.rs", 13),       // row 13
    ("src-tauri/src/pipeline/watchdog/mod.rs", 2),  // rows 2, 10
    ("src-tauri/src/privacy/enforce.rs", 1),        // URL PARSING only (reqwest::Url)
    ("src-tauri/src/setup/ollama.rs", 5),           // row 12 (loopback)
    ("src-tauri/src/tool_dispatch.rs", 1),          // doc COMMENT only; egress is row 1
    ("tools/src/bin/curated_thoughts_mcp.rs", 1),   // row 13 (MCP binary spawn)
    ("tools/src/bin/embed_bench_fixture.rs", 1),    // row 15 (Embedder::new)
    ("tools/src/bin/embed_scifact.rs", 1),          // row 15 (Embedder::new)
];

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            collect_rs(&path, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn networked_sites_are_audited() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root");
    let mut files = Vec::new();
    collect_rs(&repo.join("src-tauri/src"), &mut files);
    collect_rs(&repo.join("tools/src"), &mut files);
    // Per-FILE occurrence counts (T4 c2 m7): a new ungated call in an
    // already-audited file must trip this wire, not hide behind it.
    let mut found: Vec<(String, usize)> = files
        .iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(path).expect("read source");
            let count = NETWORK_SYMBOLS.iter().map(|s| text.matches(s).count()).sum();
            (count > 0).then(|| {
                (
                    path.strip_prefix(repo)
                        .expect("inside repo")
                        .to_string_lossy()
                        .replace('\\', "/"),
                    count,
                )
            })
        })
        .collect();
    found.sort();
    let expected: Vec<(String, usize)> = AUDITED_OCCURRENCES
        .iter()
        .map(|(p, n)| ((*p).to_string(), *n))
        .collect();
    assert_eq!(
        found, expected,
        "networked sites or their counts differ from the audited list (#393 W8.1/W8.3)"
    );
}
