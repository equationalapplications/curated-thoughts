pub mod classifier;
pub mod classifier_secrets;
pub mod config;
pub mod sidecar;

use crate::cloud_bridge::pairing::KeyringPairingTokenStore;
use crate::inference::config::{
    resolve_chat_completions_url, resolve_model_path, EmbeddingConfig, GenerationConfig,
    GenerationProviderKind,
};
use crate::inference::sidecar::{await_sidecar_ready, pick_port, spawn_sidecar, SidecarProcess};
use crate::privacy::{self, allows_external_generation};
use anyhow::Result;
use reqwest::blocking::Client;
use serde::Serialize;
use sha2::Digest;
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

pub enum GenerationProvider {
    Sidecar {
        process: SidecarProcess,
        model: String,
    },
    External {
        base_url: String,
        api_key: Option<String>,
        model_name: String,
    },
    Unconfigured,
}

pub struct InferenceState(pub Mutex<GenerationProvider>);

/// Outcome of [`apply_privacy_transition`].
pub enum PrivacyTransitionOutcome {
    /// Refusing mode evicted an active `External` provider to `Unconfigured`.
    EvictedToUnconfigured,
    /// `Unconfigured` state rebuilt from an on-disk External config.
    Rebuilt,
    /// Rebuild through `initialize_provider_inner` failed (or the on-disk
    /// config was unreadable — fail closed); state stays `Unconfigured`.
    RebuildFailed,
    /// Nothing matched an eviction/rebuild case — provider untouched.
    Untouched,
}

/// Stable privacy-refusal message (spec §T2). Every refusal producer
/// returns THIS string byte-identically (a verified gate property), and
/// `lib.rs`'s startup path keys on it to stay silent for the refusal
/// (T4 Fable r1 M1: nothing in the app matched the message, so the
/// startup emit only flipped health badges to "error" on the user's
/// intentional policy — matching case 1's eviction silence instead).
pub const PRIVACY_REFUSAL_MSG: &str = "privacy-mode-strict: external generation is disabled";

/// True when a provider-build error is the privacy refusal (see
/// [`PRIVACY_REFUSAL_MSG`]).
pub fn is_privacy_refusal(err: &str) -> bool {
    err == PRIVACY_REFUSAL_MSG
}

/// Transitions [`InferenceState`] after a privacy-mode change.
///
/// PRECONDITION: the caller persists the new mode to disk BEFORE calling
/// (production: `set_privacy_mode_config` writes before returning) — this
/// helper reads disk to decide rebuilds.
///
/// Contract (spec §T2 set-privacy transitions):
/// - Gate key is `!allows_external_generation(new_mode)` (not `== Strict`),
///   so the transition follows `enforce.rs`.
/// - Refusing mode + active `External` → evict to `Unconfigured` (no
///   substitute provider, no rebuild attempt). SILENT — callers emit nothing.
/// - Allowing mode + `Unconfigured` + on-disk `generation.provider ==
///   External` → rebuild through `initialize_provider_inner`; failure keeps
///   `Unconfigured` and returns `RebuildFailed` (fail closed: an unreadable
///   config on the leave path is also `RebuildFailed`). The trigger is
///   intentionally wider than the spec's two named cases: ANY
///   Allowing-mode set (Connected→Ephemeral, a re-set) also retries a
///   previously failed build — benign; failures now log (T4 r1 m4).
/// - Everything else → `Untouched`. A `Sidecar` provider is NEVER torn down
///   or respawned.
pub fn apply_privacy_transition(
    state: &InferenceState,
    new_mode: crate::privacy::PrivacyMode,
    brain_dir: &Path,
) -> PrivacyTransitionOutcome {
    // Phase 1 (lock): refusal eviction and the fast-path rejects happen
    // under the mutex; no I/O on this path. (#434 m2/n1 via #393 W10.1:
    // the mutex must NOT be held across `load_lenient` /
    // `initialize_provider_inner` — `generate_text_inner` waits on the
    // same lock and the call site runs on the async runtime.)
    let needs_rebuild = {
        let mut guard = state.0.lock().unwrap();
        if !allows_external_generation(new_mode) {
            if matches!(*guard, GenerationProvider::External { .. }) {
                *guard = GenerationProvider::Unconfigured;
                return PrivacyTransitionOutcome::EvictedToUnconfigured;
            }
            return PrivacyTransitionOutcome::Untouched;
        }
        matches!(*guard, GenerationProvider::Unconfigured)
    };
    if !needs_rebuild {
        return PrivacyTransitionOutcome::Untouched;
    }
    // Phase 2 (unlocked I/O): read the on-disk config and build the
    // provider. The lock is NOT held here.
    let paths = crate::retrieval::brain_paths_for(brain_dir);
    let report = match crate::config::BrainConfig::load_lenient(&paths) {
        Ok(report) => report,
        Err(e) => {
            // (T4 r1 m4) Surface rebuild failures like the startup path
            // does — a silent RebuildFailed left a Strict exit with a
            // broken on-disk config undiagnosable.
            eprintln!("[apply_privacy_transition] rebuild failed to load config: {e:#}");
            return PrivacyTransitionOutcome::RebuildFailed;
        }
    };
    if report.config.generation.provider != GenerationProviderKind::External {
        return PrivacyTransitionOutcome::Untouched;
    }
    // NOTE (impl review r3 minor 2): the rebuild path here goes through
    // `initialize_provider_inner`, which uses the GLOBAL keyring token
    // store — the `token_store` injected into `set_privacy_mode_inner`
    // for tests is NOT threaded through this rebuild leg. That is safe
    // today because this arm only runs when the mode is CHOSEN (chosen
    // mode ⇒ no keyring read, no config write), but a future test that
    // reaches this arm with an UNCHOSEN mode would touch the real
    // keyring. If that seam is ever needed, thread the store through
    // `initialize_provider_inner` first.
    match initialize_provider_inner(brain_dir, &report.config.generation, None) {
        Ok(provider) => install_rebuilt_provider(state, brain_dir, provider),
        Err(e) => {
            eprintln!("[apply_privacy_transition] rebuild failed: {e:#}");
            PrivacyTransitionOutcome::RebuildFailed
        }
    }
}

