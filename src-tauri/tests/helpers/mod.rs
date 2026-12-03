#[cfg(feature = "slow-tests")]
pub mod recall_bench;

use serde::de::DeserializeOwned;
use serde_json::Value;
use tauri::{test::MockRuntime, WebviewUrl, WebviewWindowBuilder};
use tauri_app_lib::make_test_app;
use tempfile::TempDir;

#[allow(dead_code)]
pub struct TestApp {
    pub tmp: TempDir,
    pub _app: tauri::App<MockRuntime>,
    pub webview: tauri::WebviewWindow<MockRuntime>,
}

// Drop order (reverse of declaration): webview first, _app second, tmp last.
// This ensures the SQLite connection closes before TempDir deletes the directory.

#[allow(dead_code)]
impl TestApp {
    pub fn new() -> Self {
        let tmp = TempDir::new().expect("tempdir");
        let app = make_test_app(tmp.path());
        let webview = WebviewWindowBuilder::new(&app, "main", WebviewUrl::App("index.html".into()))
            .build()
            .expect("build test webview");
        TestApp {
            tmp,
            _app: app,
            webview,
        }
    }

    /// Invoke a Tauri command and unwrap the result. Panics if the command returns an error.
    pub fn invoke<T: DeserializeOwned>(&self, cmd: &str, params: Value) -> T {
        let result = tauri::test::get_ipc_response(
            &self.webview,
            tauri::webview::InvokeRequest {
                cmd: cmd.to_string(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: "tauri://localhost".parse().unwrap(),
                body: tauri::ipc::InvokeBody::Json(params),
                headers: Default::default(),
                invoke_key: tauri::test::INVOKE_KEY.to_string(),
            },
        );
        match result {
            Ok(body) => body
                .deserialize::<T>()
                .unwrap_or_else(|e| panic!("invoke '{cmd}' deserialize failed: {e}")),
            Err(e) => panic!("invoke '{cmd}' failed: {e}"),
        }
    }

    /// Open a direct rusqlite connection to the test database for assertions.
    pub fn open_db(&self) -> rusqlite::Connection {
        let db_path = self.tmp.path().join("brain.db");
        let conn = rusqlite::Connection::open(&db_path).expect("open test db for assertions");
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn
    }

    /// Invoke a Tauri command and return the result as serde_json::Value.
    /// Returns Result for cases where the command may legitimately fail (error tests).
    pub fn invoke_result(&self, cmd: &str, params: Value) -> Result<serde_json::Value, String> {
        let result = tauri::test::get_ipc_response(
            &self.webview,
            tauri::webview::InvokeRequest {
                cmd: cmd.to_string(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: "tauri://localhost".parse().unwrap(),
                body: tauri::ipc::InvokeBody::Json(params),
                headers: Default::default(),
                invoke_key: tauri::test::INVOKE_KEY.to_string(),
            },
        );
        match result {
            Ok(body) => body
                .deserialize::<serde_json::Value>()
                .map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Flip the test instance's privacy mode to Connected (chosen). Tests that
/// exercise the networked External generation provider must call this after
/// `write_config`: the strict-by-default privacy gate (INTENT rule 11)
/// blocks unchosen providers, and a real configured user would have picked
/// a mode in onboarding.
#[allow(dead_code)]
pub fn grant_connected_privacy(brain_dir: &std::path::Path) {
    let cfg_path = brain_dir.join("config.json");
    let mut cfg: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
    cfg["privacy"] = serde_json::json!({ "mode": "connected", "chosen": true });
    std::fs::write(&cfg_path, serde_json::to_string_pretty(&cfg).unwrap()).unwrap();
}

// ── #393 W10.3 shared privacy helpers ───────────────────────────────────

/// W10.3.1 — the deduped `allow_external_generation` (was duplicated in
/// `provider_rollback.rs` and `panel_api_key.rs`).
#[allow(dead_code)]
pub fn allow_external_generation(brain_path: &std::path::Path) {
    tauri_app_lib::privacy::write_privacy_mode(
        brain_path,
        tauri_app_lib::privacy::PrivacyMode::Ephemeral,
        true,
    )
    .expect("privacy mode");
}

/// W10.3.3 — write ANY privacy mode (chosen) into a brain dir. The
/// `strict_no_egress` battery flips modes with this.
#[allow(dead_code)]
pub fn write_privacy_mode(brain_path: &std::path::Path, mode: tauri_app_lib::privacy::PrivacyMode) {
    tauri_app_lib::privacy::write_privacy_mode(brain_path, mode, true).expect("privacy mode");
}

/// #393 W8.5 — the real FastEmbed model for the slow benches. `Embedder::new`
/// now reads the privacy mode and a brain dir, so give it an allowing temp
/// brain. `HF_HOME` keeps the cache where it was (the manifest dir), so the
/// legacy-cache migration never moves it into a temp directory.
#[allow(dead_code)]
pub fn bench_embedder(brain: &std::path::Path) -> tauri_app_lib::embedder::Embedder {
    write_privacy_mode(brain, tauri_app_lib::privacy::PrivacyMode::Ephemeral);
    let cache = std::env::var_os("HF_HOME").unwrap_or_else(|| {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".fastembed_cache")
            .into_os_string()
    });
    temp_env::with_vars(
        [
            ("CURATED_BRAIN_DIR", Some(brain.as_os_str())),
            ("CURATED_BRAIN_CONFIG", None),
            ("CURATED_BRAIN_DB", None),
            ("HF_HOME", Some(cache.as_os_str())),
        ],
        || tauri_app_lib::embedder::Embedder::new().expect("embedder"),
    )
}

/// W10.3.3 — a fresh Strict brain (moved from `provider_privacy_gates.rs`).
#[allow(dead_code)]
pub fn strict_brain() -> TempDir {
    let tmp = TempDir::new().expect("tempdir");
    write_privacy_mode(tmp.path(), tauri_app_lib::privacy::PrivacyMode::Strict);
    tmp
}
