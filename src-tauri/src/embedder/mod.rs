mod ollama;

pub use ollama::{OllamaEmbedder, OLLAMA_TIMEOUT_SECS};

use anyhow::{anyhow, Result};
use fastembed::{EmbeddingModel, InitOptions, TextEmbedding};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

static LOCAL_EMBEDDER: OnceLock<Mutex<Option<Embedder>>> = OnceLock::new();

pub fn get_or_init_local_embedder() -> Result<MutexGuard<'static, Option<Embedder>>> {
    let mutex = LOCAL_EMBEDDER.get_or_init(|| Mutex::new(None));
    let mut guard = mutex
        .lock()
        .map_err(|_| anyhow!("embedder mutex poisoned"))?;
    if guard.is_none() {
        *guard = Some(Embedder::new()?);
    }
    Ok(guard)
}

/// Stable embedding privacy-refusal message (#393 W3, DD3). It mirrors
/// `inference::PRIVACY_REFUSAL_MSG` and is a stable contract: every surface
/// that crosses a string boundary sends THIS string byte-identically, and
/// `src/lib/tauri.ts` carries the same literal.
pub const EMBED_PRIVACY_REFUSAL_MSG: &str = "privacy-mode-strict: external embedding is disabled";

/// The typed embedding refusal (the `IngestRefused` shape). Only an explicit
/// Strict decision produces it; a config read failure does not (T4 M2).
#[derive(Debug)]
pub struct EmbedPrivacyRefused;

impl std::fmt::Display for EmbedPrivacyRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(EMBED_PRIVACY_REFUSAL_MSG)
    }
}

impl std::error::Error for EmbedPrivacyRefused {}

/// True when any link of the error chain is [`EmbedPrivacyRefused`] (callers
/// add context on the way up, so a root-only check is not enough).
pub fn is_embed_privacy_refusal(err: &anyhow::Error) -> bool {
    err.downcast_ref::<EmbedPrivacyRefused>().is_some()
        || err
            .chain()
            .any(|link| link.downcast_ref::<EmbedPrivacyRefused>().is_some())
}

/// String-boundary predicate (Tauri `Err(String)`): exact match only.
pub fn is_embed_privacy_refusal_msg(s: &str) -> bool {
    s == EMBED_PRIVACY_REFUSAL_MSG
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum CloudProvider {
    OpenAi,
    Voyage,
    Cohere,
}

/// External OpenAI-compatible embedding endpoint (`POST {base_url}/embeddings`,
/// request `{model, input}`, response `data[].embedding`). Works with
/// OpenRouter, OpenAI, and any compatible gateway. API key resolution order:
/// profile field → `EMBED_API_KEY` env → provider default env
/// (`OPENROUTER_API_KEY` for openrouter bases, `OPENAI_API_KEY` otherwise).
/// Default base for external embedding endpoints. OpenRouter per spec; the
/// config file intentionally stores no endpoint so secret-redaction on this
/// machine cannot corrupt it.
fn default_external_base_url() -> String {
    "https://openrouter.ai/api/v1".into()
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct ExternalEmbedProfile {
    #[serde(default = "default_external_base_url")]
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub api_key: Option<String>,
}

impl ExternalEmbedProfile {
    fn resolved_api_key(&self) -> Result<String> {
        if let Some(k) = self.api_key.as_deref() {
            let k = k.trim();
            if !k.is_empty() {
                return Ok(k.to_string());
            }
        }
        if let Ok(k) = std::env::var("EMBED_API_KEY") {
            if !k.trim().is_empty() {
                return Ok(k);
            }
        }
        let default_var = if self.base_url.contains("openrouter") {
            "OPENROUTER_API_KEY"
        } else {
            "OPENAI_API_KEY"
        };
        if let Ok(k) = std::env::var(default_var) {
            if !k.trim().is_empty() {
                return Ok(k);
            }
        }
        anyhow::bail!(
            "external embed profile has no api key: set it in the profile, EMBED_API_KEY, or {default_var}"
        );
    }

    /// Batch texts into <=64-input requests so large vaults don't blow up
    /// provider payload limits; each batch is one HTTP call.
    ///
    /// Private on purpose (#393 W2): the External arm of [`embed_batch`],
    /// behind the privacy gate, is the only path to this HTTP client.
    fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>> {
        let api_key = self.resolved_api_key()?;
        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(EXTERNAL_EMBED_TIMEOUT_SECS))
            .build()?;
        let base = self.base_url.trim_end_matches('/');
        let base = base.strip_suffix("/v1").unwrap_or(base);
        let url = format!("{base}/v1/embeddings");
        let mut out: Vec<Vec<f32>> = Vec::with_capacity(texts.len());
        for batch in texts.chunks(64) {
            let resp = client
                .post(&url)
                .header("Authorization", format!("Bearer {api_key}"))
                .json(&serde_json::json!({
                    "model": self.model,
                    "input": batch,
                }))
                .send()?;
            if !resp.status().is_success() {
                anyhow::bail!("external embeddings {} status {}", url, resp.status());
            }
            let body: serde_json::Value = resp.json()?;
            let data = body
                .get("data")
                .and_then(|d| d.as_array())
                .ok_or_else(|| anyhow!("missing data[] in embeddings response"))?;
            if data.len() != batch.len() {
                anyhow::bail!(
                    "embeddings response count mismatch: sent {} got {}",
                    batch.len(),
                    data.len()
                );
            }
            // Response items carry an `index`; honor it in case ordering differs.
            let mut batch_out: Vec<Option<Vec<f32>>> = vec![None; batch.len()];
            for item in data {
                let idx = item.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
                let emb = item
                    .get("embedding")
                    .and_then(|e| e.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_f64().map(|f| f as f32))
                            .collect::<Vec<f32>>()
                    })
                    .ok_or_else(|| anyhow!("missing embedding vector in response item"))?;
                if idx >= batch.len() {
                    anyhow::bail!("embedding index {idx} out of range");
                }
                batch_out[idx] = Some(emb);
            }
            out.extend(batch_out.into_iter().map(|o| o.unwrap_or_default()));
        }
        Ok(out)
    }
}