/// Phase 3 (lock) of `apply_privacy_transition` (W10.1, AC10.2): install
/// the provider built in phase 2 ONLY if the state is still
/// `Unconfigured` — another writer may have won the unlocked window (for
/// example a Sidecar install). Otherwise the built provider is dropped.
/// Outcomes and the "never touch a Sidecar" rule are unchanged.
fn install_rebuilt_provider(
    state: &InferenceState,
    brain_dir: &Path,
    built: GenerationProvider,
) -> PrivacyTransitionOutcome {
    // T4 m1: re-check the mode right before install, resolved from the SAME
    // brain the caller used (not the process-global resolution). A Strict
    // flip during the unlocked phase 2 must not end with an External
    // provider installed. (The per-call `call_refused` gate already
    // prevents egress; this closes the state/UI inconsistency. The read is
    // before the lock — it narrows the window; eliminating it entirely
    // would hold the mutex across I/O, which W10.1 forbids.)
    if crate::privacy::raw_configured_mode(&crate::retrieval::brain_paths_for(brain_dir))
        == Some(crate::privacy::PrivacyMode::Strict)
    {
        return PrivacyTransitionOutcome::Untouched;
    }
    let mut guard = state.0.lock().unwrap();
    if !matches!(*guard, GenerationProvider::Unconfigured) {
        return PrivacyTransitionOutcome::Untouched;
    }
    *guard = built;
    PrivacyTransitionOutcome::Rebuilt
}

#[cfg(test)]
mod privacy_transition_tests {
    //! W10.1 AC10.2 — phase 3 declines when the unlocked window was lost.
    use super::*;

    /// Trivial SidecarProcess child, same shape as `call_refused`'s test
    /// above: a fixed port, a `sleep` child (Unix-only; CI has no Windows
    /// rust leg — see `trivial_sidecar`'s note). `SidecarProcess`'s Drop
    /// kills the child when the state is dropped.
    fn trivial_sidecar_state() -> InferenceState {
        let child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .expect("spawn sleep");
        InferenceState(Mutex::new(GenerationProvider::Sidecar {
            process: crate::inference::sidecar::SidecarProcess { port: 45998, child },
            model: "local.gguf".to_string(),
        }))
    }

    #[test]
    fn install_declines_when_a_sidecar_won_the_window() {
        // The phase-3 re-check resolves from brain_dir: this tmp brain is
        // Connected, so the decline must come from the Sidecar, not Strict.
        let tmp = tempfile::TempDir::new().unwrap();
        let cfg = serde_json::json!({ "privacy": { "mode": "connected", "chosen": true } });
        std::fs::write(tmp.path().join("config.json"), cfg.to_string()).unwrap();
        let state = trivial_sidecar_state();
        let built = GenerationProvider::External {
            base_url: "https://api.example.com/v1".into(),
            api_key: None,
            model_name: "m".into(),
        };
        let outcome = install_rebuilt_provider(&state, tmp.path(), built);
        assert!(matches!(outcome, PrivacyTransitionOutcome::Untouched));
        // The "never touch a Sidecar" rule: the built provider is dropped,
        // the Sidecar stays installed.
        assert!(matches!(
            *state.0.lock().unwrap(),
            GenerationProvider::Sidecar { .. }
        ));
    }

    #[test]
    fn install_rebuilds_an_still_unconfigured_state() {
        let tmp = tempfile::TempDir::new().unwrap();
        let cfg = serde_json::json!({ "privacy": { "mode": "connected", "chosen": true } });
        std::fs::write(tmp.path().join("config.json"), cfg.to_string()).unwrap();
        let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
        let built = GenerationProvider::External {
            base_url: "https://api.example.com/v1".into(),
            api_key: None,
            model_name: "m".into(),
        };
        let outcome = install_rebuilt_provider(&state, tmp.path(), built);
        assert!(matches!(outcome, PrivacyTransitionOutcome::Rebuilt));
        assert!(matches!(
            *state.0.lock().unwrap(),
            GenerationProvider::External { .. }
        ));
    }
}

#[derive(Debug)]
enum RouteInfo {
    Unconfigured,
    Http {
        url: String,
        api_key: Option<String>,
        model: String,
    },
}

impl GenerationProvider {
    fn route_info(&self) -> RouteInfo {
        match self {
            GenerationProvider::Unconfigured => RouteInfo::Unconfigured,
            GenerationProvider::Sidecar { process, model } => RouteInfo::Http {
                url: format!("http://127.0.0.1:{}/v1/chat/completions", process.port),
                api_key: None,
                model: model.clone(),
            },
            GenerationProvider::External {
                base_url,
                api_key,
                model_name,
            } => {
                let model = if model_name.trim().is_empty() {
                    "default".to_string()
                } else {
                    model_name.clone()
                };
                RouteInfo::Http {
                    url: resolve_chat_completions_url(base_url),
                    api_key: api_key.clone(),
                    model,
                }
            }
        }
    }
}

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: Vec<ChatMessage<'a>>,
}

