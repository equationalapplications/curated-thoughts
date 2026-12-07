//! Shared resolution of brain database/config paths and read-only semantic search façade.

use anyhow::Result;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

use crate::embedder::{embed_one, EmbedProfile};
use crate::vault::VaultConfig;

/// Re-exported for integration tests that seed a brain fixture (see `tests/retrieval_facade.rs`).
pub use crate::db::queries::{
    insert_chunk, insert_embedding, mark_document_indexed, upsert_document,
};
pub use crate::db::AppDb;

/// Canonical brain layout derived from env (`CURATED_BRAIN_DB`, `CURATED_BRAIN_CONFIG`, `CURATED_BRAIN_DIR`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BrainPaths {
    pub brain_dir: PathBuf,
    pub config_path: PathBuf,
    pub db_path: PathBuf,
}

/// Resolve `brain_dir`, `config_path`, and `db_path` from environment variables.
///
/// `CURATED_BRAIN_DIR` defaults to `$HOME/.brain` via [`dirs::home_dir`].
///
/// Config: explicit `CURATED_BRAIN_CONFIG` wins; otherwise if `CURATED_BRAIN_DB` is set, use
/// `{parent(db)}/config.json`; otherwise `{brain_dir}/config.json`.
///
/// DB: `CURATED_BRAIN_DB` if set, else `{brain_dir}/brain.db`.
pub fn resolve_brain_paths() -> BrainPaths {
    let paths = resolve_brain_paths_raw();

    // Test-build guard (issue #178): a test that resolves the LIVE
    // `~/.brain` and writes through it rewrites the user's real
    // config.json — this fired twice in production (2026-09-03/04). In
    // test builds, make that resolution a loud, named failure instead.
    // Tests redirect via CURATED_BRAIN_DIR / CURATED_BRAIN_CONFIG /
    // CURATED_BRAIN_DB under temp_env::with_vars; tests that exist
    // specifically to pin the default resolution set CT_ALLOW_LIVE_BRAIN=1.
    #[cfg(any(test, feature = "test-utils"))]
    guard_against_live_brain(&paths);

    paths
}

/// The same env resolution as `resolve_brain_paths`, without the
/// test-build live-brain guard. Read-only callers that must work inside
/// arbitrary tests (e.g. per-attempt privacy checks reached from other
/// crates' tests) use this; production behavior is identical.
pub fn resolve_brain_paths_raw() -> BrainPaths {
    let brain_dir = std::env::var_os("CURATED_BRAIN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("/"))
                .join(".brain")
        });

    let db_path = std::env::var_os("CURATED_BRAIN_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| brain_dir.join("brain.db"));

    let config_path = if let Some(p) = std::env::var_os("CURATED_BRAIN_CONFIG") {
        PathBuf::from(p)
    } else if std::env::var_os("CURATED_BRAIN_DB").is_some() {
        db_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("config.json")
    } else {
        brain_dir.join("config.json")
    };

    BrainPaths {
        brain_dir,
        config_path,
        db_path,
    }
}

/// See `resolve_brain_paths` — test-build-only guard, no production code
/// path compiles this.
///
/// Trips only when the resolved config or db path IS the live one — that is
/// where test writes damage the user's installation (issue #178). A test may
/// legitimately leave `CURATED_BRAIN_DIR` unset (e.g. pinning DB-only
/// precedence) while both config and db redirect elsewhere.
#[cfg(any(test, feature = "test-utils"))]
fn guard_against_live_brain(paths: &BrainPaths) {
    // Only a truthy value opts out. `is_some()` would let
    // `CT_ALLOW_LIVE_BRAIN=0` (or an empty value inherited from a shell
    // export) silently disable the guard.
    match std::env::var("CT_ALLOW_LIVE_BRAIN") {
        Ok(v) if !matches!(v.trim(), "" | "0" | "false") => return,
        _ => {}
    }
    let Some(home) = dirs::home_dir() else {
        return;
    };
    let live_config = home.join(".brain").join("config.json");
    let live_db = home.join(".brain").join("brain.db");
    if paths.config_path == live_config || paths.db_path == live_db {
        panic!(
            "TEST BUG: resolve_brain_paths() resolved the LIVE {} at {}. \
             Writing through these paths would rewrite the user's real \
             configuration/database (issue #178). Set CURATED_BRAIN_DIR \
             (or CURATED_BRAIN_CONFIG / CURATED_BRAIN_DB) via \
             temp_env::with_vars in the test, or, if the test exists to \
             pin default resolution itself, set CT_ALLOW_LIVE_BRAIN=1.",
            if paths.config_path == live_config {
                "config.json"
            } else {
                "brain.db"
            },
            if paths.config_path == live_config {
                live_config.display()
            } else {
                live_db.display()
            }
        );
    }
}