/// HTTP ceiling for external/cloud embedding requests. The watchdog derives
/// its `Embedding` budget from this, so it must stay a shared constant rather
/// than an inline literal (spec §2.2).
pub const EXTERNAL_EMBED_TIMEOUT_SECS: u64 = 120;

/// Env kill-switch for the two-stage CLI path (issue #271 §5):
/// `CURATED_WISDOM_SINGLE_STAGE=1` forces the plain v1 path. Lives here so
/// the CLI and the desktop driver (Task 14/15) read ONE literal.
pub const SINGLE_STAGE_ENV: &str = "CURATED_WISDOM_SINGLE_STAGE";

/// True when the §5 kill-switch is set to `1` in the environment.
pub fn single_stage_env_kill() -> bool {
    std::env::var(SINGLE_STAGE_ENV).is_ok_and(|v| v == "1")
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EmbedProfile {
    Local {
        model: String,
    },
    Cloud {
        provider: CloudProvider,
        model: String,
        #[serde(default)]
        api_key: String,
    },
    External {
        #[serde(flatten)]
        profile: ExternalEmbedProfile,
    },
}

impl Default for EmbedProfile {
    fn default() -> Self {
        EmbedProfile::Local {
            model: "nomic-embed-code".to_string(),
        }
    }
}

/// When env `CURATED_EMBED_STUB=constant8`, returns tiny deterministic vectors (pipeline integration tests / CI).
/// Bench fixtures (`tests/scifact.rs`, etc.) still load frozen FastEmbed vectors — do not point those at Ollama.
///
/// `CURATED_EMBED_STUB=constant8_short` is the same shape but returns
/// `texts.len() - 1` vectors. It exists solely for the R6 length-mismatch
/// guard tests in `embed_sweep` and `db::commit` — a misbehaving provider that
/// drops a row must trip the guard, not silently mis-pair vectors.
///
/// The stub AS OBSERVED by `embed_batch` (issue #271 §8(a) embed_key rule:
/// the stub wins over the profile, so the key stamped into
/// `documents.embed_key` must be computed from the same value). Empty string
/// counts as absent, matching `gate_model_key`.
pub fn active_embed_stub() -> Option<String> {
    std::env::var("CURATED_EMBED_STUB")
        .ok()
        .filter(|s| !s.is_empty())
}

/// Test/CI embed-call counter (issue #271 Task 5 embed-skip tests): when
/// `CURATED_EMBED_COUNT_FILE` is set, every `embed_batch` call APPENDS one
/// line (the batch size) to that file — a cross-process counting stub, since
/// `ct` runs the embedder in a child process the test cannot instrument.
/// Best-effort: a counting failure NEVER fails the embed itself.
fn count_embed_call(n: usize) {
    if let Ok(path) = std::env::var("CURATED_EMBED_COUNT_FILE") {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(f, "{n}");
        }
    }
}