/// Pure gate predicate (spec §T4): true only for an installed
/// `External` provider under a refusing mode. A `Sidecar` route is
/// loopback and proceeds under any mode.
fn call_refused(provider: &GenerationProvider, mode: crate::privacy::PrivacyMode) -> bool {
    matches!(provider, GenerationProvider::External { .. }) && !allows_external_generation(mode)
}

/// Per-call-gated core of the `generate_text` command (spec §T4).
///
/// The EXISTING `route_info()` pipeline is untouched — it normalizes the
/// External URL, applies the `"default"` model fallback, and builds the
/// Sidecar loopback URL. This fn ADDS a mode check before the existing
/// `match route`; it does NOT re-derive the route. Mode resolution uses the
/// RAW-CONFIG read (`BrainConfig::load_lenient` + `privacy::effective_mode`),
/// NOT `resolve_privacy_state` (the latter hits the keyring and can WRITE
/// config.json on an unchosen mode — unacceptable per-call side effects).
/// Unchosen/unreadable reads as Strict (fail-closed), mirroring the
/// synthesis gate's documented NOTE.
pub async fn generate_text_inner(
    system_prompt: String,
    user_prompt: String,
    state: &InferenceState,
    brain_dir: &Path,
) -> Result<String, String> {
    let paths = crate::retrieval::brain_paths_for(brain_dir);
    // RAW-config read (fail-closed posture, no per-call side effects —
    // same NOTE as the synthesis gate). NOT resolve_privacy_state.
    // Resolved BEFORE the lock so the refusal decision and the route
    // come from the SAME provider snapshot (the gate calls call_refused
    // on that snapshot).
    // (impl review r2 minor 1) Track whether the mode came from a lenient
    // fallback (unreadable config or missing privacy section): a refusal
    // decided by fallback state can be SPURIOUS (the CI 2026-11-20/24
    // shape — the same path reads a valid file moments later), so that
    // case leaves an eprintln trace at the refusal, mirroring the
    // readiness path's diagnostic re-load. The trace never changes the
    // decision.
    let (mode, fallback_mode) = match crate::config::BrainConfig::load_lenient(&paths) {
        Ok(report) => {
            let fallback = report.privacy_missing;
            (
                crate::privacy::effective_mode(&report.config.privacy),
                fallback,
            )
        }
        Err(_) => (crate::privacy::PrivacyMode::Strict, true),
    };
    // NOTE (impl review r1 minor 2): a refusal in the window between this
    // read and the lock below can be spurious (mode flipped to Connected
    // in between) but is SAFE — it errs closed. The opposite race admits
    // at most one already-in-flight call.
    let (refused, route) = {
        let guard = state.0.lock().unwrap();
        (
            call_refused(&guard, mode),
            guard.route_info(), // EXISTING pipeline: URL normalization,
                                // "default" model fallback, Sidecar loopback URL
        )
    };
    if refused {
        if fallback_mode {
            eprintln!(
                "[generate_text] refused on FALLBACK privacy state (fail-closed \
                 Strict): cfg={} exists={}",
                paths.config_path.display(),
                paths.config_path.exists()
            );
        }
        return Err(PRIVACY_REFUSAL_MSG.to_string());
    }
    // EXISTING match route continues UNCHANGED (Unconfigured →
    // provider-not-ready; Http → the request build). Sidecar keeps its
    // request path under any mode.
    match route {
        RouteInfo::Unconfigured => Err("provider-not-ready".to_string()),
        RouteInfo::Http {
            url,
            api_key,
            model,
        } => {
            let payload = ChatRequest {
                model: &model,
                messages: vec![
                    ChatMessage {
                        role: "system",
                        content: &system_prompt,
                    },
                    ChatMessage {
                        role: "user",
                        content: &user_prompt,
                    },
                ],
            };
            // #393 W8 (T4 M1, refined T4 c2): the clamp protects LOOPBACK
            // targets — their authorization rests on being on-machine, so
            // proxies/redirects must never carry them off it. External
            // endpoints in allowing modes are ordinary remote services and
            // keep default proxy/redirect behavior.
            let clamp = crate::privacy::is_loopback_url(&url);
            let client = if clamp {
                reqwest::Client::builder()
                    .no_proxy()
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
                    .map_err(|e| e.to_string())?
            } else {
                reqwest::Client::new()
            };
            let mut req = client.post(&url).json(&payload);
            if let Some(key) = api_key {
                req = req.header("Authorization", format!("Bearer {key}"));
            }
            let resp = req.send().await.map_err(|e| e.to_string())?;
            let body: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
            body["choices"][0]["message"]["content"]
                .as_str()
                .map(|s| s.to_string())
                .ok_or_else(|| "missing content in /v1/chat/completions response".to_string())
        }
    }
}

#[tauri::command]
pub async fn generate_text(
    system_prompt: String,
    user_prompt: String,
    state: State<'_, InferenceState>,
) -> Result<String, String> {
    generate_text_inner(
        system_prompt,
        user_prompt,
        &state,
        &crate::retrieval::resolve_brain_paths().brain_dir,
    )
    .await
}

fn sidecar_binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "llama-server.exe"
    } else {
        "llama-server"
    }
}