/// Resolve the brain layout for an explicitly supplied `brain_dir`.
///
/// Same env-var contract as [`resolve_brain_paths`] for `CURATED_BRAIN_DB` and
/// `CURATED_BRAIN_CONFIG`, but the caller's `brain_dir` replaces
/// `CURATED_BRAIN_DIR`, so callers that already hold a brain directory (tests
/// with a temp dir, commands that take a path argument) are honored instead of
/// silently falling back to the globally resolved `~/.brain`.
pub fn brain_paths_for(brain_dir: &Path) -> BrainPaths {
    let db_path = std::env::var_os("CURATED_BRAIN_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| brain_dir.join("brain.db"));

    let config_path = if let Some(p) = std::env::var_os("CURATED_BRAIN_CONFIG") {
        PathBuf::from(p)
    } else if std::env::var_os("CURATED_BRAIN_DB").is_some() {
        db_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("config.json")
    } else {
        brain_dir.join("config.json")
    };

    BrainPaths {
        brain_dir: brain_dir.to_path_buf(),
        config_path,
        db_path,
    }
}

pub fn load_embed_profile(config_path: impl AsRef<Path>) -> Result<EmbedProfile> {
    VaultConfig::new(config_path.as_ref().to_path_buf()).get_embed_profile()
}

/// Opens the SQLite brain database read-only (`SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX`).
pub fn open_brain_readonly(db_path: &Path) -> Result<Connection> {
    if !db_path.exists() {
        anyhow::bail!(
            "brain.db not found at {}; set CURATED_BRAIN_DIR or CURATED_BRAIN_DB",
            db_path.display()
        );
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    Ok(Connection::open_with_flags(db_path, flags)?)
}

/// Embed query + cosine search (`search::semantic_search`) — mirrors Tauri `search_vault` semantics.
pub fn semantic_search_chunks(
    conn: &Connection,
    profile: &EmbedProfile,
    query: &str,
    limit: usize,
) -> Result<Vec<crate::search::SearchResult>> {
    let query_vec = embed_one(profile, query.to_string())?;
    crate::search::semantic_search(conn, &query_vec, limit.clamp(1, 50))
}

pub fn related_chunks_facade(
    conn: &Connection,
    doc_path: &str,
    limit: usize,
) -> Result<Vec<crate::search::SearchResult>> {
    crate::search::related_chunks(conn, doc_path, limit.clamp(1, 10))
}

/// Maps retrieval failures to MCP-friendly text with actionable hints (missing DB paths, SQLITE_BUSY,
/// embedding connectivity).
pub fn mcp_error_hint(err: &anyhow::Error) -> String {
    let base = format!("{err:#}");
    let lowered = base.to_lowercase();
    let hint = if lowered.contains(crate::embedder::EMBED_PRIVACY_REFUSAL_MSG) {
        // #393 W3: first, so no connectivity arm can claim a policy refusal.
        // T4 M3: the fix must not assume an External profile — a Local
        // profile with a non-loopback OLLAMA_HOST is refused too.
        Some("Strict privacy mode blocks non-loopback and external embedding endpoints. Switch to a local (on-device) embed profile, point a local Ollama profile at a loopback host, or choose Ephemeral or Connected mode.")
    } else if lowered.contains("brain.db not found")
        || lowered.contains("curated_brain_dir")
        || lowered.contains("curated_brain_db")
    {
        Some("Point CURATED_BRAIN_DIR at the folder that contains config.json and brain.db, or set CURATED_BRAIN_DB to the database file path.")
    } else if lowered.contains("database is locked")
        || lowered.contains("sqlite_busy")
        || (lowered.contains("unable to open") && lowered.contains("locked"))
    {
        Some("Another process may be writing to the database (e.g. the desktop app). Close it or retry; read-only MCP access still contends if a writer holds the journal.")
    } else if lowered.contains("/api/embed status")
        || lowered.contains("ollama")
        || ((lowered.contains("connection refused")
            || lowered.contains("error sending request for url"))
            && lowered.contains("11434"))
    {
        Some("Ensure Ollama is running (see OLLAMA_HOST) and the configured local embed model is available (e.g. ollama pull <model>).")
    } else if lowered.contains("cloud embed not implemented") {
        Some("This MCP build only resolves local Ollama embedding profiles.")
    } else if lowered.contains("error sending request for url") {
        Some("Embedding HTTP request failed; check reachability of the embedding service and TLS/network settings.")
    } else {
        None
    };

    hint_for_error_text(base, hint.map(str::to_string))
}

/// The tail of [`mcp_error_hint`]: a structured error object (a JSON text
/// with an `error` key — every `read_error` output) must stay PARSEABLE, so
/// appending `\n\nHint: …` to its text is off the table (T4 delta r2 M1: a
/// locked-DB chain matches the arms and would corrupt the object
/// mid-string). Instead the matched guidance is folded INTO the object's
/// `hint` value, so MCP keeps both the shape and the lock-contention
/// guidance (T4 delta r3 m1). Free-text errors keep the append.
/// (#444 r2: typed caller REFUSALS never reach this layer any more —
/// `read_error` wraps them in `CallerRefusal` and the MCP server maps the
/// type straight to invalid_params (the Cloud Bridge maps it to BadParams) —
/// so only failures and sidecar retrieval errors flow through here.)
fn hint_for_error_text(base: String, hint: Option<String>) -> String {
    if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&base) {
        if v.get("error").is_some() {
            if let Some(extra) = hint {
                let joined = match v.get("hint").and_then(|h| h.as_str()) {
                    Some(existing) => format!("{existing}\n\n{extra}"),
                    None => extra,
                };
                v["hint"] = serde_json::Value::String(joined);
            }
            return v.to_string();
        }
    }
    hint.map(|h| format!("{base}\n\nHint: {h}")).unwrap_or(base)
}

#[cfg(test)]
mod hint_tests {
    use super::*;
    use anyhow::anyhow;

    /// T4 delta r3 m2: the structured-object contract is pinned HERE, where
    /// a future editor of the arms will look — a structured error object
    /// keeps its shape (with any matched guidance folded into `hint`, never
    /// appended), while a context-wrapped one (free text) still gets the
    /// append.
    #[test]
    fn structured_error_objects_keep_their_shape_and_fold_guidance() {
        let err = anyhow::anyhow!(
            serde_json::json!({
                "error": "read_failed",
                "hint": "could not read rows: database is locked"
            })
            .to_string()
        );
        let out = mcp_error_hint(&err);
        let v: serde_json::Value =
            serde_json::from_str(&out).expect("structured error must stay parseable JSON");
        assert_eq!(v["error"], "read_failed");
        assert!(
            v["hint"]
                .as_str()
                .unwrap()
                .contains("Another process may be writing"),
            "matched guidance folds into the object's hint: {v}"
        );
        // A context-wrapped (non-JSON) error still gets the append form.
        let err = anyhow::anyhow!("curated_signature_list failed: database is locked");
        let out = mcp_error_hint(&err);
        assert!(out.contains("\n\nHint: Another process may be writing"));
    }

    #[test]
    fn hints_embed_privacy_refusal() {
        // #393 AC3.5: the Strict hint, even under added context that would
        // otherwise match the generic network arm.
        let err = anyhow::Error::new(crate::embedder::EmbedPrivacyRefused)
            .context("error sending request for url");
        let out = mcp_error_hint(&err);
        assert!(
            out.contains(
                "Strict privacy mode blocks non-loopback and external embedding endpoints",
            ),
            "got: {out}"
        );
        assert!(!out.contains("check reachability"), "got: {out}");
        let bare = mcp_error_hint(&anyhow::Error::new(crate::embedder::EmbedPrivacyRefused));
        assert!(bare.starts_with(crate::embedder::EMBED_PRIVACY_REFUSAL_MSG));
        assert!(bare.contains("\n\nHint: Strict privacy mode"), "got: {bare}");
    }

    #[test]
    fn hints_missing_db() {
        let e = anyhow!("brain.db not found at /tmp/x; set CURATED_BRAIN_DIR or CURATED_BRAIN_DB");
        assert!(mcp_error_hint(&e).contains("CURATED_BRAIN_DIR"));
    }

    #[test]
    fn hints_sqlite_busy() {
        assert!(mcp_error_hint(&anyhow!(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ErrorCode::DatabaseBusy as i32),
            Some("database is locked".into()),
        )))
        .contains("Another process"));
    }

    #[test]
    fn hint_cloud_embed() {
        let e = anyhow!("cloud embed not implemented");
        assert!(mcp_error_hint(&e).contains("Ollama"));
    }
}