pub fn embed_batch(profile: &EmbedProfile, texts: Vec<String>) -> Result<Vec<Vec<f32>>> {
    count_embed_call(texts.len());
    let stub = std::env::var("CURATED_EMBED_STUB").ok();
    if let Some(name) = stub.as_deref() {
        if name == "constant8" || name == "constant8_short" {
            let n = texts.len();
            let deliver = if name == "constant8_short" {
                n.saturating_sub(1)
            } else {
                n
            };
            let mut out = Vec::with_capacity(deliver);
            for i in 0..deliver {
                let mut v = vec![0_f32; 8];
                v[0] = (i + 1) as f32 * 1e-4;
                out.push(v);
            }
            return Ok(out);
        }
    }
    match profile {
        EmbedProfile::Local { .. } => {
            let embedder = OllamaEmbedder::from_profile(profile)?;
            // Host-aware (DD1 amended): a loopback Ollama is not networking,
            // so it is exempt without even reading the config.
            if !crate::privacy::is_loopback_url(embedder.base_url()) {
                require_open_embedding_gate()?;
            }
            embedder.embed(texts)
        }
        // Never networks, so no privacy read (DD2). A future Cloud backend
        // must join the gate in the same pull request.
        EmbedProfile::Cloud { .. } => Err(anyhow!("cloud embed not implemented")),
        EmbedProfile::External { profile } => {
            require_open_embedding_gate()?;
            profile.embed(texts)
        }
    }
}

/// Tri-state embedding gate (#393 W2; T4 M2 splits the refusal cause).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EmbedGate {
    /// The mode allows outbound embedding.
    GateOpen,
    /// Explicit Strict, or no usable `privacy` block (Strict by
    /// `effective_mode`). The only state that takes a gated branch.
    Gated,
    /// `config.json` could not be loaded. NOT a refusal: callers take their
    /// existing failure path, because this read can fail spuriously.
    ReadFailed,
}

/// The one mode read behind every embedding gate. Reads on every call and
/// never caches.
///
/// NOTE: this reads the RAW configured mode, deliberately fail-closed.
/// `resolve_privacy_state` can auto-upgrade an unchosen config to Connected
/// (e.g. a pairing token), and it can hit the keyring and write config.json,
/// so the two can transiently disagree — this gate errs toward blocking.
/// Other gates (`inference/mod.rs`, `librarian/synthesis.rs`, `classifier`)
/// resolve the same raw-config way; keep them aligned.
pub(crate) fn external_embedding_allowed(paths: &crate::retrieval::BrainPaths) -> EmbedGate {
    match crate::config::BrainConfig::load_lenient(paths) {
        Ok(report) => {
            let mode = crate::privacy::effective_mode(&report.config.privacy);
            if crate::privacy::allows_external_embedding(mode) {
                EmbedGate::GateOpen
            } else {
                EmbedGate::Gated
            }
        }
        Err(_) => EmbedGate::ReadFailed,
    }
}

/// What the settings panel and `--doctor` report (#393 W6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmbeddingGateStatus {
    pub profile_kind: &'static str, // "local" | "cloud" | "external" | "unknown"
    pub gated: bool,                // External profile AND the gate refuses
    pub fastembed_gated: bool,      // Local profile, Strict, FastEmbed cache cold
}

/// The one status read behind both W6 warnings. On a config load error the
/// profile is unreadable, so nothing is claimed ("unknown", not gated); the
/// embedding gate itself still fails closed on that error.
pub fn embedding_gate_status(paths: &crate::retrieval::BrainPaths) -> EmbeddingGateStatus {
    let Ok(report) = crate::config::BrainConfig::load_lenient(paths) else {
        return EmbeddingGateStatus {
            profile_kind: "unknown",
            gated: false,
            fastembed_gated: false,
        };
    };
    let profile = report.config.embed_profile.unwrap_or_default();
    let profile_kind = match &profile {
        EmbedProfile::Local { .. } => "local",
        EmbedProfile::Cloud { .. } => "cloud",
        EmbedProfile::External { .. } => "external",
    };
    // T4 M3: the warning must follow the ACTUAL gate, not the profile kind.
    // A Local profile with a non-loopback OLLAMA_HOST is refused under
    // Strict (DD1 amended) just like an External profile; only Cloud never
    // networks (DD2). `embedding_gate_open_for` carries the loopback
    // exemption so a loopback Local stays ungated here too.
    let gate_open = embedding_gate_open_for(&profile, paths);
    EmbeddingGateStatus {
        profile_kind,
        gated: profile_kind != "cloud" && !gate_open,
        fastembed_gated: profile_kind == "local"
            && external_embedding_allowed(paths) == EmbedGate::Gated
            && fastembed_is_cold(paths),
    }
}

// ── #393 W8.5: download refusal + the FastEmbed cache gate ──────────────