fn initialize_provider_inner(
    brain_dir: &Path,
    config: &GenerationConfig,
    app: Option<&AppHandle>,
) -> Result<GenerationProvider> {
    match config.provider {
        GenerationProviderKind::Unconfigured => Ok(GenerationProvider::Unconfigured),
        GenerationProviderKind::External => {
            // INTENT rule 11.1: Strict sends nothing to any other computer.
            // This arm refuses by mode alone — it never inspects the
            // address, so even a loopback External URL is refused under
            // Strict. The Sidecar arm is always local and is not gated by
            // mode at all, so the two arms disagree on loopback; the
            // divergence is tracked in #468 for an owner ruling (a rule
            // 11.2 locality question).
            // Fail closed: if the privacy state cannot be resolved (corrupt
            // config, unresolvable brain path), treat it as Strict. Same
            // stable refusal message as the save-time gate — callers and
            // tests match on it.
            // NOTE (impl review r1 minor 1): this startup/save-time gate
            // DELIBERATELY uses the keyring-aware `resolve_privacy_state`
            // (not the raw-config read the per-call gate uses): startup
            // must run the unchosen-mode migration write once, and the
            // reads currently agree. The per-call gate cannot afford that
            // read's keyring hit / config write per call.
            let mode = match crate::privacy::resolve_privacy_state(
                brain_dir,
                &crate::cloud_bridge::pairing::KeyringPairingTokenStore,
            ) {
                Ok(state) => state.mode,
                Err(_) => crate::privacy::PrivacyMode::Strict,
            };
            if !crate::privacy::allows_external_generation(mode) {
                return Err(anyhow::anyhow!(PRIVACY_REFUSAL_MSG));
            }
            let base_url = config.external_url.clone().unwrap_or_default();
            if base_url.trim().is_empty() {
                return Err(anyhow::anyhow!("external URL must not be empty"));
            }
            let model_name = config
                .model_name
                .clone()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| "default".to_string());
            Ok(GenerationProvider::External {
                base_url,
                api_key: config.api_key.clone(),
                model_name,
            })
        }
        GenerationProviderKind::Sidecar => {
            let model_rel = config
                .model_path
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("sidecar requires model_path"))?;
            let binary = brain_dir.join("bin").join(sidecar_binary_name());
            if !binary.exists() {
                return Err(anyhow::anyhow!(
                    "llama-server binary not found at {}",
                    binary.display()
                ));
            }
            let model_abs = resolve_model_path(brain_dir, model_rel);
            if !model_abs.exists() {
                return Err(anyhow::anyhow!(
                    "model file not found at {}",
                    model_abs.display()
                ));
            }
            let model_name = model_rel
                .split(std::path::MAIN_SEPARATOR)
                .next_back()
                .unwrap_or_default()
                .to_string();
            let port = pick_port()?;
            let mut proc = spawn_sidecar(&binary, &model_abs, port)?;
            let app = app.ok_or_else(|| anyhow::anyhow!("sidecar provider requires app handle"))?;
            await_sidecar_ready(&mut proc, app)?;
            std::env::set_var("OLLAMA_BASE_URL", format!("http://127.0.0.1:{}", port));
            Ok(GenerationProvider::Sidecar {
                process: proc,
                model: model_name,
            })
        }
    }
}

pub fn initialize_provider(
    brain_dir: &Path,
    config: &GenerationConfig,
    app: &AppHandle,
) -> Result<GenerationProvider> {
    initialize_provider_inner(brain_dir, config, Some(app))
}

/// Headless provider build for tests and non-GUI callers: no AppHandle,
/// so no Sidecar support (Sidecar returns the existing app-handle error).
pub fn initialize_provider_headless(
    brain_dir: &Path,
    config: &GenerationConfig,
) -> Result<GenerationProvider> {
    initialize_provider_inner(brain_dir, config, None)
}

/// Route a panel save through the unified loader + writer so we honor
/// `CURATED_BRAIN_DB` / `CURATED_BRAIN_CONFIG`, atomic temp files, and
/// malformed-JSON safety.  Preserves any legacy plaintext `api_key` already
/// on disk when the incoming value is None — matching the historical
/// `write_config` raw-document-merge contract.
#[allow(deprecated)]
pub fn update_provider_with_brain_path(
    brain_path: &Path,
    config: GenerationConfig,
    state: &InferenceState,
    app: Option<&AppHandle>,
) -> Result<(), String> {
    let privacy_state = privacy::resolve_privacy_state(brain_path, &KeyringPairingTokenStore)
        .map_err(|e| e.to_string())?;
    if config.provider == GenerationProviderKind::External
        && !allows_external_generation(privacy_state.mode)
    {
        return Err(PRIVACY_REFUSAL_MSG.to_string());
    }
    // NOTE (T4 r1 m5): the build below and the install at the end of this
    // fn do NOT hold the lifecycle lock `set_privacy_mode_inner` holds. A
    // Strict switch landing in that window finds nothing to evict and the
    // External provider installs afterwards — the T2 guarantee is
    // best-effort in that window. No leak either way: the per-call gate
    // (`generate_text_inner`) re-checks the mode before every call.

    // Use the incoming config (including its api_key) for the immediate
    // provider init only — never for disk persistence.  Credentials on disk
    // come from the environment (or pre-existing legacy entries preserved
    // here from the unified loader).
    let new_provider = match initialize_provider_inner(brain_path, &config, app) {
        Ok(provider) => provider,
        Err(e) => {
            // No disk write on this failure path (M1, opus confirming
            // review): initialize_provider_inner failed BEFORE any disk
            // write, so the on-disk config — including the generation
            // block with any legacy plaintext api_key — is already
            // exactly the user's last valid state. A rollback write here
            // (commit f9998dc reset `generation` to the shipped default
            // and rewrote the file) wiped real credentials and provider
            // settings on a failed init. NEITHER failure path in this
            // function writes to disk, and neither touches the in-memory
            // state: the file keeps the last valid configuration, so the
            // provider already running from it stays active (dropping it
            // to `Unconfigured` would disable a working provider for the
            // session while disk still says it is configured). Same
            // contract as the post-write site below.
            return Err(e.to_string());
        }
    };

    // Load the current unified config (preserves any legacy plaintext api_key
    // on disk), overlay the new generation block, and write via the unified
    // writer.  `BrainConfig::write` honors `CURATED_BRAIN_DB` /
    // `CURATED_BRAIN_CONFIG`, uses a unique temp filename, and treats
    // malformed JSON as fatal.
    let paths = crate::retrieval::brain_paths_for(brain_path);
    let mut cfg = crate::config::BrainConfig::load_lenient(&paths)
        .map_err(|e| format!("config.json failed to load: {e}"))?
        .config;

    let mut config_for_disk = config;
    // Strip the panel-supplied api_key before persisting: a new credential
    // must come from the environment, never from the settings panel.  Any
    // legacy plaintext key already on disk is carried through unchanged, so
    // a panel save can neither wipe nor replace a pre-existing credential.
    config_for_disk.api_key = cfg.generation.api_key.clone();
    cfg.generation = config_for_disk;

    if let Err(e) = cfg.write(&paths) {
        // No rollback write on this failure path (m4, opus confirming
        // review): `BrainConfig::write` is atomic — it writes a unique
        // temp file and renames only on success — so a failed write never
        // changed the file. There is nothing to undo, and re-writing the
        // just-loaded config could only add a second failure mode.
        //
        // This matches the pre-write site above: NEITHER failure path in
        // this function writes to disk. The on-disk config — including
        // the generation block with any legacy plaintext api_key — keeps
        // the user's last valid configuration untouched.
        //
        // In-memory, the PRIOR provider stays: it is exactly what disk
        // still describes. The panel's values were not persisted, so they
        // are not activated either (`new_provider` is dropped).
        return Err(format!("settings could not be saved to disk: {e}"));
    }

    let mut guard = state.0.lock().unwrap();
    *guard = new_provider;
    if let Some(app) = app {
        let _ = app.emit("provider-ready", ());
    }
    Ok(())
}

#[tauri::command]
pub fn update_provider(
    config: GenerationConfig,
    state: State<'_, InferenceState>,
    app: AppHandle,
) -> Result<(), String> {
    let brain_dir = crate::get_brain_dir_inner();
    let brain_path = Path::new(&brain_dir);

    update_provider_with_brain_path(brain_path, config, &state, Some(&app))
}

/// Frontend-facing response shape for `get_provider_config`.
///
/// The fields `generation` and `embedding` use the same flat shape the
/// previous response did so existing UI code keeps working.  The
/// `diagnostics` and `missing_blocks` surfaces expose lenient-loader output
/// so the UI can surface missing/incomplete config blocks to the user
/// rather than silently falling back to an unconfigured LLM.
#[derive(serde::Serialize)]
pub struct ProviderConfigResponse {
    pub generation: GenerationConfig,
    pub embedding: EmbeddingConfig,
    pub diagnostics: Vec<String>,
    pub missing_blocks: crate::config::MissingBlocks,
}

/// Build a [`ProviderConfigResponse`] from a [`BrainConfig::load_lenient`]
/// report.  Pulled out of the command so tests can exercise the projection
/// without standing up a full Tauri runtime.
pub fn build_provider_config_response(
    report: &crate::config::LoadReport,
) -> ProviderConfigResponse {
    let missing = crate::config::MissingBlocks {
        generation: report.generation_missing,
        embedding: report.embedding_missing,
        vault_path: report.vault_path_missing,
        privacy: report.privacy_missing,
    };

    ProviderConfigResponse {
        generation: report.config.generation.clone(),
        embedding: report.config.embedding.clone(),
        diagnostics: report.diagnostics.clone(),
        missing_blocks: missing,
    }
}

#[tauri::command]
pub fn get_provider_config() -> Result<ProviderConfigResponse, String> {
    // Use the unified lenient loader so we surface diagnostics rather than
    // silently falling back to `LlmConfig::default()` via the deprecated
    // `read_config`.  Callers that only need `generation`/`embedding` still
    // see them at the top level; diagnostics and missing-block flags ride
    // alongside them.
    let paths = crate::retrieval::resolve_brain_paths();
    let report = crate::config::BrainConfig::load_lenient(&paths)
        .map_err(|e| format!("config.json failed to load: {e}"))?;
    Ok(build_provider_config_response(&report))
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn sanitize_filename(filename: &str) -> Result<&str, String> {
    if filename.contains('/') || filename.contains('\\') {
        return Err("filename must not contain path separators".to_string());
    }
    let file_name = std::path::Path::new(filename)
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "filename must be a valid single path component".to_string())?;
    Ok(file_name)
}

pub use crate::embedder::{is_download_privacy_refusal, DOWNLOAD_PRIVACY_REFUSAL_MSG};

/// The `AppHandle`-free download gate (#393 W8.5, R5), called first by both
/// download commands. It gates the FETCH only: installed binaries and weights
/// keep running under Strict.
pub fn download_privacy_gate_inner() -> Result<(), String> {
    match privacy::raw_configured_mode(&crate::retrieval::resolve_brain_paths()) {
        Some(privacy::PrivacyMode::Strict) => Err(DOWNLOAD_PRIVACY_REFUSAL_MSG.to_string()),
        Some(_) => Ok(()),
        None => Err(
            "could not read the privacy mode from config.json; nothing was downloaded".to_string(),
        ),
    }
}