/// Stable download privacy-refusal message (#393 W8.5, R5). Covers the
/// llama-server and model-weight downloads and the FastEmbed model fetch.
/// `src/lib/privacyRefusal.ts` carries the same literal.
pub const DOWNLOAD_PRIVACY_REFUSAL_MSG: &str = "privacy-mode-strict: downloads are disabled";

/// Prefix predicate: surfaces that append a hint keep matching.
pub fn is_download_privacy_refusal(s: &str) -> bool {
    s.starts_with(DOWNLOAD_PRIVACY_REFUSAL_MSG)
}

/// The typed download refusal.
#[derive(Debug)]
pub struct DownloadPrivacyRefused;

impl std::fmt::Display for DownloadPrivacyRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(DOWNLOAD_PRIVACY_REFUSAL_MSG)
    }
}

impl std::error::Error for DownloadPrivacyRefused {}

/// True when any link of the error chain is [`DownloadPrivacyRefused`].
pub fn is_download_privacy_refusal_err(err: &anyhow::Error) -> bool {
    err.downcast_ref::<DownloadPrivacyRefused>().is_some()
        || err
            .chain()
            .any(|link| link.downcast_ref::<DownloadPrivacyRefused>().is_some())
}

/// The pinned FastEmbed cache, under the brain dir.
pub const FASTEMBED_CACHE_DIR_NAME: &str = ".fastembed_cache";

/// The pre-#393 cache: fastembed's default, relative to the working dir.
const LEGACY_FASTEMBED_CACHE_DIR: &str = ".fastembed_cache";