fn stream_download(url: &str, dest: &Path, app: &AppHandle, event: &str) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let client = Client::new();
    let mut response = client.get(url).send()?;
    let total = response.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(dest)?;
    let mut downloaded: u64 = 0;
    let mut buf = [0u8; 65536];
    loop {
        let n = response.read(&mut buf)?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut file, &buf[..n])?;
        downloaded += n as u64;
        let _ = app.emit(
            event,
            serde_json::json!({ "downloaded": downloaded, "total": total }),
        );
    }
    Ok(())
}

fn llama_server_release_url() -> Result<(String, String)> {
    if let (Ok(url), Ok(sha)) = (
        std::env::var("LLAMA_SERVER_RELEASE_URL"),
        std::env::var("LLAMA_SERVER_RELEASE_SHA256"),
    ) {
        return Ok((url, sha));
    }

    const TODO_URL: &str = "REPLACE_WITH_PINNED_LLAMA_CPP_RELEASE_URL";
    const TODO_SHA: &str = "REPLACE_WITH_SHA256_OF_BINARY";

    if TODO_URL.starts_with("REPLACE_WITH_") || TODO_SHA.starts_with("REPLACE_WITH_") {
        return Err(anyhow::anyhow!(
            "automatic sidecar download is not configured: set LLAMA_SERVER_RELEASE_URL and LLAMA_SERVER_RELEASE_SHA256 or update the hardcoded platform release values"
        ));
    }

    // Every supported target is currently served from the same release URL;
    // `cfg!` is evaluated at compile time so the `match` collapses into a single
    // concrete value at build time. When platform-specific release URLs land,
    // populate each arm with its own value.
    #[allow(clippy::if_same_then_else)]
    let url = match () {
        _ if cfg!(all(target_os = "macos", target_arch = "aarch64")) => TODO_URL.to_string(),
        _ if cfg!(all(target_os = "macos", target_arch = "x86_64")) => TODO_URL.to_string(),
        _ if cfg!(all(target_os = "windows", target_arch = "x86_64")) => TODO_URL.to_string(),
        _ if cfg!(all(target_os = "linux", target_arch = "x86_64")) => TODO_URL.to_string(),
        _ => {
            return Err(anyhow::anyhow!(
                "unsupported platform for automatic llama-server download"
            ));
        }
    };

    Ok((url, TODO_SHA.to_string()))
}

#[tauri::command]
pub fn download_sidecar_engine(app: AppHandle) -> Result<(), String> {
    download_privacy_gate_inner()?;
    let brain_dir = crate::get_brain_dir_inner();
    let brain_path = Path::new(&brain_dir);
    let (url, expected_sha) = llama_server_release_url().map_err(|e| e.to_string())?;
    let dest = brain_path.join("bin").join(sidecar_binary_name());

    stream_download(&url, &dest, &app, "sidecar-download-progress").map_err(|e| e.to_string())?;

    let actual = sha256_file(&dest).map_err(|e| e.to_string())?;
    if actual != expected_sha {
        let _ = std::fs::remove_file(&dest);
        return Err(format!(
            "checksum mismatch: expected {expected_sha}, got {actual}"
        ));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&dest)
            .map_err(|e| e.to_string())?
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&dest, perms).map_err(|e| e.to_string())?;
    }

    Ok(())
}