/// Where fastembed 4.9.1 looked BEFORE #393 pinned the brain-dir cache
/// (`fastembed-4.9.1/src/common.rs:10-11`, `get_cache_dir`): the
/// `FASTEMBED_CACHE_DIR` env var first, then a cwd-relative
/// `.fastembed_cache`. Detection and migration must mirror this exactly —
/// a user with the env var set has a warm model that a cwd-only lookup
/// would miss (gate-review MAJOR 1).
fn legacy_fastembed_cache_dir(cwd: &Path) -> PathBuf {
    std::env::var("FASTEMBED_CACHE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| cwd.join(LEGACY_FASTEMBED_CACHE_DIR))
}

/// hf-hub's folder for `AllMiniLML6V2` (`Qdrant/all-MiniLM-L6-v2-onnx`).
pub const FASTEMBED_MODEL_DIR: &str = "models--Qdrant--all-MiniLM-L6-v2-onnx";

/// Every file `TextEmbedding::try_new` fetches for `AllMiniLML6V2`, pinned
/// from fastembed 4.9.1: `model_file` (no `additional_files`) in
/// `models/text_embedding.rs`, plus `load_tokenizer_hf_hub` in `common.rs`.
/// "Warm" means all of them are cached. Re-pin on a fastembed upgrade.
pub const FASTEMBED_REQUIRED_FILES: &[&str] = &[
    "model.onnx",
    "tokenizer.json",
    "config.json",
    "special_tokens_map.json",
    "tokenizer_config.json",
];

/// Where `try_new` will actually look: fastembed lets `HF_HOME` override the
/// cache dir it is given, so the verdict has to follow it.
fn effective_fastembed_cache(pinned: &Path) -> PathBuf {
    std::env::var("HF_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| pinned.to_path_buf())
}

/// The snapshot hash when every required file is present, resolved exactly as
/// hf-hub's cache lookup does it (`refs/main` is not trimmed).
fn warm_snapshot(cache: &Path) -> Option<String> {
    let model = cache.join(FASTEMBED_MODEL_DIR);
    let hash = std::fs::read_to_string(model.join("refs").join("main")).ok()?;
    let snapshot = model.join("snapshots").join(&hash);
    FASTEMBED_REQUIRED_FILES
        .iter()
        .all(|file| snapshot.join(file).exists())
        .then_some(hash)
}

/// Cold in the pinned cache AND with nothing migratable. Read-only (the
/// status surfaces must not move files).
fn fastembed_is_cold(paths: &crate::retrieval::BrainPaths) -> bool {
    let pinned = paths.brain_dir.join(FASTEMBED_CACHE_DIR_NAME);
    warm_snapshot(&effective_fastembed_cache(&pinned)).is_none()
        && warm_snapshot(&legacy_fastembed_cache_dir(
            &std::env::current_dir().unwrap_or_default(),
        ))
        .is_none()
}

/// Move a warm legacy model cache to `cache`. Local filesystem only.
fn migrate_legacy_fastembed_cache(legacy: &Path, cache: &Path, hash: &str) -> std::io::Result<()> {
    let from = legacy.join(FASTEMBED_MODEL_DIR);
    let to = cache.join(FASTEMBED_MODEL_DIR);
    std::fs::create_dir_all(cache)?;
    // The usual case used to be a rename (same filesystem). T4 m3 +
    // CodeRabbit: the legacy dir may be a USER-CHOSEN shared cache
    // (`FASTEMBED_CACHE_DIR`), so never consume it — always COPY and leave
    // the source in place.
    let snapshot = Path::new("snapshots").join(hash);
    std::fs::create_dir_all(to.join(&snapshot))?;
    for file in FASTEMBED_REQUIRED_FILES {
        let target = to.join(&snapshot).join(file);
        // Never write THROUGH an existing (possibly dangling) symlink.
        if target.symlink_metadata().is_ok() {
            std::fs::remove_file(&target)?;
        }
        std::fs::copy(from.join(&snapshot).join(file), &target)?;
    }
    std::fs::create_dir_all(to.join("refs"))?;
    std::fs::write(to.join("refs").join("main"), hash)?;
    // Source deliberately KEPT (T4 m3 + CodeRabbit: never consume a
    // user-chosen shared cache).
    Ok(())
}

/// Run BEFORE `TextEmbedding::try_new`. Migrates a legacy cache, then lets a
/// warm cache through in every mode (loading it is offline). A cold cache
/// means `try_new` would fetch from the model hub, so it needs a mode that
/// allows downloads. Returns the pinned cache dir to load with.
pub fn prepare_fastembed_cache(
    paths: &crate::retrieval::BrainPaths,
    legacy: &Path,
) -> Result<PathBuf> {
    let pinned = paths.brain_dir.join(FASTEMBED_CACHE_DIR_NAME);
    let cache = effective_fastembed_cache(&pinned);
    if warm_snapshot(&cache).is_some() {
        return Ok(pinned);
    }
    // Never "migrate" a directory onto itself (cwd == brain dir).
    let same = matches!(
        (legacy.canonicalize(), cache.canonicalize()),
        (Ok(a), Ok(b)) if a == b
    );
    // T4 c2 nit 1 (CodeRabbit round 2): when `HF_HOME` overrides the cache,
    // `cache` IS a user-chosen shared directory — migrating model files
    // into it would be a side effect on someone else's cache. Skip.
    let hf_home_override = std::env::var("HF_HOME").is_ok();
    if let Some(hash) = warm_snapshot(legacy).filter(|_| !same && !hf_home_override) {
        if let Err(e) = migrate_legacy_fastembed_cache(legacy, &cache, &hash) {
            eprintln!("[embedder] could not migrate the legacy model cache: {e}");
        }
        if warm_snapshot(&cache).is_some() {
            return Ok(pinned);
        }
    }
    match crate::privacy::raw_configured_mode(paths) {
        Some(crate::privacy::PrivacyMode::Strict) => {
            Err(anyhow::Error::new(DownloadPrivacyRefused))
        }
        Some(_) => Ok(pinned),
        None => Err(anyhow!(
            "could not read the privacy mode from config.json; the model was not downloaded"
        )),
    }
}

/// Whether an embed under `profile` would get past the gate: a loopback Local
/// profile always does; everything else needs an open gate.
pub(crate) fn embedding_gate_open_for(
    profile: &EmbedProfile,
    paths: &crate::retrieval::BrainPaths,
) -> bool {
    if let Ok(local) = OllamaEmbedder::from_profile(profile) {
        if crate::privacy::is_loopback_url(local.base_url()) {
            return true;
        }
    }
    external_embedding_allowed(paths) == EmbedGate::GateOpen
}

/// Process-level entry of the gate for [`embed_batch`].
fn require_open_embedding_gate() -> Result<()> {
    match external_embedding_allowed(&crate::retrieval::resolve_brain_paths()) {
        EmbedGate::GateOpen => Ok(()),
        EmbedGate::Gated => Err(anyhow::Error::new(EmbedPrivacyRefused)),
        // The load error is not chained: a serde message can quote config
        // values, and config.json holds API keys.
        EmbedGate::ReadFailed => Err(anyhow!(
            "could not read the privacy mode from config.json; no embedding request was sent"
        )),
    }
}

pub fn embed_one(profile: &EmbedProfile, text: String) -> Result<Vec<f32>> {
    Ok(embed_batch(profile, vec![text])?
        .into_iter()
        .next()
        .unwrap_or_default())
}

/// FastEmbed (MiniLM-L6-V2): kept for reproducible benchmarks and frozen fixtures (`tests/` benches).
pub struct Embedder {
    model: TextEmbedding,
}

impl Embedder {
    /// The single FastEmbed constructor, so the #393 W8.5 gate lives here:
    /// it covers the desktop app and the `tools/` fixture generators alike.
    pub fn new() -> Result<Self> {
        let cache_dir = prepare_fastembed_cache(
            &crate::retrieval::resolve_brain_paths(),
            &legacy_fastembed_cache_dir(&std::env::current_dir().unwrap_or_default()),
        )?;
        let model = TextEmbedding::try_new(
            InitOptions::new(EmbeddingModel::AllMiniLML6V2)
                .with_cache_dir(cache_dir)
                .with_show_download_progress(false),
        )?;
        Ok(Embedder { model })
    }

    pub fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>> {
        self.model.embed(texts, None)
    }

    pub fn dimensions() -> usize {
        384
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_fastembed_cache_dir_mirrors_fastembed_get_cache_dir() {
        // Gate-review MAJOR 1: the pre-#393 cache location follows
        // fastembed's `get_cache_dir` — `FASTEMBED_CACHE_DIR` first, then a
        // cwd-relative `.fastembed_cache`. Detection/migration must see a
        // warm model regardless of which process cwd it runs from.
        let tmp = tempfile::TempDir::new().unwrap();
        temp_env::with_vars(
            [("FASTEMBED_CACHE_DIR", Some(tmp.path().as_os_str()))],
            || {
                // The env var REPLACES the cache dir outright (no
                // `.fastembed_cache` component appended).
                assert_eq!(
                    legacy_fastembed_cache_dir(Path::new("/whatever/cwd")),
                    tmp.path(),
                    "env var wins, verbatim"
                );
            },
        );
        temp_env::with_vars([("FASTEMBED_CACHE_DIR", None::<&str>)], || {
            assert_eq!(
                legacy_fastembed_cache_dir(Path::new("/whatever/cwd")),
                Path::new("/whatever/cwd").join(".fastembed_cache"),
                "cwd fallback when unset"
            );
        });
    }

    #[test]
    fn embed_cloud_errors() {
        // `embed_batch` checks CURATED_EMBED_STUB BEFORE it looks at the
        // profile, so a concurrently-running test that sets the stub makes
        // this return Ok and the assertion fail. Env is process-wide; pin it
        // to unset and take the shared `temp_env` lock.
        temp_env::with_vars([("CURATED_EMBED_STUB", None::<&str>)], || {
            let p = EmbedProfile::Cloud {
                provider: CloudProvider::OpenAi,
                model: "x".to_string(),
                api_key: "k".to_string(),
            };
            assert!(embed_batch(&p, vec!["a".into()]).is_err());
        });
    }

    #[test]
    fn external_profile_requires_api_key() {
        // No key in profile; env vars must not leak a value into tests, so this
        // should fail with the "no api key" message unless CI sets one.
        //
        // Same stub hazard as `embed_cloud_errors` above: CURATED_EMBED_STUB
        // short-circuits `embed_batch` before the profile is consulted.
        // #393: the External arm now reads the privacy mode, so the test
        // needs a temp brain in an ALLOWING mode to keep pinning the
        // missing-key error.
        let brain = tempfile::TempDir::new().unwrap();
        std::fs::write(
            brain.path().join("config.json"),
            r#"{"privacy":{"mode":"connected","chosen":true}}"#,
        )
        .unwrap();
        let dir = brain.path().to_string_lossy().into_owned();
        temp_env::with_vars(
            [
                ("CURATED_EMBED_STUB", None),
                ("CURATED_BRAIN_DIR", Some(dir.as_str())),
                ("CURATED_BRAIN_CONFIG", None),
                ("CURATED_BRAIN_DB", None),
            ],
            || {
                let p = EmbedProfile::External {
                    profile: ExternalEmbedProfile {
                        base_url: "https://openrouter.ai/api/v1".to_string(),
                        model: "openai/text-embedding-3-small".to_string(),
                        api_key: None,
                    },
                };
                match std::env::var("OPENROUTER_API_KEY") {
                    Ok(k) if !k.trim().is_empty() => {} // env-provided: fine
                    _ => assert!(embed_batch(&p, vec!["a".into()]).is_err()),
                }
            },
        );
    }

    #[test]
    fn external_profile_serializes_flat() {
        let p = EmbedProfile::External {
            profile: ExternalEmbedProfile {
                base_url: "https://openrouter.ai/api/v1".to_string(),
                model: "openai/text-embedding-3-small".to_string(),
                api_key: Some("k".into()),
            },
        };
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["type"], "external");
        assert_eq!(json["base_url"], "https://openrouter.ai/api/v1");
        assert_eq!(json["model"], "openai/text-embedding-3-small");
        let back: EmbedProfile = serde_json::from_value(json).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn external_embed_strips_v1_suffix() {
        // Verify URL construction without hitting the network: an unreachable
        // host must produce a connect error mentioning our normalized path.
        let p = ExternalEmbedProfile {
            base_url: "https://openrouter.invalid.example/api/v1/".to_string(),
            model: "m".to_string(),
            api_key: Some("k".into()),
        };
        let err = p.embed(vec!["a".into()]).unwrap_err().to_string();
        assert!(err.contains("/v1/embeddings"), "got: {err}");
    }

    // ── #393 W3: the typed refusal ───────────────────────────────────────

    #[test]
    fn embed_refusal_display_is_the_pinned_literal() {
        // AC3.1 + AC3.4 (Rust half; `src/__tests__/embedPrivacyRefusal.test.ts`
        // pins the frontend copy to the same literal).
        assert_eq!(
            EMBED_PRIVACY_REFUSAL_MSG,
            "privacy-mode-strict: external embedding is disabled"
        );
        assert_eq!(EmbedPrivacyRefused.to_string(), EMBED_PRIVACY_REFUSAL_MSG);
    }

    #[test]
    fn embed_refusal_predicate_walks_the_chain() {
        // AC3.2
        use anyhow::Context;
        let bare = anyhow::Error::new(EmbedPrivacyRefused);
        assert!(is_embed_privacy_refusal(&bare));
        let wrapped: Result<()> = Err(anyhow::Error::new(EmbedPrivacyRefused));
        let wrapped = wrapped
            .context("failed to embed query")
            .context("outer")
            .unwrap_err();
        assert!(is_embed_privacy_refusal(&wrapped));
        assert!(!is_embed_privacy_refusal(&anyhow!(
            "cloud embed not implemented"
        )));
        assert!(!is_embed_privacy_refusal(&anyhow::Error::new(
            crate::pipeline::IngestRefused
        )));
    }

    #[test]
    fn embed_refusal_msg_predicate_is_exact() {
        // AC3.3
        assert!(is_embed_privacy_refusal_msg(EMBED_PRIVACY_REFUSAL_MSG));
        assert!(!is_embed_privacy_refusal_msg("provider-not-ready"));
        assert!(!is_embed_privacy_refusal_msg(""));
    }

    // ── #393 W2: the chokepoint gate ─────────────────────────────────────

    const STRICT: &str = r#"{"privacy":{"mode":"strict","chosen":true}}"#;
    const EPHEMERAL: &str = r#"{"privacy":{"mode":"ephemeral","chosen":true}}"#;
    const CONNECTED: &str = r#"{"privacy":{"mode":"connected","chosen":true}}"#;

    /// Temp brain holding `config`, env pointed at it, stub unset (the
    /// production way to set the mode; there is no override variable).
    fn with_brain(config: &str, extra: &[(&str, Option<&str>)], f: impl FnOnce()) {
        let brain = tempfile::TempDir::new().unwrap();
        std::fs::write(brain.path().join("config.json"), config).unwrap();
        let dir = brain.path().to_string_lossy().into_owned();
        let mut vars: Vec<(&str, Option<&str>)> = vec![
            ("CURATED_BRAIN_DIR", Some(dir.as_str())),
            ("CURATED_BRAIN_CONFIG", None),
            ("CURATED_BRAIN_DB", None),
            ("CURATED_EMBED_STUB", None),
            ("CURATED_EMBED_COUNT_FILE", None),
        ];
        for (k, v) in extra {
            vars.retain(|(name, _)| name != k);
            vars.push((k, *v));
        }
        temp_env::with_vars(vars, f);
    }

    fn listener() -> (std::net::TcpListener, String) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        (l, base)
    }

    fn assert_no_connection(l: &std::net::TcpListener) {
        match l.accept() {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            other => panic!("expected zero connections, got {other:?}"),
        }
    }

    /// Run `call` while a helper thread accepts and immediately closes every
    /// connection, so an allowed request never waits out the 120s timeout.
    /// Returns the call's result and the number of accepted connections.
    fn counting_connections<T>(l: std::net::TcpListener, call: impl FnOnce() -> T) -> (T, usize) {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_thread = stop.clone();
        let helper = std::thread::spawn(move || {
            let mut accepted = 0usize;
            loop {
                match l.accept() {
                    Ok(_) => accepted += 1,
                    Err(_) if stop_thread.load(std::sync::atomic::Ordering::SeqCst) => break,
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(5)),
                }
            }
            accepted
        });
        let out = call();
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        (out, helper.join().unwrap())
    }

    fn external(base: &str) -> EmbedProfile {
        EmbedProfile::External {
            profile: ExternalEmbedProfile {
                base_url: base.to_string(),
                model: "m".to_string(),
                api_key: Some("k".into()),
            },
        }
    }

    fn local() -> EmbedProfile {
        EmbedProfile::Local {
            model: "m".to_string(),
        }
    }

    #[test]
    fn strict_external_is_refused_without_a_connection() {
        // AC2.1
        let (l, base) = listener();
        with_brain(STRICT, &[], || {
            let err = embed_batch(&external(&base), vec!["a".into()]).unwrap_err();
            assert!(is_embed_privacy_refusal(&err), "got: {err:#}");
            assert_no_connection(&l);
        });
    }

    #[test]
    fn connected_and_ephemeral_external_reach_the_endpoint() {
        // AC2.2 + AC2.3
        for config in [CONNECTED, EPHEMERAL] {
            let (l, base) = listener();
            with_brain(config, &[], || {
                let (out, accepted) =
                    counting_connections(l, || embed_batch(&external(&base), vec!["a".into()]));
                assert!(!is_embed_privacy_refusal(&out.unwrap_err()), "{config}");
                assert!(accepted >= 1, "{config}: no connection arrived");
            });
        }
    }

    #[test]
    fn strict_local_loopback_host_is_exempt() {
        // AC2.4 (loopback half)
        let (l, base) = listener();
        with_brain(STRICT, &[("OLLAMA_HOST", Some(base.as_str()))], || {
            let (out, accepted) =
                counting_connections(l, || embed_batch(&local(), vec!["a".into()]));
            assert!(!is_embed_privacy_refusal(&out.unwrap_err()));
            assert!(accepted >= 1, "loopback Ollama must still be called");
        });
    }

    #[test]
    fn strict_local_non_loopback_host_is_refused() {
        // AC2.4 (non-loopback half). `0.0.0.0` is outside the loopback
        // definition yet reaches a listener on this machine, so the
        // zero-connection assertion is observable without a real remote.
        let l = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let base = format!("http://0.0.0.0:{}", l.local_addr().unwrap().port());
        with_brain(STRICT, &[("OLLAMA_HOST", Some(base.as_str()))], || {
            let err = embed_batch(&local(), vec!["a".into()]).unwrap_err();
            assert!(is_embed_privacy_refusal(&err), "got: {err:#}");
            assert_no_connection(&l);
        });
    }

    #[test]
    fn strict_stub_short_circuits_before_the_gate() {
        // AC2.5
        let (l, base) = listener();
        with_brain(STRICT, &[("CURATED_EMBED_STUB", Some("constant8"))], || {
            let out = embed_batch(&external(&base), vec!["a".into()]).unwrap();
            assert_eq!(out.len(), 1);
            assert_eq!(out[0].len(), 8);
            assert_no_connection(&l);
        });
    }

    #[test]
    fn corrupt_config_is_a_failure_not_a_refusal() {
        // AC2.6 (ReadFailed half; T4 M2)
        let (l, base) = listener();
        with_brain("{ not json", &[], || {
            let err = embed_batch(&external(&base), vec!["a".into()]).unwrap_err();
            assert!(!is_embed_privacy_refusal(&err), "got: {err:#}");
            assert!(err.to_string().contains("privacy mode"), "got: {err:#}");
            assert_no_connection(&l);
        });
    }

    #[test]
    fn missing_privacy_block_is_gated() {
        // AC2.6 (missing-block half)
        let (l, base) = listener();
        with_brain("{}", &[], || {
            let err = embed_batch(&external(&base), vec!["a".into()]).unwrap_err();
            assert!(is_embed_privacy_refusal(&err), "got: {err:#}");
            assert_no_connection(&l);
        });
    }

    #[test]
    fn refused_calls_still_write_one_count_line_each() {
        // AC2.7
        let dir = tempfile::TempDir::new().unwrap();
        let count = dir.path().join("count");
        let count_str = count.to_string_lossy().into_owned();
        let (_l, base) = listener();
        with_brain(
            STRICT,
            &[("CURATED_EMBED_COUNT_FILE", Some(count_str.as_str()))],
            || {
                assert!(embed_batch(&external(&base), vec!["a".into()]).is_err());
                assert!(embed_batch(&external(&base), vec!["a".into(), "b".into()]).is_err());
                assert_eq!(std::fs::read_to_string(&count).unwrap(), "1\n2\n");
            },
        );
    }
}