#[tauri::command]
pub fn download_model_weights(
    url: String,
    filename: String,
    expected_sha256: String,
    app: AppHandle,
) -> Result<(), String> {
    download_privacy_gate_inner()?;
    let brain_dir = crate::get_brain_dir_inner();
    let brain_path = Path::new(&brain_dir);
    let filename = sanitize_filename(&filename)?;
    let dest = brain_path.join("models").join(filename);

    stream_download(&url, &dest, &app, "gguf-download-progress").map_err(|e| e.to_string())?;

    let actual = sha256_file(&dest).map_err(|e| e.to_string())?;
    if actual != expected_sha256 {
        let _ = std::fs::remove_file(&dest);
        return Err(format!(
            "model checksum mismatch: expected {expected_sha256}, got {actual}"
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privacy::PrivacyMode;
    use tempfile::TempDir;

    #[test]
    fn chat_request_serializes_to_openai_schema() {
        let req = ChatRequest {
            model: "llama3.2",
            messages: vec![
                ChatMessage {
                    role: "system",
                    content: "be helpful",
                },
                ChatMessage {
                    role: "user",
                    content: "hello",
                },
            ],
        };
        let json: serde_json::Value = serde_json::to_value(&req).unwrap();
        assert_eq!(json["messages"][0]["role"], "system");
        assert_eq!(json["messages"][0]["content"], "be helpful");
        assert_eq!(json["messages"][1]["role"], "user");
        assert_eq!(json["messages"][1]["content"], "hello");
        assert!(
            json.get("stream").is_none(),
            "payload should not include stream"
        );
        assert!(
            json.get("messages").is_some(),
            "top-level 'messages' key must exist"
        );
        assert!(json["messages"].is_array(), "'messages' must be an array");
    }

    #[test]
    fn unconfigured_provider_routes_to_unconfigured() {
        let p = GenerationProvider::Unconfigured;
        assert!(matches!(p.route_info(), RouteInfo::Unconfigured));
    }

    #[test]
    fn external_provider_normalizes_url_correctly() {
        let p = GenerationProvider::External {
            base_url: "http://localhost:11434/v1".to_string(),
            api_key: None,
            model_name: "llama3.2".to_string(),
        };
        let RouteInfo::Http { url, .. } = p.route_info() else {
            panic!()
        };
        assert_eq!(url, "http://localhost:11434/v1/chat/completions");
    }

    #[test]
    fn external_provider_without_v1_suffix_gets_it_appended() {
        let p = GenerationProvider::External {
            base_url: "http://localhost:11434".to_string(),
            api_key: Some("key123".to_string()),
            model_name: "gpt-4o".to_string(),
        };
        let RouteInfo::Http {
            url,
            api_key,
            model,
        } = p.route_info()
        else {
            panic!()
        };
        assert_eq!(url, "http://localhost:11434/v1/chat/completions");
        assert_eq!(api_key.as_deref(), Some("key123"));
        assert_eq!(model, "gpt-4o");
    }

    #[test]
    fn external_provider_versioned_base_appends_chat_completions_only() {
        let p = GenerationProvider::External {
            base_url: "https://api.z.ai/api/coding/paas/v4".to_string(),
            api_key: Some("key123".to_string()),
            model_name: "glm-5.3-flash".to_string(),
        };
        let RouteInfo::Http { url, .. } = p.route_info() else {
            panic!()
        };
        assert_eq!(url, "https://api.z.ai/api/coding/paas/v4/chat/completions");
    }

    #[test]
    fn external_provider_with_empty_model_name_defaults_to_default() {
        let p = GenerationProvider::External {
            base_url: "http://localhost:11434".to_string(),
            api_key: Some("key123".to_string()),
            model_name: "  ".to_string(),
        };
        let RouteInfo::Http { model, .. } = p.route_info() else {
            panic!()
        };
        assert_eq!(model, "default");
    }

    /// (T4 r1 M1) The startup emit-suppression keys on this predicate:
    /// the refusal itself is policy-silent, any other error still
    /// emits provider-error.
    #[test]
    fn is_privacy_refusal_matches_only_the_stable_message() {
        assert!(crate::inference::is_privacy_refusal(
            crate::inference::PRIVACY_REFUSAL_MSG
        ));
        assert!(!crate::inference::is_privacy_refusal(
            "external URL must not be empty"
        ));
        assert!(!crate::inference::is_privacy_refusal(""));
    }

    /// Pure gate predicate pin (spec §T4): `call_refused` keys on the
    /// INSTALLED PROVIDER VARIANT, not the route shape — true only for
    /// `External` under a refusing mode; a `Sidecar` route under Strict
    /// must NOT be refused (loopback).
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
        // Trivial SidecarProcess child, same shape as the integration
        // test's trivial_sidecar helper.
        let child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .expect("spawn sleep");
        let sidecar = GenerationProvider::Sidecar {
            process: crate::inference::sidecar::SidecarProcess {
                // Arbitrary fixed port: this assert exercises ONLY the
                // call_refused predicate — no route is built and no
                // network is touched — so the integration helper's
                // portpicker is unnecessary here (impl review r2 minor 5).
                // (T4 r1 m8) `sleep` is Unix-only; see trivial_sidecar's
                // note — CI has no Windows rust leg.
                port: 45999,
                child,
            },
            model: "local.gguf".to_string(),
        };
        assert!(!call_refused(&sidecar, PrivacyMode::Strict));
    }

    #[test]
    fn sha256_file_produces_correct_hash() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("test.bin");
        std::fs::write(&path, b"hello world").unwrap();
        let hash = sha256_file(&path).unwrap();
        assert_eq!(hash.len(), 64, "SHA-256 hex is 64 chars");
        assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    }

    /// End-to-end: `build_provider_config_response` against the unified
    /// lenient loader.  A configuration that is missing the generation
    /// block must surface that fact via `missing_blocks.generation == true`
    /// and a `diagnostics` entry rather than silently producing a default
    /// `LlmConfig` (the historical failure mode of `read_config`).
    #[test]
    fn provider_config_response_surfaces_missing_blocks_as_diagnostics() {
        use crate::config::BrainConfig;
        use crate::retrieval::BrainPaths;
        use std::fs;

        let temp = TempDir::new().unwrap();
        let config_path = temp.path().join("config.json");
        // Only vault_path; generation / embedding / privacy are absent.
        fs::write(&config_path, r#"{"vault_path":"~/vault"}"#).unwrap();

        let paths = BrainPaths {
            brain_dir: temp.path().to_path_buf(),
            config_path: temp.path().join("config.json"),
            db_path: temp.path().join("brain.db"),
        };

        let report = BrainConfig::load_lenient(&paths).unwrap();
        assert!(report.generation_missing, "gen block should be missing");
        assert!(report.embedding_missing, "emb block should be missing");

        let resp = build_provider_config_response(&report);
        assert!(
            resp.missing_blocks.generation,
            "missing_blocks.generation must be true so the UI can show it"
        );
        assert!(
            resp.missing_blocks.embedding,
            "missing_blocks.embedding must be true so the UI can show it"
        );
        assert!(
            !resp.missing_blocks.vault_path,
            "vault_path was present so missing flag must be false"
        );
        // Always-empty diagnostics for a missing-but-parseable file:
        // the helper tracks missing blocks, the message lives in
        // `missing_blocks`.  This test confirms the projection copies
        // diagnostics verbatim.
        assert_eq!(
            resp.diagnostics.len(),
            report.diagnostics.len(),
            "diagnostics must be passed through verbatim"
        );

        // The response must serialize to a JSON shape that the existing
        // frontend wrapper (`useSetupStatus`) can read without further
        // parsing: `generation` and `embedding` ride at the top level.
        let value = serde_json::to_value(&resp).unwrap();
        assert!(value.get("generation").is_some(), "generation at top level");
        assert!(value.get("embedding").is_some(), "embedding at top level");
        assert!(value.get("missing_blocks").is_some());
        assert!(value.get("diagnostics").is_some());
    }

    /// When `config.json` does not exist, the lenient loader returns
    /// diagnostics (`config.json not found: ...`) and flags every block as
    /// missing.  The provider-config command must relay that — never silently
    /// drop it.
    #[test]
    fn provider_config_response_surfaces_missing_config_file() {
        use crate::config::BrainConfig;
        use crate::retrieval::BrainPaths;

        let temp = TempDir::new().unwrap();
        let paths = BrainPaths {
            brain_dir: temp.path().to_path_buf(),
            config_path: temp.path().join("nonexistent.json"),
            db_path: temp.path().join("brain.db"),
        };

        let report = BrainConfig::load_lenient(&paths).unwrap();
        assert!(
            report.diagnostics.iter().any(|d| d.contains("not found")),
            "lenient load must report missing config.json, got {:?}",
            report.diagnostics
        );

        let resp = build_provider_config_response(&report);
        assert!(
            resp.diagnostics.iter().any(|d| d.contains("not found")),
            "missing-config diagnostics must surface verbatim"
        );
        assert!(resp.missing_blocks.generation);
        assert!(resp.missing_blocks.embedding);
        assert!(resp.missing_blocks.vault_path);
    }

    /// m3 (opus confirming review): exercise the REAL failure paths of
    /// `update_provider_with_brain_path` — not hand-rolled re-creations.
    ///
    /// Both failure paths must leave the on-disk config.json byte-identical:
    /// NEITHER failure path may write to disk (M1/m4), so the user's last
    /// valid configuration — including the generation block with any legacy
    /// plaintext api_key — survives a failed save untouched, while the
    /// in-memory state machine reports `Unconfigured` (the panel's values
    /// were never persisted, so reporting them active would lie).
    #[test]
    fn update_provider_init_failure_leaves_disk_untouched() {
        use crate::config::BrainConfig;

        let temp = TempDir::new().unwrap();
        let config_path = temp.path().join("config.json");
        // Privacy is pre-chosen + ephemeral so resolve_privacy_state neither
        // queries the keyring nor writes the Strict default into the file —
        // the only disk mutation under test is the handler's own.
        std::fs::write(
            &config_path,
            r#"{"generation":{"provider":"unconfigured"},"privacy":{"mode":"ephemeral","chosen":true},"x_custom":1}"#,
        )
        .unwrap();
        let before = std::fs::read_to_string(&config_path).unwrap();

        // External + empty external_url fails inside initialize_provider_inner
        // BEFORE any disk write (the pre-write failure path).
        let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
        let err = update_provider_with_brain_path(
            temp.path(),
            GenerationConfig {
                provider: GenerationProviderKind::External,
                external_url: Some(String::new()),
                ..GenerationConfig::default()
            },
            &state,
            None,
        )
        .unwrap_err();
        assert!(
            err.contains("external URL must not be empty"),
            "unexpected error: {err}"
        );
        assert_eq!(
            std::fs::read_to_string(&config_path).unwrap(),
            before,
            "pre-write failure path must not touch config.json"
        );
        assert!(matches!(
            *state.0.lock().unwrap(),
            GenerationProvider::Unconfigured
        ));
        // Sanity: the file is still loadable and carries the unknown key.
        let cfg = BrainConfig::load_lenient(&crate::retrieval::brain_paths_for(temp.path()))
            .unwrap()
            .config;
        assert_eq!(
            cfg.preserved_keys.as_ref().and_then(|v| v.get("x_custom")),
            Some(&serde_json::json!(1))
        );
    }

    /// m3 twin-site companion (opus confirming review): the POST-write
    /// failure path (cfg.write fails) must also leave the on-disk file
    /// byte-identical and drop the state machine to `Unconfigured`. The
    /// brain dir is made read-only AFTER the config is written, so the
    /// atomic write fails creating its temp file while every read in the
    /// handler still succeeds; the pre-chosen privacy block keeps
    /// resolve_privacy_state from writing.
    #[test]
    #[cfg(unix)] // PermissionsExt — the read-only-dir trick has no Windows twin
    fn update_provider_write_failure_leaves_disk_untouched() {
        use std::os::unix::fs::PermissionsExt;

        let temp = TempDir::new().unwrap();
        let config_path = temp.path().join("config.json");
        std::fs::write(
            &config_path,
            r#"{"generation":{"provider":"unconfigured"},"privacy":{"mode":"ephemeral","chosen":true},"x_custom":1}"#,
        )
        .unwrap();
        let before = std::fs::read_to_string(&config_path).unwrap();

        std::fs::set_permissions(temp.path(), std::fs::Permissions::from_mode(0o555)).unwrap();

        let state = InferenceState(Mutex::new(GenerationProvider::Unconfigured));
        let err = update_provider_with_brain_path(
            temp.path(),
            GenerationConfig {
                provider: GenerationProviderKind::External,
                external_url: Some("http://localhost:11434/v1".to_string()),
                ..GenerationConfig::default()
            },
            &state,
            None,
        )
        .unwrap_err();

        // Restore before TempDir drop (remove_dir_all needs write access).
        std::fs::set_permissions(temp.path(), std::fs::Permissions::from_mode(0o755)).unwrap();

        assert!(
            err.starts_with("settings could not be saved to disk:"),
            "unexpected error: {err}"
        );
        assert!(
            !err.contains("rollback failed:"),
            "no rollback write exists, so no rollback-failure suffix: {err}"
        );
        assert_eq!(
            std::fs::read_to_string(&config_path).unwrap(),
            before,
            "post-write failure path must not touch config.json"
        );
        assert!(matches!(
            *state.0.lock().unwrap(),
            GenerationProvider::Unconfigured
        ));
    }
}
