pub mod chunker;
pub mod cloud_bridge;
pub mod commands;
pub mod config;
pub mod ct_sql_functions;
pub mod db;
pub mod doctor;

/// Re-export: every filtered consumer calls this before preparing its
/// chunk query (working-memory-age plan Task 2; registration-at-consumer
/// sites land in Task 4).
pub use ct_sql_functions::register_ct_functions;
mod drafts_api;
pub mod embed_scheme;
pub mod embed_sweep;
pub mod embedder;
mod entities_api;
pub mod graph;
mod hasher;
pub mod indexer;
pub mod inference;
pub mod librarian;
#[cfg(feature = "mcp-server")]
pub mod mcp_server;
pub mod okf;
mod okf_api;
pub mod onboard;
pub mod ontology_config;
pub mod outbox;
mod pipeline;
pub mod privacy;
pub mod prompt_drop;
mod proposals_api;
pub mod queue_api;
pub mod recall_bench_fixture;
pub mod reconcile;
pub mod retrieval;
pub mod scifact_fixture;
pub mod search;
mod setup;
mod timeline_api;
pub mod tool_dispatch;
pub mod trusted_links;
pub mod two_stage;
pub mod vault;
pub mod walk_vault;
pub mod watcher;
pub mod wiki_diagnostics;
pub mod wiki_graph;
pub mod wisdom_brief;
pub mod wisdom_deposit;
pub mod wisdom_kind;
pub mod wisdom_match;

use crate::embedder::embed_batch;
use crate::inference::{
    download_model_weights, download_sidecar_engine, generate_text, get_provider_config,
    initialize_provider, update_provider, GenerationProvider, InferenceState,
};
use crate::vault::safe_path::AGENTS_DEPOSIT_DIR;
use chunker::should_ingest_extension;
use cloud_bridge::pairing::PairingTokenStore;
use db::queue::enqueue_vault_event;
use db::reconcile::ReconcileSummary;
use db::AppDb;
use outbox::{
    postgres::{spawn_postgres_worker, OutboxWorkerHandle},
    OutboxConfig,
};
#[cfg(feature = "test-utils")]
pub use pipeline::watchdog::heartbeat::Heartbeat;
// The pending-queue drain surface (spec §5 sweep) — integration tests drive
// the production drain directly (T7 cadence pins, spec §7.5.2–4). Gated on
// test-utils like the Heartbeat export it mirrors (T3 ladder m4): the only
// consumers are the integration targets, which build with the feature.
#[cfg(feature = "test-utils")]
pub use pipeline::watchdog::sweep::{sweep, InFlightClaims};
#[cfg(not(feature = "test-utils"))]
use pipeline::PipelineJob;
use pipeline::{start_pipeline, PipelineStatusEvent};
#[cfg(feature = "test-utils")]
pub use pipeline::{PipelineJob, PipelineWorker};
// #393 W10.4: test-utils-gated re-export conveniences for the integration
// tests (the W8 battery). SPEC ADAPTATION: the spec's `pub(crate)` +
// `pub use` pattern does not compile (E0364/E0365 — a `pub use` cannot
// re-export a `pub(crate)` item), so the items stay `pub` (as the
// PipelineJob pattern above does) and only the crate-root re-exports are
// feature-gated. Same-module items (set_privacy_mode_inner,
// SetPrivacyModeResult) need no re-export.
#[cfg(feature = "test-utils")]
pub use inference::{apply_privacy_transition, PrivacyTransitionOutcome};
#[cfg(any(test, feature = "test-utils"))]
pub use outbox::postgres::dummy_outbox_handle;
// OutboxWorkerState is `pub` in the public `outbox` module (reachable as
// `tauri_app_lib::outbox::OutboxWorkerState` regardless), so this re-export
// is unconditional — gating it would only change the convenience path.
pub use outbox::OutboxWorkerState;
use rusqlite::types::Value as SqlVal;
use rusqlite::OptionalExtension;
use serde_json::{json, Value as JsonVal};
use setup::{
    check_ollama as ollama_check, list_local_models as ollama_models, pull_model as ollama_pull,
    recommended_model as ollama_recommended, start_ollama_server as ollama_start, OllamaStatus,
};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc::Sender, Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use vault::VaultConfig;
use watcher::{spawn_vault_watcher, VaultEvent, VaultLock, WatcherHandle};

pub struct DbState(Mutex<AppDb>);
struct VaultConfigState(Mutex<VaultConfig>);
pub struct EmbedProfileState(Mutex<crate::embedder::EmbedProfile>);

/// Inner components of `PipelineHolder`: the job sender, worker thread, the
/// consumer-side job counter, the optional channel for `PipelineStatusEvent`
/// listeners, and the worker's `Heartbeat` (spec §2.1) shared with the
/// watchdog supervisor. Extracted as a type alias so `PipelineHolder`'s
/// declaration stays below clippy::type_complexity's threshold.
type PipelineHolderInner = Option<pipeline::PipelineHandle>;

struct PipelineHolder(Mutex<PipelineHolderInner>);
struct WatcherStarted(Mutex<Option<(PathBuf, WatcherHandle)>>);
struct ReconcileScheduler(Mutex<Option<(Sender<()>, std::thread::JoinHandle<()>)>>);
struct WikiStatusState(Mutex<WikiStatusFlags>);
/// Periodic watcher self-check monitor (spec 2026-09-24 §2): cancel flag +
/// join handle, owned by `start_file_watcher_inner` the same way the
/// watchdog supervisor is. One monitor runs per armed watcher; the monitor
/// resolves the live handle and vault per tick and latches degraded when the
/// watcher never armed, died (no Linux inotify fd), or recorded a notify
/// error since the last clean tick.
struct WatcherMonitor(Mutex<Option<WatcherMonitorHandle>>);
struct WatcherMonitorHandle {
    cancel: Arc<AtomicBool>,
    join: std::thread::JoinHandle<()>,
}

impl WatcherMonitorHandle {
    /// Signal the monitor to exit and give it a bounded window (spec §2:
    /// on timeout abandon — safe because a wedged monitor that eventually
    /// wakes re-resolves state per tick and, after `replace_monitor` has
    /// swapped in the new generation, no longer finds the stale handle it
    /// was inspecting — worst case it logs one latched line alongside the
    /// new monitor before exiting; the spec accepts that window).
    fn stop(self) {
        self.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        let finished =
            crate::pipeline::watchdog::join_with_timeout(self.join, Duration::from_secs(2));
        if !finished {
            eprintln!("[watcher-monitor] monitor thread did not exit within 2s; abandoning it");
        }
    }
}

/// Latch degraded watcher health + append to the vault's errors.log (spec
/// §2: same write_error_log pattern as pipeline/mod.rs, spec §4: errors.log
/// is the persistent, loud surface the status event cannot guarantee).
fn latch_watcher_degraded(app: &AppHandle, reason: &str) {
    let vault = app
        .try_state::<VaultConfigState>()
        .and_then(|vs| {
            let guard = vs.0.lock().ok()?;
            guard.get_vault_path().ok().flatten()
        })
        .map(PathBuf::from);
    pipeline::write_error_log(
        vault.as_deref(),
        &format!("[watcher-monitor] degraded: {reason}"),
    );
    update_wiki_status_from_app(app, |flags| {
        flags.watcher_health = WatcherHealth::Degraded;
    });
}

/// Process-wide re-arm backoff (#297). A `static`, not per monitor:
/// every start replaces the monitor, so a per-monitor count would
/// reset on each failure and never exhaust.
struct RearmBackoff {
    attempts: u32,
    last_attempt: Option<Instant>,
    in_flight: bool,
    exhausted_logged: bool,
}

impl RearmBackoff {
    /// Start a fresh episode. `in_flight` stays: the detached re-arm
    /// thread owns that flag.
    fn reset(&mut self) {
        self.attempts = 0;
        self.last_attempt = None;
        self.exhausted_logged = false;
    }
}

static WATCHER_REARM: Mutex<RearmBackoff> = Mutex::new(RearmBackoff {
    attempts: 0,
    last_attempt: None,
    in_flight: false,
    exhausted_logged: false,
});

/// Clear the degraded latch (recovery: monitor tick saw an armed, live,
/// error-free watcher again, or a fresh watcher just armed successfully).
fn clear_watcher_degraded(app: &AppHandle) {
    WATCHER_REARM
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .reset();
    update_wiki_status_from_app(app, |flags| {
        flags.watcher_health = WatcherHealth::Working;
    });
}

/// Verdict for one monitor tick, pure so the latch semantics (spec §2 +
/// Opus review M1/m4) are unit-testable without an AppHandle, a notify
/// backend, or wall-clock sleeps: feed it the tick plate and the latches
/// the thread carries, get back what to do.
///
/// `last_seen_error_secs` is the highest error timestamp already judged —
/// comparing against IT (not the last clean tick) means an error recorded
/// in the same wall-clock second as a clean tick is still seen (m4), and
/// a consumed error never re-trips on later ticks (M1).
///
/// The returned `degraded_now` is `true` when the tick must be latched
/// degraded (armed_at == 0, dead watcher, a NEW notify error, or no handle
/// at all — which spec §2 treats as "never armed") and `false` on a clean
/// tick. `new_seen_error` hands back the consumed timestamp so the caller
/// can update its latch even when the verdict is clean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MonitorTick {
    degraded_now: bool,
    new_seen_error: u64,
}

fn monitor_tick_verdict(tick: Option<(u64, u64, bool)>, last_seen_error_secs: u64) -> MonitorTick {
    let Some((armed_at, last_error_at, alive)) = tick else {
        // No registered handle: degraded by definition; nothing new consumed.
        return MonitorTick {
            degraded_now: true,
            new_seen_error: last_seen_error_secs,
        };
    };
    let new_seen_error = last_error_at.max(last_seen_error_secs);
    let is_degraded =
        armed_at == 0 || !alive || (last_error_at != 0 && last_error_at > last_seen_error_secs);
    MonitorTick {
        degraded_now: is_degraded,
        new_seen_error,
    }
}

/// Minimum gap before re-arm attempt N+1, measured from attempt N.
/// Attempt 1 fires at the first tick that finds no handle.
const REARM_MIN_GAPS: [Duration; 5] = [
    Duration::from_secs(0),
    Duration::from_secs(60),
    Duration::from_secs(120),
    Duration::from_secs(300),
    Duration::from_secs(600),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RearmDecision {
    Attempt,
    Wait,
    Exhausted,
}

/// Pure backoff verdict (#297): `Exhausted` once every gap is spent,
/// `Attempt` when no attempt ran yet or the gap has passed, else `Wait`.
fn rearm_decision(attempts: u32, since_last: Option<Duration>) -> RearmDecision {
    let Some(gap) = REARM_MIN_GAPS.get(attempts as usize) else {
        return RearmDecision::Exhausted;
    };
    match since_last {
        None => RearmDecision::Attempt,
        Some(elapsed) if elapsed >= *gap => RearmDecision::Attempt,
        Some(_) => RearmDecision::Wait,
    }
}

#[cfg(test)]
mod watcher_rearm_tests {
    use super::{rearm_decision, RearmBackoff, RearmDecision, REARM_MIN_GAPS};
    use std::time::{Duration, Instant};

    #[test]
    fn rearm_first_attempt_fires_at_once() {
        assert_eq!(rearm_decision(0, None), RearmDecision::Attempt);
    }

    #[test]
    fn rearm_waits_for_the_gap() {
        assert_eq!(
            rearm_decision(1, Some(Duration::from_secs(59))),
            RearmDecision::Wait
        );
        assert_eq!(
            rearm_decision(1, Some(Duration::from_secs(60))),
            RearmDecision::Attempt
        );
    }

    #[test]
    fn rearm_schedule_is_non_decreasing() {
        for pair in REARM_MIN_GAPS.windows(2) {
            assert!(pair[1] >= pair[0], "gaps must not decrease: {pair:?}");
        }
    }

    #[test]
    fn rearm_gaps_match_the_spec_table() {
        // Pins the exact §3.3 values, not just monotonicity: each gap
        // boundary flips Wait → Attempt at the gap, never before.
        let spec: [u64; 5] = [0, 60, 120, 300, 600];
        for (n, gap) in spec.iter().enumerate() {
            let g = Duration::from_secs(*gap);
            assert_eq!(REARM_MIN_GAPS[n], g, "gap {n} must match spec §3.3");
            if *gap > 0 {
                assert_eq!(
                    rearm_decision(n as u32, Some(g - Duration::from_secs(1))),
                    RearmDecision::Wait,
                    "one second before gap {n} must still Wait"
                );
            }
            assert_eq!(
                rearm_decision(n as u32, Some(g)),
                RearmDecision::Attempt,
                "the gap {n} boundary must Attempt"
            );
        }
    }

    #[test]
    fn rearm_exhausts_after_five() {
        assert_eq!(
            rearm_decision(5, Some(Duration::from_secs(3600))),
            RearmDecision::Exhausted
        );
        // Off-by-one guard on the other side: the last attempt stays live.
        assert_eq!(
            rearm_decision(4, Some(Duration::from_secs(601))),
            RearmDecision::Attempt
        );
    }

    #[test]
    fn clear_resets_the_backoff_record() {
        let mut rec = RearmBackoff {
            attempts: 3,
            last_attempt: Some(Instant::now()),
            in_flight: true,
            exhausted_logged: true,
        };
        rec.reset();
        assert_eq!(rec.attempts, 0);
        assert!(rec.last_attempt.is_none());
        assert!(!rec.exhausted_logged);
        assert!(rec.in_flight, "the detached thread owns in_flight");
    }
}

/// Clears `WATCHER_REARM.in_flight` when the detached re-arm thread
/// ends: on a normal return, on a missing state, and on a panic unwind.
/// Without the guard, a panic in the attempt would leave `in_flight`
/// set, and the monitor would never re-arm again in this process.
struct RearmInFlightGuard;

impl Drop for RearmInFlightGuard {
    fn drop(&mut self) {
        WATCHER_REARM
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .in_flight = false;
    }
}

/// One re-arm step for a "no registered handle" tick (#297). Runs on the
/// monitor thread; the attempt itself runs on a detached thread, because
/// `start_file_watcher_inner` calls `replace_monitor`, which joins the
/// calling monitor (a self-join waits the full 2 s timeout).
fn maybe_rearm_watcher(app: &AppHandle) {
    let mut rec = WATCHER_REARM
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if rec.in_flight {
        return;
    }
    match rearm_decision(rec.attempts, rec.last_attempt.map(|t| t.elapsed())) {
        RearmDecision::Wait => {}
        RearmDecision::Exhausted => {
            if !rec.exhausted_logged {
                rec.exhausted_logged = true;
                drop(rec);
                let reason = format!(
                    "watcher re-arm gave up after {} attempts; restart the \
                     app, or switch to another vault and back, to retry",
                    REARM_MIN_GAPS.len()
                );
                latch_watcher_degraded(app, &reason);
            }
        }
        RearmDecision::Attempt => {
            rec.attempts += 1;
            rec.last_attempt = Some(Instant::now());
            rec.in_flight = true;
            drop(rec);
            let app_thread = app.clone();
            let spawned = std::thread::Builder::new()
                .name("watcher-rearm".into())
                .spawn(move || {
                    let _in_flight = RearmInFlightGuard;
                    run_rearm_attempt(&app_thread);
                });
            if spawned.is_err() {
                // Spawn refused (e.g. thread limit): clear in_flight so
                // a later tick retries after the gap; the failure counts
                // as one attempt, so the schedule stays bounded. No
                // errors.log write here (T3 step 9 rule).
                let mut rec = WATCHER_REARM
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                rec.in_flight = false;
            }
        }
    }
}

/// One re-arm attempt: resolve the seven managed states, then start.
/// A missing state ends the attempt; the result is discarded. Failure
/// paths that reach the start wrapper's `Err` arm latch and log, but
/// an early `?` inside `start_file_watcher_inner` (e.g.
/// `canonical_vault_from_config` on a missing or unmounted vault
/// directory) consumes the attempt silently; until the exhausted line
/// fires, those attempts leave no other trace.
fn run_rearm_attempt(app: &AppHandle) {
    let (
        Some(pipeline),
        Some(db_state),
        Some(vault_state),
        Some(watcher_started),
        Some(heal_scheduler),
        Some(monitor),
        Some(status_state),
    ) = (
        app.try_state::<PipelineHolder>(),
        app.try_state::<DbState>(),
        app.try_state::<VaultConfigState>(),
        app.try_state::<WatcherStarted>(),
        app.try_state::<ReconcileScheduler>(),
        app.try_state::<WatcherMonitor>(),
        app.try_state::<WikiStatusState>(),
    )
    else {
        return;
    };
    let _ = start_file_watcher_inner(
        app,
        pipeline,
        db_state,
        vault_state,
        watcher_started,
        heal_scheduler,
        monitor,
        status_state,
    );
}

/// Spawn the periodic self-check thread. First tick after 5s (quick
/// detection of the never-armed incident class), then every 60s.
///
/// Latch discipline (Opus review of PR #228, M1/M2): the thread tracks its
/// own `degraded` state and only appends to errors.log / emits a status
/// change **on a transition** — a persistent problem writes one line per
/// episode, not one per tick, and a recovery is actually observable. The
/// error disjunct compares against the *consumed* error timestamp
/// (`last_seen_error_secs`), not the last clean tick, so an error recorded
/// in the same wall-clock second as a clean tick is not silently dropped
/// (m4) and a later clean tick can clear the latch.
///
/// Caveat (round-2 m5, reworded round-4 m2): the thread's `degraded` latch
/// is its own view. A caller latch (the start wrapper's, on any Err) CAN
/// outlive this thread's healthy first tick — e.g. the second
/// `canonical_vault_from_config` fails after a concurrent start has already
/// registered a live handle: the wrapper latches Degraded, and a fresh
/// monitor seeing a healthy handle never transitions, so the status stays
/// Degraded until the next start/restart. That is ACCEPTED: the next vault
/// operation clears it, the alternative (per-tick `WikiStatusState` reads)
/// couples the thread to the status lock, and the stale-Degraded window is
/// bounded by the next user-visible watcher action. A missing handle (no
/// registered watcher) now triggers bounded re-arm attempts instead (#297;
/// see `maybe_rearm_watcher`). A "re-arm attempt" is one call of
/// `start_file_watcher_inner` that the monitor triggers after a failed start.
fn spawn_watcher_monitor(app: AppHandle) -> WatcherMonitorHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_thread = cancel.clone();
    let join = std::thread::spawn(move || {
        // Highest `last_error_at` value this loop has already judged. A
        // strictly newer value means a NEW notify error occurred since we
        // last looked (spec §2 tick-latch disjunct). Starts at 0 so an
        // error recorded before the first tick still trips.
        let mut last_seen_error_secs: u64 = 0;
        // Degraded latch: only act on transitions (spec §2 "once per
        // transition"); a clean tick while already working is a no-op.
        // Starts as `None` ("unknown"): the FIRST tick always publishes its
        // verdict — a healthy first tick actively clears any stale caller
        // latch (round-5 m2: a same-vault `start_file_watcher` early-return
        // touches neither monitor nor status, so without this the wrapper's
        // Degraded could outlive it indefinitely), and a degraded first
        // tick logs once (the spec §2 re-assert) instead of being swallowed
        // by a pre-seeded `false`.
        let mut degraded: Option<bool> = None;
        let mut first = true;
        loop {
            let wait = if first {
                first = false;
                Duration::from_secs(5)
            } else {
                Duration::from_secs(60)
            };
            // Sleep in short slices so cancel is honored promptly.
            let deadline = std::time::Instant::now() + wait;
            while std::time::Instant::now() < deadline {
                if cancel_thread.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            if cancel_thread.load(std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            // Per-tick live resolution (spec §2): re-read both states so a
            // vault switch mid-sleep can never make us inspect a stale pair.
            let Some(watcher_state) = app.try_state::<WatcherStarted>() else {
                return;
            };
            // Per-tick verdict computed while briefly holding the watcher
            // lock: armed_at / last_error_at loads + the /proc fd scan are
            // all sub-millisecond, and latching happens outside the guard.
            // (WatcherHandle is not Clone — the thread join handle cannot be
            // — so the monitor inspects in place instead of snapshotting.)
            let tick = watcher_state.0.lock().ok().and_then(|g| {
                g.as_ref().map(|(_p, h)| {
                    (
                        h.armed_at.load(std::sync::atomic::Ordering::SeqCst),
                        h.last_error_at.load(std::sync::atomic::Ordering::SeqCst),
                        h.is_alive(),
                    )
                })
            });

            // Pure verdict (unit-tested below): degrades on armed_at==0,
            // dead watcher, or a NEW error; consumes the error timestamp so
            // a later clean tick clears the latch (M1/m4).
            let verdict = monitor_tick_verdict(tick, last_seen_error_secs);
            last_seen_error_secs = verdict.new_seen_error;
            if verdict.degraded_now {
                if degraded != Some(true) {
                    degraded = Some(true);
                    let reason = match tick {
                        None => "watcher monitor found no registered handle".to_string(),
                        Some((armed_at, _, alive)) => {
                            if armed_at == 0 {
                                "watcher never armed (armed_at == 0)".to_string()
                            } else if !alive {
                                "watcher not alive (no inotify fd under /proc/self/fd)".to_string()
                            } else {
                                "notify event loop recorded an error since the last tick"
                                    .to_string()
                            }
                        }
                    };
                    latch_watcher_degraded(&app, &reason);
                }
                if tick.is_none() {
                    maybe_rearm_watcher(&app);
                }
                continue;
            }
            // Clean tick: clear the latch only on the degraded → working
            // transition, or on the very first tick while the state is
            // still unknown (round-5 m2: the first tick ALWAYS publishes so
            // a stale caller latch cannot outlive the monitor's first
            // healthy verdict; M2: a clean tick while already working must
            // not emit anything).
            if degraded != Some(false) {
                degraded = Some(false);
                clear_watcher_degraded(&app);
            }
        }
    });
    WatcherMonitorHandle { cancel, join }
}
/// Active watchdog supervisor: stop flag + JoinHandle. `switch_vault` and
/// repeated `start_file_watcher` calls set the flag and join the handle
/// before spawning a new supervisor so old supervisors cannot keep writing
/// `flags.ingest.health` (CodeRabbit review PRRT_kwDOSVmXas6d28dj).
struct WatchdogSupervisor(Mutex<Option<WatchdogSupervisorHandle>>);
struct WatchdogSupervisorHandle {
    stop: Arc<AtomicBool>,
    join: std::thread::JoinHandle<()>,
}
pub struct CloudBridgeState(pub std::sync::Mutex<Option<cloud_bridge::CloudBridgeHandle>>);
pub struct CloudBridgeLifecycle(pub tokio::sync::Mutex<()>);

/// Latest `config-malformed` payload surfaced by the setup hook. The setup
/// thread can emit before the frontend listener registers (Tauri does not
/// buffer events), so we also stash the payload here and let `AppShell`
/// drain it on mount via `peek_pending_config_malformed` — CodeRabbit #19,
/// PR #120.
#[derive(serde::Serialize, Clone)]
struct ConfigMalformedPayload {
    config_path: String,
    diagnostics: Vec<String>,
    remediation: String,
}

struct PendingConfigMalformed(Mutex<Option<ConfigMalformedPayload>>);

// No longer `Copy`: `ingest` carries a stage and subject, so the derive
// narrows to `Clone` (spec §7).
#[derive(Clone, Default)]
struct IngestStatus {
    health: crate::pipeline::watchdog::PipelineHealth,
    stage: Option<String>,
    subject: Option<String>,
}

/// Health of the vault watcher, carried on `wiki-status-change` +
/// `get_wiki_status` (spec 2026-09-24 §3). `working` = armed and alive at
/// the last monitor tick (or monitor not yet started); `degraded` = the
/// monitor (or a spawn failure) observed never-armed / dead / erroring.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum WatcherHealth {
    #[default]
    Working,
    Degraded,
}

impl WatcherHealth {
    fn as_str(&self) -> &'static str {
        match self {
            WatcherHealth::Working => "working",
            WatcherHealth::Degraded => "degraded",
        }
    }
}

#[derive(Clone, Default)]
struct WikiStatusFlags {
    ingest: IngestStatus,
    librarian: bool,
    reconciling: bool,
    pruning: bool,
    forgetting: bool,
    diagnostics: wiki_diagnostics::DiagnosticCounts,
    watcher_health: WatcherHealth,
}

fn emit_wiki_status(app: &AppHandle, current: &WikiStatusFlags) {
    let _ = app.emit(
        "wiki-status-change",
        json!({
            "ingest": current.ingest.health.as_str(),
            "ingestStage": current.ingest.stage,
            "ingestSubject": current.ingest.subject,
            "librarian": current.librarian,
            "reconciling": current.reconciling,
            "pruning": current.pruning,
            "forgetting": current.forgetting,
            "diagnosticErrors": current.diagnostics.errors,
            "diagnosticWarnings": current.diagnostics.warnings,
            "watcherHealth": current.watcher_health.as_str(),
        }),
    );
}

fn update_wiki_status(
    app: &AppHandle,
    state: &State<'_, WikiStatusState>,
    updater: impl FnOnce(&mut WikiStatusFlags),
) {
    let mut guard = state.0.lock().unwrap();
    updater(&mut guard);
    emit_wiki_status(app, &guard);
}

fn normalize_database_url(url: String) -> Option<String> {
    let db_url = url.trim();
    if db_url.is_empty() {
        None
    } else {
        Some(db_url.to_string())
    }
}

fn configured_database_url() -> Option<String> {
    std::env::var("DATABASE_URL")
        .ok()
        .and_then(normalize_database_url)
}

/// Builds the read-only `ToolDispatchContext` the cloud bridge queries against — its own
/// connection via `retrieval::open_brain_readonly`, independent of `DbState`, so a slow
/// embed/query never contends with the GUI's live read/write connection (mirrors how the
/// `--mcp` binary opens its own connection in `mcp_server::async_run`).
///
/// `db_path` is deliberately pointed at a sentinel that can never exist: remote clanker
/// sessions must not reach the curated memory write tools (PR #185 follow-up, Kurt's
/// Option B). `with_rw` never creates the file, and the curated tools' fail-closed audit
/// INSERT rides the same RW connection, so all six curated tools fail closed for bridge
/// sessions while the 8 legacy read/vault tools are unaffected.
fn build_cloud_bridge_ctx() -> anyhow::Result<tool_dispatch::ToolDispatchContext> {
    let paths = retrieval::resolve_brain_paths();
    let profile = retrieval::load_embed_profile(&paths.config_path)?;
    let conn = retrieval::open_brain_readonly(&paths.db_path)?;
    let vault_dir = VaultConfig::new(paths.config_path.clone())
        .get_vault_path()
        .ok()
        .flatten()
        .map(PathBuf::from)
        .and_then(|p| p.canonicalize().ok());
    Ok(tool_dispatch::ToolDispatchContext {
        conn: Arc::new(Mutex::new(conn)),
        profile,
        vault_dir,
        client: "clanker-bridge".into(),
        db_path: bridge_no_curated_tools_db_path(),
        rw_conn: Arc::new(Mutex::new(None)),
    })
}

/// Sentinel brain path handed to cloud-bridge sessions instead of the real `db_path`.
/// `PathBuf` has no `const` constructor, so this is a named function rather than a constant.
fn bridge_no_curated_tools_db_path() -> PathBuf {
    PathBuf::from("/nonexistent/clanker-bridge-no-curated-tools.db")
}

async fn start_cloud_bridge_if_configured_unlocked(
    state: &CloudBridgeState,
    token_store: &dyn cloud_bridge::pairing::PairingTokenStore,
    brain_dir: &Path,
) {
    let privacy = match privacy::resolve_privacy_state(brain_dir, token_store) {
        Ok(state) => state,
        Err(e) => {
            eprintln!("[cloud_bridge] failed to resolve privacy state: {e}");
            return;
        }
    };
    if !privacy::allows_cloud_bridge(privacy.mode) {
        let existing = { state.0.lock().unwrap().take() };
        if let Some(handle) = existing {
            handle.stop().await;
        }
        return;
    }
    let Some(config) = cloud_bridge::CloudBridgeConfig::resolve() else {
        return;
    };
    let Ok(Some(token)) = token_store.get() else {
        return;
    };
    let ctx = match build_cloud_bridge_ctx() {
        Ok(ctx) => ctx,
        Err(e) => {
            eprintln!("[cloud_bridge] failed to build dispatch context: {e}");
            return;
        }
    };
    let existing = { state.0.lock().unwrap().take() };
    if let Some(handle) = existing {
        handle.stop().await;
    }
    let handle = cloud_bridge::spawn(config, token, ctx);
    *state.0.lock().unwrap() = Some(handle);
}

async fn start_cloud_bridge_if_configured(
    lifecycle: &CloudBridgeLifecycle,
    state: &CloudBridgeState,
    token_store: &dyn cloud_bridge::pairing::PairingTokenStore,
    brain_dir: &Path,
) {
    let _guard = lifecycle.0.lock().await;
    start_cloud_bridge_if_configured_unlocked(state, token_store, brain_dir).await;
}

fn cloud_bridge_is_pairing_configured() -> bool {
    let has_token = cloud_bridge::pairing::KeyringPairingTokenStore
        .get()
        .ok()
        .flatten()
        .is_some();
    has_token && cloud_bridge::CloudBridgeConfig::resolve().is_some()
}

fn validate_outbox_database_url(database_url: Option<String>) -> Result<String, String> {
    match database_url {
        Some(url) => {
            let url = url.trim();
            if url.is_empty() {
                Err("database_url cannot be empty".to_string())
            } else {
                Ok(url.to_string())
            }
        }
        None => configured_database_url().ok_or_else(|| {
            "DATABASE_URL is not configured; runtime outbox start is not allowed.".to_string()
        }),
    }
}

async fn replace_outbox_worker(state: &OutboxWorkerState, new_handle: OutboxWorkerHandle) -> bool {
    let old_handle = { state.0.lock().unwrap().take() };
    let replaced = old_handle.is_some();
    if let Some(handle) = old_handle {
        handle.stop().await;
    }
    *state.0.lock().unwrap() = Some(new_handle);
    replaced
}

fn update_wiki_status_from_app(app: &AppHandle, updater: impl FnOnce(&mut WikiStatusFlags)) {
    let state = app.state::<WikiStatusState>();
    update_wiki_status(app, &state, updater);
}

async fn spawn_outbox_worker_if_configured(
    app: &AppHandle,
    outbox_state: State<'_, OutboxWorkerState>,
    sqlite_path: PathBuf,
    fallback_config: Option<OutboxConfig>,
) {
    let existing_handle = {
        let mut guard = outbox_state.0.lock().unwrap();
        guard.take()
    };

    if let Some(handle) = existing_handle {
        handle.stop().await;
    }

    let config = if let Some(mut config) = fallback_config {
        config.sqlite_path = sqlite_path;
        config
    } else if let Some(db_url) = configured_database_url() {
        OutboxConfig {
            sqlite_path,
            db_url,
            ..OutboxConfig::default()
        }
    } else {
        return;
    };

    // Gated by Strict (#393 W8.4): no store, no started event.
    let Some(handle) = spawn_postgres_worker(config, Some(app.clone())) else {
        return;
    };
    *outbox_state.0.lock().unwrap() = Some(handle);
    let _ = app.emit("outbox-worker-started", ());
}

/// Vault-relative display path; rejects traversal so `..` cannot be silently dropped.
fn to_forward_slash_relative(path: &Path) -> Result<String, String> {
    let mut out = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(seg) => out.push(seg.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir => return Err("path contains traversal segment".to_string()),
            Component::Prefix(_) => {
                return Err("path contains invalid prefix component".to_string())
            }
            Component::RootDir => return Err("path contains unexpected root component".to_string()),
        }
    }
    Ok(out.join("/"))
}

/// Convert an absolute path under the vault into a vault-relative forward-slash path.
/// Uses canonical prefixes so DB/search paths still work when spellings differ (symlinks,
/// `/var` vs `/private/var` on macOS, etc.). Paths that canonicalize outside the vault are rejected.
fn normalize_path_argument_to_vault_relative(
    path: &str,
    vault_root: &Path,
) -> Result<String, String> {
    let candidate = Path::new(path);
    if !candidate.is_absolute() {
        return Ok(path.to_string());
    }

    let canon_root = vault_root
        .canonicalize()
        .map_err(|e| format!("failed to canonicalize vault root: {}", e))?;

    if let Ok(canon_candidate) = candidate.canonicalize() {
        if !canon_candidate.starts_with(&canon_root) {
            return Err("absolute path outside vault".to_string());
        }
        let rel = canon_candidate
            .strip_prefix(&canon_root)
            .map_err(|_| "path strip failed".to_string())?;
        return to_forward_slash_relative(rel);
    }

    // Path may not exist yet, or the vault root spelling may differ from the path prefix until
    // an ancestor canonicalizes. Walk up until some prefix resolves under `canon_root`.
    let mut cur = candidate.to_path_buf();
    let mut tail = PathBuf::new();
    loop {
        match cur.canonicalize() {
            Ok(canon_prefix) => {
                if !canon_prefix.starts_with(&canon_root) {
                    return Err("absolute path outside vault".to_string());
                }
                let inside = canon_prefix
                    .strip_prefix(&canon_root)
                    .map_err(|_| "path strip failed".to_string())?;
                let combined = if inside.as_os_str().is_empty() {
                    tail
                } else if tail.as_os_str().is_empty() {
                    inside.to_path_buf()
                } else {
                    inside.join(&tail)
                };
                return to_forward_slash_relative(&combined);
            }
            Err(_) => {
                let name = cur
                    .file_name()
                    .ok_or_else(|| "absolute path outside vault".to_string())?
                    .to_owned();
                tail = Path::new(&name).join(&tail);
                if !cur.pop() {
                    return Err("absolute path outside vault".to_string());
                }
            }
        }
    }
}

fn reconcile_invalid_sources(
    db_state: &DbState,
    vault_state: &VaultConfigState,
) -> Result<ReconcileSummary, String> {
    let vault = vault_state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no vault configured".to_string())?;
    // The vault path is read here so the function fails fast when no vault
    // is configured (matches pre-fix behavior). The actual existence checks
    // are now driven by `source_ref_is_still_grounded`, which checks the
    // `documents.path` and `chunks.id` tables — the vault_root is not
    // consulted on disk any more.
    let vault_root = std::path::PathBuf::from(&vault);

    let mut guard = db_state.0.lock().unwrap();
    let conn = &mut guard.0;
    crate::db::reconcile::reconcile_invalid_sources_conn(conn, vault_root)
        .map_err(|e| e.to_string())
}

fn spawn_reconcile_scheduler(app: AppHandle) -> (Sender<()>, std::thread::JoinHandle<()>) {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let handle = std::thread::spawn(move || {
        let db_state = app.state::<DbState>();
        let vault_state = app.state::<VaultConfigState>();

        loop {
            if rx.recv().is_err() {
                break;
            }

            let mut deadline = Instant::now() + Duration::from_secs(3);
            loop {
                let now = Instant::now();
                let timeout = deadline.saturating_duration_since(now);
                match rx.recv_timeout(timeout) {
                    Ok(()) => {
                        deadline = Instant::now() + Duration::from_secs(3);
                        continue;
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                    Err(_) => return,
                }
            }

            update_wiki_status_from_app(&app, |flags| {
                flags.reconciling = true;
            });
            // Final fresh-eyes review, m5: the summary and errors are no
            // longer silently discarded — a failed reconcile pass is exactly the
            // kind of silent no-op the Sep 10-13 incident was made of.
            match reconcile_invalid_sources(&db_state, &vault_state) {
                Ok(summary) if summary.soft_deleted > 0 => {
                    eprintln!(
                        "[reconcile] scheduler: evaluated {} live row(s), soft-deleted {}, purged {} edge(s)",
                        summary.evaluated, summary.soft_deleted, summary.edges_purged
                    );
                }
                Ok(_) => {}
                Err(e) => {
                    eprintln!("[reconcile] scheduler: reconcile pass failed: {e}");
                }
            }
            update_wiki_status_from_app(&app, |flags| {
                flags.reconciling = false;
            });
        }
    });

    (tx, handle)
}

fn normalize_wiki_relative_path(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let already_wiki = matches!(
        Path::new(&normalized).components().next(),
        Some(Component::Normal(seg)) if seg == OsStr::new("wiki")
    );
    if already_wiki {
        normalized
    } else {
        format!("wiki/{}", normalized)
    }
}

// ── Workspace identity ────────────────────────────────────────────────────────

fn normalize_workspace_path(path: &str) -> String {
    let mut normalized = path.replace('\\', "/");
    if normalized != "/" {
        normalized = normalized.trim_end_matches('/').to_string();
        if normalized.ends_with(':') {
            normalized.push('/');
        }
        if normalized.is_empty() {
            normalized = "/".to_string();
        }
    }
    normalized
}

#[tauri::command]
fn get_workspace_id(path: String) -> String {
    // Canonicalize so a symlinked vault hashes consistently with the Rust pipeline
    // (which canonicalizes before starting). Fall back to the raw path when the
    // path doesn't exist yet (e.g. unit tests with fictional paths).
    let pb = std::path::PathBuf::from(&path);
    let canonical_str = pb
        .canonicalize()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or(path);
    // hash_bytes returns hex::encode(sha256) — 64 lowercase hex chars — safe to slice to 16.
    let normalized_path = normalize_workspace_path(&canonical_str);
    let hash = crate::hasher::hash_bytes(normalized_path.as_bytes());
    format!("tier_working::{}", &hash[..16])
}

// ── Vault commands ────────────────────────────────────────────────────────────

#[tauri::command]
fn get_vault_path(state: State<VaultConfigState>) -> Result<Option<String>, String> {
    state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_vault_path(path: String, state: State<VaultConfigState>) -> Result<(), String> {
    // trusted: vault root from Tauri file picker dialog (user selects directory)
    state
        .0
        .lock()
        .unwrap()
        .set_vault_path(&path)
        .map_err(|e| e.to_string())?;
    let root = std::path::Path::new(&path);
    // v2 layout: migrate a v1 vault (documents/ → immutable-source-files/)
    // BEFORE creating subdirs, otherwise both folders would exist and the
    // startup migration would block with BothFoldersExist.
    crate::vault::config::migrate_vault(root).map_err(|e| e.to_string())?;
    for subdir in &[crate::vault::IMMUTABLE_DIR, crate::vault::WIKI_DIR] {
        std::fs::create_dir_all(root.join(subdir)).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(root.join(AGENTS_DEPOSIT_DIR)).map_err(|e| e.to_string())?;
    Ok(())
}

fn get_brain_dir_inner() -> String {
    let paths = retrieval::resolve_brain_paths();
    paths
        .db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| paths.brain_dir.to_string_lossy().into_owned())
}

#[tauri::command]
fn get_brain_dir() -> String {
    get_brain_dir_inner()
}

/// Indicates how the resolved brain dir was chosen. The AgentIntegrationPanel
/// surfaces this so the user can verify they're pointing at the instance
/// they expect (env override vs. the home-dir default).
#[derive(serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum BrainDirSource {
    /// `CURATED_BRAIN_DIR` was set in the environment.
    Env,
    /// No env override; fell back to `$HOME/.brain`.
    Default,
}

/// Bundles the resolved brain dir with its source so the frontend can
/// display both in the AgentIntegrationPanel status line.
#[derive(serde::Serialize)]
struct BrainDirInfo {
    brain_dir: String,
    source: BrainDirSource,
}

#[tauri::command]
fn get_brain_dir_info() -> BrainDirInfo {
    let brain_dir = get_brain_dir_inner();
    let source = if std::env::var_os("CURATED_BRAIN_DIR").is_some() {
        BrainDirSource::Env
    } else {
        BrainDirSource::Default
    };
    BrainDirInfo { brain_dir, source }
}

#[tauri::command]
fn get_binary_path() -> Result<String, String> {
    std::env::current_exe()
        .map_err(|e| e.to_string())
        .map(|path| path.to_string_lossy().into_owned())
}

// ── OKF Write Commands ────────────────────────────────────────────────────────
// Thin Tauri adapters (spec v2): all write logic lives in `okf::write`.

fn vault_root_from_state(
    vault_root_state: &VaultConfigState,
) -> Result<std::path::PathBuf, String> {
    vault_root_state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?
        .map(std::path::PathBuf::from)
        .ok_or_else(|| "Vault not configured".to_string())
}

#[tauri::command]
fn vault_write_note(
    _conn: State<DbState>,
    vault_root_state: State<VaultConfigState>,
    path: String,
    frontmatter: okf::OkfFrontmatter,
    body: String,
    allow_shrink: Option<bool>,
    allow_key_drop: Option<bool>,
) -> Result<okf::WriteNoteResult, String> {
    let vault_root = vault_root_from_state(&vault_root_state)?;
    // The request frontmatter's `updated_at` is the If-Match token; on success
    // the core stamps a fresh token so the next edit must observe the new one.
    // allow_shrink (issue #240): omitted ⇒ false — the guard is opt-out only.
    // allow_key_drop (issue #245): omitted ⇒ false — Tauri command params do
    // not honor #[serde(default)], hence Option + unwrap_or.
    okf::write::write_note(
        &vault_root,
        &path,
        &frontmatter,
        &body,
        frontmatter.updated_at.as_deref(),
        allow_shrink.unwrap_or(false),
        allow_key_drop.unwrap_or(false),
    )
    .map_err(|e| e.to_string())
}

/// Report-only diagnostic: list notes under `wiki/` and
/// `immutable-source-files/agents/` whose frontmatter fails the strict parse
/// (the future `existing_unparsable` clients). NEVER modifies any file.
#[tauri::command]
async fn scan_unparsable_notes(
    vault_root_state: State<'_, VaultConfigState>,
) -> Result<Vec<okf::repair_scan::UnparsableNote>, String> {
    // Async per Tauri conventions: `spawn_blocking` keeps the recursive
    // directory walk (blocking filesystem I/O, potentially thousands of
    // entries) OFF the async executor thread so it never stalls other
    // commands on the same runtime.
    let vault_root = vault_root_from_state(&vault_root_state)?;
    let hits =
        tokio::task::spawn_blocking(move || okf::repair_scan::scan_unparsable_notes(&vault_root))
            .await
            .map_err(|e| format!("scan_unparsable_notes join error: {e}"))?;
    tracing::info!("scan_unparsable_notes: {} unparsable note(s)", hits.len());
    Ok(hits)
}

#[tauri::command]
fn vault_upsert_index_entry(
    vault_root_state: State<VaultConfigState>,
    index_path: String,
    entry_name: String,
    entry_path: String,
    entry_type: String,
    metadata: Option<serde_json::Value>,
) -> Result<okf::UpsertResult, String> {
    let vault_root = vault_root_from_state(&vault_root_state)?;
    okf::write::upsert_index_entry(
        &vault_root,
        &index_path,
        &entry_name,
        &entry_path,
        &entry_type,
        metadata.as_ref(),
    )
    .map_err(|e| e.to_string())
}

/// Swaps the live DB handle for a temporary empty DB so `brain.db` can be replaced on disk.
/// Returns the temp stub path; callers must call [`cleanup_temp_stub_db`] after the stub
/// connection is dropped (otherwise `-wal` / `-shm` sidecars and the file may remain, especially on Windows).
fn release_global_db_lock(db_state: &DbState) -> Result<PathBuf, String> {
    let stub_path = std::env::temp_dir().join(format!(
        "curated-thoughts-db-stub-{}.db",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    ));
    remove_sqlite_sidecars(&stub_path);
    let _ = std::fs::remove_file(&stub_path);
    // The stub lives in temp_dir() with no real config — pass the default
    // config path so open_with_config_without_activation reads a (likely
    // absent) config.json and falls through to a vault_root = None
    // migration, which is safe for an empty stub DB. This open must NOT
    // activate (#414): the stub is not a host brain.
    let stub =
        AppDb::open_with_config_without_activation(&stub_path, VaultConfig::default_config_path())
            .map_err(|e| e.to_string())?;
    let mut guard = db_state.0.lock().unwrap();
    let prev = std::mem::replace(&mut *guard, stub);
    drop(guard);
    drop(prev);
    Ok(stub_path)
}

fn cleanup_temp_stub_db(stub_path: &Path) {
    remove_sqlite_sidecars(stub_path);
    let _ = std::fs::remove_file(stub_path);
}

#[tauri::command]
fn backup_vault_db(
    vault_state: State<VaultConfigState>,
    db_state: State<DbState>,
) -> Result<String, String> {
    let vault = vault_state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no vault configured".to_string())?;

    let vault_root = validated_new_vault_root(&vault)?;
    let vault_meta = std::fs::metadata(&vault_root).map_err(|e| {
        format!(
            "configured vault is not accessible ({}): {}",
            vault_root.display(),
            e
        )
    })?;
    if !vault_meta.is_dir() {
        return Err(format!(
            "configured vault path is not a directory: {}",
            vault_root.display()
        ));
    }

    // Same fix as `switch_vault` (CodeRabbit review on PR #96): the
    // backup source path was hardcoded to `~/.brain/brain.db`. With
    // `CURATED_BRAIN_DIR` set, the backup silently captured the wrong
    // database. Route through the canonical resolver.
    let src = retrieval::resolve_brain_paths().db_path;
    if !src.exists() {
        return Err("no database to back up".to_string());
    }

    let dest_dir = vault_root.join(".brain");
    let guard = db_state.0.lock().unwrap();
    backup_db_snapshot(&guard.0, &dest_dir)
}

/// Snapshot the brain database into `dest_dir/brain.db.bak`, atomically.
///
/// INTENT rule 11: a recovery snapshot is replaced, never destroyed. The
/// copy is written to a `.tmp` sibling and renamed over the previous
/// snapshot only after the backup succeeds, so a failed backup (disk-full,
/// lock, IO error) leaves the previous `brain.db.bak` intact and cleans up
/// the temp file. Returns the final snapshot path.
fn backup_db_snapshot(conn: &rusqlite::Connection, dest_dir: &Path) -> Result<String, String> {
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let dest = dest_dir.join("brain.db.bak");
    let tmp = dest_dir.join("brain.db.bak.tmp");
    // SQLite may leave `-journal`/`-wal`/`-shm` siblings beside the temp
    // path when a backup is interrupted; sweep them wherever the temp entry
    // itself is cleaned so crash debris cannot pile up. Best-effort: the
    // backup overwrites every page, so stale sidecars never corrupt it.
    fn remove_snapshot_sidecars(tmp: &Path) {
        // Best-effort per sibling: a missing suffix must not stop the rest
        // of the sweep, so errors are ignored one file at a time (an `?`
        // form would abort at the first absent `-journal`).
        for suffix in ["-journal", "-wal", "-shm"] {
            let mut name = tmp.as_os_str().to_owned();
            name.push(suffix);
            let _ = std::fs::remove_file(Path::new(&name));
        }
    }
    // Unlink any stale entry at the temp path first. `remove_file` does not
    // follow symlinks, so a leftover `tmp -> brain.db.bak` symlink (crash
    // debris or tampering) cannot route the new backup through the link and
    // overwrite the snapshot it is supposed to replace. The helper owns
    // this temp name — removing a leftover entry loses no data. Any removal
    // failure other than "not there" aborts the backup BEFORE the copy: a
    // surviving entry could be that stale symlink, and writing through it
    // is the hazard this unlink exists to prevent. Missing = success.
    remove_snapshot_sidecars(&tmp);
    if let Err(e) = std::fs::remove_file(&tmp) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(format!("clearing stale backup temp entry failed: {e}"));
        }
    }

    if let Err(e) = conn.backup(rusqlite::DatabaseName::Main, &tmp, None) {
        remove_snapshot_sidecars(&tmp);
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    // Durability before the install rename: a power loss could otherwise
    // persist the rename while the .tmp data never reached disk, leaving a
    // truncated snapshot — exactly the destruction rule 11 forbids. The
    // handle must carry WRITE access: on Windows `sync_all` routes to
    // `FlushFileBuffers`, which requires GENERIC_WRITE and fails with
    // ERROR_ACCESS_DENIED on a read-only handle.
    if let Err(e) = std::fs::OpenOptions::new()
        .write(true)
        .open(&tmp)
        .and_then(|f| f.sync_all())
    {
        remove_snapshot_sidecars(&tmp);
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("syncing backup snapshot failed: {e}"));
    }
    // Sweep any sidecars SQLite created beside the temp path before the
    // install rename, so a successful backup leaves no debris behind.
    remove_snapshot_sidecars(&tmp);
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        remove_snapshot_sidecars(&tmp);
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("installing backup snapshot failed: {e}"));
    }
    // Best-effort directory fsync so the rename itself survives power loss.
    // Accepted window: if this fsync is lost, a post-crash mount can revert
    // to the previous COMPLETE snapshot (the old `brain.db.bak`) — rule 11
    // holds either way, so the failure is deliberately non-fatal. On
    // Windows, opening a directory for fsync is unsupported by std::fs,
    // which makes this sweep a no-op there (`let _` swallows the error).
    if let Ok(dir) = std::fs::File::open(dest_dir) {
        let _ = dir.sync_all();
    }

    Ok(dest.to_string_lossy().into_owned())
}

#[cfg(test)]
mod backup_snapshot_tests {
    use super::*;

    #[test]
    fn happy_path_replaces_previous_snapshot_atomically() {
        let dir = tempfile::TempDir::new().unwrap();
        let dest_dir = dir.path().join(".brain");
        std::fs::create_dir_all(&dest_dir).unwrap();
        // A previous snapshot exists; the new backup must replace it via
        // rename (never remove-then-write) and leave no `.tmp` behind.
        std::fs::write(dest_dir.join("brain.db.bak"), b"stale snapshot").unwrap();
        // Stale crash debris beside the temp path must also be swept.
        std::fs::write(dest_dir.join("brain.db.bak.tmp-journal"), b"stale journal").unwrap();
        std::fs::write(dest_dir.join("brain.db.bak.tmp-wal"), b"stale wal").unwrap();

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute("CREATE TABLE t (v TEXT)", []).unwrap();
        conn.execute("INSERT INTO t VALUES ('row-from-backup')", [])
            .unwrap();

        let reported = backup_db_snapshot(&conn, &dest_dir).unwrap();
        assert_eq!(
            reported,
            dest_dir.join("brain.db.bak").to_string_lossy().into_owned()
        );

        // The installed snapshot is a real database carrying the backed-up
        // rows — proof the sentinel was replaced, not kept.
        let restored = rusqlite::Connection::open(dest_dir.join("brain.db.bak")).unwrap();
        let v: String = restored
            .query_row("SELECT v FROM t LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, "row-from-backup");
        assert!(!dest_dir.join("brain.db.bak.tmp").exists());
        assert!(!dest_dir.join("brain.db.bak.tmp-journal").exists());
        assert!(!dest_dir.join("brain.db.bak.tmp-wal").exists());
    }

    // Rename-not-copy proof: a copy-install truncates and rewrites the
    // EXISTING dest file (inode preserved); a rename install swaps in the
    // tmp file's inode. Recorded while dest is still the stale snapshot.
    #[cfg(unix)]
    #[test]
    fn install_is_rename_not_copy_via_inode_swap() {
        use std::os::unix::fs::MetadataExt;

        let dir = tempfile::TempDir::new().unwrap();
        let dest_dir = dir.path().join(".brain");
        std::fs::create_dir_all(&dest_dir).unwrap();
        let dest = dest_dir.join("brain.db.bak");
        std::fs::write(&dest, b"stale snapshot").unwrap();
        let old_ino = std::fs::metadata(&dest).unwrap().ino();

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute("CREATE TABLE t (v TEXT)", []).unwrap();

        backup_db_snapshot(&conn, &dest_dir).unwrap();
        let new_ino = std::fs::metadata(&dest).unwrap().ino();
        assert_ne!(
            old_ino, new_ino,
            "dest inode must change: install is a rename of the .tmp, not a copy over dest"
        );
    }

    #[cfg(unix)]
    #[test]
    fn failed_backup_leaves_previous_snapshot_intact_and_cleans_tmp() {
        let dir = tempfile::TempDir::new().unwrap();
        let dest_dir = dir.path().join(".brain");
        std::fs::create_dir_all(&dest_dir).unwrap();
        let dest = dest_dir.join("brain.db.bak");
        std::fs::write(&dest, b"previous snapshot").unwrap();

        // Injection: a DIRECTORY parked at the temp path makes the stale
        // temp-entry unlink fail regardless of uid (root ignores directory
        // write bits, so a chmod-based injection would silently succeed as
        // root) — which hits the early abort BEFORE the backup copy runs.
        // The previous snapshot must survive untouched and the temp path
        // must be cleaned — but cleanup must remove a FILE, so the
        // directory sentinel itself is expected to survive.
        std::fs::create_dir(dest_dir.join("brain.db.bak.tmp")).unwrap();
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let result = backup_db_snapshot(&conn, &dest_dir);

        // Assert the early-abort arm specifically: a plain Err would also
        // pass with the guard reverted (the copy would fail on the same
        // sentinel), proving nothing about the unlink strictness.
        let err = result.expect_err("expected the backup to fail");
        assert!(
            err.starts_with("clearing stale backup temp entry failed:"),
            "expected the stale-entry unlink abort, got: {err}"
        );
        assert_eq!(std::fs::read(&dest).unwrap(), b"previous snapshot");
        // The temp FILE cleanup cannot remove a directory sentinel; its
        // survival is the witness that the failure happened at the unlink.
        assert!(dest_dir.join("brain.db.bak.tmp").is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn failed_install_rename_cleans_tmp_and_keeps_previous_snapshot() {
        let dir = tempfile::TempDir::new().unwrap();
        let dest_dir = dir.path().join(".brain");
        std::fs::create_dir_all(&dest_dir).unwrap();
        let dest = dest_dir.join("brain.db.bak");
        // Injection: a non-empty DIRECTORY at the final snapshot path makes
        // the install rename fail (ENOTEMPTY) AFTER the copy succeeded —
        // the second error arm. The temp file must be cleaned and whatever
        // occupied the snapshot path must survive byte-identical.
        std::fs::create_dir(&dest).unwrap();
        std::fs::write(dest.join("occupied"), b"x").unwrap();

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute("CREATE TABLE t (v TEXT)", []).unwrap();
        let result = backup_db_snapshot(&conn, &dest_dir);

        // Branch-specific: a plain is_err() could pass via the copy-failure
        // arm without exercising the install rename at all.
        let err = result.expect_err("expected the install rename to fail");
        assert!(
            err.contains("installing backup snapshot failed"),
            "wrong error arm: {err}"
        );
        assert!(
            !dest_dir.join("brain.db.bak.tmp").exists(),
            "failed install must clean the temp file"
        );
        assert!(dest.join("occupied").exists(), "previous snapshot survived");
    }
}

/// Remove SQLite `-wal` / `-shm` siblings so a restored or reused `brain.db` is not paired with stale journals.
fn remove_sqlite_sidecars(db_path: &Path) {
    let base = db_path.to_string_lossy();
    let _ = std::fs::remove_file(format!("{base}-wal"));
    let _ = std::fs::remove_file(format!("{base}-shm"));
}

/// Delete `user_doc` rows whose vault-relative path contains an excluded
/// directory component (spec item 3b).
///
/// The desktop is where the immortal-pending bug was reported, and
/// desktop-only users never run `ct ingest` -- `reconcile_vault`'s only
/// production caller. Without this the ingress closes but the symptom stays
/// live for the primary user population.
///
/// `vault_root` MUST be the vault root (`target_canonical`), never
/// `raw_docs`: the latter is `<vault>/immutable-source-files`, one level
/// inside the vault, so a row at `<vault>/.brain/errors.log` would fail to
/// relativize and -- fail-open per spec D2b -- survive forever.
///
/// Returns the number of rows deleted. Non-fatal on failure: the caller
/// logs, the whole pass rolls back, and the next launch retries.
fn purge_excluded_rows(
    conn: &mut rusqlite::Connection,
    vault_root: &Path,
) -> anyhow::Result<usize> {
    let paths: Vec<String> = {
        let mut stmt = conn.prepare("SELECT path FROM documents WHERE tier = 'user_doc'")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    // One checked transaction around the loop: every delete records
    // pending-proposal provenance first (issue #211 spec D5). All-or-nothing
    // is safe because this reconcile retries on the next launch.
    let tx = conn.transaction()?;
    let mut deleted = 0usize;
    for path in paths {
        if !crate::walk_vault::abs_path_is_excluded_in_vault(Path::new(&path), vault_root) {
            continue;
        }
        let n = crate::db::queries::delete_document(&tx, &path)?;
        if n > 0 {
            eprintln!("[reconcile] purging excluded-directory row: {path}");
        }
        deleted += n;
    }
    tx.commit()?;
    Ok(deleted)
}

#[cfg(test)]
mod watcher_monitor_verdict_tests {
    use super::monitor_tick_verdict;

    /// M1 regression: a consumed error must NOT re-trip on later ticks.
    /// Tick 1 sees error@100 (degraded, consumes 100); tick 2 sees the same
    /// last_error_at=100 — no NEW error — so the verdict is clean and the
    /// thread can clear its latch.
    #[test]
    fn consumed_error_does_not_retrip_on_later_ticks() {
        let first = monitor_tick_verdict(Some((50, 100, true)), 0);
        assert!(first.degraded_now, "new error degrades");
        assert_eq!(first.new_seen_error, 100);

        let second = monitor_tick_verdict(Some((50, 100, true)), first.new_seen_error);
        assert!(
            !second.degraded_now,
            "the same error must not re-trip after being consumed"
        );
        assert_eq!(second.new_seen_error, 100);
    }

    /// m4 regression: an error recorded in the SAME wall-clock second as a
    /// clean tick used to be dropped by a strict `>` against the tick time.
    /// The consumed-timestamp comparison sees it.
    #[test]
    fn same_second_error_is_still_seen() {
        // Clean tick at t=200; error also stamped t=200 arrives before the
        // next tick. `last_error_at (200) > last_seen_error_secs (0)` — seen.
        let v = monitor_tick_verdict(Some((150, 200, true)), 0);
        assert!(v.degraded_now);
        assert_eq!(v.new_seen_error, 200);
    }

    /// Spec §2 disjuncts: armed_at == 0 degrades; a dead watcher degrades;
    /// an armed+alive watcher with no new error is clean even when the
    /// thread's latch says degraded (the caller clears on transition).
    #[test]
    fn armed_zero_degrades_and_dead_degrades_and_healthy_is_clean() {
        let never_armed = monitor_tick_verdict(Some((0, 0, true)), 0);
        assert!(never_armed.degraded_now);

        let dead = monitor_tick_verdict(Some((50, 0, false)), 0);
        assert!(dead.degraded_now);

        let healthy = monitor_tick_verdict(Some((50, 0, true)), 0);
        assert!(
            !healthy.degraded_now,
            "healthy tick must be clean so the latch can clear"
        );
    }

    /// Spec §2: a missing registered handle reads as "never armed" —
    /// degraded — and consumes nothing.
    #[test]
    fn missing_handle_reads_as_never_armed() {
        let v = monitor_tick_verdict(None, 77);
        assert!(v.degraded_now);
        assert_eq!(v.new_seen_error, 77, "nothing new consumed");
    }

    /// A strictly newer error after a consumed one re-trips (second
    /// episode, not a stuck latch).
    #[test]
    fn newer_error_after_consumed_one_retrips() {
        let v = monitor_tick_verdict(Some((50, 300, true)), 100);
        assert!(v.degraded_now);
        assert_eq!(v.new_seen_error, 300);
    }
}

#[cfg(test)]
mod excluded_row_purge_tests {
    use super::purge_excluded_rows;

    /// Spec item 3b: the desktop must self-reconcile with no `ct ingest` run.
    ///
    /// The top-level `<vault>/.brain/errors.log` row is the assertion that
    /// pins the corrected root: a purge scoped to `raw_docs`
    /// (`<vault>/immutable-source-files`) cannot relativize it, and by
    /// spec D2b a failed relativization is fail-open, so that row would
    /// survive forever while the nested one was cleaned up.
    #[test]
    fn desktop_purge_clears_brain_rows_at_every_depth() {
        let tmp = tempfile::TempDir::new().unwrap();
        let vault_root = tmp.path().join("vault");
        std::fs::create_dir_all(&vault_root).unwrap();

        let mut conn = crate::db::connection::open_in_memory().unwrap();

        let insert = |p: &std::path::Path, tier: &str| {
            conn.execute(
                "INSERT INTO documents (path, hash, tier) VALUES (?1, 'h', ?2)",
                rusqlite::params![p.to_string_lossy(), tier],
            )
            .unwrap();
        };

        let top = vault_root.join(".brain").join("errors.log");
        let nested = vault_root
            .join("immutable-source-files")
            .join("agents")
            .join("people")
            .join(".brain")
            .join("errors.log");
        let keep = vault_root.join("immutable-source-files").join("notes.md");
        let lookalike = vault_root.join("my.brain.notes").join("x.md");
        let wiki = vault_root.join(".brain").join("page.md");
        insert(&top, "user_doc");
        insert(&nested, "user_doc");
        insert(&keep, "user_doc");
        insert(&lookalike, "user_doc");
        insert(&wiki, "wiki");

        // Seed chunk rows for every document so the cascade assertion
        // below can detect orphaned chunks if `foreign_keys` is off.
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position)
             SELECT id, 'x', 0 FROM documents",
            [],
        )
        .unwrap();
        let chunk_count = |conn: &rusqlite::Connection| -> i64 {
            conn.query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(chunk_count(&conn), 5);

        let n = purge_excluded_rows(&mut conn, &vault_root).unwrap();
        assert_eq!(n, 2, "expected both .brain rows purged");

        let survivors: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT path FROM documents ORDER BY path")
                .unwrap();
            let r = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
            r.collect::<std::result::Result<Vec<_>, _>>().unwrap()
        };
        assert!(survivors.contains(&keep.to_string_lossy().into_owned()));
        assert!(survivors.contains(&lookalike.to_string_lossy().into_owned()));
        assert!(
            survivors.contains(&wiki.to_string_lossy().into_owned()),
            "wiki-tier rows must never be purged"
        );
        assert!(!survivors.iter().any(|s| s.contains(".brain/errors.log")));
        assert_eq!(
            chunk_count(&conn),
            3,
            "cascade must remove chunks of purged rows (foreign_keys=ON)"
        );
    }

    /// Spec test 12: the reconcile records pending-proposal provenance and keeps
    /// its count.
    #[test]
    fn desktop_purge_records_deleted_sources() {
        use crate::db::proposals::test_support::{deleted_source_rows, seed_pending_proposal};
        use crate::db::proposals::ProposalSourceRole::Trigger;

        let tmp = tempfile::TempDir::new().unwrap();
        let vault_root = tmp.path().join("vault");
        std::fs::create_dir_all(&vault_root).unwrap();
        let mut conn = crate::db::connection::open_in_memory().unwrap();

        let brain = vault_root.join(".brain").join("errors.log");
        let brain_str = brain.to_string_lossy().into_owned();
        let doc_id = crate::db::upsert_document(&conn, &brain_str, "h-brain-log").unwrap();
        seed_pending_proposal(&conn, "prop-purge", &[(doc_id, Trigger)]);

        let n = purge_excluded_rows(&mut conn, &vault_root).unwrap();

        assert_eq!(n, 1);
        assert_eq!(
            deleted_source_rows(&conn, "prop-purge"),
            vec![(brain_str, "h-brain-log".into(), "trigger".into())]
        );
    }
}

fn validated_new_vault_root(path: &str) -> Result<PathBuf, String> {
    if path.is_empty() {
        return Err("vault path is empty".to_string());
    }
    let p = Path::new(path);
    if !p.is_absolute() {
        return Err("vault path must be an absolute directory path".to_string());
    }
    if p.components().any(|c| c == Component::ParentDir) {
        return Err("vault path must not contain '..'".to_string());
    }
    Ok(p.to_path_buf())
}

/// Returns true when `new_root` is the same directory as the configured vault (symlinks resolved).
fn switching_to_same_vault_as_configured(current: &str, new_root: &Path) -> bool {
    match (Path::new(current).canonicalize(), new_root.canonicalize()) {
        (Ok(cur), Ok(next)) => cur == next,
        _ => false,
    }
}

fn canonical_vault_from_config(vault_state: &VaultConfigState) -> Result<PathBuf, String> {
    let configured_vault = vault_state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no vault configured".to_string())?;
    let vault_root = PathBuf::from(&configured_vault);
    vault_root
        .canonicalize()
        .map_err(|e| format!("failed to canonicalize configured vault: {}", e))
}

#[allow(clippy::too_many_arguments)]
fn start_file_watcher_inner(
    app: &AppHandle,
    pipeline: State<'_, PipelineHolder>,
    _db_state: State<'_, DbState>,
    vault_state: State<'_, VaultConfigState>,
    watcher_started: State<'_, WatcherStarted>,
    reconcile_scheduler: State<'_, ReconcileScheduler>,
    monitor: State<'_, WatcherMonitor>,
    status_state: State<'_, WikiStatusState>,
) -> Result<(), String> {
    let target_canonical = canonical_vault_from_config(&vault_state)?;

    let old_handle_to_stop = {
        let mut watcher_guard = watcher_started.0.lock().unwrap();
        if let Some((prev_path, handle)) = watcher_guard.take() {
            if prev_path == target_canonical {
                // Early-return path (spec §2): the existing handle AND its
                // monitor are reinstated untouched — nothing is stopped,
                // nothing is restarted, no tick can fire against a stale
                // handle.
                *watcher_guard = Some((prev_path, handle));
                return Ok(());
            }
            Some(handle)
        } else {
            None
        }
    };

    // Real start/switch (spec §2): stop the OLD MONITOR FIRST (cancel +
    // 2s bounded join; on timeout abandon), then the old watcher, then
    // spawn both anew.
    // Round-5 m4: take() must not hold the MutexGuard across `stop()` (its
    // join can block up to 2s); bind first, drop the guard, then stop.
    let old_monitor = monitor.0.lock().unwrap().take();
    if let Some(old_monitor) = old_monitor {
        old_monitor.stop();
    }

    if let Some(h) = old_handle_to_stop {
        h.stop();
    }

    // Round-2 M2 (Opus review of PR #228): from this point on, NO watcher
    // and NO monitor are running. Every failure exit below must (a) latch
    // degraded and (b) restart the monitor, or the app is silently watchless
    // with status "working" — the exact incident class this PR exists to
    // kill (the vault-lock failure is the live case: another process holds
    // the lock, nothing runs, nothing says so). The closure keeps those
    // exits on ONE path instead of four scattered `?` returns.
    let outcome = (|| -> Result<(), String> {
        let old_reconcile_scheduler = {
            let mut scheduler_guard = reconcile_scheduler.0.lock().unwrap();
            scheduler_guard.take()
        };
        if let Some((sender, handle)) = old_reconcile_scheduler {
            drop(sender);
            let _ = handle.join();
        }

        let status_rx = {
            let mut guard = pipeline.0.lock().unwrap();
            let tuple = guard
                .as_mut()
                .ok_or_else(|| "pipeline not running".to_string())?;
            tuple.status_rx.take()
        };

        if let Some(status_rx) = status_rx {
            let app_handle = app.clone();
            std::thread::spawn(move || {
                for event in status_rx {
                    let PipelineStatusEvent::PendingCount(count) = event;
                    update_wiki_status_from_app(&app_handle, |flags| {
                        // The supervisor's on_health callback owns the
                        // Stalled/Degraded latches; this listener only refreshes
                        // the worker-derived stage/subject from the pending count
                        // and avoids overwriting health while latched
                        // (CodeRabbit review PRRT_kwDOSVmXas6d28dc).
                        if !matches!(
                            flags.ingest.health,
                            pipeline::watchdog::PipelineHealth::Stalled
                                | pipeline::watchdog::PipelineHealth::Degraded
                        ) {
                            flags.ingest.health = if count > 0 {
                                pipeline::watchdog::PipelineHealth::Working
                            } else {
                                pipeline::watchdog::PipelineHealth::Idle
                            };
                        }
                    });
                }
            });
        }

        {
            let (tx, heartbeat) = {
                let guard = pipeline.0.lock().unwrap();
                match guard.as_ref() {
                    Some(t) => (t.tx.clone(), t.heartbeat.clone()),
                    None => return Err("pipeline not running".to_string()),
                }
            };
            let brain_paths = crate::retrieval::resolve_brain_paths();
            let report = crate::config::BrainConfig::load_lenient(&brain_paths)
                .map_err(|e| e.to_string())?;
            let profile = report.config.embed_profile.clone().unwrap_or_default();
            let gen_timeout_secs = 600; // matches librarian/synthesis.rs default

            let app_handle = app.clone();
            let stop = Arc::new(AtomicBool::new(false));
            // on_replace_worker: actually rebuild the channel and spawn a fresh
            // worker, then publish the new sender so every producer — and the
            // supervisor's own sweep — stops writing into the queue the
            // abandoned worker still owns
            // (CodeRabbit review PRRT_kwDOSVmXas6d28dw / PRRT_kwDOSVmXas6d3ZYn).
            let replace_app = app.clone();
            let join = pipeline::watchdog::spawn_supervisor(pipeline::watchdog::SupervisorConfig {
                db_path: brain_paths.db_path.clone(),
                heartbeat: heartbeat.clone(),
                tx,
                profile,
                gen_timeout_secs,
                stop: stop.clone(),
                on_health: Box::new(move |update| {
                    update_wiki_status_from_app(&app_handle, |flags| {
                        flags.ingest.health = update.health;
                        flags.ingest.stage = update.stage.map(|s| s.as_str().to_string());
                        flags.ingest.subject = update.subject;
                    });
                }),
                on_replace_worker: Box::new(move || {
                    let holder = replace_app.try_state::<PipelineHolder>()?;
                    let mut guard = match holder.0.lock() {
                        Ok(g) => g,
                        // A panicking producer poisoned the holder; recovering the
                        // sender from it would be worse than parking in degraded.
                        Err(e) => {
                            eprintln!("[watchdog] pipeline holder poisoned: {e}");
                            return None;
                        }
                    };
                    let handle = guard.as_mut()?;
                    let new_tx = handle.respawn_worker();
                    eprintln!("[watchdog] replacement pipeline worker spawned");
                    Some(new_tx)
                }),
            });
            // Stash the supervisor's stop flag + join handle so the next
            // `switch_vault` (or another watcher start) can signal and join
            // before spawning a new supervisor
            // (CodeRabbit review PRRT_kwDOSVmXas6d28dj).
            if let Some(sup_state) = app.try_state::<WatchdogSupervisor>() {
                let prev = sup_state
                    .0
                    .lock()
                    .unwrap()
                    .replace(WatchdogSupervisorHandle {
                        stop: stop.clone(),
                        join,
                    });
                if let Some(prev) = prev {
                    prev.stop.store(true, std::sync::atomic::Ordering::SeqCst);
                    let _ = prev.join.join();
                }
            }
        }

        let raw_docs = target_canonical.join(crate::vault::safe_path::IMMUTABLE_DIR);
        let documents_root = std::fs::canonicalize(&raw_docs).unwrap_or(raw_docs.clone());

        {
            // Open a fresh WAL-mode connection for the reconcile pass instead of
            // holding `db_state.0.lock()` across the (potentially slow) sha256
            // hashing. This keeps the UI's long-lived connection free to read
            // while the reconcile writes. See spec §11 mutex trap.
            //
            // If the connection open fails (e.g. fresh install with no brain.db
            // yet), log and skip the reconcile pass — but DO continue to spawn the
            // watcher below, which will catch new events as they arrive.
            //
            // Use the shared `retrieval::resolve_brain_paths()` so desktop and
            // `ct watch` agree on the brain path (see CodeRabbit review on
            // PR #96 — previously this constructed the path inline via
            // `dirs::home_dir().join(".brain")` which silently diverged from
            // the canonical resolver when `CURATED_BRAIN_DIR` was set).
            let brain_db_path = retrieval::resolve_brain_paths().db_path;
            // Open a fresh WAL-mode connection for the reconcile pass (spec §11
            // mutex trap — keeps the UI's long-lived `DbState` connection free
            // to read while we hash and upsert).
            //
            // If the open fails (e.g. fresh install with no `brain.db` yet), log
            // and skip the reconcile — but DO continue so the watcher spawn below
            // still runs and catches new events as they arrive.
            let mut conn_opt: Option<rusqlite::Connection> = match rusqlite::Connection::open(
                &brain_db_path,
            ) {
                Ok(c) => {
                    // Busy-timeout pragma (CodeRabbit review on PR #96):
                    // the reconcile writer participates in WAL mode,
                    // but `ct watch`'s per-event connection also opens
                    // RW against the same DB. Without a timeout,
                    // contention with a checkpoint or another writer
                    // fails instantly with SQLITE_BUSY. 5s matches
                    // `tauri_app_lib::db::AppDb`'s default.
                    if let Err(e) = c.busy_timeout(std::time::Duration::from_secs(5)) {
                        eprintln!("[reconcile] failed to set busy_timeout: {e}");
                        // Non-fatal: continue without the pragma.
                    }
                    // PRAGMA foreign_keys is per-connection and this
                    // connection bypasses migrate() (spec 3b): without
                    // this, `chunks`' ON DELETE CASCADE never fires and
                    // both purges below orphan chunk rows.
                    if let Err(e) = c.execute_batch("PRAGMA foreign_keys=ON;") {
                        eprintln!("[reconcile] failed to enable foreign_keys: {e}");
                    }
                    Some(c)
                }
                Err(e) => {
                    eprintln!(
                        "[reconcile] skipping reconcile pass — failed to open {brain_db_path:?}: {e}"
                    );
                    None
                }
            };

            // Purge documents rows whose backing file no longer exists on disk.
            // Each per-row query failure is logged and skipped — we do NOT
            // abort the reconcile pass on a single bad row, otherwise a
            // single corrupt DB row would silently disable vault reconcile
            // (CodeRabbit review on PR #96).
            if let Some(conn) = conn_opt.as_mut() {
                // Self-reconcile: drop rows the pipeline can never ingest. Runs
                // BEFORE the existence-based purge below because those files
                // still exist on disk -- `.brain/errors.log` is actively
                // appended -- so the existence check would never catch them
                // (spec item 3b).
                match purge_excluded_rows(conn, &target_canonical) {
                    Ok(0) => {}
                    Ok(n) => eprintln!("[reconcile] purged {n} excluded-directory row(s)"),
                    Err(e) => eprintln!("[reconcile] excluded-row purge failed: {e}"),
                }

                let db_paths: Vec<String> = match conn
                    .prepare("SELECT path FROM documents WHERE tier = 'user_doc'")
                    .and_then(|mut stmt| {
                        let mut rows = stmt.query([])?;
                        let mut v = Vec::new();
                        while let Some(row) = rows.next()? {
                            v.push(row.get::<_, String>(0)?);
                        }
                        Ok::<_, rusqlite::Error>(v)
                    }) {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!(
                            "[reconcile] skipping path purge — SELECT path FROM documents failed: {e}"
                        );
                        Vec::new()
                    }
                };
                for path in db_paths {
                    if !std::path::Path::new(&path).exists() {
                        eprintln!("[reconcile] purging deleted file from index: {}", path);
                        if let Err(e) = enqueue_vault_event(
                            conn,
                            notify::EventKind::Remove(notify::event::RemoveKind::Any),
                            std::path::Path::new(&path),
                            Some(&target_canonical),
                        ) {
                            eprintln!("[reconcile] enqueue_vault_event (Remove) failed: {e}");
                        }
                    }
                }

                if raw_docs.exists() {
                    for entry in walkdir::WalkDir::new(&raw_docs)
                        .min_depth(1)
                        .into_iter()
                        // Same exclusion the vault walker applies, so one notion
                        // of "excluded" governs every traversal and the descent
                        // cost disappears. Relativized against the vault root,
                        // never matched absolute (spec D1). The `raw_docs` root
                        // itself is never tested: `min_depth(1)` already skips
                        // it, and `filter_entry` at depth 0 would short-circuit
                        // the whole walk.
                        .filter_entry(|e| {
                            e.depth() == 0
                                || !crate::walk_vault::abs_path_is_excluded_in_vault(
                                    e.path(),
                                    &target_canonical,
                                )
                        })
                        .filter_map(|e| e.ok())
                        .filter(|e| e.file_type().is_file())
                    {
                        let ext = entry
                            .path()
                            .extension()
                            .and_then(|s| s.to_str())
                            .unwrap_or("");
                        if should_ingest_extension(ext) {
                            let normalized = std::fs::canonicalize(entry.path())
                                .unwrap_or_else(|_| entry.path().to_path_buf())
                                .to_string_lossy()
                                .into_owned();
                            update_wiki_status(app, &status_state, |flags| {
                                flags.ingest.health = pipeline::watchdog::PipelineHealth::Working;
                            });
                            if let Err(e) = enqueue_vault_event(
                                conn,
                                notify::EventKind::Create(notify::event::CreateKind::Any),
                                std::path::Path::new(&normalized),
                                Some(&target_canonical),
                            ) {
                                eprintln!("[reconcile] enqueue_vault_event (Create) failed: {e}");
                            }
                        }
                    }
                }
            }
            // `conn_opt` drops here, releasing the WAL writer slot.
        }

        // Acquire the vault lock. This function is called from TWO outer
        // entrypoints:
        //   1. `start_file_watcher` (Tauri command) — no upstream lock.
        //   2. `switch_vault` — acquires the lock at its own line ~1077
        //      BEFORE the teardown block (CodeRabbit review on PR #96
        //      pass 3, comment #11). That outer acquire is the FAIL-FAST
        //      gate that protects the watcher from being torn down while a
        //      headless `ct watch` holds the lock.
        //
        // The double-acquire here is intentional and harmless: `flock` is
        // per-file-descriptor on Linux (and per-handle on Windows), so the
        // same process acquiring the same lock file from two `OpenOptions`
        // handles produces two independent locks. Both release on drop. The
        // `WatcherHandle` returned below stores THIS lock (the inner one),
        // so its drop releases the inner lock; the outer lock in `switch_vault`
        // drops when that function returns.
        //
        // ...[truncated]

        let (reconcile_tx, reconcile_thread) = spawn_reconcile_scheduler(app.clone());
        let mut scheduler_guard = reconcile_scheduler.0.lock().unwrap();
        *scheduler_guard = Some((reconcile_tx.clone(), reconcile_thread));

        // Resolve the brain DB path for the per-event ephemeral WAL-mode
        // connection (line 910 below). The vault lock was already acquired
        // at the top of this function — see the double-acquire rationale in
        // the block comment above. (CodeRabbit review on PR #96 pass 3.)
        let brain_paths = retrieval::resolve_brain_paths();
        let brain_db_path = brain_paths.db_path.clone();

        // Acquire the vault lock for the WatcherHandle. The outer lock in
        // `switch_vault` is the FAIL-FAST gate that prevents tearing down
        // the old watcher when a headless `ct watch` holds the lock (see
        // CodeRabbit review on PR #96 pass 3, comment #11). This inner
        // lock is owned by the returned `WatcherHandle` and released when
        // `WatcherHandle::stop` runs. Same-process double-flock is harmless
        // (flock is per-fd); see the detailed rationale in the block comment
        // above the `start_file_watcher_inner` function.
        let vault_lock = VaultLock::acquire(&brain_paths.brain_dir).map_err(|e| {
            format!(
                "failed to acquire vault lock for {:?}: {e}",
                brain_paths.brain_dir
            )
        })?;

        let app_for_events = app.clone();
        // Separate clone for the monitor spawn / degraded-clear after
        // registration (the events clone is moved into the watcher closure).
        let app_handle_for_monitor = app.clone();
        let vault_for_watcher = target_canonical.clone();
        // Owned copy for the event callback: `vault_for_watcher` is moved into
        // `spawn_vault_watcher` itself.
        let vault_root_for_events = target_canonical.clone();
        // Brain DB path for the per-event ephemeral WAL-mode connection.
        // Spec §11 mutex trap: do NOT touch `db_state.0` here — holding the lock
        // during the (potentially slow) sha256 hash freezes the UI.
        let handle = spawn_vault_watcher(vault_for_watcher, move |event| {
            let _ = app_for_events.emit("vault-event", &event);
            let path_str = match &event {
                VaultEvent::Added(p) | VaultEvent::Modified(p) | VaultEvent::Deleted(p) => p,
            };
            let canonical = std::fs::canonicalize(path_str)
                .unwrap_or_else(|_| std::path::PathBuf::from(path_str));
            if !canonical.starts_with(&documents_root) {
                return;
            }
            let normalized = canonical.to_string_lossy().into_owned();
            // Open a fresh WAL-mode connection per event. WAL mode allows
            // concurrent reader + writer, so the UI's long-lived connection in
            // `DbState` keeps reading while we hash and upsert here.
            let conn_result = rusqlite::Connection::open(&brain_db_path);
            let mut conn = match conn_result {
                Ok(c) => c,
                Err(e) => {
                    eprintln!(
                        "[watch] failed to open brain.db at {brain_db_path:?}: {e}; event dropped: {normalized}"
                    );
                    return;
                }
            };
            // Busy-timeout pragma (CodeRabbit review on PR #96):
            // without this, transient contention with a WAL checkpoint
            // or another writer instantly fails with SQLITE_BUSY. 5s
            // matches `tauri_app_lib::db::AppDb`'s default and the
            // `ct watch` side (`tools/src/write.rs::open_rw`).
            if let Err(e) = conn.busy_timeout(std::time::Duration::from_secs(5)) {
                eprintln!("[watch] failed to set busy_timeout: {e}");
                // Non-fatal: continue.
            }
            let event_kind = match &event {
                VaultEvent::Added(_) => {
                    update_wiki_status_from_app(&app_for_events, |flags| {
                        flags.ingest.health = pipeline::watchdog::PipelineHealth::Working;
                    });
                    Ok(notify::EventKind::Create(notify::event::CreateKind::Any))
                }
                VaultEvent::Modified(_) => {
                    update_wiki_status_from_app(&app_for_events, |flags| {
                        flags.ingest.health = pipeline::watchdog::PipelineHealth::Working;
                    });
                    Ok(notify::EventKind::Modify(notify::event::ModifyKind::Any))
                }
                VaultEvent::Deleted(_) => {
                    let _ = reconcile_tx.send(());
                    Ok(notify::EventKind::Remove(notify::event::RemoveKind::Any))
                }
            };
            let event_kind = match event_kind {
                Ok(k) => k,
                Err(()) => return,
            };
            if let Err(e) = enqueue_vault_event(
                &mut conn,
                event_kind,
                std::path::Path::new(&normalized),
                Some(vault_root_for_events.as_path()),
            ) {
                eprintln!("[watch] enqueue_vault_event failed for {normalized}: {e}");
            }
            // conn drops here, releasing the WAL writer slot.
        });
        // Spawn-failure latch (spec §2): the incident class is a watcher that
        // silently doesn't exist, so before returning the error we latch
        // degraded (errors.log + status) so the failure is loud and persistent
        // even when this caller only `eprintln!`s it (e.g. the switch_vault
        // restart paths).
        //
        // The monitor is (re)started BEFORE the early returns below — spec §2
        // "Spawn failure": the monitor still starts. With the change-only gate
        // it re-asserts exactly once at its first tick; the DURABLE recovery
        // channel for a webview that subscribes later is the `get_wiki_status`
        // snapshot, which reads the latched flag. (Round-2 m2: reworded — the
        // original "later re-assert" overstated the tick behavior.)
        let handle = match handle {
            Ok(h) => h.with_lock(vault_lock),
            // Latch + monitor restart happen once at the wrapper (round-2 m1:
            // latching here AND there wrote the same failure twice).
            Err(e) => return Err(e.to_string()),
        };

        let mut watcher_guard = watcher_started.0.lock().unwrap();
        let still_canonical = match canonical_vault_from_config(&vault_state) {
            Ok(p) => p,
            Err(e) => {
                drop(watcher_guard);
                handle.stop();
                return Err(e);
            }
        };
        if still_canonical != target_canonical {
            // A concurrent switch superseded this generation: the newer
            // `start_file_watcher_inner` owns the (watcher, monitor) pair
            // from here and installs its own monitor at registration
            // (round-3 M1: leaving zero monitors on this Ok exit was a
            // closure-refactor regression). Spawn ONLY if the slot is still
            // empty (round-4 m1 / round-5 m1): unconditionally replacing
            // here would race B's install, and while B is mid-reconcile the
            // slot is empty anyway — so this monitor's 5s first tick CAN
            // still fire "no registered handle" into errors.log and latch
            // Degraded until B registers. Accepted: the window is one line
            // per overlapping start, self-clears on B's success, and NOT
            // spawning would leave zero monitors if no follow-up start ever
            // comes.
            drop(watcher_guard);
            handle.stop();
            let mut guard = monitor.0.lock().unwrap();
            if guard.is_none() {
                *guard = Some(spawn_watcher_monitor(app.clone()));
            }
            drop(guard);
            return Ok(());
        }

        if let Some((_p, old)) = watcher_guard.take() {
            old.stop();
        }
        // Registration succeeded: (re)arm the periodic self-check monitor and
        // clear any stale degraded latch from a previous generation (recovery
        // clears the latch, spec §2).
        replace_monitor(&monitor, &app_handle_for_monitor);
        clear_watcher_degraded(&app_handle_for_monitor);
        *watcher_guard = Some((still_canonical, handle));
        Ok(())
    })();

    match outcome {
        Ok(()) => Ok(()),
        Err(e) => {
            latch_watcher_degraded(app, &format!("watcher start failed: {e}"));
            replace_monitor(&monitor, app);
            Err(e)
        }
    }
}

/// Stop any monitor in `monitor` and spawn a fresh one owned by `app`.
/// Extracted so every lifecycle path of `start_file_watcher_inner` (success
/// AND the failure early-returns, spec §2 "the monitor still starts") uses
/// one orderly sequence. Order (round-5 m3): spawn-new FIRST while holding
/// the lock, swap, release, THEN stop-old — so for a sub-second window two
/// monitors overlap; that is harmless (the new one's first tick is 5s away,
/// the old one exits within ~200ms of its cancel flag).
fn replace_monitor(monitor: &State<'_, WatcherMonitor>, app: &AppHandle) {
    // Atomic swap (round-4 M1): install the new handle while holding the
    // lock in ONE critical section, and only then stop the old handle
    // outside the lock (its join can wait up to 2s). The take-then-install
    // sequencing left a window where a concurrent start could install M2
    // into the empty slot and have it silently dropped by this call's
    // install — `WatcherMonitorHandle` has no Drop, so M2 would keep
    // running for the life of the process (duplicate errors.log lines,
    // duelling degraded latches).
    let old_monitor = monitor
        .0
        .lock()
        .unwrap()
        .replace(spawn_watcher_monitor(app.clone()));
    if let Some(old_monitor) = old_monitor {
        old_monitor.stop();
    }
}
/// Best-effort restore of DB handle, pipeline, file watcher, and outbox worker after a failed `switch_vault`.
/// Returns whether `db_state` was successfully reopened on `db_path` (so temp stub files are safe to delete).
#[allow(clippy::too_many_arguments)]
fn recover_after_failed_switch_vault(
    app: &AppHandle,
    db_path: &Path,
    db_state: State<'_, DbState>,
    pipeline: State<'_, PipelineHolder>,
    vault_state: State<'_, VaultConfigState>,
    watcher_started: State<'_, WatcherStarted>,
    reconcile_scheduler: State<'_, ReconcileScheduler>,
    monitor: State<'_, WatcherMonitor>,
    status_state: State<'_, WikiStatusState>,
    _outbox_state: State<'_, OutboxWorkerState>,
) -> bool {
    let config_path = retrieval::resolve_brain_paths().config_path;
    let reopened = (|| -> Result<(), String> {
        let mut guard = db_state
            .0
            .lock()
            .map_err(|_| "db mutex poisoned".to_string())?;
        *guard = AppDb::open_with_config(db_path, &config_path).map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(e) = &reopened {
        eprintln!("[switch_vault] recovery: failed to reopen {db_path:?}: {e}");
        return false;
    }
    if let Ok(mut g) = pipeline.0.lock() {
        if g.is_none() {
            let vault_root = vault_state
                .0
                .lock()
                .ok()
                .and_then(|vc| vc.get_vault_path().ok().flatten())
                .map(|s| {
                    let p = PathBuf::from(s);
                    p.canonicalize().unwrap_or(p)
                });
            *g = Some(start_pipeline(db_path.to_path_buf(), vault_root));
        }
    }
    if let Err(e) = start_file_watcher_inner(
        app,
        pipeline,
        db_state.clone(),
        vault_state.clone(),
        watcher_started.clone(),
        reconcile_scheduler.clone(),
        monitor.clone(),
        status_state.clone(),
    ) {
        eprintln!("[switch_vault] recovery: failed to restart file watcher: {e}");
        // Escalation (errors.log + degraded status + monitor restart) is
        // owned by `start_file_watcher_inner`'s wrapper, which latches on
        // every Err — callers must NOT latch again (round-3 m1: the same
        // failure was being written to errors.log up to three times).
    }
    // NOTE: worker spawn moved to switch_vault recovery branch to avoid
    // duplicate workers after failed switch.
    true
}

/// Spec §2-A: after a restore publishes, rederive the stated-ledger keys from
/// the NEW root unconditionally. On failure the stamp is deleted so the
/// open-time gate retries; the error is returned for the caller to log.
pub(crate) fn restore_rederive_with<F>(
    conn: &rusqlite::Connection,
    root: &Path,
    rederive: F,
) -> Result<(), String>
where
    F: FnOnce(&rusqlite::Connection, &Path) -> anyhow::Result<db::stated_ledger::RebuildReport>,
{
    match rederive(conn, root) {
        Ok(report) => {
            eprintln!("[ct::switch] stated-ledger rederive after restore: {report:?}");
            Ok(())
        }
        Err(e) => {
            // Not permanent: with the stamp gone the open-time gate retries.
            // The delete's failure is propagated into the error text (T4 m1):
            // the failures are correlated — a rederive that failed on a
            // locked database will likely fail the DELETE too — and a stale
            // stamp behind a "stamp cleared" log line would hide a permanent
            // residue.
            match conn.execute(
                "DELETE FROM llm_wiki_meta WHERE key='stated_ledger_rederived'",
                [],
            ) {
                Ok(_) => Err(format!("{e:#}")),
                Err(del) => Err(format!(
                    "{e:#}; ALSO the stamp delete failed ({del:#}) — the next open will NOT retry"
                )),
            }
        }
    }
}

/// The post-sweep / post-install reopen of `switch_vault`. A seam so the pin
/// tests drive the SAME open the switch uses: the open resolves the vault root
/// from `config_path`, so the config must already name the new vault (S5b).
pub(crate) fn switch_reopen_paths(db_path: &Path, config_path: &Path) -> anyhow::Result<AppDb> {
    AppDb::open_with_config(db_path, config_path)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn switch_vault(
    new_path: String,
    restore_backup: bool,
    app: AppHandle,
    db_state: State<'_, DbState>,
    vault_state: State<'_, VaultConfigState>,
    pipeline: State<'_, PipelineHolder>,
    watcher_started: State<'_, WatcherStarted>,
    reconcile_scheduler: State<'_, ReconcileScheduler>,
    monitor: State<'_, WatcherMonitor>,
    status_state: State<'_, WikiStatusState>,
    outbox_state: State<'_, OutboxWorkerState>,
) -> Result<(), String> {
    // CodeRabbit review on PR #96: the inner `start_file_watcher_inner`
    // was already migrated to `retrieval::resolve_brain_paths()` for the
    // watcher brain dir / brain db path, but the outer `switch_vault`
    // scope was still using the hardcoded `~/.brain/brain.db`. With
    // `CURATED_BRAIN_DIR` set, the outbox worker + sidecar recovery +
    // db-path-cleanup were silently operating on the WRONG brain.db.
    // Route through the canonical resolver so the two paths agree.
    let db_path = retrieval::resolve_brain_paths().db_path;
    let config_path = retrieval::resolve_brain_paths().config_path;

    let new_root = validated_new_vault_root(&new_path)?;

    if let Ok(Some(ref current)) = vault_state.0.lock().unwrap().get_vault_path() {
        if switching_to_same_vault_as_configured(current, new_root.as_path()) {
            return Ok(());
        }
    }

    // Acquire the vault lock BEFORE tearing anything down. If a headless
    // `ct watch` is currently holding the lock, we want to fail FAST
    // with the old watcher + pipeline + outbox still running — the previous
    // ordering (teardown, then lock acquire at line 884 inside
    // `start_file_watcher_inner`) silently disabled desktop file watching
    // on lock-conflict and required an app restart to recover.
    // CodeRabbit review on PR #96 (review pass 3, comment #11).
    let brain_dir_for_lock = retrieval::resolve_brain_paths().brain_dir;
    let _vault_lock = VaultLock::acquire(&brain_dir_for_lock).map_err(|e| {
        format!(
            "failed to acquire vault lock for {brain_dir_for_lock:?}: {e} \
             — a headless `ct watch` may be holding this vault; \
             stop it and retry"
        )
    })?;

    // v2 layout: migrate a v1 vault (documents/ → immutable-source-files/)
    // BEFORE creating subdirs, otherwise both folders would exist and the
    // startup migration would block with BothFoldersExist.
    crate::vault::config::migrate_vault(new_root.as_path()).map_err(|e| e.to_string())?;
    for subdir in &[crate::vault::IMMUTABLE_DIR, crate::vault::WIKI_DIR] {
        std::fs::create_dir_all(new_root.join(subdir)).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(new_root.join(AGENTS_DEPOSIT_DIR)).map_err(|e| e.to_string())?;

    {
        let mut g = watcher_started.0.lock().unwrap();
        if let Some((_p, h)) = g.take() {
            h.stop();
        }
    }
    // Final fresh-eyes review, m1: stop the monitor HERE too, before the
    // long teardown (pipeline join ≤10s, outbox stop, restore/clear, DB
    // reopen). Leaving it running meant a 60s tick landing in that window
    // saw no registered watcher and wrote a false "no registered handle"
    // line to errors.log + flipped the UI to Degraded. Restart and recovery
    // both respawn it via `start_file_watcher_inner`.
    {
        let mut g = monitor.0.lock().unwrap();
        if let Some(old_monitor) = g.take() {
            old_monitor.stop();
        }
    }

    {
        let mut g = pipeline.0.lock().unwrap();
        if let Some(handle) = g.take() {
            let pipeline::PipelineHandle {
                tx,
                join,
                heartbeat,
                ..
            } = handle;
            drop(tx);
            // Supersede first, so a worker that later wakes exits without
            // racing the replacement (spec §4.1), then give it a bounded
            // window rather than blocking switch_vault forever (spec §6).
            heartbeat.bump_epoch();
            let finished = pipeline::watchdog::join_with_timeout(join, Duration::from_secs(10));
            if !finished {
                eprintln!("[switch_vault] pipeline worker did not exit within 10s; abandoning it");
            }
        }
    }

    // Stop outbox worker before WAL cleanup and DB file operations; its dedicated
    // SQLite connection would otherwise keep polling a stale/replaced file.
    // Do not notify the frontend here, because vault switching internally restarts
    // the worker and emitting a stop event would race with the ongoing database swap.
    let (maybe_outbox_config, maybe_handle) = {
        let mut g = outbox_state.0.lock().unwrap();
        let maybe_handle = g.take();
        let maybe_config = maybe_handle.as_ref().map(|handle| handle.config.clone());
        (maybe_config, maybe_handle)
    };
    if let Some(handle) = maybe_handle {
        handle.stop().await;
    }

    let stub_path = release_global_db_lock(&db_state)?;
    let mut pending_config_align_to: Option<String> = None;
    // Whether the restore already replaced `brain.db`. Once it has, an
    // unpublished capture is the only record of what the replica is owed, so
    // the error path must not throw it away.
    let mut restore_installed = false;
    // Whether the in-place branch swept the vault-scoped tables (Run 1 follows).
    let mut swept = false;

    let switch_result = (|| -> Result<(), String> {
        let backup_path = new_root.join(".brain").join("brain.db.bak");
        let has_backup = backup_path.exists();
        let will_restore = restore_backup && has_backup;
        let now = crate::pipeline::watchdog::heartbeat::now_ms();

        // Spec D3: capture what the replica still owes BEFORE the sidecars go.
        // A concurrent --mcp connection blocks the implicit WAL checkpoint, so
        // rows written since the last checkpoint live only in the -wal that
        // `remove_sqlite_sidecars` is about to delete. Capturing after that
        // reads a stale main file and silently misses records.
        if will_restore {
            db::restore_sync::capture_to_sidecar(&db_path)
                .map_err(|e| format!("restore-sync capture failed: {e}"))?;
        }

        if will_restore {
            // Spec D3: stage the backup, then install it with one rename, so
            // `db_path` is either the old database or the whole backup and
            // never a torn copy that the reopen (or the failed-switch
            // recovery, which opens this same path) cannot use.
            let staged = db::restore_sync::stage_backup(&backup_path, &db_path)
                .map_err(|e| format!("staging the backup failed: {e}"))?;
            // The marker is durable BEFORE anything destructive happens:
            // crash recovery pairs it with the staged file to tell
            // "committed" from "never happened" — the install rename
            // consumes the staged file, so marker-present plus
            // staged-absent is the only combination that can arise after
            // the rename returned.
            db::restore_sync::write_install_marker(&db_path, &new_path)
                .map_err(|e| format!("writing the install marker failed: {e}"))?;
            // A concurrent --mcp connection blocks the WAL checkpoint on
            // close, so committed rows can live only in the -wal that
            // removal is about to delete. Keep a rollback copy: a failed
            // install must reopen the outgoing database whole.
            db::restore_sync::preserve_outgoing_wal(&db_path)
                .map_err(|e| format!("preserving the outgoing -wal failed: {e}"))?;
            remove_sqlite_sidecars(&db_path);
            // §2-A structural retry (T4 M2): clear the rederive stamp from
            // the STAGED backup before the rename, so whichever open comes
            // next — the happy-path reopen, a failed-step recovery reopen,
            // or the startup reconciliation after a crash mid-install —
            // finds no stamp and rederives from the new root. This runs
            // BEFORE the point of no return: a failed clear fails the
            // switch with the outgoing database still in place.
            db::restore_sync::clear_staged_rederive_stamp(&staged).map_err(|e| {
                format!("clearing the rederive stamp from the staged backup failed: {e}")
            })?;
            db::restore_sync::commit_staged_backup(&staged, &db_path)
                .map_err(|e| format!("installing the backup failed: {e}"))?;
            // The rename is the point of no return — set before the dir
            // fsync below, which must not be mistaken for "the old database
            // is still in place": from here on the file on disk is the new
            // vault's, so the error path must align the config with it
            // however the rest of the switch goes.
            restore_installed = true;
            pending_config_align_to = Some(new_path.clone());
            db::restore_sync::sync_install_dir(&db_path)
                .map_err(|e| format!("fsyncing the installed database's directory failed: {e}"))?;
            // Only now is the capture publishable: a sidecar visible before
            // the install would be replayed against the outgoing database.
            db::restore_sync::publish_sidecar(&db_path)
                .map_err(|e| format!("publishing the restore-sync capture failed: {e}"))?;
            // The install committed; the outgoing journal has done its job.
            db::restore_sync::discard_outgoing_wal(&db_path);
            // S5b: the config must name the NEW vault BEFORE the reopen —
            // every root-dependent step of the open resolves its root from it.
            vault_state
                .0
                .lock()
                .unwrap()
                .set_vault_path(&new_path)
                .map_err(|e| e.to_string())?;
            pending_config_align_to = None;
            // The marker is removed ONLY after the config names the new
            // vault (T4-follow-up round 2): a process exit before
            // `set_vault_path` must leave the marker — with its recorded
            // destination — on disk, so the next startup's reconciliation can
            // still align the config. Removing it earlier re-opens the
            // crash window this marker exists to close.
            db::restore_sync::clear_install_marker(&db_path);
        } else {
            // No file replacement happens here, so the journals are NOT
            // removed: deleting the -wal would silently drop rows committed
            // since the last checkpoint (a concurrent --mcp connection
            // blocks the checkpoint on close) before clear_vault_tables can
            // read them to build the replica's Delete events. Opening the
            // connection recovers the -wal natively.
            let mut conn = rusqlite::Connection::open(&db_path).map_err(|e| e.to_string())?;
            db::clear_vault_tables(&mut conn, now).map_err(|e| e.to_string())?;
            // The sweep committed: the brain is no longer vault A's. If the
            // config rewrite below fails, the error path must align the
            // config with it (mirrors the restore branch) instead of
            // reopening A over a swept brain.
            pending_config_align_to = Some(new_path.clone());
            // S5b: config names the NEW vault before the reopen (see above).
            vault_state
                .0
                .lock()
                .unwrap()
                .set_vault_path(&new_path)
                .map_err(|e| e.to_string())?;
            pending_config_align_to = None;
            swept = true;
        }

        {
            let mut guard = db_state.0.lock().unwrap();
            *guard = switch_reopen_paths(&db_path, &config_path).map_err(|e| e.to_string())?;
            // Spec §2-A (#382): a restored backup carries the stamp and the
            // OLD root's keys, so the open skipped the walk — rederive from
            // the new root unconditionally.
            if will_restore {
                let canonical_new_root =
                    new_root.canonicalize().unwrap_or_else(|_| new_root.clone());
                if let Err(e) = restore_rederive_with(
                    &guard.0,
                    &canonical_new_root,
                    db::stated_ledger::rebuild_rederive,
                ) {
                    eprintln!("[ct::switch] stated-ledger rederive after restore failed: {e}");
                    pipeline::write_error_log(
                        Some(&canonical_new_root),
                        &format!("[ct::switch] stated-ledger rederive after restore failed: {e}"),
                    );
                }
            }
        }

        // Run 1: the sweep emptied the stated-ledger tables; repopulate them
        // from the NEW vault's ledgers on the reopened connection.
        if swept {
            let canonical_new_root = new_root.canonicalize().unwrap_or_else(|_| new_root.clone());
            let guard = db_state.0.lock().unwrap();
            match db::stated_ledger::rebuild_rederive(&guard.0, &canonical_new_root) {
                Ok(report) => {
                    eprintln!("[ct::switch] stated-ledger rederive after sweep: {report:?}")
                }
                Err(e) => {
                    // Run 2 does NOT retry the table legs (spec S5: Run 2 is
                    // the confirmations leg) and the stamp gate blocks a
                    // re-run, so this failure is permanent until the operator
                    // re-switches or reconciles (`ct reconcile`). Persist it to the
                    // vault's errors.log rather than only stderr. No
                    // diagnostics flag: none fits, and the success path below
                    // resets diagnostics anyway.
                    eprintln!("[ct::switch] stated-ledger rederive after sweep failed: {e}");
                    pipeline::write_error_log(
                        Some(&canonical_new_root),
                        &format!(
                            "[ct::switch] stated-ledger rederive after sweep failed: {e:#}; \
                             denials/attribution for this vault are empty — re-switch or run `ct reconcile`"
                        ),
                    );
                }
            }
        }

        // Spec D3: sync on the reopened file, before the outbox worker
        // restarts below. On failure the sidecar is kept and startup recovery
        // finishes the job.
        {
            let guard = db_state.0.lock().unwrap();
            db::restore_sync::run_pending(&guard.0, &db_path, now)
                .map_err(|e| format!("restore-sync failed: {e}"))?;
        }

        {
            let mut g = pipeline.0.lock().unwrap();
            let canon_root = new_root.canonicalize().unwrap_or_else(|_| new_root.clone());
            let handle = start_pipeline(db_path.clone(), Some(canon_root));
            *g = Some(handle);
        }

        let _ = app.emit("vault-switched", &new_path);

        update_wiki_status(&app, &status_state, |flags| {
            flags.diagnostics = Default::default();
        });

        Ok(())
    })();

    let mut recovery_reopened_db = false;
    if switch_result.is_err() {
        // A capture that never got published belongs to a restore that never
        // installed; drop it so it cannot be mistaken for pending work. If the
        // install DID land, keep it: publishing it is all that stands between
        // the replica and a silent divergence, and the next attempt can still
        // find it. A published sidecar is untouched either way — startup
        // recovery owes its sync. The staged copy is only ever useful to the
        // attempt that made it.
        if restore_installed {
            // The rename already happened, so however the rest of the switch
            // went the outgoing -wal must not come back and the capture is
            // owed. A publish that already renamed but failed its directory
            // fsync retries as a no-op here.
            if let Err(e) = db::restore_sync::publish_sidecar(&db_path) {
                eprintln!(
                    "[switch_vault] backup installed but its replica capture could not be published ({e}); the replica may diverge for the outgoing vault"
                );
            }
            db::restore_sync::discard_outgoing_wal(&db_path);
        } else {
            // The install never committed: the database at db_path is still
            // the outgoing one, so give it back its -wal (committed rows may
            // live only there) before the recovery reopen, and drop the
            // capture and staged copy of a restore that never happened.
            db::restore_sync::discard_pending_sidecar(&db_path);
            db::restore_sync::restore_outgoing_wal(&db_path);
            let _ = std::fs::remove_file(db::restore_sync::staged_backup_path(&db_path));
        }
        db::restore_sync::clear_install_marker(&db_path);
        if let Some(ref p) = pending_config_align_to {
            if let Err(e) = vault_state.0.lock().unwrap().set_vault_path(p) {
                eprintln!(
                    "[switch_vault] failed to align vault config with on-disk DB after error: {e}"
                );
            }
        }
        eprintln!(
            "[switch_vault] switch failed ({:?}); attempting recovery for configured vault",
            switch_result.as_ref().err()
        );
        recovery_reopened_db = recover_after_failed_switch_vault(
            &app,
            &db_path,
            db_state.clone(),
            pipeline.clone(),
            vault_state.clone(),
            watcher_started.clone(),
            reconcile_scheduler.clone(),
            monitor.clone(),
            status_state.clone(),
            outbox_state.clone(),
        );
    }

    // Only delete stub files after `db_state` no longer holds an open connection to `stub_path`.
    if switch_result.is_ok() || recovery_reopened_db {
        cleanup_temp_stub_db(&stub_path);
    } else {
        eprintln!(
            "[switch_vault] skipping temp stub cleanup; real DB reopen failed and db_state may still reference {:?}",
            stub_path
        );
    }

    if switch_result.is_ok() {
        spawn_outbox_worker_if_configured(
            &app,
            outbox_state.clone(),
            db_path.clone(),
            maybe_outbox_config.clone(),
        )
        .await;
        if let Err(e) = start_file_watcher_inner(
            &app,
            pipeline.clone(),
            db_state.clone(),
            vault_state.clone(),
            watcher_started.clone(),
            reconcile_scheduler.clone(),
            monitor.clone(),
            status_state.clone(),
        ) {
            eprintln!("[switch_vault] failed to restart file watcher after successful switch: {e}");
            // Escalation (errors.log + degraded status + monitor restart)
            // is owned by `start_file_watcher_inner`'s wrapper (round-3 m1).
        }
    } else if recovery_reopened_db {
        spawn_outbox_worker_if_configured(
            &app,
            outbox_state.clone(),
            db_path.clone(),
            maybe_outbox_config,
        )
        .await;
    } else if maybe_outbox_config.is_some() {
        // Both switch and recovery failed; the worker was stopped and will not be
        // restarted. Notify the frontend so it disables outbox writes.
        let _ = app.emit("outbox-worker-stopped", ());
    }

    switch_result
}

#[tauri::command]
fn check_vault_backup(path: String) -> Result<bool, String> {
    let root = validated_new_vault_root(&path)?;
    Ok(root.join(".brain").join("brain.db.bak").exists())
}

#[tauri::command]
fn reveal_vault(vault_state: State<VaultConfigState>) -> Result<(), String> {
    let vault = vault_state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no vault configured".to_string())?;

    #[cfg(target_os = "macos")]
    std::process::Command::new("open")
        .arg(&vault)
        .spawn()
        .map_err(|e| e.to_string())?;

    #[cfg(target_os = "linux")]
    std::process::Command::new("xdg-open")
        .arg(&vault)
        .spawn()
        .map_err(|e| e.to_string())?;

    #[cfg(target_os = "windows")]
    std::process::Command::new("explorer")
        .arg(&vault)
        .spawn()
        .map_err(|e| e.to_string())?;

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = vault;
        return Err("reveal_vault is not supported on this platform".to_string());
    }

    Ok(())
}

// ── Watcher + pipeline ────────────────────────────────────────────────────────

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn start_file_watcher(
    app: AppHandle,
    pipeline: State<PipelineHolder>,
    db_state: State<DbState>,
    vault_state: State<VaultConfigState>,
    watcher_started: State<WatcherStarted>,
    reconcile_scheduler: State<ReconcileScheduler>,
    monitor: State<WatcherMonitor>,
    status_state: State<WikiStatusState>,
) -> Result<(), String> {
    start_file_watcher_inner(
        &app,
        pipeline.clone(),
        db_state.clone(),
        vault_state.clone(),
        watcher_started.clone(),
        reconcile_scheduler.clone(),
        monitor.clone(),
        status_state.clone(),
    )
}

// ── Indexing status ───────────────────────────────────────────────────────────

#[derive(serde::Serialize)]
pub struct IndexingStatus {
    pub indexed: i64,
    pub pending: i64,
}

#[tauri::command]
fn get_indexing_status(db_state: State<DbState>) -> Result<IndexingStatus, String> {
    let guard = db_state.0.lock().unwrap();
    let conn = &guard.0;
    let indexed = db::count_indexed_documents(conn).map_err(|e| e.to_string())?;
    let pending = db::count_pending_documents(conn).map_err(|e| e.to_string())?;
    Ok(IndexingStatus { indexed, pending })
}

/// Enqueue ingestion for every indexed user document. After chunk strategy (`ast_*`) or
/// embedding model changes, pass `force_rechunk: true` so work runs even when bytes are
/// unchanged (`Ingest` alone would no-op on matching hash).
#[tauri::command]
fn queue_full_reindex(
    force_rechunk: bool,
    pipeline: State<PipelineHolder>,
    db_state: State<DbState>,
) -> Result<usize, String> {
    // Read the work list under the lock, then release it. Holding `db_state`
    // across the whole enqueue loop serializes every other IPC handler behind
    // this command for the duration of a full-vault reindex, freezing the UI
    // (spec §11 mutex trap).
    let paths = {
        let guard = db_state.0.lock().unwrap();
        crate::db::list_indexed_user_doc_paths(&guard.0).map_err(|e| e.to_string())?
    };
    let tx = {
        let pipeline_guard = pipeline.0.lock().unwrap();
        pipeline_guard
            .as_ref()
            .ok_or_else(|| "pipeline not running".to_string())?
            .tx
            .clone()
    };
    let mut queued = 0usize;
    let mut deferred: Vec<String> = Vec::new();
    let total = paths.len();
    for path in paths {
        if !std::path::Path::new(&path).exists() {
            eprintln!("[queue_full_reindex] skip missing file: {path}");
            continue;
        }
        let job = if force_rechunk {
            PipelineJob::rechunk(&path)
        } else {
            PipelineJob::ingest(&path)
        };
        // try_send, not send: a blocking send here freezes the Tauri IPC
        // thread when the channel fills (spec §6). These rows were selected
        // from `list_indexed_user_doc_paths` (status='indexed'), so the §5
        // pending sweep cannot rescue them — stage them below so the sweep
        // can (CodeRabbit review PRRT_kwDOSVmXas6d28dn).
        match tx.try_send(job) {
            Ok(()) => queued += 1,
            Err(std::sync::mpsc::TrySendError::Full(_)) => deferred.push(path),
            Err(std::sync::mpsc::TrySendError::Disconnected(e)) => {
                return Err(format!("pipeline channel closed: {e:?}"));
            }
        }
    }

    if !deferred.is_empty() {
        // Stage every deferred row in one short critical section. The status
        // must match the job that was dropped: only a forced rechunk becomes
        // 'pending_reindex' (which the sweep re-enqueues with force=true); a
        // plain ingest becomes 'pending' so the sweep does not silently
        // upgrade it into a rechunk.
        let staged_status = if force_rechunk {
            crate::pipeline::watchdog::sweep::STATUS_PENDING_REINDEX
        } else {
            "pending"
        };
        let guard = db_state.0.lock().unwrap();
        for path in &deferred {
            if let Err(e) = guard.0.execute(
                "UPDATE documents SET status = ?2
                   WHERE path = ?1 AND status = 'indexed'",
                rusqlite::params![path, staged_status],
            ) {
                eprintln!("[queue_full_reindex] failed to stage {path} as {staged_status}: {e}");
            }
        }
        eprintln!(
            "[queue_full_reindex] queued {queued} of {total}; {} deferred (status={staged_status} for sweep pickup)",
            deferred.len()
        );
    }
    Ok(queued)
}

// ── Maintenance commands ──────────────────────────────────────────────────────

fn reconcile_lost_librarian_inferred(
    conn: &rusqlite::Connection,
    _vault_root: &Path,
) -> Result<usize, String> {
    // Source-ref consumer is now the shared helper
    // (`source_ref_is_still_grounded`) which handles both legacy path and
    // JSON shapes, so the on-disk `vault_root` no longer participates in
    // the existence check. Kept in the signature so existing call sites
    // continue to compile unchanged. Follow-up note: this sibling reconcile
    // pass is deliberately untouched by the reconcile-core extraction
    // (`db::reconcile::reconcile_invalid_sources_conn`) — `run_wiki_reconcile` (the GUI
    // "Reconcile Database" button) calls THIS pass only; `reconcile_invalid_sources`
    // runs from the scheduler thread and headless `ct reconcile` covers the
    // invalid-source pass (final fresh-eyes review, m3).
    let entries: Vec<(i64, String, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT rowid, source_ref, id FROM llm_wiki_entries
                     WHERE deleted_at IS NULL
                       AND source_ref IS NOT NULL
                       AND source_type = 'librarian_inferred'",
            )
            .map_err(|e| e.to_string())?;
        let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
        let mut v = Vec::new();
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            v.push((
                row.get::<_, i64>(0).map_err(|e| e.to_string())?,
                row.get::<_, String>(1).map_err(|e| e.to_string())?,
                row.get::<_, String>(2).map_err(|e| e.to_string())?,
            ));
        }
        v
    };

    // Task 10 (spec §10): the breaker decision is BATCH-scoped — computed
    // ONCE before the loop over the whole would-be-doomed set. A per-row
    // check would let iteration 2+ proceed after a full-population refusal
    // (|doomed| shrinks by one each time a row is deleted), which is exactly
    // the salami-slice the breaker exists to stop. On refusal: NOTHING is
    // soft-deleted, NOTHING is spent, and the line names the threshold hit.
    if !entries.is_empty() {
        let own_l = crate::db::breaker::reconcile_denominator(conn).map_err(|e| e.to_string())?;
        let threshold = crate::db::breaker::reconcile_threshold(conn).map_err(|e| e.to_string())?;
        let mut doomed = 0usize;
        for (_, source_ref, _) in &entries {
            if !crate::db::commit::source_ref_is_still_grounded(conn, source_ref) {
                doomed += 1;
            }
        }
        let tx =
            rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| e.to_string())?;
        let verdict = crate::db::breaker::breaker_check(
            &tx,
            doomed,
            own_l,
            threshold,
            crate::db::breaker::BREAKER_L_HEAL,
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        if let crate::db::breaker::BreakerVerdict::Refuse { reason } = verdict {
            eprintln!("refusing reconcile (GUI button): {reason}");
            return Ok(0);
        }
    }

    let mut updated = 0;
    for (rowid, source_ref, entry_id) in entries {
        // §8(b) transaction fix: `unchecked_transaction()` was DEFERRED and
        // the grounding check ran BEFORE it — a concurrent writer could race
        // the read-then-write window or hit an upgrade SQLITE_BUSY. The tx is
        // now `Transaction::new_unchecked` + `TransactionBehavior::Immediate`
        // (keeping the `&Connection` signature), `source_ref_is_still_grounded`
        // runs INSIDE the txn (as `reconcile.rs` already does), and the UPDATE is
        // conditional on `deleted_at IS NULL AND source_ref = ?` so an
        // already-soft-deleted (or re-reffed) row is skipped without
        // re-stamping or double-counting.
        let tx =
            rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)
                .map_err(|e| e.to_string())?;
        if !crate::db::commit::source_ref_is_still_grounded(&tx, &source_ref) {
            let changed = tx
                .execute(
                    "UPDATE llm_wiki_entries
                     SET deleted_at = ?1
                     WHERE rowid = ?2
                       AND deleted_at IS NULL
                       AND source_ref = ?3",
                    rusqlite::params![crate::db::commit::ms_now(), rowid, source_ref],
                )
                .map_err(|e| e.to_string())?;
            if changed == 0 {
                // Row was already soft-deleted (or its source_ref changed)
                // between the SELECT and this txn — nothing to cascade,
                // nothing to count (mirrors `reconcile.rs`).
                tx.commit().map_err(|e| e.to_string())?;
                continue;
            }
            crate::db::edge_purge::purge_edges_for_entry(&tx, &entry_id)
                .map_err(|e| e.to_string())?;
            // Task 10 (spec §10): the soft-delete spends the SHARED counter
            // INSIDE this per-row IMMEDIATE transaction.
            crate::db::breaker::breaker_spend(&tx, changed as i64).map_err(|e| e.to_string())?;
            tx.commit().map_err(|e| e.to_string())?;
            updated += 1;
        } else {
            // Grounded: release the IMMEDIATE lock so the next iteration can
            // open its own tx without contention.
            tx.commit().map_err(|e| e.to_string())?;
        }
    }
    Ok(updated)
}

/// Hard-delete `librarian_inferred` entries that have been soft-deleted for
/// more than 7 days.
///
/// `now_ms` is unix **milliseconds**, matching `llm_wiki_entries.deleted_at`,
/// which every writer stores in milliseconds (`ms_now()`, `db::commit`). This
/// function previously took seconds and compared them against millisecond
/// stamps, so it never deleted anything; see design spec §2.1.
fn prune_old_librarian_inferred(conn: &rusqlite::Connection, now_ms: i64) -> Result<usize, String> {
    const SEVEN_DAYS_MS: i64 = 7 * 86_400 * 1000;
    let cutoff = now_ms - SEVEN_DAYS_MS;

    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;

    // Collect the doomed ids first: the DELETE is predicate-driven, but the edge
    // purge and the outbox push both need concrete ids (and the outbox push
    // also needs entity_id). All three must commit together (spec §2).
    //
    // Spec override (2026-09-01): the seconds→ms fix (commit `2333479`) made
    // this hard-delete actually fire for the first time. Without an
    // `OutboxOperation::Delete` push, replicas created from any prune that
    // runs after that fix will silently retain pruned rows. The spec had this
    // as a non-goal; the human partner upgraded it to in-scope once the ms/s
    // fix was live. See `.superpowers/sdd/.../remediation/task-R7-brief.md`.
    let doomed: Vec<(String, String)> = {
        let mut stmt = tx
            .prepare(
                "SELECT id, entity_id FROM llm_wiki_entries
                     WHERE source_type = 'librarian_inferred'
                       AND deleted_at IS NOT NULL
                       AND deleted_at < ?1",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([cutoff], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?;
        rows.collect::<rusqlite::Result<Vec<(String, String)>>>()
            .map_err(|e| e.to_string())?
    };

    // The shared hard-delete ceremony (`commit::hard_delete_entries`): outbox
    // Delete per row (entity_id sourced from the doomed row itself — the
    // outbox is keyed on entity, so pushing the wrong partition would
    // mis-attribute the delete), the paired evidence delete, the entry
    // hard-DELETE, and the edge sweep — all in this one transaction. The set
    // was selected under the same transaction, so deleting by id is exactly
    // the old predicate DELETE.
    crate::db::commit::hard_delete_entries(&tx, &doomed, now_ms).map_err(|e| e.to_string())?;

    tx.commit().map_err(|e| e.to_string())?;
    Ok(doomed.len())
}

/// Named thresholds for the prune-time vector-removal valve, matching the
/// engine's `MaintenanceService` constants verbatim (engine commit
/// `d8185687`, spec `specs/2026-11-28-expo-llm-wiki-9.20-bump-fmt-ci`).
const MAX_PENDING_LEDGER_ROWS: i64 = 10_000;
const WARN_PENDING_LEDGER_ROWS: i64 = 500;
const TRIM_CHUNK_ROWS: i64 = 5_000;

// Compile-time version of the engine's `chunk > cap` guard
// (`trimPendingOverflow` throws when chunk > cap); clippy
// `assertions_on_constants` requires the const form here.
const _: () = assert!(TRIM_CHUNK_ROWS <= MAX_PENDING_LEDGER_ROWS);

/// Outcome of the prune-time ledger valve. An enum, not a log parse: tests
/// assert outcomes directly.
#[derive(Debug, Clone, PartialEq, Eq)]
enum BacklogOutcome {
    /// Pending rows deleted (oldest first).
    Trimmed(usize),
    /// External index in use and pending rows exceed the warn threshold;
    /// nothing was deleted (the host owns the owed deletions).
    WarnBacklog {
        count: i64,
        oldest_enqueued_at: Option<i64>,
        max_attempts: i64,
    },
    /// Nothing to do (no ledger table, no overflow, or quiet warn region).
    Noop,
}

/// Prune-time drain valve for the `llm_wiki_vector_removals` backlog —
/// port of the engine's 9.19.0 prune-time valve (`MaintenanceService.ts`,
/// commit `d8185687`); INTENT §12: the Rust side follows the engine's
/// words. Two disclosed adaptations (spec §5): the trim is whole-DB (no
/// `entity_id` filter — CT's prune is whole-DB, the engine's is
/// per-entity) and the backlog warning is not gated on
/// `owner === 'host'` (CT's Rust prune IS the host).
///
/// Best-effort by contract: every error returns `Err(reason)` and the
/// caller logs it as `vector_removals_trim_failed`; the prune NEVER fails
/// because the valve failed.
///
/// The engine's valve runs only for hookless stores (`gate === 'none'`,
/// i.e. no deletion hook). CT has no deletion hook (grep `deletionHook` /
/// `removalGate` over `src-tauri/src/`: zero hits), so that gate always
/// holds today; a future hook adoption must revisit this valve (C2-n2).
///
/// Semantics (engine `trimPendingOverflow` + valve branch):
/// - missing ledger table → `Noop` (engine `ledgerPresent()` probe);
/// - `external_index_in_use` exactly `'1'` → warn above
///   `WARN_PENDING_LEDGER_ROWS`, delete nothing; absent or `'0'` trims;
/// - trim: the cap boundary is the newest pending row just past
///   `MAX_PENDING_LEDGER_ROWS` (`ORDER BY seq DESC LIMIT 1 OFFSET cap`);
///   no cap row → `Noop` (engine `if (!capRow) return 0`), whatever the
///   chunk probe says. The chunk boundary is the pending row at
///   `ORDER BY seq ASC LIMIT 1 OFFSET chunk-1`; cutoff = MIN of the two
///   (chunk row missing → cutoff = cap row). One chunk per call,
///   converging to the cap across repeated prunes, oldest pending rows
///   first — the newest `MAX_PENDING_LEDGER_ROWS` survive.
fn trim_vector_removal_backlog(conn: &rusqlite::Connection) -> Result<BacklogOutcome, String> {
    // Engine `ledgerPresent()`: stores predating the ledger migration have
    // no table; that is a no-op, never a trim failure.
    let present: bool = conn
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master
                 WHERE type = 'table' AND name = 'llm_wiki_vector_removals')",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !present {
        return Ok(BacklogOutcome::Noop);
    }

    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;

    // Engine structure: when the external index is in use, the host owns
    // the owed deletions — warn above the threshold, delete nothing. (The
    // engine additionally gates the warning on `owner === 'host'`; CT is
    // always the host — disclosed adaptation, spec §5.)
    let external_in_use: bool = tx
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM llm_wiki_meta
                 WHERE key = 'external_index_in_use' AND value = '1')",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if external_in_use {
        let (count, oldest_enqueued_at, max_attempts): (i64, Option<i64>, i64) = tx
            .query_row(
                "SELECT COUNT(*), MIN(enqueued_at), COALESCE(MAX(attempts), 0)
                     FROM llm_wiki_vector_removals WHERE confirmed_at IS NULL",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        if count > WARN_PENDING_LEDGER_ROWS {
            return Ok(BacklogOutcome::WarnBacklog {
                count,
                oldest_enqueued_at,
                max_attempts,
            });
        }
        return Ok(BacklogOutcome::Noop);
    }

    // NOTE: the global `ORDER BY seq` (no `entity_id` filter) cannot use the
    // partial index llm_wiki_vector_removals_pending (entity_id, attempts,
    // seq) for ordering — full partial-index scan plus sort, fine at 10^4
    // rows. Do not add an index for this (spec plan rev 2, r1 n1).
    //
    // Transaction placement (C2-n3, stated): only the sqlite_master probe
    // above runs outside the transaction; the marker read, both boundary
    // probes, and the DELETE all share this one transaction — stricter than
    // the engine, which reads the marker outside its trim transaction.
    let deleted = trim_pending_overflow(&tx, MAX_PENDING_LEDGER_ROWS, TRIM_CHUNK_ROWS)?;
    tx.commit().map_err(|e| e.to_string())?;
    match deleted {
        0 => Ok(BacklogOutcome::Noop),
        n => Ok(BacklogOutcome::Trimmed(n)),
    }
}

/// Engine `trimPendingOverflow` ported verbatim (VectorRemovalRepository.ts
/// at tag v9.20.1, lines 278-308). Oldest-first FIFO: the cap boundary is
/// the newest pending row just past `cap` (`ORDER BY seq DESC LIMIT 1
/// OFFSET cap`); no cap row → 0 deletions, whatever the chunk probe says
/// (engine `if (!capRow) return 0`). The chunk boundary is the pending row
/// at `ORDER BY seq ASC LIMIT 1 OFFSET chunk-1`; cutoff = MIN of the two
/// (chunk row missing → cutoff = cap row). One chunk per call, converging
/// to the cap across repeated calls.
///
/// The DELETE carries the engine's in-transaction `NOT EXISTS` re-check
/// verbatim: the `external_index_in_use` marker can flip between the
/// caller's branch read and this DELETE (r1 m1 — check-then-act gap closed
/// inside the transaction). Extracted as its own fn so a test can pin that
/// guard directly (C2-m1, test `trim_overflow_inner_marker_one_deletes_nothing`).
fn trim_pending_overflow(
    tx: &rusqlite::Transaction<'_>,
    cap: i64,
    chunk: i64,
) -> Result<usize, String> {
    let cap_seq: Option<i64> = tx
        .query_row(
            "SELECT seq FROM llm_wiki_vector_removals WHERE confirmed_at IS NULL
                 ORDER BY seq DESC LIMIT 1 OFFSET ?1",
            [cap],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(cap_seq) = cap_seq else {
        return Ok(0);
    };
    let chunk_seq: Option<i64> = tx
        .query_row(
            "SELECT seq FROM llm_wiki_vector_removals WHERE confirmed_at IS NULL
                 ORDER BY seq ASC LIMIT 1 OFFSET ?1",
            [chunk - 1],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let cutoff = match chunk_seq {
        Some(chunk_seq) => cap_seq.min(chunk_seq),
        None => cap_seq,
    };
    let deleted = tx
        .execute(
            "DELETE FROM llm_wiki_vector_removals
                 WHERE confirmed_at IS NULL AND seq <= ?1
                   AND NOT EXISTS (SELECT 1 FROM llm_wiki_meta
                                       WHERE key = 'external_index_in_use'
                                         AND value = '1')",
            [cutoff],
        )
        .map_err(|e| e.to_string())?;
    Ok(deleted)
}

/// Body of `run_wiki_prune`, extracted with the trim step injected as a
/// closure so a unit test can prove the failure contract. Order matters
/// (engine valve placement): the librarian prune runs first; the ledger
/// valve is its own best-effort step — its error is logged as
/// `vector_removals_trim_failed` and NEVER fails the prune; the librarian
/// result still propagates normally.
fn run_wiki_prune_steps(
    conn: &rusqlite::Connection,
    trim: impl FnOnce(&rusqlite::Connection) -> Result<BacklogOutcome, String>,
) -> Result<(), String> {
    let librarian = prune_old_librarian_inferred(conn, crate::db::commit::ms_now());
    match trim(conn) {
        Ok(BacklogOutcome::Trimmed(n)) if n > 0 => {
            eprintln!(
                "[wiki-prune] vector_removals backlog trimmed {n} pending rows (oldest first)"
            );
        }
        Ok(BacklogOutcome::WarnBacklog {
            count,
            oldest_enqueued_at,
            max_attempts,
        }) => {
            // Engine diagnostic code `vector_removals_backlog`
            // (operation prune): the host owns the owed deletions.
            eprintln!(
                "[wiki-prune] vector_removals_backlog: {count} pending rows exceed the \
                     {WARN_PENDING_LEDGER_ROWS}-row warn threshold while the external index \
                     is in use (oldest enqueued_at = {oldest_enqueued_at:?}, \
                     max_attempts = {max_attempts}); drain owed deletions"
            );
        }
        Ok(_) => {}
        Err(reason) => {
            // Engine diagnostic code `vector_removals_trim_failed`:
            // logged, never rethrown.
            eprintln!("[wiki-prune] vector_removals_trim_failed: {reason}");
        }
    }
    librarian.map(|_| ())
}

/// Run a bounded null-embedding sweep against the app's live DB connection.
///
/// The sweep is the recovery path for entries whose write-time embed did not
/// run or failed (Part B's `precompute_entry_embeddings` returns an empty map
/// on provider error). It is triggered from two places (design spec §3):
/// once at startup and from `run_wiki_reconcile`. Its `embedding_blob IS NULL`
/// predicate makes a no-op run nearly free, so over-triggering is cheap and
/// under-triggering loses embeddings.
///
/// Errors from the embedding provider are absorbed by the sweep itself and
/// reported in `SweepReport::failed`; this returns `Err` only if the database
/// is unreachable.
pub(crate) fn run_embedding_sweep(db_state: &DbState) -> Result<embed_sweep::SweepReport, String> {
    const MAX_BATCHES_PER_RUN: usize = 8; // <= 512 entries per trigger

    let paths = retrieval::resolve_brain_paths();
    let profile = retrieval::load_embed_profile(&paths.config_path).map_err(|e| e.to_string())?;

    // Critical: do NOT hold `db_state.0` across `embed_batch` (the blocking
    // network round-trip) — every Tauri DB command queues behind this mutex,
    // and a long embed would starve proposal approval, the reconcile path, and
    // user-initiated reads. The invariant is: lock only for the SELECT and
    // UPDATE halves of a batch, drop it before the network call.
    let mut report = embed_sweep::SweepReport::default();

    for _ in 0..MAX_BATCHES_PER_RUN {
        let pending: Vec<(String, String, String)> = {
            let guard = db_state.0.lock().unwrap();
            embed_sweep::pending_null_batch(&guard.0, embed_sweep::SWEEP_BATCH_SIZE)
                .map_err(|e| e.to_string())?
        };
        if pending.is_empty() {
            break;
        }

        let texts: Vec<String> = pending
            .iter()
            .map(|(_, title, body)| embed_sweep::embed_text_for_entry(title, body))
            .collect();

        // Lock is NOT held here — other Tauri DB commands may interleave.
        let vectors = match embed_batch(&profile, texts) {
            Ok(v) => v,
            // #393 W4.6: policy, not failure. Rows stay NULL.
            Err(e) if crate::embedder::is_embed_privacy_refusal(&e) => {
                report.privacy_gated = true;
                break;
            }
            Err(e) => {
                eprintln!(
                    "embed_sweep: batch of {} entries failed to embed: {e}",
                    pending.len()
                );
                report.failed += pending.len();
                // Stop rather than hammering a provider that is already failing.
                break;
            }
        };

        let apply_result = {
            let guard = db_state.0.lock().unwrap();
            embed_sweep::apply_embeddings(&guard.0, &pending, &vectors)
        };
        let filled = match apply_result {
            Ok(n) => n,
            // R6 zip-truncation guard: apply_embeddings refuses to pair a
            // mismatched batch. Count it as failed and stop the run — the
            // next batch could have different ids and we don't want to mix
            // them in either.
            Err(e) if e.to_string().contains("length mismatch") => {
                eprintln!(
                    "embed_sweep: provider returned a mismatched number of vectors; \
                     skipping batch to avoid mis-pairing"
                );
                report.failed += pending.len();
                break;
            }
            Err(e) => return Err(e.to_string()),
        };
        report.filled += filled;
    }

    report.remaining_null = {
        let guard = db_state.0.lock().unwrap();
        embed_sweep::count_null_entries(&guard.0).map_err(|e| e.to_string())?
    };

    Ok(report)
}

/// Resolve the live brain's profile and queue documents that still lack
/// embeddings (see [`pipeline::requeue_unembedded_docs`]).
fn requeue_unembedded_documents(
    db_state: &DbState,
    tx: &std::sync::mpsc::SyncSender<PipelineJob>,
) -> Result<usize, String> {
    let paths = retrieval::resolve_brain_paths();
    let profile = retrieval::load_embed_profile(&paths.config_path).map_err(|e| e.to_string())?;
    let guard = db_state.0.lock().unwrap();
    pipeline::requeue_unembedded_docs(&guard.0, &profile, &paths, tx).map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_wiki_reconcile(
    app: AppHandle,
    db_state: State<'_, DbState>,
    vault_state: State<'_, VaultConfigState>,
    pipeline: State<'_, PipelineHolder>,
    status_state: State<'_, WikiStatusState>,
) -> Result<(), String> {
    update_wiki_status(&app, &status_state, |flags| {
        flags.reconciling = true;
    });

    let result = (|| -> Result<(), String> {
        let vault = vault_state
            .0
            .lock()
            .unwrap()
            .get_vault_path()
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "no vault configured".to_string())?;
        let vault_root = std::path::PathBuf::from(&vault);

        {
            let guard = db_state.0.lock().unwrap();
            reconcile_lost_librarian_inferred(&guard.0, &vault_root)?;
        } // guard dropped here — run_embedding_sweep takes its own lock

        if let Err(e) = run_embedding_sweep(&db_state) {
            eprintln!("wiki reconcile: embedding sweep skipped: {e}");
        }

        // #393 W4.7: documents ingested while embeddings were gated recover
        // here, once the gate is open.
        let tx = pipeline.0.lock().unwrap().as_ref().map(|p| p.tx.clone());
        if let Some(tx) = tx {
            if let Err(e) = requeue_unembedded_documents(&db_state, &tx) {
                eprintln!("wiki reconcile: document re-embed re-queue skipped: {e}");
            }
        }
        Ok(())
    })();

    update_wiki_status(&app, &status_state, |flags| {
        flags.reconciling = false;
    });

    result
}

#[tauri::command]
async fn run_wiki_prune(
    app: AppHandle,
    db_state: State<'_, DbState>,
    status_state: State<'_, WikiStatusState>,
) -> Result<(), String> {
    update_wiki_status(&app, &status_state, |flags| {
        flags.pruning = true;
    });

    let result = {
        let guard = db_state.0.lock().unwrap();
        run_wiki_prune_steps(&guard.0, trim_vector_removal_backlog)
    };

    update_wiki_status(&app, &status_state, |flags| {
        flags.pruning = false;
    });

    result
}

/// Engine `onDiagnostic` sink (spec CT-REQ-DIAG-01). Logs the diagnostic and
/// bumps the per-severity counts carried on `wiki-status-change`.
#[tauri::command]
fn record_wiki_diagnostic(
    app: AppHandle,
    status_state: State<'_, WikiStatusState>,
    diagnostic: wiki_diagnostics::WikiDiagnostic,
) {
    eprintln!("{}", wiki_diagnostics::log_line(&diagnostic));
    update_wiki_status(&app, &status_state, |flags| {
        flags.diagnostics.record(&diagnostic.severity);
    });
}

/// Snapshot of the current `WikiStatusFlags`. The frontend calls this on
/// mount so a hook that subscribes to `wiki-status-change` sees the same
/// counters the engine has already accumulated during `setupWiki` (the
/// listener is not installed yet at that point — see `useWikiStatus`).
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct WikiStatusSnapshot {
    ingest: String,
    ingest_stage: Option<String>,
    ingest_subject: Option<String>,
    librarian: bool,
    reconciling: bool,
    pruning: bool,
    forgetting: bool,
    diagnostic_errors: u32,
    diagnostic_warnings: u32,
    watcher_health: String,
}

#[tauri::command]
fn get_wiki_status(status_state: State<'_, WikiStatusState>) -> WikiStatusSnapshot {
    let flags = status_state.0.lock().unwrap();
    WikiStatusSnapshot {
        ingest: flags.ingest.health.as_str().to_string(),
        ingest_stage: flags.ingest.stage.clone(),
        ingest_subject: flags.ingest.subject.clone(),
        librarian: flags.librarian,
        reconciling: flags.reconciling,
        pruning: flags.pruning,
        forgetting: flags.forgetting,
        diagnostic_errors: flags.diagnostics.errors,
        diagnostic_warnings: flags.diagnostics.warnings,
        watcher_health: flags.watcher_health.as_str().to_string(),
    }
}

#[tauri::command]
async fn run_wiki_forget(
    app: AppHandle,
    db_state: State<'_, DbState>,
    vault_state: State<'_, VaultConfigState>,
    status_state: State<'_, WikiStatusState>,
    source_path: String,
) -> Result<(), String> {
    update_wiki_status(&app, &status_state, |flags| {
        flags.forgetting = true;
    });

    let result = (|| -> Result<(), String> {
        let root = vault_state
            .0
            .lock()
            .unwrap()
            .get_vault_path()
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "no vault path configured".to_string())?;
        let vault_root = std::path::PathBuf::from(&root);
        let normalized_rel = normalize_path_argument_to_vault_relative(&source_path, &vault_root)?;

        let safe = crate::vault::safe_vault_path(
            &vault_root,
            &normalized_rel,
            crate::vault::WRITABLE_SUBDIRS,
            crate::vault::PathMode::MayCreate,
        )
        .map_err(|e| e.to_string())?;
        let safe_string = safe.to_string_lossy().into_owned();

        let mut guard = db_state.0.lock().unwrap();
        let conn = &mut guard.0;
        let (_, now_ms) = crate::db::commit::now_timestamps();
        let removed = crate::db::wiki_forget::forget_entries_by_source_refs(
            conn,
            &[normalized_rel.clone(), safe_string.clone()],
            now_ms,
        )
        .map_err(|e| e.to_string())?;
        eprintln!("run_wiki_forget: removed {removed} entries and their edges");
        Ok(())
    })();

    update_wiki_status(&app, &status_state, |flags| {
        flags.forgetting = false;
    });

    result
}

#[tauri::command]
async fn run_wiki_reembed(
    app: AppHandle,
    db_state: State<'_, DbState>,
    pipeline: State<'_, PipelineHolder>,
    status_state: State<'_, WikiStatusState>,
) -> Result<usize, String> {
    let tx = {
        let pipeline_guard = pipeline.0.lock().unwrap();
        match pipeline_guard.as_ref() {
            Some(p) => p.tx.clone(),
            None => {
                update_wiki_status(&app, &status_state, |flags| {
                    flags.ingest.health = pipeline::watchdog::PipelineHealth::Idle;
                });
                return Err("pipeline not running".to_string());
            }
        }
    };

    let result = (|| -> Result<usize, String> {
        // Read the work list under the lock, then release it. Holding
        // `db_state` across the whole enqueue loop serializes every other IPC
        // handler behind this command for the duration of a full-vault
        // re-embed, which freezes the UI (spec §11 mutex trap).
        let paths = {
            let guard = db_state.0.lock().unwrap();
            crate::db::list_indexed_user_doc_paths(&guard.0).map_err(|e| e.to_string())?
        };

        let mut queued = 0usize;
        let mut deferred: Vec<String> = Vec::new();
        let total = paths.len();
        for path in paths {
            if !std::path::Path::new(&path).exists() {
                continue;
            }
            // try_send, not send: a blocking send here freezes the Tauri IPC
            // thread when the channel fills (spec §6). The original rows
            // were 'indexed' so the §5 pending sweep can't rescue them.
            // Stage them as 'pending_reindex' so the sweep picks them up
            // as `PipelineJob::rechunk_for_reembed`
            // (CodeRabbit review PRRT_kwDOSVmXas6d28dn).
            match tx.try_send(PipelineJob::rechunk_for_reembed(path.clone())) {
                Ok(()) => queued += 1,
                Err(std::sync::mpsc::TrySendError::Full(_)) => deferred.push(path),
                Err(std::sync::mpsc::TrySendError::Disconnected(e)) => {
                    return Err(format!("pipeline channel closed: {e:?}"));
                }
            }
        }

        // Stage every deferred row in one short critical section rather than
        // re-taking the lock per path.
        if !deferred.is_empty() {
            let guard = db_state.0.lock().unwrap();
            for path in &deferred {
                if let Err(e) = guard.0.execute(
                    "UPDATE documents SET status = 'pending_reindex'
                       WHERE path = ?1 AND status = 'indexed'",
                    rusqlite::params![path],
                ) {
                    eprintln!("[run_wiki_reembed] failed to stage {path} as pending_reindex: {e}");
                }
            }
            eprintln!(
                "[run_wiki_reembed] queued {queued} of {total}; {} deferred (status=pending_reindex for sweep pickup)",
                deferred.len()
            );
        }
        Ok(queued)
    })();

    if result.is_err() {
        update_wiki_status(&app, &status_state, |flags| {
            flags.ingest.health = pipeline::watchdog::PipelineHealth::Idle;
        });
    }

    result
}

#[tauri::command]
async fn run_wiki_reindex(
    app: AppHandle,
    db_state: State<'_, DbState>,
    pipeline: State<'_, PipelineHolder>,
    status_state: State<'_, WikiStatusState>,
) -> Result<usize, String> {
    run_wiki_reembed(app, db_state, pipeline, status_state).await
}

// ── Wiki SQL bridge ───────────────────────────────────────────────────────────
// Implements SQLiteAdapter interface for @equationalapplications/react-llm-wiki

fn json_to_sql(v: &JsonVal) -> SqlVal {
    match v {
        JsonVal::Null => SqlVal::Null,
        JsonVal::Bool(b) => SqlVal::Integer(if *b { 1 } else { 0 }),
        JsonVal::Number(n) => {
            if let Some(i) = n.as_i64() {
                SqlVal::Integer(i)
            } else {
                SqlVal::Real(n.as_f64().unwrap_or(0.0))
            }
        }
        JsonVal::String(s) => SqlVal::Text(s.clone()),
        JsonVal::Array(a) => SqlVal::Blob(
            a.iter()
                .filter_map(|v| v.as_u64().map(|n| n as u8))
                .collect(),
        ),
        JsonVal::Object(_) => SqlVal::Null,
    }
}

fn row_to_json(
    row: &rusqlite::Row,
    col_names: &[String],
) -> rusqlite::Result<serde_json::Map<String, JsonVal>> {
    let mut map = serde_json::Map::new();
    for (i, name) in col_names.iter().enumerate() {
        let val = match row.get_ref(i)? {
            rusqlite::types::ValueRef::Null => JsonVal::Null,
            rusqlite::types::ValueRef::Integer(n) => JsonVal::Number(n.into()),
            rusqlite::types::ValueRef::Real(f) => serde_json::Number::from_f64(f)
                .map(JsonVal::Number)
                .unwrap_or(JsonVal::Null),
            rusqlite::types::ValueRef::Text(s) => {
                JsonVal::String(String::from_utf8_lossy(s).into())
            }
            rusqlite::types::ValueRef::Blob(b) => {
                JsonVal::Array(b.iter().map(|&n| JsonVal::Number(n.into())).collect())
            }
        };
        map.insert(name.clone(), val);
    }
    Ok(map)
}

fn query_rows(
    sql: &str,
    params: &[JsonVal],
    conn: &rusqlite::Connection,
) -> Result<Vec<serde_json::Map<String, JsonVal>>, String> {
    let sql_params: Vec<SqlVal> = params.iter().map(json_to_sql).collect();
    let refs: Vec<&dyn rusqlite::ToSql> = sql_params
        .iter()
        .map(|v| v as &dyn rusqlite::ToSql)
        .collect();
    let mut out = Vec::new();
    {
        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let col_names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
        let mut rows = stmt.query(refs.as_slice()).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            out.push(row_to_json(row, &col_names).map_err(|e| e.to_string())?);
        }
    }
    Ok(out)
}

#[tauri::command]
fn wiki_exec(sql: String, db_state: State<DbState>) -> Result<(), String> {
    db_state
        .0
        .lock()
        .unwrap()
        .0
        .execute_batch(&sql)
        .map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
struct WikiRunResult {
    changes: i64,
    last_insert_row_id: i64,
}

#[tauri::command]
fn wiki_run(
    sql: String,
    params: Vec<JsonVal>,
    db_state: State<DbState>,
) -> Result<WikiRunResult, String> {
    let guard = db_state.0.lock().unwrap();
    let conn = &guard.0;
    let sql_params: Vec<SqlVal> = params.iter().map(json_to_sql).collect();
    let refs: Vec<&dyn rusqlite::ToSql> = sql_params
        .iter()
        .map(|v| v as &dyn rusqlite::ToSql)
        .collect();
    let changes = conn
        .execute(&sql, refs.as_slice())
        .map_err(|e| e.to_string())?;
    Ok(WikiRunResult {
        changes: changes as i64,
        last_insert_row_id: conn.last_insert_rowid(),
    })
}

#[tauri::command]
fn wiki_clear_tier_typed_data(
    entity_id: String,
    db_state: State<DbState>,
) -> Result<crate::db::tier_switch_clear::SwitchClearReport, String> {
    let guard = db_state.0.lock().unwrap();
    crate::db::tier_switch_clear::clear_tier_typed_data(&guard.0, &entity_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn wiki_get_all(
    sql: String,
    params: Vec<JsonVal>,
    db_state: State<DbState>,
) -> Result<Vec<serde_json::Map<String, JsonVal>>, String> {
    query_rows(&sql, &params, &db_state.0.lock().unwrap().0)
}

#[tauri::command]
fn wiki_get_first(
    sql: String,
    params: Vec<JsonVal>,
    db_state: State<DbState>,
) -> Result<Option<serde_json::Map<String, JsonVal>>, String> {
    Ok(query_rows(&sql, &params, &db_state.0.lock().unwrap().0)?
        .into_iter()
        .next())
}

// ── Embed text (for wiki llmProvider.embed) ───────────────────────────────────

#[tauri::command]
fn embed_text(text: String) -> Result<Vec<f32>, String> {
    crate::embedder::get_or_init_local_embedder()
        .and_then(|guard| guard.as_ref().unwrap().embed(vec![text]))
        .map(|mut v| v.pop().unwrap_or_default())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn init_fastembed(app: AppHandle) -> Result<(), String> {
    let _ = app.emit("embed-init-progress", ());
    match crate::embedder::get_or_init_local_embedder() {
        Ok(_) => {
            let _ = app.emit("embed-init-done", ());
            Ok(())
        }
        Err(e) => {
            // Gate-review minor 3: surface a download refusal as the bare
            // constant wherever it sits in the error chain (W3 boundary
            // rule), not just when it happens to be the outermost error.
            let msg = if crate::embedder::is_download_privacy_refusal_err(&e) {
                crate::embedder::DOWNLOAD_PRIVACY_REFUSAL_MSG.to_string()
            } else {
                e.to_string()
            };
            let _ = app.emit("embed-init-error", serde_json::json!({ "message": msg }));
            Err(msg)
        }
    }
}

// ── Ollama commands ───────────────────────────────────────────────────────────

#[tauri::command]
fn check_ollama() -> OllamaStatus {
    ollama_check()
}

#[tauri::command]
fn list_local_models() -> Result<Vec<String>, String> {
    ollama_models().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_recommended_model() -> String {
    ollama_recommended().to_string()
}

#[tauri::command]
fn start_ollama_server() -> Result<(), String> {
    ollama_start().map_err(|e| e.to_string())
}

#[tauri::command]
fn pull_model(model_id: String, app: AppHandle) -> Result<(), String> {
    ollama_pull(&model_id, move |completed, total| {
        let _ = app.emit(
            "ollama-pull-progress",
            serde_json::json!({ "completed": completed, "total": total }),
        );
    })
    .map_err(|e| e.to_string())
}

// ── Off-manifest edge sweep (#158) ────────────────────────────────────────────
//
// Triggered by:
//   - `applyOntologyChange` in `src/lib/wiki.ts` after the new manifest is
//     committed (spec §4 trigger (a)).
//   - `ct wiki sweep` for operator-initiated cleanup (spec §4 trigger (c)).
//
// Both surfaces share `db::edge_purge::purge_off_manifest_edges_all`, which
// enumerates curated `entity_id` partitions actually carrying edges (the
// tier ids are not in `llm_wiki_edges.entity_id`, see the helper's doc
// comment) and runs the per-id purge inside one transaction. E2 (spec
// r24): rows whose endpoints the write gate would SKIP today (off /
// opted-out) are spared by that sweep — "off means off", retroactively.

#[tauri::command]
fn purge_off_manifest_edges_cmd(db_state: State<DbState>) -> Result<usize, String> {
    let guard = db_state.0.lock().unwrap();
    crate::db::edge_purge::purge_off_manifest_edges_all(&guard.0).map_err(|e| e.to_string())
}

// ── Search commands ───────────────────────────────────────────────────────────

#[tauri::command]
fn search_vault(
    query: String,
    limit: usize,
    db_state: State<DbState>,
    cfg: State<VaultConfigState>,
) -> Result<Vec<search::SearchResult>, String> {
    let profile = cfg
        .0
        .lock()
        .unwrap()
        .get_embed_profile()
        .map_err(|e| e.to_string())?;
    let guard = db_state.0.lock().unwrap();
    retrieval::semantic_search_chunks(&guard.0, &profile, &query, limit).map_err(|e| {
        // #393 W5.1: the frontend matches the bare constant exactly, so no
        // context may be wrapped around a Strict refusal.
        if embedder::is_embed_privacy_refusal(&e) {
            embedder::EMBED_PRIVACY_REFUSAL_MSG.to_string()
        } else {
            e.to_string()
        }
    })
}

/// Settings warning data (#393 W6.2). Deliberately carries no URL, model name
/// or key.
#[derive(serde::Serialize)]
struct EmbeddingPrivacyStatus {
    profile_kind: &'static str,
    gated: bool,
    /// Local profile, Strict, FastEmbed cache cold (#393 W8.5).
    fastembed_gated: bool,
    unembedded_chunks: usize,
    unembedded_entries: usize,
}

#[tauri::command]
fn get_embedding_privacy_status(
    db_state: State<DbState>,
) -> Result<EmbeddingPrivacyStatus, String> {
    let gate = embedder::embedding_gate_status(&retrieval::resolve_brain_paths());
    let guard = db_state.0.lock().unwrap();
    Ok(EmbeddingPrivacyStatus {
        profile_kind: gate.profile_kind,
        gated: gate.gated,
        fastembed_gated: gate.fastembed_gated,
        unembedded_chunks: embed_sweep::count_unembedded_chunks(&guard.0)
            .map_err(|e| e.to_string())?,
        unembedded_entries: embed_sweep::count_null_entries(&guard.0).map_err(|e| e.to_string())?,
    })
}

#[tauri::command]
fn get_related_chunks(
    doc_path: String,
    limit: usize,
    db_state: State<DbState>,
    vault_state: State<VaultConfigState>,
) -> Result<Vec<search::SearchResult>, String> {
    let root = vault_state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no vault path set".to_string())?;
    let vault_root = std::path::PathBuf::from(&root);

    let normalized_rel = normalize_path_argument_to_vault_relative(&doc_path, &vault_root)?;
    // `related_chunks_try_paths` only reads SQLite; the document row may still exist after the
    // file was removed from disk. MayCreate validates containment via the parent dir without
    // requiring the target file to exist.
    let safe = crate::vault::safe_vault_path(
        &vault_root,
        &normalized_rel,
        crate::vault::READABLE_SUBDIRS,
        crate::vault::PathMode::MayCreate,
    )
    .map_err(|e| e.to_string())?;

    let mut candidates: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !candidates.iter().any(|e| e == &s) {
            candidates.push(s);
        }
    };
    if safe.exists() {
        if let Ok(canon) = std::fs::canonicalize(&safe) {
            push(canon.to_string_lossy().into_owned());
        }
    }
    push(safe.to_string_lossy().into_owned());
    push(normalized_rel.clone());
    push(
        vault_root
            .join(Path::new(&normalized_rel))
            .to_string_lossy()
            .into_owned(),
    );

    let guard = db_state.0.lock().unwrap();
    crate::search::related_chunks_try_paths(&guard.0, &candidates, limit).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_impact_radius(
    root_chunk_id: i64,
    entity_id: String,
    direction: String,
    max_hops: u32,
    db_state: State<DbState>,
) -> Result<Vec<graph::NeighborRow>, String> {
    let max_hops = max_hops.min(5);
    let guard = db_state.0.lock().unwrap();
    let conn = &guard.0;

    match direction.as_str() {
        "callees" => graph::get_callees(conn, root_chunk_id, &entity_id, max_hops),
        "callers" => graph::get_callers(conn, root_chunk_id, &entity_id, max_hops),
        "both" => graph::get_both(conn, root_chunk_id, &entity_id, max_hops),
        other => Err(anyhow::anyhow!("unknown direction: {}", other)),
    }
    .map_err(|e| e.to_string())
}

/// Returns graph-adjacent chunks for `doc_path` with `structural: true` and `rel_type` set,
/// so the frontend can display them as "Connected" results alongside semantic hits.
const MAX_STRUCTURAL_NEIGHBORS: usize = 100;

#[tauri::command]
fn get_structural_neighbors(
    doc_path: String,
    max_hops: u32,
    db_state: State<DbState>,
    vault_state: State<VaultConfigState>,
) -> Result<Vec<search::SearchResult>, String> {
    let root = vault_state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no vault path set".to_string())?;
    let vault_root = {
        let p = std::path::PathBuf::from(&root);
        p.canonicalize().unwrap_or(p)
    };

    let normalized_rel = normalize_path_argument_to_vault_relative(&doc_path, &vault_root)?;
    let safe = crate::vault::safe_vault_path(
        &vault_root,
        &normalized_rel,
        crate::vault::READABLE_SUBDIRS,
        crate::vault::PathMode::MustExist,
    )
    .map_err(|e| e.to_string())?;
    let abs_path = safe.to_string_lossy().into_owned();
    let canonical_root = vault_root.to_string_lossy().into_owned();
    let entity_id = pipeline::entity_id_for_path(&abs_path, Some(&canonical_root));

    let max_hops = max_hops.min(5);
    let guard = db_state.0.lock().unwrap();
    let conn = &guard.0;

    let source_chunk_ids: Vec<i64> = {
        let mut stmt = conn
            .prepare(
                "SELECT c.id FROM chunks c
                 JOIN documents d ON d.id = c.doc_id
                 WHERE d.path = ?1 AND d.status = 'indexed'",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([&abs_path], |row| row.get::<_, i64>(0))
            .map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };

    let mut seen_ids = std::collections::HashSet::new();
    for id in &source_chunk_ids {
        seen_ids.insert(*id);
    }

    let mut neighbor_pairs: Vec<(i64, String)> = Vec::new();
    for chunk_id in source_chunk_ids {
        if neighbor_pairs.len() >= MAX_STRUCTURAL_NEIGHBORS {
            break;
        }
        if let Ok(neighbors) = crate::graph::get_both(conn, chunk_id, &entity_id, max_hops) {
            for n in neighbors {
                if neighbor_pairs.len() >= MAX_STRUCTURAL_NEIGHBORS {
                    break;
                }
                if seen_ids.insert(n.chunk_id) {
                    neighbor_pairs.push((n.chunk_id, n.rel_type));
                }
            }
        }
    }

    let mut results = Vec::new();
    for (chunk_id, rel_type) in neighbor_pairs {
        let row = conn.query_row(
            "SELECT d.path, c.chunk_text, c.position, c.start_line, c.end_line,
             COALESCE(c.symbol_name, '') AS symbol_name, c.strategy
             FROM chunks c JOIN documents d ON d.id = c.doc_id
             WHERE c.id = ?1 AND d.status = 'indexed'",
            [chunk_id],
            |row| {
                let sym: String = row.get(5)?;
                Ok(search::SearchResult {
                    doc_path: row.get(0)?,
                    chunk_text: row.get(1)?,
                    chunk_position: row.get(2)?,
                    score: 0.0,
                    start_line: row.get(3)?,
                    end_line: row.get(4)?,
                    symbol_name: if sym.is_empty() { None } else { Some(sym) },
                    strategy: row.get(6)?,
                    structural: Some(true),
                    rel_type: Some(rel_type.clone()),
                    entity_id: None,
                })
            },
        );
        if let Ok(r) = row {
            results.push(r);
        }
    }

    Ok(results)
}

/// Chunk ids underlying a wiki entry.
///
/// Librarian rows carry a token and keep their evidence in
/// `librarian_evidence` (spec §2.3); document-sourced rows keep a path ref and
/// resolve through the vault as before.
///
/// The old code took an `i64` and matched `WHERE rowid = ?1 OR id = ?1`.
/// `llm_wiki_entries.id` is TEXT (`fact_<hex>`), so the `id` half could never
/// match an integer bind — the clause was dead. The parameter is now the entry
/// id proper. Spec §7.7.
///
/// Pure and connection-only so it is testable without a Tauri `State`; the
/// command below is a thin wrapper. `vault_root` is `None` when no vault is
/// configured, in which case document-sourced rows resolve to empty.
pub fn chunk_ids_for_entry(
    conn: &rusqlite::Connection,
    entry_id: &str,
    entity_id: &str,
    vault_root: Option<&std::path::Path>,
) -> Vec<i64> {
    let source_ref: Option<String> = conn
        .query_row(
            "SELECT source_ref FROM llm_wiki_entries WHERE id = ?1",
            [entry_id],
            |row| row.get(0),
        )
        .optional()
        .unwrap_or(None)
        .flatten();
    let Some(source_ref) = source_ref else {
        return Vec::new();
    };

    // Strict token shape, not a prefix test — same contract as
    // `source_docs_from_ref`. Spec §2.2.
    if crate::db::commit::is_librarian_source_ref_token(&source_ref) {
        let Ok(Some(json)) = crate::db::commit::evidence_json_for_entry(conn, entry_id) else {
            return Vec::new();
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&json) else {
            return Vec::new();
        };
        let Some(evidence) = value.get("evidence").and_then(|v| v.as_array()) else {
            return Vec::new();
        };
        let mut ids = Vec::new();
        for item in evidence {
            // Mirror `evidence_has_live_chunk` exactly (review round 5,
            // finding 9): hashes match with NO entity filter, and the
            // chunk_id rowid is a fallback only when the item carries no
            // usable hash. The old `AND c.entity_id = ?2` filter let a fact
            // be provably grounded yet yield zero chunk ids (e.g. a
            // workspace/entity-id transition re-stamped the chunk), and
            // skipping chunk_id-only items dropped legacy anchors the
            // grounding predicate still accepts — so the wiki graph showed
            // no neighbors for a fact the system insisted was grounded.
            let hash = item
                .get("content_hash")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let resolved: Option<i64> = if let Some(hash) = hash {
                conn.query_row(
                    "SELECT id FROM chunks WHERE content_hash = ?1 LIMIT 1",
                    [hash],
                    |r| r.get(0),
                )
                .optional()
                .unwrap_or(None)
            } else {
                item.get("chunk_id")
                    .and_then(|v| v.as_i64())
                    .and_then(|cid| {
                        conn.query_row("SELECT id FROM chunks WHERE id = ?1 LIMIT 1", [cid], |r| {
                            r.get(0)
                        })
                        .optional()
                        .unwrap_or(None)
                    })
            };
            if let Some(id) = resolved {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        return ids;
    }

    // Document-sourced path ref: unchanged legacy behavior.
    let Some(vault_root) = vault_root else {
        return Vec::new();
    };
    let Ok(normalized_rel) = normalize_path_argument_to_vault_relative(&source_ref, vault_root)
    else {
        return Vec::new();
    };
    let Ok(safe) = crate::vault::safe_vault_path(
        vault_root,
        &normalized_rel,
        crate::vault::READABLE_SUBDIRS,
        crate::vault::PathMode::MustExist,
    ) else {
        return Vec::new();
    };
    let abs_path = safe.to_string_lossy().into_owned();
    let Ok(mut stmt) = conn.prepare(
        "SELECT c.id FROM chunks c
         JOIN documents d ON d.id = c.doc_id
         WHERE d.path = ?1 AND c.entity_id = ?2 AND d.status = 'indexed'",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([&abs_path, entity_id], |row| row.get::<_, i64>(0)) else {
        return Vec::new();
    };
    rows.flatten().collect()
}

#[tauri::command]
fn get_chunk_ids_for_wiki_entry(
    entry_id: String,
    entity_id: String,
    db_state: State<DbState>,
    vault_state: State<VaultConfigState>,
) -> Result<Vec<i64>, String> {
    let root = vault_state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?;
    let vault_root = root.map(std::path::PathBuf::from);
    let guard = db_state.0.lock().unwrap();
    Ok(chunk_ids_for_entry(
        &guard.0,
        &entry_id,
        &entity_id,
        vault_root.as_deref(),
    ))
}

// ── Vault file listing ────────────────────────────────────────────────────────

#[derive(serde::Serialize, Clone)]
pub struct VaultFile {
    pub path: String,
    pub name: String,
    pub tier: String, // "user_doc" — wiki/ is archive-only post-V7, not listed for ingest
}

#[tauri::command]
fn list_vault_files(state: State<VaultConfigState>) -> Result<Vec<VaultFile>, String> {
    let root = match state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?
    {
        Some(p) => std::path::PathBuf::from(p),
        None => return Ok(vec![]),
    };

    let root = root
        .canonicalize()
        .map_err(|e| format!("vault path not accessible: {}", e))?;

    let mut files = Vec::new();

    // Scan ONLY the immutable source tier. wiki/ is archive-only post-V7
    // (and now post-v2) and must never appear in list_vault_files — the
    // folder tree renders wiki/ from get_vault_layout instead.
    for subdir in &[crate::vault::IMMUTABLE_DIR] {
        let dir = root.join(subdir);
        if !dir.exists() {
            continue;
        }
        let walker = walkdir::WalkDir::new(&dir)
            .min_depth(1)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| {
                let ext = e.path().extension().and_then(|s| s.to_str()).unwrap_or("");
                should_ingest_extension(ext)
            });

        for entry in walker {
            // Return vault-relative paths for safe_vault_path compatibility.
            // Skip any entry that can't be made relative (shouldn't happen in normal operation,
            // but could occur if the vault contains symlinks pointing outside).
            let Some(relative) = entry.path().strip_prefix(&root).ok() else {
                continue;
            };
            let Ok(path) = to_forward_slash_relative(relative) else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_string();
            files.push(VaultFile {
                path,
                name,
                tier: "user_doc".to_string(),
            });
        }
    }

    Ok(files)
}

#[tauri::command]
fn read_document(path: String, state: State<VaultConfigState>) -> Result<String, String> {
    let root = match state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?
    {
        Some(p) => std::path::PathBuf::from(p),
        None => return Err("no vault path set".to_string()),
    };

    let normalized_path = normalize_path_argument_to_vault_relative(&path, &root)?;

    let safe = crate::vault::safe_vault_path(
        &root,
        &normalized_path,
        crate::vault::READABLE_SUBDIRS,
        crate::vault::PathMode::MustExist,
    )
    .map_err(|e| e.to_string())?;

    std::fs::read_to_string(&safe).map_err(|e| e.to_string())
}

// ── Review queue (see proposals_api.rs) ───────────────────────────────────────

// ── Folder rules ──────────────────────────────────────────────────────────────

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct FolderRule {
    pub id: i64,
    pub folder_path: String,
    pub librarian_mode: String,
    pub auto_approve: bool,
}

#[tauri::command]
fn get_folder_rules(db_state: State<DbState>) -> Result<Vec<FolderRule>, String> {
    let guard = db_state.0.lock().unwrap();
    let conn = &guard.0;
    let mut stmt = conn
        .prepare("SELECT id, folder_path, librarian_mode, auto_approve FROM folder_rules ORDER BY folder_path")
        .map_err(|e| e.to_string())?;
    let mut rules = Vec::new();
    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        rules.push(FolderRule {
            id: row.get(0).map_err(|e| e.to_string())?,
            folder_path: row.get(1).map_err(|e| e.to_string())?,
            librarian_mode: row.get(2).map_err(|e| e.to_string())?,
            auto_approve: row.get::<_, i64>(3).map_err(|e| e.to_string())? != 0,
        });
    }
    Ok(rules)
}

#[derive(serde::Serialize)]
pub struct VaultFolder {
    pub name: String,
    pub label: String,
}

#[tauri::command]
fn get_vault_layout() -> Vec<VaultFolder> {
    vec![
        VaultFolder {
            name: crate::vault::safe_path::IMMUTABLE_DIR.to_string(),
            label: "Source Files".to_string(),
        },
        VaultFolder {
            name: crate::vault::safe_path::WIKI_DIR.to_string(),
            label: "Wiki Pages".to_string(),
        },
    ]
}

#[tauri::command]
fn set_folder_rule(
    folder_path: String,
    librarian_mode: String,
    auto_approve: bool,
    db_state: State<DbState>,
) -> Result<(), String> {
    let auto_i: i64 = if auto_approve { 1 } else { 0 };
    db_state
        .0
        .lock()
        .unwrap()
        .0
        .execute(
            "INSERT INTO folder_rules (folder_path, librarian_mode, auto_approve)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(folder_path) DO UPDATE SET librarian_mode = ?2, auto_approve = ?3",
            rusqlite::params![folder_path, librarian_mode, auto_i],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn delete_folder_rule(id: i64, db_state: State<DbState>) -> Result<(), String> {
    db_state
        .0
        .lock()
        .unwrap()
        .0
        .execute("DELETE FROM folder_rules WHERE id = ?1", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn save_wiki_page(
    path: String,
    content: String,
    vault_state: State<VaultConfigState>,
) -> Result<(), String> {
    let vault = vault_state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?
        .ok_or("no vault set".to_string())?;
    let vault_root = std::path::PathBuf::from(&vault);
    // Ensure the allowed subdir exists before resolving the user path.
    std::fs::create_dir_all(vault_root.join("wiki")).map_err(|e| e.to_string())?;

    // Reject absolute paths before normalization
    if std::path::Path::new(&path).is_absolute() {
        return Err("absolute paths not allowed".to_string());
    }

    // Normalize separators and ensure a wiki/ prefix for backward compatibility.
    let normalized_path = normalize_wiki_relative_path(&path);

    let safe = crate::vault::safe_vault_path(
        &vault_root,
        &normalized_path,
        crate::vault::WRITABLE_SUBDIRS,
        crate::vault::PathMode::MayCreate,
    )
    .map_err(|e| e.to_string())?;

    crate::vault::safe_path::safe_write_bytes(&safe, content.as_bytes())
        .map_err(|e| e.to_string())?;
    Ok(())
}

// ── File management ───────────────────────────────────────────────────────────

#[tauri::command]
fn delete_vault_file(path: String, state: State<VaultConfigState>) -> Result<(), String> {
    let root = state
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no vault set".to_string())?;
    let vault_root = std::path::PathBuf::from(&root);

    let normalized_path = normalize_path_argument_to_vault_relative(&path, &vault_root)?;

    let safe = crate::vault::safe_vault_path(
        &vault_root,
        &normalized_path,
        crate::vault::READABLE_SUBDIRS,
        crate::vault::PathMode::MustExist,
    )
    .map_err(|e| e.to_string())?;

    std::fs::remove_file(&safe).map_err(|e| e.to_string())
}

/// `n == 0` returns `original`; larger `n` inserts ` (n)` before the extension (Windows/macOS style).
fn drop_destination_filename(original: &str, n: u32) -> String {
    if n == 0 {
        return original.to_string();
    }
    let p = std::path::Path::new(original);
    let stem = p.file_stem().and_then(|s| s.to_str());
    let ext = p.extension().and_then(|e| e.to_str());
    match (stem, ext) {
        (Some(stem), Some(ext)) if !stem.is_empty() => {
            format!("{} ({}).{}", stem, n, ext)
        }
        _ => format!("{} ({})", original, n),
    }
}

fn unique_drop_destination(
    vault_root: &std::path::Path,
    original_file_name: &str,
) -> Result<std::path::PathBuf, String> {
    use crate::vault::safe_path::IMMUTABLE_DIR;
    const MAX_TRIES: u32 = 10_000;
    for n in 0..MAX_TRIES {
        let candidate_name = drop_destination_filename(original_file_name, n);
        let rel = format!("{IMMUTABLE_DIR}/{candidate_name}");
        match crate::vault::safe_vault_path(
            vault_root,
            &rel,
            &[IMMUTABLE_DIR],
            crate::vault::PathMode::MustExist,
        ) {
            Ok(_) => continue,
            Err(crate::vault::SafePathError::NotFound(_)) => {
                return crate::vault::safe_vault_path(
                    vault_root,
                    &rel,
                    &[IMMUTABLE_DIR],
                    crate::vault::PathMode::MayCreate,
                )
                .map_err(|e| e.to_string());
            }
            // Directory, symlink escape, or other non-file collision: treat as "name taken"
            // and try the next ` (n)` suffix instead of failing the whole drop batch.
            Err(
                crate::vault::SafePathError::NotARegularFile
                | crate::vault::SafePathError::Outside
                | crate::vault::SafePathError::InvalidName
                | crate::vault::SafePathError::Absolute
                | crate::vault::SafePathError::Traversal,
            ) => continue,
            Err(crate::vault::SafePathError::Io(e)) => return Err(e.to_string()),
        }
    }
    Err(format!(
        "could not find a free filename under {IMMUTABLE_DIR}/ for {original_file_name}"
    ))
}

fn copy_os_drop_paths_to_vault(
    app: &AppHandle,
    paths: &[std::path::PathBuf],
) -> Result<Vec<String>, String> {
    use crate::vault::safe_path::IMMUTABLE_DIR;
    let vault_path = app
        .state::<VaultConfigState>()
        .0
        .lock()
        .unwrap()
        .get_vault_path()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no vault configured".to_string())?;
    let vault_root = std::path::PathBuf::from(&vault_path);
    std::fs::create_dir_all(vault_root.join(IMMUTABLE_DIR)).map_err(|e| e.to_string())?;

    let mut copied_paths = Vec::new();

    for src in paths {
        if !src.is_file() {
            continue;
        }

        let file_name = match src.file_name().and_then(|n| n.to_str()) {
            Some(name) => name,
            None => {
                eprintln!("[drop-copy] skipping file with invalid filename: {:?}", src);
                continue;
            }
        };

        let dest = unique_drop_destination(&vault_root, file_name)?;

        crate::vault::safe_path::safe_copy_file(src, &dest).map_err(|e| e.to_string())?;

        // Ingest and vault-event are emitted by the filesystem watcher; no
        // manual enqueue/emit here to avoid duplicated pipeline jobs and UI
        // events for every dropped file.
        copied_paths.push(dest.to_string_lossy().into_owned());
    }

    Ok(copied_paths)
}

// ── Test utilities ────────────────────────────────────────────────────────────

pub use pipeline::{
    chunk_list_for_text, entity_id_for_path, entity_id_for_virtual_path, ingest_document,
    ingest_document_virtual, ingest_document_with_vault_root,
};
// Task 9 (issue #271 §8(c)): out-of-tree callers (`ct ingest`, `bulk_reindex`)
// downcast to the typed refusal for their skip accounting.
pub use pipeline::IngestRefused;

#[tauri::command]
fn ingest_document_cmd(
    app: tauri::AppHandle,
    db: tauri::State<'_, crate::DbState>,
    embed_profile: tauri::State<'_, crate::EmbedProfileState>,
    path: String,
) -> Result<(), String> {
    run_ingest_with_app(&app, &db.0, &embed_profile.0, path)
}

/// Phase 9: gate query so the frontend knows whether to mount the
/// `SplashScreen` and wait for `migration-complete`. Returns `true` when
/// at least one chunk row is missing `content_hash` (i.e. the one-time
/// chunk-hash migration still has work to do). The migration itself is
/// dispatched by the `setup` hook at startup; this command is the
/// read-side companion the frontend polls on mount. Defaults to `true`
/// on error so the splash mounts and the user at least sees a stuck UI
/// rather than a silent dead-load if the gate query itself fails.
#[tauri::command]
fn needs_chunk_hash_migration(db: tauri::State<'_, crate::DbState>) -> Result<bool, String> {
    let guard = db.0.lock().map_err(|e| format!("db lock poisoned: {e}"))?;
    crate::db::migration::chunks_have_content_hash(&guard.0)
        .map(|ok| !ok)
        .map_err(|e| e.to_string())
}

/// Synchronous ingest + progress event emitter. Extracted from
/// `ingest_document_cmd` so the event-emission sequence can be exercised in a
/// test against a real `tauri::App<MockRuntime>` (AppHandle as a Tauri command
/// argument is not supported by `MockRuntime`'s `CommandArg` extractor).
/// Non-destructive read of the most recent `config-malformed` payload
/// stashed by the setup hook. The setup thread can emit the event before
/// the frontend listener registers (Tauri does not buffer events emitted
/// before the corresponding `listen()` resolves), so `AppShell` peeks on
/// mount to recover any payload that was missed — CodeRabbit #19, PR #120.
/// Returns `None` if the setup hook never produced a malformed-config
/// report. Pairs with `ack_pending_config_malformed`, which the caller
/// MUST invoke after successfully rendering the payload — CodeRabbit #21,
/// PR #120. The earlier destructive `take_` variant dropped the payload
/// whenever cleanup ran before the IPC `.then` resolved.
#[tauri::command]
fn peek_pending_config_malformed(
    state: tauri::State<'_, PendingConfigMalformed>,
) -> Option<ConfigMalformedPayload> {
    state.0.lock().unwrap().clone()
}

/// Clears the stashed `config-malformed` payload after the caller has
/// successfully rendered it — pairs with `peek_pending_config_malformed`.
/// No-op if no payload is pending. Safe to call multiple times.
#[tauri::command]
fn ack_pending_config_malformed(state: tauri::State<'_, PendingConfigMalformed>) {
    let _ = state.0.lock().unwrap().take();
}
fn run_ingest_with_app<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    db: &Mutex<AppDb>,
    embed_profile: &Mutex<crate::embedder::EmbedProfile>,
    path: String,
) -> Result<(), String> {
    let conn = db.lock().map_err(|e| e.to_string())?;
    let profile = embed_profile.lock().map_err(|e| e.to_string())?.clone();
    let _ = app.emit(
        "ingest-progress",
        serde_json::json!({"phase": "chunking", "path": path}),
    );
    let result = crate::pipeline::ingest_document(&conn.0, &profile, &path, false);
    let _ = app.emit(
        "ingest-progress",
        serde_json::json!({"phase": "embedding", "path": path}),
    );
    match &result {
        Ok(()) => {
            // Look up the most-recent pending proposal citing this path (if any)
            // and surface its id in the ready event. `None` is serialized as
            // JSON `null` — Task 3's TypeScript contract is `proposalId: string | null`,
            // and Task 7's `useEffect` skips routing when the value is `null`
            // (it would otherwise route to a nonexistent proposal id).
            let proposal_id = crate::db::proposals::latest_pending_for_path(&conn.0, &path)
                .ok()
                .flatten();
            let _ = app.emit(
                "ingest-proposal-ready",
                serde_json::json!({"path": path, "proposalId": proposal_id}),
            );
        }
        Err(e) => {
            let _ = app.emit(
                "ingest-error",
                serde_json::json!({"message": e.to_string()}),
            );
        }
    }
    Ok(())
}

#[cfg(feature = "test-utils")]
pub fn make_test_app(tmp_path: &std::path::Path) -> tauri::App<tauri::test::MockRuntime> {
    let db_path = tmp_path.join("brain.db");
    let config_path = tmp_path.join("config.json");
    let db = db::AppDb::open_with_config(&db_path, &config_path).expect("open test db");
    let config = vault::VaultConfig::new(tmp_path.join("config.json"));
    tauri::test::mock_builder()
        .manage(DbState(std::sync::Mutex::new(db)))
        .manage(VaultConfigState(std::sync::Mutex::new(config)))
        // Registered so commands that take `State<EmbedProfileState>` (e.g.,
        // `add_entity_fact_cmd`, `update_entity_fact_cmd`) can extract it.
        //
        // Deliberately NOT `EmbedProfile::default()` — that is
        // `Local { nomic-embed-code }`, an Ollama profile, so every commit
        // path that now embeds at write time would make an HTTP call to
        // localhost:11434 from the test suite: a hang or a connection error
        // depending on whether the machine happens to run Ollama, and
        // different results on a developer box than on CI. `Cloud` returns
        // "cloud embed not implemented" without touching the network, which
        // collapses to the NULL-blob path every non-embedding test expects.
        //
        // Tests that DO want vectors set `CURATED_EMBED_STUB=constant8`;
        // `embed_batch` checks that env var before it looks at the profile, so
        // the stub still works with this profile in place.
        .manage(EmbedProfileState(std::sync::Mutex::new(
            crate::embedder::EmbedProfile::Cloud {
                provider: crate::embedder::CloudProvider::OpenAi,
                model: "offline-test-profile".to_string(),
                api_key: String::new(),
            },
        )))
        // No background pipeline thread: integration tests invoke DB-only commands;
        // pipeline work is covered by `PipelineWorker` tests in `tests/pipeline.rs`.
        .manage(PipelineHolder(std::sync::Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![
            get_vault_path,
            set_vault_path,
            get_workspace_id,
            wiki_clear_tier_typed_data,
            proposals_api::get_review_queue,
            proposals_api::approve_wiki_page,
            proposals_api::reject_wiki_page,
            proposals_api::get_proposed_content,
            entities_api::list_entities_cmd,
            entities_api::get_entity_cmd,
            entities_api::create_entity_cmd,
            entities_api::update_entity_summary_cmd,
            entities_api::archive_entity_cmd,
            entities_api::get_entity_connections_cmd,
            entities_api::add_entity_fact_cmd,
            entities_api::update_entity_fact_cmd,
            entities_api::archive_entity_fact_cmd,
            queue_api::queue_list_cmd,
            queue_api::signature_list_cmd,
            queue_api::queue_confirm_cmd,
            queue_api::queue_deny_cmd,
            queue_api::queue_undeny_cmd,
            queue_api::queue_denied_cmd,
            queue_api::queue_capture_cmd,
            queue_api::queue_confirm_or_capture_cmd,
            queue_api::queue_fact_get_cmd,
            queue_api::unverified_prompts_drain_cmd,
            timeline_api::list_events_cmd,
            timeline_api::contradiction_report_cmd,
            timeline_api::contradiction_reverse_cmd,
            timeline_api::contradiction_retire_older_cmd,
            timeline_api::list_tasks_cmd,
            timeline_api::create_task_cmd,
            timeline_api::set_task_status_cmd,
            timeline_api::archive_task_cmd,
            okf_api::okf_export_bundle_cmd,
            okf_api::okf_import_preview_cmd,
            okf_api::okf_import_apply_cmd,
            proposals_api::list_proposals_cmd,
            proposals_api::get_proposal_detail_cmd,
            proposals_api::resolve_proposal_cmd,
            get_folder_rules,
            set_folder_rule,
            delete_folder_rule,
            get_vault_layout,
            get_indexing_status,
            list_vault_files,
            read_document,
            search_vault,
            get_embedding_privacy_status,
            get_related_chunks,
            save_wiki_page,
            queue_full_reindex,
            get_impact_radius,
            get_binary_path,
            get_brain_dir,
            get_brain_dir_info,
            commands::chunks::resolve_chunk_overlay,
            commands::chunks::fetch_chunk_content,
            needs_chunk_hash_migration,
            vault_write_note,
            scan_unparsable_notes,
            vault_upsert_index_entry,
            get_ontology_selection,
            set_ontology_selection,
            list_pending_links,
            approve_link,
            revoke_link,
            purge_off_manifest_edges_cmd,
        ])
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap()
}

// ── App entry ─────────────────────────────────────────────────────────────────

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Same fix as `switch_vault` (CodeRabbit review on PR #96): the
    // entrypoint was hardcoded to `~/.brain/`. With `CURATED_BRAIN_DIR`
    // set, the app would bootstrap a directory the user never asked
    // for. Route through the canonical resolver.
    let paths = retrieval::resolve_brain_paths();
    let brain_dir = paths.brain_dir.clone();
    std::fs::create_dir_all(&brain_dir).ok();

    let db_path = paths.db_path.clone();
    let config_path = paths.config_path.clone();

    // Task 17: surface malformed config immediately so headless launches
    // (and CI logs) see the hint before the Tauri setup hook runs.
    // The in-app banner is emitted from the setup hook below; this early
    // check is a stderr fallback that never blocks startup.  Reuses the
    // unified lenient loader so the diagnostic wording stays in sync with
    // the desktop banner — no second copy of the JSON parse gate.
    if paths.config_path.exists() {
        // load_lenient now returns Result; a fatal Err (malformed JSON,
        // non-object root, non-string vault_path) is the desktop §7 M2
        // "show actionable banner, continue with defaults" path.
        if let Err(e) = crate::config::BrainConfig::load_lenient(&paths) {
            eprintln!(
                "warning: config.json failed to load at {}: {e}. Run `curated-thoughts --doctor`, then `curated-thoughts --onboard --force` to repair.",
                paths.config_path.display()
            );
        }
    }

    let config = VaultConfig::new(config_path.clone());

    // Resolve the embed profile BEFORE any vault-recovery path can run.
    // `set_vault_path()` rewrites an unreadable config.json as a default
    // (vault_path only, no embed_profile), so resolving after recovery would
    // see an absent key and silently default to Local -- exactly the
    // corruption this startup gate exists to prevent. Failing here also
    // preserves the user's on-disk config for diagnosis instead of
    // overwriting it.
    //
    // A config we cannot read must not become an Ollama profile. Embedding
    // new content with a different model than the existing corpus silently
    // corrupts similarity across the whole index -- there is no error, just
    // degraded recall forever. Refuse to start instead.
    let embed_profile = match config.get_embed_profile() {
        Ok(profile) => profile,
        Err(e) => {
            eprintln!("[fatal] embed profile could not be read: {e}");
            eprintln!(
                "        Refusing to start rather than embedding with a \
                 fallback model, which would corrupt the existing index."
            );
            eprintln!("        Fix or remove config.json, then relaunch.");
            std::process::exit(1);
        }
    };

    let vault_path_for_migration = config.get_vault_path().ok().flatten();
    let vault_migration_needed = !config.has_migrated_to_v2().unwrap_or(false);

    if config.get_vault_path().ok().flatten().is_none() {
        let default_vault = VaultConfig::default_vault_path();
        let mut all_dirs_created = true;
        for subdir in &[crate::vault::safe_path::IMMUTABLE_DIR, "wiki"] {
            if let Err(e) = std::fs::create_dir_all(default_vault.join(subdir)) {
                eprintln!("warning: failed to create default vault subdirectory {subdir}: {e}");
                all_dirs_created = false;
            }
        }
        if let Err(e) = std::fs::create_dir_all(default_vault.join(AGENTS_DEPOSIT_DIR)) {
            eprintln!("warning: failed to create default vault immutable-source-files/agents: {e}");
            all_dirs_created = false;
        }
        if all_dirs_created {
            if let Some(vault_str) = default_vault.to_str() {
                if let Err(e) = config.set_vault_path(vault_str) {
                    eprintln!("warning: failed to persist default vault path: {e}");
                }
            } else {
                eprintln!("warning: default vault path contains invalid UTF-8");
            }
        } else {
            // Fallback: use temp directory to prevent app from getting stuck in setup
            eprintln!("error: failed to create default vault directory structure; falling back to temporary directory");
            let fallback_vault = std::env::temp_dir().join("Curated-Thoughts-recovery");
            let mut fallback_dirs_created = true;
            for subdir in &[crate::vault::safe_path::IMMUTABLE_DIR, "wiki"] {
                if let Err(e) = std::fs::create_dir_all(fallback_vault.join(subdir)) {
                    eprintln!("error: failed to create fallback vault subdir {subdir}: {e}");
                    fallback_dirs_created = false;
                }
            }
            if let Err(e) = std::fs::create_dir_all(fallback_vault.join(AGENTS_DEPOSIT_DIR)) {
                eprintln!("error: failed to create fallback vault subdir immutable-source-files/agents: {e}");
                fallback_dirs_created = false;
            }
            if fallback_dirs_created {
                eprintln!(
                    "warning: using temporary recovery vault at: {}",
                    fallback_vault.display()
                );
                if let Some(vault_str) = fallback_vault.to_str() {
                    if let Err(e) = config.set_vault_path(vault_str) {
                        eprintln!("warning: failed to persist fallback vault path: {e}");
                    }
                }
            } else {
                eprintln!("error: also failed to create fallback vault directory structure");
            }
        }
    }

    // A vault switch that died mid-install leaves a marker beside the brain;
    // resolve which side of the commit point the crash landed on BEFORE the
    // brain is opened, so the database is never read with its -wal missing or
    // an owed capture left unpublished. No marker is the normal case and
    // costs one `stat`.
    if let Err(e) = crate::db::restore_sync::reconcile_interrupted_install(&db_path, &config_path) {
        // Fail-closed (T4-follow-up round 2): the install committed but the
        // config could not be aligned to the recorded destination. Opening
        // now would rederive — and stamp complete — the wrong root over the
        // restored brain. Exit so the next start retries the alignment; the
        // marker (and its recorded destination) is retained on disk.
        eprintln!(
            "error: restore-sync reconciliation could not align the config to the \
             recorded restore destination: {e}; refusing to open the vault until \
             the alignment succeeds (restart to retry)"
        );
        std::process::exit(1);
    }
    let db = AppDb::open_with_config(&db_path, &config_path).expect("failed to open database");
    // A switch that crashed between the backup copy and its replica sync left
    // a capture sidecar behind; finish it now. No sidecar is the normal case
    // and costs one `stat`. A failure here keeps the sidecar for the next
    // start rather than dropping the outgoing vault's replica deletes.
    match crate::db::restore_sync::run_pending(
        &db.0,
        &db_path,
        crate::pipeline::watchdog::heartbeat::now_ms(),
    ) {
        Ok(true) => {
            eprintln!("[startup] finished a pending restore-sync from an interrupted vault switch")
        }
        Ok(false) => {}
        Err(e) => eprintln!("[startup] pending restore-sync failed, will retry next start: {e}"),
    }
    // Phase 9: one-time content_hash migration gate. The V9 schema adds
    // the column; this returns true on the first start after the schema
    // ships. The actual data migration is dispatched in the setup
    // closure (below) once the AppHandle is available; this block only
    // captures the flag for that closure to pick up. On error from the
    // check, default to "needs migration" so the gate self-reconciles.
    let needs_migration = !crate::db::migration::chunks_have_content_hash(&db.0).unwrap_or(false);
    let initial_vault_root = config.get_vault_path().ok().flatten().map(|p| {
        let pb = PathBuf::from(&p);
        pb.canonicalize().unwrap_or(pb)
    });
    // The migration derives `chunks.entity_id` from this root. It must
    // match the canonical spelling used by the pipeline and by the
    // graph readers, otherwise the hashed `tier_working::` prefix
    // diverges for non-`documents/` paths and neighbor lookups return
    // nothing. Reuse the canonicalized value before `initial_vault_root`
    // is moved into `start_pipeline`.
    let migration_vault_root = initial_vault_root
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());
    let pipeline = start_pipeline(db_path.clone(), initial_vault_root);

    // `embed_profile` was resolved above, before vault recovery could
    // rewrite an unreadable config.json -- see the comment at the top of
    // this function's config handling.

    tauri::Builder::default()
        .manage(OutboxWorkerState(Mutex::new(None)))
        .manage(CloudBridgeState(Mutex::new(None)))
        .manage(CloudBridgeLifecycle(tokio::sync::Mutex::new(())))
        .setup({
            let db_path = db_path.clone();
            move |app| {
                // Phase 9: run the chunk-hash migration if the gate
                // flagged it. The frontend SplashScreen (Task 9)
                // listens to `migration-progress` /
                // `migration-complete` / `migration-error` events and
                // gates the rest of the UI until the migration
                // finishes; spawn_blocking keeps the runtime
                // responsive while the transaction runs. The DbState
                // wraps Mutex<AppDb> and Connection isn't Clone, so
                // we re-take the lock inside the spawn_blocking
                // closure (Option B from the brief) instead of
                // trying to move the lock across threads.

                // Vault migration: migrate documents/ -> immutable-source-files/
                if vault_migration_needed {
                    if let Some(vault_path) = vault_path_for_migration {
                        let vault_root = PathBuf::from(&vault_path);
                        let config_for_migration = VaultConfig::new(retrieval::resolve_brain_paths().config_path);
                        match crate::vault::config::migrate_vault(&vault_root) {
                            Ok(()) => {
                                if let Err(e) = config_for_migration.set_migrated_to_v2() {
                                    eprintln!("warning: failed to persist migration flag: {e}");
                                }
                                let _ = app.emit(
                                    "vault-migration-success",
                                    serde_json::json!({
                                        "message": "Documents folder renamed to 'immutable-source-files' to match app conventions. Your files are unchanged.",
                                    }),
                                );
                            }
                            Err(crate::vault::config::MigrationError::BothFoldersExist { old, new }) => {
                                // Blocking error: emit blocking dialog event
                                let _ = app.emit(
                                    "vault-migration-blocked",
                                    serde_json::json!({
                                        "message": format!(
                                            "Migration blocked: both '{}' and '{}' exist. Move your files from '{}' into '{}' manually, then restart the app. (Files left in '{}' are not visible to the app.)",
                                            old.display(), new.display(), old.display(), new.display(), old.display()
                                        ),
                                    }),
                                );
                            }
                            Err(e) => {
                                eprintln!("warning: vault migration failed: {e}");
                                let _ = app.emit(
                                    "vault-migration-error",
                                    serde_json::json!({
                                        "message": format!("Migration failed: {e}"),
                                    }),
                                );
                            }
                        }
                    }
                }

                if needs_migration {
                    let app_handle = app.app_handle().clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        let db_state = app_handle.state::<DbState>();
                        let mut guard = match db_state.0.lock() {
                            Ok(g) => g,
                            Err(e) => {
                                let _ = app_handle.emit(
                                    "migration-error",
                                    serde_json::json!({
                                        "message": format!("db lock poisoned: {e}"),
                                    }),
                                );
                                return;
                            }
                        };
                        let emit = |p: crate::db::migration::MigrationProgress| {
                            let _ = app_handle.emit(
                                "migration-progress",
                                serde_json::json!({
                                    "current": p.current,
                                    "total": p.total,
                                    "phase": p.phase,
                                }),
                            );
                        };
                        match crate::db::migration::run_chunk_hash_migration(
                            &mut guard.0,
                            migration_vault_root.as_deref(),
                            emit,
                        ) {
                            Ok(()) => {
                                let _ = app_handle.emit("migration-complete", ());
                            }
                            Err(e) => {
                                let _ = app_handle.emit(
                                    "migration-error",
                                    serde_json::json!({
                                        "message": e.to_string(),
                                    }),
                                );
                            }
                        }
                    });
                }

                if let Some(db_url) = configured_database_url() {
                    let config = OutboxConfig {
                        sqlite_path: db_path.clone(),
                        db_url,
                        ..OutboxConfig::default()
                    };
                    // `None` under Strict (#393 W8.4).
                    let handle = spawn_postgres_worker(config, Some(app.app_handle().clone()));
                    let state = app.state::<OutboxWorkerState>();
                    *state.0.lock().unwrap() = handle;
                }

                let app_handle = app.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    let state = app_handle.state::<CloudBridgeState>();
                    let lifecycle = app_handle.state::<CloudBridgeLifecycle>();
                    start_cloud_bridge_if_configured(
                        &lifecycle,
                        &state,
                        &cloud_bridge::pairing::KeyringPairingTokenStore,
                        &PathBuf::from(get_brain_dir_inner()),
                    )
                    .await;
                });

                let app_handle = app.app_handle().clone();
                std::thread::spawn(move || {
                    let _ = app_handle.emit("embed-init-progress", ());
                    match crate::embedder::get_or_init_local_embedder() {
                        Ok(_) => {
                            let _ = app_handle.emit("embed-init-done", ());
                        }
                        Err(e) => {
                            let _ = app_handle.emit(
                                "embed-init-error",
                                serde_json::json!({ "message": e.to_string() }),
                            );
                        }
                    }

                    let brain_dir_str = get_brain_dir_inner();
                    let brain_path = std::path::Path::new(&brain_dir_str);
                    // Use the unified resolver so we honor `CURATED_BRAIN_DB`
                    // / `CURATED_BRAIN_CONFIG` and stay in sync with every
                    // other config-loading call site.
                    let resolved_paths = crate::retrieval::resolve_brain_paths();
                    let report = crate::config::BrainConfig::load_lenient(
                        &crate::retrieval::BrainPaths {
                            brain_dir: brain_path.to_path_buf(),
                            config_path: resolved_paths.config_path.clone(),
                            db_path: brain_path.join("brain.db"),
                        },
                    );
                    // Task 17: desktop startup surfaces malformed config with a
                    // recoverable banner instead of crash-looping.  The same
                    // load_lenient call drives the in-app banner and a
                    // stderr hint for headless launches; on Err we fall back
                    // to a default config so the session can still run
                    // --doctor (the §7 M2 degrade-visibly-not-crash-loop rule).
                    let (config, malformed_diagnostics): (
                        crate::config::BrainConfig,
                        Vec<String>,
                    ) = match report {
                        Ok(report) => {
                            // Leniency diagnostics are noisy on their own; only
                            // surface those that explicitly mention "malformed"
                            // (matches the wording of `ConfigError::MalformedJson`).
                            let mut diags: Vec<String> = report
                                .diagnostics
                                .iter()
                                .filter(|d| d.contains("malformed"))
                                .cloned()
                                .collect();
                            // Required-block absences are loud per spec §4 — the
                            // banner must fire when `load_lenient` defaulted a
                            // required block (missing key, OR unparseable nested
                            // block whose serde error doesn't contain the literal
                            // "malformed"). Without this trigger a user with e.g.
                            // `{"generation": {"provider": "future_kind"}}` gets a
                            // defaulted Unconfigured LLM and no signal to fix it.
                            if report.generation_missing {
                                diags.push(
                                    "generation block missing or unparseable".to_string(),
                                );
                            }
                            if report.embedding_missing {
                                diags.push(
                                    "embedding block missing or unparseable".to_string(),
                                );
                            }
                            if report.privacy_missing {
                                diags.push("privacy block missing or unparseable".to_string());
                            }
                            (report.config, diags)
                        }
                        Err(e) => (
                            crate::config::BrainConfig::default(),
                            vec![format!("config.json failed to load: {e}")],
                        ),
                    };
                    if !malformed_diagnostics.is_empty() {
                        eprintln!(
                            "warning: config.json is malformed at {}. Run `curated-thoughts --doctor`, then `curated-thoughts --onboard --force` to repair.",
                            resolved_paths.config_path.display()
                        );
                        // Stash the payload so `AppShell` can recover it on
                        // mount via `peek_pending_config_malformed`. Tauri
                        // does not buffer events emitted before the frontend
                        // listener registers, and this background thread can
                        // finish before the React app boots — CodeRabbit #19,
                        // PR #120.
                        let payload = ConfigMalformedPayload {
                            config_path: resolved_paths.config_path.to_string_lossy().to_string(),
                            diagnostics: malformed_diagnostics,
                            remediation: "Run `curated-thoughts --doctor`, then `curated-thoughts --onboard --force` to repair.".to_string(),
                        };
                        *app_handle.state::<PendingConfigMalformed>().0.lock().unwrap() =
                            Some(payload.clone());
                        let _ = app_handle.emit("config-malformed", payload);
                    }

                    match initialize_provider(brain_path, &config.generation, &app_handle) {
                        Ok(provider) => {
                            let state = app_handle.state::<InferenceState>();
                            let mut guard = state.0.lock().unwrap();
                            *guard = provider;
                            let _ = app_handle.emit("provider-ready", ());
                        }
                        Err(e) => {
                            // (T4 Fable r1 M1) A privacy refusal at startup
                            // is the user's intentional policy, not a
                            // provider failure — case 1's eviction of the
                            // SAME state is silent, and nothing in the app
                            // matched the refusal message (frontend has no
                            // consumer), so the emit only flipped health
                            // badges to "error" on an intentional
                            // configuration. Stay silent for the refusal;
                            // genuine build failures still emit.
                            // (T4-fix delta n3) This keys on the EXACT
                            // message — `initialize_provider` must keep
                            // surfacing the refusal without extra
                            // `.context(...)` wrapping, or the suppression
                            // silently stops matching. The unit test on
                            // `is_privacy_refusal` pins the predicate.
                            if !crate::inference::is_privacy_refusal(&e.to_string()) {
                                let _ = app_handle.emit(
                                    "provider-error",
                                    serde_json::json!({ "message": e.to_string() }),
                                );
                            }
                        }
                    }
                });

                // Post-schema-guard null-embedding sweep (spec §3). Errors
                // here are normal offline conditions (provider unreachable,
                // missing config); the sweep itself absorbs provider failures
                // into `SweepReport::failed` and only returns `Err` when the
                // DB is unreachable. Runs on a background thread so up to 8
                // remote-embedding round-trips never freeze the wry/window
                // event loop on first launch. The mutex is locked only for
                // each DB read/write half (per the `run_embedding_sweep`
                // contract) — never across the network call.
                let app_handle = app.app_handle().clone();
                std::thread::spawn(move || {
                    let db_state = app_handle.state::<DbState>();
                    match run_embedding_sweep(&db_state) {
                        Ok(report) if report.privacy_gated => {
                            eprintln!(
                                "startup embedding sweep: gated by strict privacy, {} still null",
                                report.remaining_null
                            );
                        }
                        Ok(report) if report.filled > 0 || report.failed > 0 => {
                            eprintln!(
                                "startup embedding sweep: filled {}, failed {}, {} still null",
                                report.filled, report.failed, report.remaining_null
                            );
                        }
                        Ok(_) => {}
                        Err(e) => eprintln!("startup embedding sweep skipped: {e}"),
                    }
                });

                // Spec §5 (2026-09-25 follow-up branch): one startup log line
                // reporting the report-only unparsable-note scan
                // (`okf::repair_scan::scan_unparsable_notes`, PR #232).
                // Fire-and-forget: the recursive walk runs off the setup path
                // via spawn_blocking and NEVER delays or fails startup — any
                // error is swallowed to a `tracing::warn!`.
                let app_handle = app.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    let vault_root = {
                        let vault_state = app_handle.state::<VaultConfigState>();
                        let Ok(guard) = vault_state.0.lock() else {
                            tracing::warn!(
                                "startup unparsable-notes scan skipped: vault config lock poisoned"
                            );
                            return;
                        };
                        match guard.get_vault_path() {
                            Ok(Some(path)) => std::path::PathBuf::from(path),
                            // Fresh install, vault not configured yet: there
                            // is nothing to scan — not an error.
                            Ok(None) => return,
                            Err(e) => {
                                tracing::warn!("startup unparsable-notes scan skipped: {e}");
                                return;
                            }
                        }
                    };
                    let hits = tokio::task::spawn_blocking(move || {
                        okf::repair_scan::scan_unparsable_notes(&vault_root)
                    })
                    .await
                    .unwrap_or_else(|e| {
                        tracing::warn!("startup unparsable-notes scan join error: {e}");
                        Vec::new()
                    });
                    tracing::info!(
                        "startup scan_unparsable_notes: {} unparsable note(s){}",
                        hits.len(),
                        if hits.is_empty() {
                            String::new()
                        } else {
                            format!(
                                ": {}",
                                hits.iter()
                                    .map(|h| format!("{} ({})", h.path, h.reason))
                                    .collect::<Vec<_>>()
                                    .join("; ")
                            )
                        }
                    );
                });

                Ok(())
            }
        })
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_notification::init())
        // Handle file-drop in Rust so source paths come from OS drop events,
        // not from attacker-controlled webview command arguments.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                let paths = paths.clone();
                let app = window.app_handle().clone();
                // FS copies can be large; keep the wry/window event loop responsive.
                std::thread::spawn(move || {
                    if let Err(e) = copy_os_drop_paths_to_vault(&app, &paths) {
                        eprintln!("[drop-copy] failed: {e}");
                    }
                });
            }
        })
        .manage(DbState(Mutex::new(db)))
        .manage(VaultConfigState(Mutex::new(config)))
        .manage(EmbedProfileState(Mutex::new(embed_profile)))
        .manage(PipelineHolder(Mutex::new(Some(pipeline))))
        .manage(WikiStatusState(Mutex::new(WikiStatusFlags::default())))
        .manage(InferenceState(Mutex::new(GenerationProvider::Unconfigured)))
        .manage(WatcherStarted(Mutex::new(None)))
        .manage(WatcherMonitor(Mutex::new(None)))
        .manage(ReconcileScheduler(Mutex::new(None)))
        .manage(WatchdogSupervisor(Mutex::new(None)))
        .manage(PendingConfigMalformed(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![
            get_vault_path,
            set_vault_path,
            get_workspace_id,
            backup_vault_db,
            switch_vault,
            check_vault_backup,
            reveal_vault,
            start_file_watcher,
            get_indexing_status,
            queue_full_reindex,
            wiki_exec,
            wiki_run,
            wiki_get_all,
            wiki_get_first,
            wiki_clear_tier_typed_data,
            purge_off_manifest_edges_cmd,
            embed_text,
            generate_text,
            update_provider,
            get_provider_config,
            download_sidecar_engine,
            download_model_weights,
            init_fastembed,
            check_ollama,
            list_local_models,
            pull_model,
            start_ollama_server,
            get_recommended_model,
            search_vault,
            get_embedding_privacy_status,
            get_related_chunks,
            list_vault_files,
            read_document,
            proposals_api::get_review_queue,
            proposals_api::approve_wiki_page,
            proposals_api::reject_wiki_page,
            proposals_api::get_proposed_content,
            entities_api::list_entities_cmd,
            entities_api::get_entity_cmd,
            entities_api::create_entity_cmd,
            entities_api::update_entity_summary_cmd,
            entities_api::archive_entity_cmd,
            entities_api::get_entity_connections_cmd,
            entities_api::add_entity_fact_cmd,
            entities_api::update_entity_fact_cmd,
            entities_api::archive_entity_fact_cmd,
            queue_api::queue_list_cmd,
            queue_api::signature_list_cmd,
            queue_api::queue_confirm_cmd,
            queue_api::queue_deny_cmd,
            queue_api::queue_undeny_cmd,
            queue_api::queue_denied_cmd,
            queue_api::queue_capture_cmd,
            queue_api::queue_confirm_or_capture_cmd,
            queue_api::queue_fact_get_cmd,
            queue_api::unverified_prompts_drain_cmd,
            timeline_api::list_events_cmd,
            timeline_api::contradiction_report_cmd,
            timeline_api::contradiction_reverse_cmd,
            timeline_api::contradiction_retire_older_cmd,
            timeline_api::list_tasks_cmd,
            timeline_api::create_task_cmd,
            timeline_api::set_task_status_cmd,
            timeline_api::archive_task_cmd,
            okf_api::okf_export_bundle_cmd,
            okf_api::okf_import_preview_cmd,
            okf_api::okf_import_apply_cmd,
            proposals_api::list_proposals_cmd,
            proposals_api::get_proposal_detail_cmd,
            proposals_api::resolve_proposal_cmd,
            drafts_api::promote_draft_cmd,
            get_folder_rules,
            set_folder_rule,
            delete_folder_rule,
            get_vault_layout,
            save_wiki_page,
            delete_vault_file,
            run_wiki_reconcile,
            run_wiki_prune,
            run_wiki_forget,
            run_wiki_reembed,
            run_wiki_reindex,
            get_chunk_ids_for_wiki_entry,
            get_impact_radius,
            get_structural_neighbors,
            start_outbox_worker,
            stop_outbox_worker,
            outbox_is_configured,
            set_cloud_bridge_pairing_token,
            clear_cloud_bridge_pairing_token,
            get_cloud_bridge_status,
            retry_cloud_bridge_now,
            get_privacy_mode,
            set_privacy_mode,
            acknowledge_migration_disclosure,
            acknowledge_ephemeral_disclosure,
            get_ontology_selection,
            set_ontology_selection,
            list_pending_links,
            approve_link,
            revoke_link,
            get_binary_path,
            get_brain_dir,
            get_brain_dir_info,
            commands::chunks::resolve_chunk_overlay,
            commands::chunks::fetch_chunk_content,
            ingest_document_cmd,
            needs_chunk_hash_migration,
            peek_pending_config_malformed,
            ack_pending_config_malformed,
            vault_write_note,
            scan_unparsable_notes,
            vault_upsert_index_entry,
            record_wiki_diagnostic,
            get_wiki_status,
            inference::classifier::classify,
            inference::classifier::classifier_status,
            inference::classifier::get_classifier_config,
            inference::classifier::set_classifier_config,
        ])
        .run(tauri::generate_context!())
        .expect("error running Tauri application");
}

/// What `start_outbox_worker` did (#393 W8.4): a privacy-gated start is a
/// defined answer, never a silent success.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum StartOutboxWorkerResult {
    Started,
    /// "Outbox gated by privacy mode": Strict is active, nothing was spawned.
    PrivacyGated,
}

/// `AppHandle`-optional core of `start_outbox_worker`.
pub async fn start_outbox_worker_inner(
    state: &OutboxWorkerState,
    config: OutboxConfig,
    app_handle: Option<tauri::AppHandle>,
) -> StartOutboxWorkerResult {
    // Before the same-config shortcut: an idling worker is not "started".
    if outbox::gated_by_strict() {
        return StartOutboxWorkerResult::PrivacyGated;
    }

    // Take the existing handle out of state before any await to avoid
    // holding MutexGuard across await (which violates Send bounds).
    let existing = {
        let mut guard = state.0.lock().unwrap();
        match &*guard {
            Some(handle) if !handle.is_finished() && handle.config == config => {
                return StartOutboxWorkerResult::Started;
            }
            Some(_) => guard.take(),
            None => None,
        }
    };
    if let Some(handle) = existing {
        handle.stop().await;
    }

    let Some(handle) = spawn_postgres_worker(config, app_handle.clone()) else {
        return StartOutboxWorkerResult::PrivacyGated;
    };
    let _ = replace_outbox_worker(state, handle).await;

    // Notify frontend that outbox is now active so it can recreate the wiki
    // with enableOutbox: true for runtime worker starts.
    if let Some(app_handle) = app_handle {
        let _ = app_handle.emit("outbox-worker-started", ());
    }

    StartOutboxWorkerResult::Started
}

#[tauri::command]
async fn start_outbox_worker(
    app_handle: tauri::AppHandle,
    database_url: Option<String>,
    poll_interval_ms: Option<u64>,
    batch_size: Option<usize>,
    on_error: Option<String>,
    state: tauri::State<'_, OutboxWorkerState>,
) -> Result<StartOutboxWorkerResult, String> {
    let db_url = validate_outbox_database_url(database_url)?;

    let sqlite_path = {
        let db_state = app_handle.state::<DbState>();
        let guard = db_state
            .0
            .lock()
            .map_err(|e| format!("db state lock poisoned: {e}"))?;
        guard
            .0
            .path()
            .ok_or_else(|| "database path unavailable".to_string())
            .map(PathBuf::from)?
    };

    let config = OutboxConfig {
        sqlite_path,
        db_url,
        poll_interval_ms: poll_interval_ms.unwrap_or(5000).clamp(100, 60_000),
        batch_size: batch_size.unwrap_or(100).clamp(1, 10_000),
        on_error: match on_error.as_deref() {
            Some("skip") => outbox::ErrorPolicy::Skip,
            Some("halt") | None => outbox::ErrorPolicy::Halt,
            Some(other) => {
                return Err(format!("unsupported on_error value: {}", other));
            }
        },
        ..OutboxConfig::default()
    };

    Ok(start_outbox_worker_inner(&state, config, Some(app_handle)).await)
}

#[tauri::command]
async fn stop_outbox_worker(
    app_handle: tauri::AppHandle,
    state: tauri::State<'_, OutboxWorkerState>,
) -> Result<(), String> {
    let handle = {
        let mut guard = state.0.lock().unwrap();
        guard.take()
    };
    if let Some(handle) = handle {
        handle.stop().await;
        let _ = app_handle.emit("outbox-worker-stopped", ());
    }
    Ok(())
}

/// Whether the frontend should keep queuing outbox rows (#393 W8.4 item 3):
/// `env_configured AND (mode == Strict OR a live handle)`. Under Strict the
/// network worker is gated but writes still queue as pending rows. Outside
/// Strict a finished or missing worker answers false.
pub fn outbox_is_configured_inner(state: &OutboxWorkerState) -> bool {
    // T4/CodeRabbit formula refinement (W8.4 item 3): under Strict the
    // frontend queues while a restart would find the configuration (the
    // env URL). Outside Strict the frontend queues to a LIVE worker —
    // including one started via `start_outbox_worker` with an EXPLICIT
    // database URL while `DATABASE_URL` is unset — and a finished or
    // missing worker answers false (a restart without env would not
    // respawn it).
    let handle_live = state
        .0
        .lock()
        .map(|guard| matches!(&*guard, Some(handle) if !handle.is_finished()))
        .unwrap_or(false);
    if outbox::gated_by_strict() {
        configured_database_url().is_some()
    } else {
        handle_live
    }
}

#[tauri::command]
fn outbox_is_configured(state: tauri::State<'_, OutboxWorkerState>) -> bool {
    outbox_is_configured_inner(&state)
}

#[derive(serde::Serialize)]
pub struct PrivacyStatePayload {
    pub mode: &'static str,
    pub chosen: bool,
    pub needs_migration_disclosure: bool,
    pub ephemeral_disclosure_acknowledged: bool,
}

fn privacy_mode_label(mode: privacy::PrivacyMode) -> &'static str {
    match mode {
        privacy::PrivacyMode::Strict => "strict",
        privacy::PrivacyMode::Ephemeral => "ephemeral",
        privacy::PrivacyMode::Connected => "connected",
    }
}

fn privacy_state_payload(state: privacy::PrivacyState) -> PrivacyStatePayload {
    PrivacyStatePayload {
        mode: privacy_mode_label(state.mode),
        chosen: state.chosen,
        needs_migration_disclosure: state.needs_migration_disclosure,
        ephemeral_disclosure_acknowledged: state.ephemeral_disclosure_acknowledged,
    }
}

fn parse_privacy_mode(mode: &str) -> Result<privacy::PrivacyMode, String> {
    match mode {
        "strict" => Ok(privacy::PrivacyMode::Strict),
        "ephemeral" => Ok(privacy::PrivacyMode::Ephemeral),
        "connected" => Ok(privacy::PrivacyMode::Connected),
        _ => Err(format!("unknown privacy mode: {mode}")),
    }
}

#[tauri::command]
fn get_privacy_mode() -> Result<PrivacyStatePayload, String> {
    let brain_dir = PathBuf::from(get_brain_dir_inner());
    let state = privacy::resolve_privacy_state(
        &brain_dir,
        &cloud_bridge::pairing::KeyringPairingTokenStore,
    )
    .map_err(|e| e.to_string())?;
    Ok(privacy_state_payload(state))
}

#[derive(serde::Serialize)]
pub struct SetPrivacyModeResult {
    pub disconnected_bridge: bool,
    pub state: PrivacyStatePayload,
}

/// All `set_privacy_mode` logic, extracted runtime-generically so a
/// MockRuntime seam test can call it with an injected pairing-token store
/// (the keyring store is GLOBAL — a tmp brain does not isolate it, so tests
/// MUST pass an in-memory fake).
#[allow(clippy::too_many_arguments)]
pub async fn set_privacy_mode_inner<R: tauri::Runtime>(
    mode: String,
    brain_dir: &Path,
    inference: &crate::inference::InferenceState,
    bridge_state: &CloudBridgeState,
    lifecycle: &CloudBridgeLifecycle,
    outbox_state: &OutboxWorkerState,
    token_store: &dyn cloud_bridge::pairing::PairingTokenStore,
    app: &tauri::AppHandle<R>,
) -> Result<SetPrivacyModeResult, String> {
    let mode = parse_privacy_mode(&mode)?;
    let brain_dir = brain_dir.to_path_buf();
    let _guard = lifecycle.0.lock().await;
    let (privacy_state, disconnected_bridge) =
        privacy::set_privacy_mode_config(&brain_dir, mode, token_store)
            .map_err(|e| e.to_string())?;
    // #393 W8.4 live stop-on-flip (fast path; the per-poll check is what
    // reaches other processes). Deliberately NOT `stop_outbox_worker`: no
    // `outbox-worker-stopped`, which would make the frontend stop queuing.
    // Pending rows stay in SQLite untouched.
    if privacy_state.mode == privacy::PrivacyMode::Strict {
        let handle = { outbox_state.0.lock().unwrap().take() };
        if let Some(handle) = handle {
            handle.stop().await;
        }
    }
    // NOTE (#393 spec §11 non-goal): there is deliberately NO live start of
    // the worker on a flip AWAY from Strict — R4 rules only the live stop;
    // the worker starts when the app next starts. Pending rows stay in
    // SQLite untouched and `outbox_is_configured` reads false until then
    // (spec W8.4 item 3's formula: env_configured AND (Strict OR live
    // handle)). The T4 review (2026-12-03) confirmed the §11 reading after
    // an earlier controller fix respawned here; live-start is an owner
    // spec amendment if wanted, not a mid-fold choice.
    // Mode is now persisted to disk — transition the inference provider.
    let outcome =
        crate::inference::apply_privacy_transition(inference, privacy_state.mode, &brain_dir);
    if matches!(outcome, crate::inference::PrivacyTransitionOutcome::Rebuilt) {
        let _ = app.emit("provider-ready", ());
    }
    // EvictedToUnconfigured / RebuildFailed / Untouched: emit NOTHING —
    // the mode UI refreshes via the existing privacy-mode-changed emit below.
    if disconnected_bridge {
        let handle = { bridge_state.0.lock().unwrap().take() };
        if let Some(handle) = handle {
            handle.stop().await;
        }
    } else if privacy::allows_cloud_bridge(privacy_state.mode) {
        start_cloud_bridge_if_configured_unlocked(bridge_state, token_store, &brain_dir).await;
    }
    let payload = privacy_state_payload(privacy_state);
    let _ = app.emit("privacy-mode-changed", &payload);
    Ok(SetPrivacyModeResult {
        disconnected_bridge,
        state: payload,
    })
}

#[tauri::command]
async fn set_privacy_mode(
    mode: String,
    inference: tauri::State<'_, crate::inference::InferenceState>,
    state: tauri::State<'_, CloudBridgeState>,
    lifecycle: tauri::State<'_, CloudBridgeLifecycle>,
    outbox_state: tauri::State<'_, OutboxWorkerState>,
    app: tauri::AppHandle,
) -> Result<SetPrivacyModeResult, String> {
    let brain_dir = PathBuf::from(get_brain_dir_inner());
    set_privacy_mode_inner(
        mode,
        &brain_dir,
        &inference,
        &state,
        &lifecycle,
        &outbox_state,
        &cloud_bridge::pairing::KeyringPairingTokenStore,
        &app,
    )
    .await
}

#[tauri::command]
fn acknowledge_migration_disclosure() -> Result<(), String> {
    let brain_dir = PathBuf::from(get_brain_dir_inner());
    privacy::acknowledge_migration_disclosure(&brain_dir).map_err(|e| e.to_string())
}

#[tauri::command]
fn acknowledge_ephemeral_disclosure(app: tauri::AppHandle) -> Result<(), String> {
    let brain_dir = PathBuf::from(get_brain_dir_inner());
    acknowledge_ephemeral_disclosure_inner(
        &brain_dir,
        &cloud_bridge::pairing::KeyringPairingTokenStore,
        &app,
    )
}

/// #463: all `acknowledge_ephemeral_disclosure` logic, extracted
/// runtime-generically so a MockRuntime seam test can drive it with an
/// injected pairing-token store (the keyring store is GLOBAL — see the
/// `set_privacy_mode_inner` note). After persisting the ack, emits
/// `privacy-mode-changed` with the full resolved payload — mounted
/// `usePrivacyMode` consumers only refresh their
/// `ephemeral_disclosure_acknowledged` copy via mount-fetch or this event,
/// so without the emit an already-mounted consumer (e.g. GenerationPanel)
/// keeps its stale `ack=false` and re-prompts mid-session (fails toward
/// MORE prompting). Mirrors `set_privacy_mode`'s emit; the payload carries
/// every privacy flag, so the event stays correct as further ack flags land.
pub fn acknowledge_ephemeral_disclosure_inner<R: tauri::Runtime>(
    brain_dir: &Path,
    token_store: &dyn cloud_bridge::pairing::PairingTokenStore,
    app: &tauri::AppHandle<R>,
) -> Result<(), String> {
    privacy::acknowledge_ephemeral_disclosure(brain_dir).map_err(|e| e.to_string())?;
    // The ack is ON DISK at this point — the command's contract is
    // fulfilled. resolve_privacy_state can still fail (e.g. a keyring read
    // on the !chosen upgrade path); reporting that as a command error would
    // tell the user the save failed when it landed, and skip the refresh
    // emit — the exact stale-ack bug #463 fixes. Resolve + emit are
    // therefore best-effort: a resolve failure logs and returns Ok.
    let state = match privacy::resolve_privacy_state(brain_dir, token_store) {
        Ok(state) => state,
        Err(e) => {
            eprintln!(
                "[privacy] ack persisted but privacy-state resolve failed; \
                 skipping privacy-mode-changed emit: {e}"
            );
            return Ok(());
        }
    };
    let _ = app.emit("privacy-mode-changed", &privacy_state_payload(state));
    Ok(())
}

#[tauri::command]
fn get_ontology_selection() -> Result<String, String> {
    use crate::ontology_config::OntologySelection;
    let paths = retrieval::resolve_brain_paths();
    let report = config::BrainConfig::load_lenient(&paths).map_err(|e| e.to_string())?;
    // An unparseable `ontology` block (e.g. `{"schema":"unknown"}`) must
    // surface as an error, not fall back to the desktop default — that
    // fallback is reserved for "never chosen" (the field genuinely absent).
    // Masking a parse failure here would silently start the General
    // ontology when config.json actually names something else.
    if report.ontology_unparseable {
        return Err(format!(
            "ontology selection in config.json is invalid: {}",
            report
                .diagnostics
                .iter()
                .find(|d| d.starts_with("ontology block unparseable"))
                .cloned()
                .unwrap_or_else(|| "unparseable ontology block".to_string())
        ));
    }
    let selection = report
        .config
        .ontology
        .schema
        // Never chosen → the Desktop default. The CLI writes its own default
        // during --onboard, so an absent value here means a Desktop-first vault.
        .unwrap_or(OntologySelection::DESKTOP_DEFAULT);
    serde_json::to_value(selection)
        .map_err(|e| e.to_string())?
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "ontology selection did not serialize to a string".to_string())
}

#[tauri::command]
fn set_ontology_selection(selection: String) -> Result<(), String> {
    use crate::ontology_config::OntologySelection;
    let parsed: OntologySelection =
        serde_json::from_value(serde_json::Value::String(selection.clone()))
            .map_err(|_| format!("unknown ontology selection: {selection}"))?;

    let paths = retrieval::resolve_brain_paths();
    let mut cfg = config::BrainConfig::load(&paths).map_err(|e| e.to_string())?;
    // Deliberate schema change (r17-MAJOR-2): goes through `replace_ontology`
    // so an unparseable on-disk ontology block (raw_ontology set, degraded)
    // is cleared and re-written instead of silently discarded by the
    // leave-untouched write guard.
    cfg.replace_ontology(
        crate::ontology_config::OntologyConfigBlock {
            schema: Some(parsed),
        },
        &paths,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(serde::Serialize)]
struct PendingLinkPayload {
    link: String,
    target: String,
}

#[tauri::command]
fn list_pending_links() -> Result<Vec<PendingLinkPayload>, String> {
    let paths = retrieval::resolve_brain_paths();
    // Use the lenient loader so a malformed-but-mine unrelated block
    // (e.g. `generation` missing after an upstream provider rename) does
    // not block the remediation surface. The walker only needs
    // `vault_path` + `trusted_links`, both of which `load_lenient`
    // populates with sensible fallbacks (`*_missing = true` if absent)
    // and returns in the same shape.
    let report = config::BrainConfig::load_lenient(&paths).map_err(|e| e.to_string())?;
    let cfg = report.config;
    let vault_root = cfg
        .vault_path
        .clone()
        .ok_or_else(|| "no vault configured".to_string())?;

    let outcome = walk_vault::walk_vault(
        std::path::Path::new(&vault_root),
        &cfg.trusted_links,
        dirs::home_dir().as_deref(),
    );
    Ok(outcome
        .pending
        .into_iter()
        .map(|p| PendingLinkPayload {
            link: p.link,
            target: p.target,
        })
        .collect())
}

#[tauri::command]
fn approve_link(link: String) -> Result<(), String> {
    use crate::trusted_links::{approve_into, LinkVerdict};

    let paths = retrieval::resolve_brain_paths();
    let mut cfg = config::BrainConfig::load(&paths).map_err(|e| e.to_string())?;
    let vault_root = std::path::PathBuf::from(
        cfg.vault_path
            .clone()
            .ok_or_else(|| "no vault configured".to_string())?,
    );
    // Canonicalize the vault root so `classify_link` compares both sides on
    // matching prefixes. Without this, a vault reached through a symlink
    // would let a link to its physical parent pass as Pending instead of
    // being refused as a vault ancestor.
    let vault_root = std::fs::canonicalize(&vault_root).unwrap_or(vault_root);

    let verdict = approve_into(
        &mut cfg.trusted_links,
        &link,
        &vault_root,
        dirs::home_dir().as_deref(),
    )?;
    match verdict {
        // In-vault (Trusted) and newly-approved (Pending) both produce a
        // possibly-changed ledger, so persist either way. The helper
        // already skipped the push for Trusted (spec D3a — vault
        // containment is the trust boundary), so this write may be a
        // no-op for the in-vault case.
        LinkVerdict::Denied(reason) => Err(format!("refused: {}", reason.message())),
        LinkVerdict::Trusted | LinkVerdict::Pending => cfg.write(&paths).map_err(|e| e.to_string()),
    }
}

#[tauri::command]
fn revoke_link(link: String) -> Result<(), String> {
    let paths = retrieval::resolve_brain_paths();
    let mut cfg = config::BrainConfig::load(&paths).map_err(|e| e.to_string())?;
    cfg.trusted_links.retain(|e| e.link != link);
    cfg.write(&paths).map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_cloud_bridge_pairing_token(
    token: String,
    state: tauri::State<'_, CloudBridgeState>,
    lifecycle: tauri::State<'_, CloudBridgeLifecycle>,
) -> Result<(), String> {
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err("pairing token cannot be empty".to_string());
    }
    let brain_dir = PathBuf::from(get_brain_dir_inner());
    let privacy_state = privacy::resolve_privacy_state(
        &brain_dir,
        &cloud_bridge::pairing::KeyringPairingTokenStore,
    )
    .map_err(|e| e.to_string())?;
    if !privacy::allows_cloud_bridge(privacy_state.mode) {
        return Err("Cloud Bridge is only available in Connected agent privacy mode".to_string());
    }
    let _guard = lifecycle.0.lock().await;
    cloud_bridge::pairing::KeyringPairingTokenStore
        .set(&token)
        .map_err(|e| e.to_string())?;
    start_cloud_bridge_if_configured_unlocked(
        &state,
        &cloud_bridge::pairing::KeyringPairingTokenStore,
        &brain_dir,
    )
    .await;
    Ok(())
}

#[tauri::command]
async fn clear_cloud_bridge_pairing_token(
    state: tauri::State<'_, CloudBridgeState>,
    lifecycle: tauri::State<'_, CloudBridgeLifecycle>,
) -> Result<(), String> {
    let _guard = lifecycle.0.lock().await;
    cloud_bridge::pairing::KeyringPairingTokenStore
        .delete()
        .map_err(|e| e.to_string())?;
    let handle = { state.0.lock().unwrap().take() };
    if let Some(handle) = handle {
        handle.stop().await;
    }
    Ok(())
}

#[derive(serde::Serialize)]
struct CloudBridgeStatusPayload {
    configured: bool,
    connection_status: &'static str,
}

#[tauri::command]
fn retry_cloud_bridge_now(state: tauri::State<'_, CloudBridgeState>) -> Result<(), String> {
    let guard = state.0.lock().unwrap();
    let Some(handle) = guard.as_ref() else {
        return Err("cloud bridge is not running".to_string());
    };
    handle.retry_now();
    Ok(())
}

#[tauri::command]
fn get_cloud_bridge_status(state: tauri::State<'_, CloudBridgeState>) -> CloudBridgeStatusPayload {
    let guard = state.0.lock().unwrap();
    match guard.as_ref() {
        Some(handle) => CloudBridgeStatusPayload {
            configured: true,
            connection_status: match handle.status() {
                cloud_bridge::ConnectionStatus::Disconnected => "disconnected",
                cloud_bridge::ConnectionStatus::Connecting => "connecting",
                cloud_bridge::ConnectionStatus::Authenticating => "authenticating",
                cloud_bridge::ConnectionStatus::Connected => "connected",
                cloud_bridge::ConnectionStatus::Reconnecting => "reconnecting",
                cloud_bridge::ConnectionStatus::AuthRejected => "auth_rejected",
            },
        },
        None => CloudBridgeStatusPayload {
            configured: cloud_bridge_is_pairing_configured(),
            connection_status: "disconnected",
        },
    }
}

#[cfg(test)]
mod normalize_path_tests {
    use super::normalize_path_argument_to_vault_relative;
    use std::fs;
    use std::path::Path;

    #[test]
    fn absolute_path_inside_vault_nonexistent_target_normalizes_without_canonicalize() {
        let tmp = tempfile::TempDir::new().unwrap();
        let vault = tmp.path();
        fs::create_dir_all(vault.join("documents")).unwrap();
        let canon = vault.canonicalize().unwrap();
        let missing = canon.join("documents").join("not_created_yet.md");
        let rel =
            normalize_path_argument_to_vault_relative(&missing.to_string_lossy(), vault).unwrap();
        assert_eq!(rel, "documents/not_created_yet.md");
    }

    /// When the configured vault path and an absolute argument use different spellings for the
    /// same directory (symlink), normalization must still produce a vault-relative path.
    #[test]
    #[cfg(unix)]
    fn absolute_path_normalizes_when_vault_is_symlink_alias() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::TempDir::new().unwrap();
        let real_vault = tmp.path().join("real_vault");
        fs::create_dir_all(real_vault.join("documents")).unwrap();
        let link = tmp.path().join("link_vault");
        symlink(&real_vault, &link).unwrap();

        let file = real_vault.join("documents").join("note.md");
        fs::write(&file, b"x").unwrap();

        let abs_via_real = file.canonicalize().unwrap();
        let rel = normalize_path_argument_to_vault_relative(
            &abs_via_real.to_string_lossy(),
            Path::new(&link),
        )
        .unwrap();
        assert_eq!(rel, "documents/note.md");
    }
}

#[cfg(test)]
mod reconcile_invalid_sources_tests {
    use super::{reconcile_invalid_sources, DbState, VaultConfigState};
    use crate::db::AppDb;
    use crate::vault::VaultConfig;
    use rusqlite::params;
    use std::sync::Mutex;
    use tempfile::TempDir;

    #[test]
    fn missing_vault_sources_are_marked_deleted() {
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        // Redirect the brain dir: this test resolved the LIVE ~/.brain
        // without a guard (issue #178).
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                // Explicitly clear CONFIG: an inherited value would override the
                // redirected brain dir and make the test non-hermetic (#178).
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let tmp = TempDir::new().unwrap();
                let vault_root = tmp.path().join("vault");
                std::fs::create_dir_all(vault_root.join("documents")).unwrap();

                let config = VaultConfig::new(tmp.path().join("config.json"));
                config.set_vault_path(vault_root.to_str().unwrap()).unwrap();

                let db_path = tmp.path().join("brain.db");
                let db = AppDb::open_with_config(&db_path, tmp.path().join("config.json")).unwrap();
                let db_state = DbState(Mutex::new(db));
                let vault_state = VaultConfigState(Mutex::new(config));

                {
                    let guard = db_state.0.lock().unwrap();
                    let conn = &guard.0;
                    conn.execute(
                        "INSERT INTO llm_wiki_entries (
                        id, entity_id, title, body, tags, confidence, source_type,
                        source_ref, created_at, updated_at, deleted_at
                     ) VALUES (?1, ?2, ?3, ?4, '[]', 'inferred', 'librarian_inferred',
                               ?5, 1, 1, NULL)",
                        params![
                            "entry-missing",
                            "tier_fact",
                            "Missing",
                            "body",
                            "documents/missing.md"
                        ],
                    )
                    .unwrap();

                    // Task 10: a grounded companion keeps the batch PARTIAL —
                    // a lone ungrounded row would be the ENTIRE selection
                    // (L=1) and the rev-34 breaker refuses it before the
                    // soft-delete assertion could ever be exercised.
                    conn.execute(
                        "INSERT INTO documents (path, hash, tier, status)
                         VALUES ('documents/alive.md', 'h', 'user_doc', 'indexed')",
                        [],
                    )
                    .unwrap();
                    conn.execute(
                        "INSERT INTO llm_wiki_entries (
                        id, entity_id, title, body, tags, confidence, source_type,
                        source_ref, created_at, updated_at, deleted_at
                     ) VALUES ('alive-companion', 'tier_fact', 'Title alive-companion',
                               'body', '[]', 'inferred', 'librarian_inferred',
                               'documents/alive.md', 1, 1, NULL)",
                        [],
                    )
                    .unwrap();

                    let before: Option<i64> = conn
                        .query_row(
                            "SELECT deleted_at FROM llm_wiki_entries WHERE rowid = 1",
                            [],
                            |r| r.get(0),
                        )
                        .unwrap();
                    assert!(before.is_none());
                }

                reconcile_invalid_sources(&db_state, &vault_state).unwrap();

                let after: Option<i64> = db_state
                    .0
                    .lock()
                    .unwrap()
                    .0
                    .query_row(
                        "SELECT deleted_at FROM llm_wiki_entries WHERE rowid = 1",
                        [],
                        |r| r.get(0),
                    )
                    .unwrap();
                assert!(after.is_some());
            },
        );
    }
}

#[cfg(test)]
mod drop_destination_tests {
    use super::drop_destination_filename;
    use super::unique_drop_destination;
    use std::fs;

    #[test]
    fn drop_destination_filename_zero_is_unchanged() {
        assert_eq!(drop_destination_filename("note.md", 0), "note.md");
    }

    #[test]
    fn drop_destination_filename_inserts_counter_before_extension() {
        assert_eq!(drop_destination_filename("note.md", 1), "note (1).md");
        assert_eq!(drop_destination_filename("note.md", 2), "note (2).md");
    }

    #[test]
    fn unique_drop_uses_original_when_unused() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join(crate::vault::safe_path::IMMUTABLE_DIR)).unwrap();
        let p = unique_drop_destination(root, "fresh.txt").unwrap();
        assert_eq!(p.file_name().and_then(|n| n.to_str()), Some("fresh.txt"));
    }

    #[test]
    fn unique_drop_avoids_overwriting_existing_basename() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join(crate::vault::safe_path::IMMUTABLE_DIR)).unwrap();
        fs::write(
            root.join(crate::vault::safe_path::IMMUTABLE_DIR)
                .join("dup.md"),
            b"x",
        )
        .unwrap();
        let p = unique_drop_destination(root, "dup.md").unwrap();
        assert_eq!(p.file_name().and_then(|n| n.to_str()), Some("dup (1).md"));
    }

    #[test]
    fn unique_drop_skips_directory_with_same_basename() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join(crate::vault::safe_path::IMMUTABLE_DIR)).unwrap();
        fs::create_dir_all(
            root.join(crate::vault::safe_path::IMMUTABLE_DIR)
                .join("dup.md"),
        )
        .unwrap();
        let p = unique_drop_destination(root, "dup.md").unwrap();
        assert_eq!(p.file_name().and_then(|n| n.to_str()), Some("dup (1).md"));
    }
}

#[cfg(all(test, feature = "test-utils"))]
mod outbox_runtime_tests {
    use super::{replace_outbox_worker, validate_outbox_database_url, OutboxWorkerState};
    use crate::outbox::postgres::dummy_outbox_handle;
    use std::sync::Mutex;

    #[tokio::test]
    async fn validate_outbox_database_url_rejects_empty_string() {
        let err = validate_outbox_database_url(Some("  ".to_string())).unwrap_err();
        assert_eq!(err, "database_url cannot be empty");
    }

    #[tokio::test]
    async fn replace_outbox_worker_stops_existing_handle_before_inserting_new_one() {
        let state = OutboxWorkerState(Mutex::new(Some(dummy_outbox_handle())));
        let replaced = replace_outbox_worker(&state, dummy_outbox_handle()).await;

        assert!(replaced);
        assert!(state.0.lock().unwrap().is_some());
    }
}

#[cfg(test)]
mod workspace_id_tests {
    use super::get_workspace_id;

    #[test]
    fn has_tier_working_prefix() {
        let id = get_workspace_id("/Users/foo/Vault".to_string());
        assert!(id.starts_with("tier_working::"), "got: {id}");
    }

    #[test]
    fn hash_segment_is_16_lowercase_hex_chars() {
        let id = get_workspace_id("/Users/foo/Vault".to_string());
        let hash = id.strip_prefix("tier_working::").unwrap();
        assert_eq!(
            hash.len(),
            16,
            "hash segment should be 16 chars, got: {hash}"
        );
        assert!(
            hash.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
            "hash should be lowercase hex, got: {hash}"
        );
    }

    #[test]
    fn is_deterministic() {
        assert_eq!(
            get_workspace_id("/Users/foo/Vault".to_string()),
            get_workspace_id("/Users/foo/Vault".to_string())
        );
    }

    #[test]
    fn normalizes_trailing_slashes_and_windows_paths() {
        assert_eq!(
            get_workspace_id("/Users/foo/Vault".to_string()),
            get_workspace_id("/Users/foo/Vault/".to_string())
        );
        assert_eq!(
            get_workspace_id("C:\\Users\\foo\\Vault".to_string()),
            get_workspace_id("C:/Users/foo/Vault".to_string())
        );
    }

    #[test]
    fn different_vaults_produce_different_ids() {
        assert_ne!(
            get_workspace_id("/Users/foo/VaultA".to_string()),
            get_workspace_id("/Users/foo/VaultB".to_string())
        );
    }
}

#[cfg(test)]
mod maintenance_command_tests {
    use super::{
        prune_old_librarian_inferred, reconcile_invalid_sources, reconcile_lost_librarian_inferred,
        run_embedding_sweep, run_wiki_prune_steps, trim_pending_overflow,
        trim_vector_removal_backlog, BacklogOutcome, DbState, VaultConfigState,
        MAX_PENDING_LEDGER_ROWS, TRIM_CHUNK_ROWS, WARN_PENDING_LEDGER_ROWS,
    };
    use crate::db::connection::open_in_memory;
    use rusqlite::{params, Connection, OptionalExtension};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use tempfile::TempDir;

    fn insert_wiki_entry(
        conn: &Connection,
        id: &str,
        source_type: &str,
        source_ref: &str,
        deleted_at: Option<i64>,
    ) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type, source_ref,
                created_at, updated_at, deleted_at
             ) VALUES (?1, 'tier_fact', ?2, 'body', '[]', 'inferred', ?3, ?4, 1, 1, ?5)",
            params![
                id,
                format!("Title {id}"),
                source_type,
                source_ref,
                deleted_at
            ],
        )
        .unwrap();
    }

    /// Like `insert_wiki_entry`, but names the unit explicitly: `deleted_at` is
    /// MILLISECONDS, matching every production writer (`ms_now()`).
    fn insert_wiki_entry_ms(
        conn: &Connection,
        id: &str,
        source_type: &str,
        source_ref: &str,
        deleted_at_ms: Option<i64>,
    ) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embedding
             ) VALUES (?1, 'ent-1', 'T', 'B', '[]', 'inferred', ?2,
                       NULL, ?3, 100, 100, NULL, 0, ?4, NULL, NULL)",
            params![id, source_type, source_ref, deleted_at_ms],
        )
        .unwrap();
    }

    #[test]
    fn prune_deletes_old_rows_when_deleted_at_is_milliseconds() {
        let conn = open_in_memory().unwrap();
        let now_ms: i64 = 1_756_000_000_000; // a plausible 2026 millisecond stamp
        let eight_days_ms = 8 * 86_400 * 1000;
        let one_day_ms = 86_400 * 1000;

        // Production writers store `deleted_at` in MILLISECONDS (ms_now()).
        insert_wiki_entry_ms(
            &conn,
            "old-inferred",
            "librarian_inferred",
            "documents/old.md",
            Some(now_ms - eight_days_ms),
        );
        insert_wiki_entry_ms(
            &conn,
            "fresh-inferred",
            "librarian_inferred",
            "documents/fresh.md",
            Some(now_ms - one_day_ms),
        );
        insert_wiki_entry_ms(
            &conn,
            "old-immutable",
            "immutable_document",
            "documents/immutable.md",
            Some(now_ms - eight_days_ms),
        );

        let deleted = prune_old_librarian_inferred(&conn, now_ms).unwrap();

        assert_eq!(
            deleted, 1,
            "only the old librarian_inferred row should be deleted"
        );
        let remaining: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(remaining, 2);
        let old_gone: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE id = 'old-inferred'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(old_gone, 0);
    }

    #[test]
    fn prune_old_librarian_inferred_leaves_no_orphaned_evidence() {
        let conn = open_in_memory().unwrap();
        // brain.db has connections whose `PRAGMA foreign_keys` state we do not
        // control (spec §2.1); replicate the OFF case so the test cannot pass
        // via FK CASCADE.
        conn.execute("PRAGMA foreign_keys=OFF", []).unwrap();
        let now_ms = 1_000_000_000_000i64;
        let old = now_ms - 8 * 24 * 60 * 60 * 1000;
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence,
                 source_type, source_ref, created_at, updated_at, access_count, deleted_at)
             VALUES ('fact_p','ent','t','b','[]','inferred','librarian_inferred',?1,1,1,0,?2)",
            rusqlite::params![crate::db::commit::librarian_source_ref_token("fact_p"), old],
        )
        .unwrap();
        crate::db::commit::insert_librarian_evidence(
            &conn,
            "fact_p",
            "prop_p",
            r#"{"evidence":[],"proposal_id":"prop_p"}"#,
            false,
            1,
        )
        .unwrap();

        let deleted = prune_old_librarian_inferred(&conn, now_ms).unwrap();
        assert_eq!(deleted, 1);

        let orphaned: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM librarian_evidence WHERE entry_id='fact_p'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(orphaned, 0, "evidence row must be deleted with its entry");
    }

    // ===== Prune-time vector-removal ledger valve (engine 9.19.0 port) =====
    //
    // Tests assert `BacklogOutcome` values directly — never logs. The RED
    // pin for this battery: the cap boundary is the newest pending row just
    // past the cap (ORDER BY seq DESC OFFSET cap), the chunk boundary is
    // the oldest-side chunk row (ORDER BY seq ASC OFFSET chunk-1), so the
    // OLDEST pending rows go first and the newest MAX_PENDING_LEDGER_ROWS
    // survive (spec plan rev 2, r1 M1-M3 + owner cleanup 2a).

    /// Bulk-insert `n` pending ledger rows (`confirmed_at IS NULL`) with
    /// monotonically increasing `enqueued_at` (= insertion order) so the
    /// oldest-first assertions are exact. `prefix` keeps `fact_id` UNIQUE
    /// across helper calls in one connection.
    fn insert_pending_ledger_rows_prefix(conn: &Connection, prefix: &str, n: usize) {
        let tx = conn.unchecked_transaction().unwrap();
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO llm_wiki_vector_removals (entity_id, fact_id, enqueued_at)
                     VALUES ('ent-1', ?1, ?2)",
                )
                .unwrap();
            for i in 0..n {
                stmt.execute(params![format!("{prefix}-fact-{i}"), i as i64])
                    .unwrap();
            }
        }
        tx.commit().unwrap();
    }

    fn pending_count(conn: &Connection) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM llm_wiki_vector_removals WHERE confirmed_at IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn total_count(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM llm_wiki_vector_removals", [], |r| {
            r.get(0)
        })
        .unwrap()
    }

    fn min_pending_seq(conn: &Connection) -> i64 {
        conn.query_row(
            "SELECT MIN(seq) FROM llm_wiki_vector_removals WHERE confirmed_at IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn set_external_index_marker(conn: &Connection, value: &str) {
        conn.execute(
            "INSERT OR REPLACE INTO llm_wiki_meta (key, value)
             VALUES ('external_index_in_use', ?1)",
            params![value],
        )
        .unwrap();
    }

    #[test]
    fn valve_noop_when_ledger_table_absent() {
        // Raw in-memory connection: no CT schema at all, so the
        // `ledgerPresent()` probe finds nothing. Must be `Noop`, never an
        // error — a pre-ledger store must not log trim failures.
        let conn = Connection::open_in_memory().unwrap();
        assert_eq!(
            trim_vector_removal_backlog(&conn).unwrap(),
            BacklogOutcome::Noop
        );
    }

    #[test]
    fn valve_noop_on_empty_ledger() {
        let conn = open_in_memory().unwrap();
        assert_eq!(
            trim_vector_removal_backlog(&conn).unwrap(),
            BacklogOutcome::Noop
        );
        assert_eq!(total_count(&conn), 0);
    }

    #[test]
    fn valve_noop_under_cap() {
        let conn = open_in_memory().unwrap();
        // 6 000 pending: past the 5 000 chunk boundary, under the 10 000
        // cap. The engine's `if (!capRow) return 0` means NO trim — the
        // chunk probe alone must never delete (r1 M2).
        insert_pending_ledger_rows_prefix(&conn, "undercap", 6_000);
        assert_eq!(
            trim_vector_removal_backlog(&conn).unwrap(),
            BacklogOutcome::Noop
        );
        assert_eq!(pending_count(&conn), 6_000, "nothing deleted under the cap");
    }

    #[test]
    fn valve_trims_overflow_at_cap() {
        let conn = open_in_memory().unwrap();
        // 10 500 pending → exactly the 500 OLDEST go (cap boundary DESC
        // OFFSET 10 000 = seq 500 beats chunk boundary ASC OFFSET 4 999 =
        // seq 5 000; cutoff = MIN = 500). The newest 10 000 survive.
        insert_pending_ledger_rows_prefix(&conn, "cap", 10_500);
        assert_eq!(
            trim_vector_removal_backlog(&conn).unwrap(),
            BacklogOutcome::Trimmed(500)
        );
        assert_eq!(pending_count(&conn), 10_000);
        assert_eq!(
            min_pending_seq(&conn),
            501,
            "the 500 oldest pending rows (seq 1..=500) are gone"
        );
        // The second call is a Noop: exactly 10 000 remain, none past the cap.
        assert_eq!(
            trim_vector_removal_backlog(&conn).unwrap(),
            BacklogOutcome::Noop
        );
        assert_eq!(pending_count(&conn), MAX_PENDING_LEDGER_ROWS);
    }

    #[test]
    fn valve_trims_chunk_when_far_above_cap() {
        let conn = open_in_memory().unwrap();
        // 16 000 pending → call 1 trims one chunk of the 5 000 oldest
        // (cutoff = chunk boundary seq 5 000), call 2 trims the next 1 000
        // (cutoff = cap boundary seq 6 000), call 3 is a Noop at the cap.
        insert_pending_ledger_rows_prefix(&conn, "chunk", 16_000);
        assert_eq!(
            trim_vector_removal_backlog(&conn).unwrap(),
            BacklogOutcome::Trimmed(TRIM_CHUNK_ROWS as usize)
        );
        assert_eq!(min_pending_seq(&conn), 5_001);
        assert_eq!(
            trim_vector_removal_backlog(&conn).unwrap(),
            BacklogOutcome::Trimmed(1_000)
        );
        assert_eq!(min_pending_seq(&conn), 6_001);
        assert_eq!(pending_count(&conn), MAX_PENDING_LEDGER_ROWS);
        assert_eq!(
            trim_vector_removal_backlog(&conn).unwrap(),
            BacklogOutcome::Noop
        );
        assert_eq!(pending_count(&conn), MAX_PENDING_LEDGER_ROWS);
    }

    #[test]
    fn valve_deletes_nothing_while_external_index_in_use() {
        let conn = open_in_memory().unwrap();
        set_external_index_marker(&conn, "1");
        // Above both the warn threshold and the cap: the host owns the owed
        // deletions, so the valve warns and deletes NOTHING. The DELETE's
        // in-transaction NOT EXISTS guard has its own direct pin below
        // (`trim_overflow_inner_marker_one_deletes_nothing`, C2-m1 6b) —
        // through the valve, this branch can never reach the DELETE.
        insert_pending_ledger_rows_prefix(&conn, "extuse", 10_501);
        assert_eq!(
            trim_vector_removal_backlog(&conn).unwrap(),
            BacklogOutcome::WarnBacklog {
                count: 10_501,
                oldest_enqueued_at: Some(0),
                max_attempts: 0,
            }
        );
        assert_eq!(total_count(&conn), 10_501, "nothing deleted while in use");
    }

    #[test]
    fn trim_overflow_inner_marker_one_deletes_nothing() {
        // C2-m1 6b — the DIRECT pin on the DELETE's in-transaction
        // `NOT EXISTS` guard: with the marker set to exactly '1', calling
        // the extracted engine `trimPendingOverflow` port above the cap
        // must delete 0 rows. Dropping the NOT EXISTS clause from the
        // DELETE turns this test red; no branch-level test can.
        let conn = open_in_memory().unwrap();
        set_external_index_marker(&conn, "1");
        insert_pending_ledger_rows_prefix(&conn, "innerpin", 10_501);
        let tx = conn.unchecked_transaction().unwrap();
        let deleted = trim_pending_overflow(&tx, MAX_PENDING_LEDGER_ROWS, TRIM_CHUNK_ROWS).unwrap();
        tx.commit().unwrap();
        assert_eq!(deleted, 0, "NOT EXISTS guard must block every deletion");
        assert_eq!(total_count(&conn), 10_501, "table unchanged");
    }

    #[test]
    fn valve_quiet_below_warn_threshold() {
        let conn = open_in_memory().unwrap();
        set_external_index_marker(&conn, "1");
        // Boundary pin (C2-n1): quiet AT 500 (the warning is strictly
        // `>`), firing AT 501.
        insert_pending_ledger_rows_prefix(&conn, "quiet", WARN_PENDING_LEDGER_ROWS as usize);
        assert_eq!(
            trim_vector_removal_backlog(&conn).unwrap(),
            BacklogOutcome::Noop
        );
        assert_eq!(pending_count(&conn), 500);
        // One more row crosses the threshold in the same fixture (different
        // prefix: fact_id is UNIQUE).
        insert_pending_ledger_rows_prefix(&conn, "quietx", 1);
        match trim_vector_removal_backlog(&conn).unwrap() {
            BacklogOutcome::WarnBacklog { count, .. } => {
                assert_eq!(count, 501);
            }
            other => panic!("expected WarnBacklog at 501 pending, got {other:?}"),
        }
        assert_eq!(pending_count(&conn), 501, "warning deletes nothing");
    }

    #[test]
    fn valve_marker_zero_or_absent_trims() {
        // Only the EXACT marker value '1' blocks the trim (r1 m3).
        let zero_conn = open_in_memory().unwrap();
        set_external_index_marker(&zero_conn, "0");
        insert_pending_ledger_rows_prefix(&zero_conn, "zero", 10_500);
        assert_eq!(
            trim_vector_removal_backlog(&zero_conn).unwrap(),
            BacklogOutcome::Trimmed(500)
        );

        // Key entirely absent: same trim semantics (test 4's case, pinned
        // here explicitly next to the '0' case).
        let absent_conn = open_in_memory().unwrap();
        insert_pending_ledger_rows_prefix(&absent_conn, "absent", 10_500);
        assert_eq!(
            trim_vector_removal_backlog(&absent_conn).unwrap(),
            BacklogOutcome::Trimmed(500)
        );
    }

    #[test]
    fn valve_trims_only_pending() {
        let conn = open_in_memory().unwrap();
        insert_pending_ledger_rows_prefix(&conn, "mix", 10_500);
        // Confirm the 200 lowest-seq rows; they must SURVIVE the trim even
        // though their seq is below the cutoff — only pending rows go.
        conn.execute(
            "UPDATE llm_wiki_vector_removals SET confirmed_at = 1 WHERE seq <= 200",
            [],
        )
        .unwrap();
        assert_eq!(
            // Pending = seq 201..10500 (10 300 rows). Cap boundary
            // (DESC OFFSET 10 000) = seq 500; chunk boundary (ASC OFFSET
            // 4 999) = seq 5 200; cutoff = MIN = 500 → the 300 pending
            // rows at seq 201..=500 go, the 200 confirmed rows at seq
            // 1..=200 survive.
            trim_vector_removal_backlog(&conn).unwrap(),
            BacklogOutcome::Trimmed(300)
        );
        let confirmed: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_vector_removals WHERE confirmed_at IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(confirmed, 200, "confirmed rows survive the trim");
        assert_eq!(pending_count(&conn), 10_000);
    }

    #[test]
    fn prune_succeeds_when_trim_errors() {
        // Owner review 2026-11-29: the failure contract as a REAL unit
        // test. An injected trim error must be contained (logged, never
        // rethrown) while the librarian prune still runs and the call
        // still succeeds.
        let conn = open_in_memory().unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let old = (now - Duration::from_secs(7 * 86400 + 60)).as_millis() as i64;
        insert_wiki_entry_ms(
            &conn,
            "trim-err-old",
            "librarian_inferred",
            "documents/trim-err.md",
            Some(old),
        );

        let injected = |_: &Connection| -> Result<BacklogOutcome, String> {
            Err("injected trim failure".to_string())
        };
        let result = run_wiki_prune_steps(&conn, injected);
        assert!(
            result.is_ok(),
            "a trim failure must NEVER fail the prune: {result:?}"
        );

        // The librarian prune still executed despite the trim error.
        let remaining: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE id = 'trim-err-old'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(remaining, 0, "the librarian prune still executed");
    }

    #[test]
    fn valve_quiet_noop_when_in_use_with_zero_pending() {
        // CodeRabbit PR #411 review (Minor, functional correctness): with
        // the marker at exactly '1' and NO pending rows, MAX(attempts)
        // aggregates to NULL — the warn branch must still return the quiet
        // Noop, never a trim failure. Two cases: an empty ledger and a
        // confirmed-only ledger.
        let empty_conn = open_in_memory().unwrap();
        set_external_index_marker(&empty_conn, "1");
        assert_eq!(
            trim_vector_removal_backlog(&empty_conn).unwrap(),
            BacklogOutcome::Noop
        );
        assert_eq!(total_count(&empty_conn), 0);

        let confirmed_conn = open_in_memory().unwrap();
        set_external_index_marker(&confirmed_conn, "1");
        insert_pending_ledger_rows_prefix(&confirmed_conn, "confonly", 300);
        confirmed_conn
            .execute(
                "UPDATE llm_wiki_vector_removals
                     SET confirmed_at = 1 WHERE fact_id LIKE 'confonly-%'",
                [],
            )
            .unwrap();
        assert_eq!(
            trim_vector_removal_backlog(&confirmed_conn).unwrap(),
            BacklogOutcome::Noop
        );
        assert_eq!(
            pending_count(&confirmed_conn),
            0,
            "confirmed-only ledger stays untouched"
        );
        assert_eq!(total_count(&confirmed_conn), 300);
    }

    #[test]
    fn prune_only_removes_old_librarian_inferred_rows() {
        let conn = open_in_memory().unwrap();

        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let old = now - Duration::from_secs(7 * 86400 + 1);
        let fresh = now - Duration::from_secs(7 * 86400 - 1);

        insert_wiki_entry_ms(
            &conn,
            "old-inferred",
            "librarian_inferred",
            "documents/old.md",
            Some(old.as_millis() as i64),
        );
        insert_wiki_entry_ms(
            &conn,
            "fresh-inferred",
            "librarian_inferred",
            "documents/fresh.md",
            Some(fresh.as_millis() as i64),
        );
        insert_wiki_entry_ms(
            &conn,
            "old-immutable",
            "immutable_document",
            "documents/immutable.md",
            Some(old.as_millis() as i64),
        );

        let deleted = prune_old_librarian_inferred(&conn, now.as_millis() as i64).unwrap();
        assert_eq!(
            deleted, 1,
            "only the old librarian_inferred row should be deleted"
        );

        let remaining: i64 = conn
            .query_row("SELECT COUNT(*) FROM llm_wiki_entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(remaining, 2, "immutable or fresh rows must remain");

        let types: Vec<String> = conn
            .prepare("SELECT source_type FROM llm_wiki_entries ORDER BY source_type")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(
            types,
            vec![
                "immutable_document".to_string(),
                "librarian_inferred".to_string()
            ]
        );
    }

    // ── Spec section 6: reconcile_unit_contracts (E1-E5) ──────────────────────────
    // The original `reconcile_soft_deletes_missing_librarian_inferred_entries_only`
    // test (Bug A pre-fix) is replaced here. Its three-row setup (existing,
    // missing, immutable) is preserved across E1 + E2 + E3, with the new
    // contract: every assertion must reflect the JSON `source_ref` shape and
    // the `librarian_inferred` filter, not the legacy path check.

    /// E1 — JSON source_ref with at least one live chunk → preserved (no
    /// soft-delete). Refactor of the existing test's "existing inferred
    /// row stays alive" assertion under the new JSON contract.
    #[test]
    fn e1_reconcile_lost_librarian_inferred_preserves_json_source_refs_with_alive_chunk() {
        let conn = open_in_memory().unwrap();

        // Seed a document + chunk so `source_ref_is_still_grounded` finds
        // at least one live chunk_id.
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('documents/notes.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        let doc_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line,
                                 symbol_name, strategy, content_hash)
             VALUES (?1, 'chunk text', 0, 1, 3, NULL, 'prose', 'h_alive')",
            [doc_id],
        )
        .unwrap();
        let chunk_id = conn.last_insert_rowid();

        let live_json = format!(
            r#"{{"proposal_id":"prop_alive","evidence":[{{"chunk_id"{chunk_id},"content_hash":"h_alive","quote":"q","start_line":1,"end_line":3,"source_kind":"prose"}}]}}"#,
            chunk_id = chunk_id,
        );
        insert_wiki_entry(&conn, "json-live", "librarian_inferred", &live_json, None);

        let tmp = tempfile::TempDir::new().unwrap();
        let updated = reconcile_lost_librarian_inferred(&conn, tmp.path()).unwrap();
        assert_eq!(
            updated, 0,
            "JSON-shaped source_ref with a live chunk must be preserved"
        );

        let deleted_at: Option<i64> = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'json-live'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            deleted_at.is_none(),
            "live JSON source_ref must NOT have deleted_at set"
        );
    }

    /// E2 — JSON source_ref whose chunk is gone from `chunks` → soft-delete.
    /// Refactor of the existing test's "missing inferred row gets deleted"
    /// assertion under the new JSON contract.
    #[test]
    fn e2_reconcile_lost_librarian_inferred_soft_deletes_json_source_refs_with_all_dead_chunks() {
        let conn = open_in_memory().unwrap();

        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('documents/gone.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        let doc_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, start_line, end_line,
                                 symbol_name, strategy, content_hash)
             VALUES (?1, 'gone text', 0, 1, 3, NULL, 'prose', 'h_gone')",
            [doc_id],
        )
        .unwrap();
        let chunk_id = conn.last_insert_rowid();

        let dead_json = format!(
            r#"{{"proposal_id":"prop_dead","evidence":[{{"chunk_id":{chunk_id},"content_hash":"h_gone","quote":"q","start_line":1,"end_line":3,"source_kind":"prose"}}]}}"#
        );
        insert_wiki_entry(&conn, "json-dead", "librarian_inferred", &dead_json, None);
        // Task 10: a grounded companion keeps the batch PARTIAL — a lone row
        // would be the ENTIRE selection and the rev-34 breaker refuses it.
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('documents/alive.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        insert_wiki_entry(
            &conn,
            "json-anchor",
            "librarian_inferred",
            "documents/alive.md",
            None,
        );

        // Kill the chunk — simulate vault-pruning.
        conn.execute("DELETE FROM chunks WHERE id = ?1", [chunk_id])
            .unwrap();

        let tmp = tempfile::TempDir::new().unwrap();
        let updated = reconcile_lost_librarian_inferred(&conn, tmp.path()).unwrap();
        assert_eq!(
            updated, 1,
            "JSON source_ref whose chunk is gone must be soft-deleted"
        );

        let deleted_at: Option<i64> = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'json-dead'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            deleted_at.is_some(),
            "dead JSON source_ref must be marked deleted"
        );
    }

    /// E3 — `reconcile_invalid_sources` is scoped to `librarian_inferred`. The
    /// watcher fires this on every `VaultEvent::Deleted`; without the
    /// source_type filter it would wipe `user_stated` rows (whose source_ref
    /// is the `MANUAL_SOURCE_REF` JSON sentinel — which `safe_vault_path`
    /// would also reject) and `immutable_document` rows.
    #[test]
    fn e3_reconcile_invalid_sources_is_scoped_to_librarian_inferred() {
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        // Redirect the brain dir: this test resolved the LIVE ~/.brain
        // without a guard (issue #178).
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                // Explicitly clear CONFIG: an inherited value would override the
                // redirected brain dir and make the test non-hermetic (#178).
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let tmp = tempfile::TempDir::new().unwrap();
                let vault_root = tmp.path();
                std::fs::create_dir_all(vault_root.join("documents")).unwrap();

                // Build a DbState backed by a file DB and seed three rows: one
                // librarian_inferred (must be soft-deleted), one user_stated
                // (must NOT be touched), one immutable_document (must NOT be
                // touched). The reconcile function takes &DbState directly so we seed
                // against the AppDb's connection rather than an in-memory one.
                let db_path = tmp.path().join("test.db");
                let db =
                    crate::db::AppDb::open_with_config(&db_path, tmp.path().join("config.json"))
                        .expect("open test db");
                let manual = r#"{"proposal_id":null,"evidence":[]}"#;
                // Three rows: one librarian_inferred (must be touched), one
                // user_stated with the MANUAL sentinel (must NOT be touched), one
                // immutable_document with a missing path (must NOT be touched).
                db.0.execute(
                    "INSERT INTO llm_wiki_entries
                    (id, entity_id, title, body, tags, confidence, source_type,
                     source_ref, created_at, updated_at, deleted_at)
                 VALUES (?1, 'tier_fact', 'Title lost-inferred', 'body', '[]',
                         'inferred', 'librarian_inferred', 'documents/gone.md', 1, 1, NULL)",
                    rusqlite::params!["lost-inferred"],
                )
                .expect("insert librarian_inferred");
                db.0.execute(
                    "INSERT INTO llm_wiki_entries
                    (id, entity_id, title, body, tags, confidence, source_type,
                     source_ref, created_at, updated_at, deleted_at)
                 VALUES (?1, 'tier_fact', 'Title user-stated', 'body', '[]',
                         'confirmed', 'user_stated', ?2, 1, 1, NULL)",
                    rusqlite::params!["user-stated", manual],
                )
                .expect("insert user_stated");
                db.0.execute(
                    "INSERT INTO llm_wiki_entries
                    (id, entity_id, title, body, tags, confidence, source_type,
                     source_ref, created_at, updated_at, deleted_at)
                 VALUES (?1, 'tier_fact', 'Title immutable', 'body', '[]',
                         'inferred', 'immutable_document', 'documents/gone.md', 1, 1, NULL)",
                    rusqlite::params!["immutable"],
                )
                .expect("insert immutable_document");
                // Task 10: a grounded companion keeps the batch PARTIAL — a
                // lone ungrounded row would be the ENTIRE selection (L=1) and
                // the rev-34 breaker refuses it before the scope assertions
                // could ever be exercised.
                db.0.execute(
                    "INSERT INTO documents (path, hash, tier, status)
                     VALUES ('documents/alive.md', 'h', 'user_doc', 'indexed')",
                    [],
                )
                .expect("insert grounded companion document");
                db.0.execute(
                    "INSERT INTO llm_wiki_entries
                    (id, entity_id, title, body, tags, confidence, source_type,
                     source_ref, created_at, updated_at, deleted_at)
                 VALUES ('alive-companion', 'tier_fact', 'Title alive-companion',
                         'body', '[]', 'inferred', 'librarian_inferred',
                         'documents/alive.md', 1, 1, NULL)",
                    [],
                )
                .expect("insert grounded companion entry");

                let cfg = crate::vault::VaultConfig::new(tmp.path().join("config.json"));
                cfg.set_vault_path(&vault_root.to_string_lossy())
                    .expect("set vault");
                let db_state = DbState(std::sync::Mutex::new(db));
                let vault_state = VaultConfigState(std::sync::Mutex::new(cfg));

                reconcile_invalid_sources(&db_state, &vault_state)
                    .expect("reconcile_invalid_sources");

                let deleted_at_lost: Option<i64> = db_state
                    .0
                    .lock()
                    .unwrap()
                    .0
                    .query_row(
                        "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'lost-inferred'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                assert!(
                deleted_at_lost.is_some(),
                "lost-inferred (librarian_inferred) must be soft-deleted by reconcile_invalid_sources"
            );
                for id in ["user-stated", "immutable"] {
                    let deleted_at: Option<i64> = db_state
                        .0
                        .lock()
                        .unwrap()
                        .0
                        .query_row(
                            "SELECT deleted_at FROM llm_wiki_entries WHERE id = ?1",
                            [id],
                            |row| row.get(0),
                        )
                        .unwrap();
                    assert!(
                        deleted_at.is_none(),
                        "{id} (non-librarian_inferred) must NOT be touched by reconcile_invalid_sources"
                    );
                }
            },
        );
    }

    /// E4 — Both reconcile writers write `deleted_at` in milliseconds (post-fix).
    /// Direct regression test for Bug C: assert the value is at least
    /// `SEC_VS_MS_THRESHOLD` (any ms timestamp after 2001-09-09), so a
    /// regressed seconds-valued writer (≈1.7e9) would fail loudly.
    #[test]
    fn e4_reconcile_writers_set_deleted_at_in_milliseconds() {
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        // Redirect the brain dir: this test resolved the LIVE ~/.brain
        // without a guard (issue #178).
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                // Explicitly clear CONFIG: an inherited value would override the
                // redirected brain dir and make the test non-hermetic (#178).
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                use crate::db::schema::SEC_VS_MS_THRESHOLD;

                // (a) reconcile_lost_librarian_inferred
                let conn = open_in_memory().unwrap();
                insert_wiki_entry(
                    &conn,
                    "target-lost",
                    "librarian_inferred",
                    "documents/missing.md",
                    None,
                );
                // Task 10: a grounded companion keeps the batch PARTIAL — a
                // lone ungrounded row would be the ENTIRE selection (L=1) and
                // the rev-34 breaker refuses it before the millisecond-stamp
                // assertions could ever be exercised.
                conn.execute(
                    "INSERT INTO documents (path, hash, tier, status)
                     VALUES ('documents/alive.md', 'h', 'user_doc', 'indexed')",
                    [],
                )
                .unwrap();
                insert_wiki_entry(
                    &conn,
                    "alive-companion",
                    "librarian_inferred",
                    "documents/alive.md",
                    None,
                );
                let tmp = tempfile::TempDir::new().unwrap();
                reconcile_lost_librarian_inferred(&conn, tmp.path()).unwrap();
                let deleted_at_lost: i64 = conn
                    .query_row(
                        "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'target-lost'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap();
                assert!(
                    deleted_at_lost >= SEC_VS_MS_THRESHOLD,
                    "reconcile_lost_librarian_inferred wrote seconds (deleted_at={deleted_at_lost})"
                );

                // (b) reconcile_invalid_sources
                let db_path = tmp.path().join("e4.db");
                let db =
                    crate::db::AppDb::open_with_config(&db_path, tmp.path().join("e4-config.json"))
                        .expect("open test db");
                db.0.execute(
                    "INSERT INTO llm_wiki_entries
                    (id, entity_id, title, body, tags, confidence, source_type,
                     source_ref, created_at, updated_at, deleted_at)
                 VALUES ('target-invalid', 'tier_fact', 'Title target-invalid', 'body',
                         '[]', 'inferred', 'librarian_inferred',
                         'documents/missing.md', 1, 1, NULL)",
                    [],
                )
                .expect("insert target-invalid");
                // Task 10: same breaker-necessitated companion as (a) — a
                // lone ungrounded row is the ENTIRE selection and the rev-34
                // breaker refuses it wholesale.
                db.0.execute(
                    "INSERT INTO documents (path, hash, tier, status)
                     VALUES ('documents/alive.md', 'h', 'user_doc', 'indexed')",
                    [],
                )
                .expect("insert grounded companion document");
                db.0.execute(
                    "INSERT INTO llm_wiki_entries
                    (id, entity_id, title, body, tags, confidence, source_type,
                     source_ref, created_at, updated_at, deleted_at)
                 VALUES ('alive-companion', 'tier_fact', 'Title alive-companion',
                         'body', '[]', 'inferred', 'librarian_inferred',
                         'documents/alive.md', 1, 1, NULL)",
                    [],
                )
                .expect("insert grounded companion entry");
                let cfg = crate::vault::VaultConfig::new(tmp.path().join("e4-config.json"));
                cfg.set_vault_path(&tmp.path().to_string_lossy())
                    .expect("set vault");
                let db_state = DbState(std::sync::Mutex::new(db));
                let vault_state = VaultConfigState(std::sync::Mutex::new(cfg));
                reconcile_invalid_sources(&db_state, &vault_state)
                    .expect("reconcile_invalid_sources");
                let deleted_at_invalid: Option<i64> = db_state
                    .0
                    .lock()
                    .unwrap()
                    .0
                    .query_row(
                        "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'target-invalid'",
                        [],
                        |row| row.get(0),
                    )
                    .expect("query target-invalid");
                assert!(
                deleted_at_invalid.is_some_and(|v| v >= SEC_VS_MS_THRESHOLD),
                "reconcile_invalid_sources wrote seconds or NULL (deleted_at={deleted_at_invalid:?})"
            );
            },
        );
    }

    /// E5 — MIGRATION_V12 mix-and-idempotency: a row whose `deleted_at` is
    /// in seconds (the only known bad unit) gets multiplied; an already-ms
    /// row is left alone; a second run is a no-op.
    #[test]
    fn e5_v12_promotes_seconds_leaves_ms_alone_and_is_idempotent() {
        use crate::db::schema::SEC_VS_MS_THRESHOLD;

        let conn = open_in_memory().unwrap();
        insert_wiki_entry(
            &conn,
            "secs",
            "librarian_inferred",
            "documents/gone.md",
            Some(1_700_000_000),
        );
        insert_wiki_entry(
            &conn,
            "ms",
            "user_stated",
            r#"{"proposal_id":null,"evidence":[]}"#,
            Some(SEC_VS_MS_THRESHOLD + 60_000),
        );

        conn.execute_batch(&format!(
            "BEGIN;\n{}\nCOMMIT;",
            crate::db::schema::MIGRATION_V12
        ))
        .unwrap();
        let secs_after: i64 = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'secs'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let ms_after: i64 = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'ms'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(secs_after, 1_700_000_000 * 1000, "seconds row promoted");
        assert_eq!(ms_after, SEC_VS_MS_THRESHOLD + 60_000, "ms row untouched");

        // Idempotency: re-run and re-check.
        conn.execute_batch(&format!(
            "BEGIN;\n{}\nCOMMIT;",
            crate::db::schema::MIGRATION_V12
        ))
        .unwrap();
        let secs_after2: i64 = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'secs'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let ms_after2: i64 = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'ms'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            secs_after2,
            1_700_000_000 * 1000,
            "second run is no-op for secs"
        );
        assert_eq!(
            ms_after2,
            SEC_VS_MS_THRESHOLD + 60_000,
            "second run is no-op for ms"
        );
    }

    #[test]
    fn prune_purges_edges_of_hard_deleted_entries() {
        let conn = open_in_memory().unwrap();
        let now_ms: i64 = 1_756_000_000_000;
        let eight_days_ms = 8 * 86_400 * 1000;

        insert_wiki_entry_ms(
            &conn,
            "old-inferred",
            "librarian_inferred",
            "documents/old.md",
            Some(now_ms - eight_days_ms),
        );
        // R1 (remediation): the new heterogeneous contract only purges edges
        // whose partner is also dead in every endpoint table. Soft-delete
        // live-a (with a recent timestamp so it is NOT prune-eligible —
        // prune only matches `deleted_at < cutoff`) so the cascade treats
        // edge_doomed as purgeable. Without this, edge_doomed would survive
        // because live-a remains alive in `llm_wiki_entries`.
        insert_wiki_entry_ms(
            &conn,
            "live-a",
            "librarian_inferred",
            "documents/a.md",
            Some(now_ms),
        );
        insert_wiki_entry_ms(
            &conn,
            "live-b",
            "librarian_inferred",
            "documents/b.md",
            None,
        );

        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge_doomed', 'ent-1', 'old-inferred', 'live-a', 'related_to', 1757000000000)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge_survivor', 'ent-1', 'live-a', 'live-b', 'related_to', 1757000000000)",
            [],
        )
        .unwrap();

        let deleted = prune_old_librarian_inferred(&conn, now_ms).unwrap();
        assert_eq!(deleted, 1, "only old-inferred is older than 7 days");

        let remaining: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT id FROM llm_wiki_edges ORDER BY id")
                .unwrap();
            let rows = stmt.query_map([], |r| r.get(0)).unwrap();
            rows.collect::<rusqlite::Result<Vec<String>>>().unwrap()
        };
        assert_eq!(
            remaining,
            vec!["edge_survivor".to_string()],
            "the hard-deleted entry's edge must go, the live one must stay"
        );
    }

    /// R7: each hard-deleted `librarian_inferred` row must produce exactly
    /// one `llm_wiki_outbox` row with `operation = 'Delete'`, keyed by the
    /// doomed row's entity_id (so replicas converge on the prune). Rows that
    /// are too fresh, or that are not `librarian_inferred`, must NOT emit
    /// outbox rows.
    #[test]
    fn prune_old_librarian_inferred_pushes_delete_outbox_per_pruned_id() {
        let conn = open_in_memory().unwrap();
        let now_ms: i64 = 1_756_000_000_000;
        let eight_days_ms = 8 * 86_400 * 1000;
        let one_day_ms = 86_400 * 1000;

        // Two doomed librarian_inferred rows that must each produce an outbox Delete.
        insert_wiki_entry_ms(
            &conn,
            "old-inferred-1",
            "librarian_inferred",
            "documents/old1.md",
            Some(now_ms - eight_days_ms),
        );
        insert_wiki_entry_ms(
            &conn,
            "old-inferred-2",
            "librarian_inferred",
            "documents/old2.md",
            Some(now_ms - eight_days_ms),
        );
        // Fresh librarian_inferred row: must NOT be pruned and must NOT produce an outbox row.
        insert_wiki_entry_ms(
            &conn,
            "fresh-inferred",
            "librarian_inferred",
            "documents/fresh.md",
            Some(now_ms - one_day_ms),
        );
        // Old non-librarian row: must NOT be pruned and must NOT produce an outbox row.
        insert_wiki_entry_ms(
            &conn,
            "old-immutable",
            "immutable_document",
            "documents/immutable.md",
            Some(now_ms - eight_days_ms),
        );

        let deleted = prune_old_librarian_inferred(&conn, now_ms).unwrap();
        assert_eq!(
            deleted, 2,
            "only the two old librarian_inferred rows should be deleted"
        );

        // Outbox: exactly two entries-table Delete rows, one per pruned id,
        // both carrying entity_id = 'ent-1' (the entity the doomed rows lived
        // in). No rows for the fresh row or the immutable row.
        let outbox_rows: Vec<(String, String, String, String)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT record_id, entity_id, operation, payload
                     FROM llm_wiki_outbox
                     WHERE table_name = 'entries'
                     ORDER BY record_id",
                )
                .unwrap();
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                })
                .unwrap();
            rows.collect::<rusqlite::Result<Vec<_>>>().unwrap()
        };

        assert_eq!(
            outbox_rows.len(),
            2,
            "expected exactly two entries-table outbox rows, got: {outbox_rows:?}"
        );

        let expected: std::collections::BTreeMap<String, (String, String)> = [
            (
                "old-inferred-1".to_string(),
                (
                    "ent-1".to_string(),
                    r#"{"id":"old-inferred-1"}"#.to_string(),
                ),
            ),
            (
                "old-inferred-2".to_string(),
                (
                    "ent-1".to_string(),
                    r#"{"id":"old-inferred-2"}"#.to_string(),
                ),
            ),
        ]
        .into_iter()
        .collect();

        let actual: std::collections::BTreeMap<String, (String, String)> = outbox_rows
            .into_iter()
            .map(|(record_id, entity_id, operation, payload)| {
                assert_eq!(
                    operation, "DELETE",
                    "prune must push DELETE outbox rows, got {operation} for {record_id}"
                );
                (record_id, (entity_id, payload))
            })
            .collect();

        assert_eq!(
            actual, expected,
            "outbox rows must be Delete keyed by doomed id with matching entity_id"
        );

        // Belt-and-braces: the doomed rows are gone, the survivors remain.
        let remaining_ids: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT id FROM llm_wiki_entries ORDER BY id")
                .unwrap();
            let rows = stmt.query_map([], |r| r.get(0)).unwrap();
            rows.collect::<rusqlite::Result<Vec<_>>>().unwrap()
        };
        assert_eq!(
            remaining_ids,
            vec!["fresh-inferred".to_string(), "old-immutable".to_string()],
            "only the pruned rows should be gone; the fresh and immutable rows stay"
        );
    }

    #[test]
    fn reconcile_lost_librarian_inferred_purges_edges_of_soft_deleted_entries() {
        let conn = open_in_memory().unwrap();
        // An entry whose source_ref points at a document that does not exist
        // in the `documents` table is "lost" and gets soft-deleted by the
        // reconcile pass. Use a legacy path shape (not the JSON `{"doc_path":...}`
        // shape) because `source_ref_is_still_grounded` treats a JSON shape
        // without an `evidence` field as already-grounded; the legacy path
        // branch is what the reconcile's "demonstrably stale" policy actually
        // catches in this fixture.
        insert_wiki_entry_ms(
            &conn,
            "lost-entry",
            "librarian_inferred",
            "documents/vanished.md",
            None,
        );
        insert_wiki_entry_ms(
            &conn,
            "live-a",
            "librarian_inferred",
            "documents/a.md",
            None,
        );
        // Task 10: `documents/a.md` must EXIST in the fixture for live-b to
        // be genuinely grounded (previously only live-a referenced it, and
        // live-a was soft-deleted below). live-b keeps the reconcile's selection
        // from being a single-row population, which the rev-34 breaker
        // refuses outright (|doomed| >= L).
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('documents/a.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        insert_wiki_entry_ms(
            &conn,
            "live-b",
            "librarian_inferred",
            "documents/a.md",
            None,
        );

        // R1 (remediation): the new heterogeneous contract only purges edges
        // whose partner is also dead in every endpoint table. Soft-delete
        // live-a so the cascade treats edge_doomed as purgeable, and so live-a
        // is excluded from the reconcile's own SELECT (which filters
        // `deleted_at IS NULL`) — without the exclusion, live-a would also
        // be considered ungrounded and the reconcile would report `healed = 2`.
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at = 100 WHERE id = 'live-a'",
            [],
        )
        .unwrap();

        conn.execute(
            "INSERT INTO llm_wiki_edges (id, entity_id, source_id, target_id, edge_type, created_at)
             VALUES ('edge_doomed', 'ent-1', 'lost-entry', 'live-a', 'related_to', 1757000000000)",
            [],
        )
        .unwrap();

        let healed =
            reconcile_lost_librarian_inferred(&conn, std::path::Path::new("/vault")).unwrap();
        assert_eq!(healed, 1, "the ungrounded entry should be soft-deleted");

        let dangling: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_edges
                  WHERE source_id = 'lost-entry' OR target_id = 'lost-entry'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(dangling, 0, "soft-delete must purge edges too (spec §2)");
    }

    // ── Task 10 (spec §10 + §8(b)): the GUI button writer's breaker + fix ────

    /// Task 10 (spec §10, rev-34): the GUI "Reconcile Database" writer REFUSES a
    /// batch that would remove the ENTIRE selected population — nothing is
    /// soft-deleted and the shared counter stays unspent.
    #[test]
    fn reconcile_lost_librarian_inferred_refuses_full_population_batch() {
        let conn = open_in_memory().unwrap();
        insert_wiki_entry(
            &conn,
            "lost0",
            "librarian_inferred",
            "documents/v0.md",
            None,
        );
        insert_wiki_entry(
            &conn,
            "lost1",
            "librarian_inferred",
            "documents/v1.md",
            None,
        );
        insert_wiki_entry(
            &conn,
            "lost2",
            "librarian_inferred",
            "documents/v2.md",
            None,
        );
        // L=3, |doomed|=3 ⇒ refuse (Small-L rule; 3 ≤ threshold 10).

        let tmp = tempfile::TempDir::new().unwrap();
        let updated = reconcile_lost_librarian_inferred(&conn, tmp.path()).unwrap();
        assert_eq!(
            updated, 0,
            "a full-population batch must soft-delete NOTHING on the button path"
        );
        let alive: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM llm_wiki_entries WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(alive, 3);
        // Task 10: a REFUSED pass writes NO `breaker_spent` key at all (the
        // shared counter stays untouched, per spec §10) — absence is the
        // contract, so an absent key reads as 0 spent.
        let spent: i64 = conn
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM llm_wiki_meta WHERE key = 'breaker_spent'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap()
            .unwrap_or(0);
        assert_eq!(spent, 0, "a refused pass must not spend the shared budget");
    }

    /// Task 10 (spec §8(b)): the button writer's per-row transaction moves to
    /// IMMEDIATE (`Transaction::new_unchecked`) with the grounding check
    /// INSIDE the txn and the CONDITIONAL UPDATE
    /// (`WHERE deleted_at IS NULL AND source_ref = ?`) — a row already
    /// soft-deleted (or whose ref changed) between the SELECT and the txn is
    /// NOT re-stamped and NOT counted.
    #[test]
    fn reconcile_lost_librarian_inferred_skips_already_deleted_rows_without_double_counting() {
        let conn = open_in_memory().unwrap();
        insert_wiki_entry(
            &conn,
            "lost",
            "librarian_inferred",
            "documents/vanished.md",
            None,
        );
        // Pre-soft-delete the row BEFORE the pass: the old unconditional
        // `UPDATE ... WHERE rowid = ?` would re-stamp and count it.
        conn.execute(
            "UPDATE llm_wiki_entries SET deleted_at = 100 WHERE id = 'lost'",
            [],
        )
        .unwrap();

        let tmp = tempfile::TempDir::new().unwrap();
        let updated = reconcile_lost_librarian_inferred(&conn, tmp.path()).unwrap();
        assert_eq!(
            updated, 0,
            "an already-soft-deleted row must not be re-stamped or counted"
        );
        let deleted_at: i64 = conn
            .query_row(
                "SELECT deleted_at FROM llm_wiki_entries WHERE id = 'lost'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            deleted_at, 100,
            "the original stamp must be preserved (conditional UPDATE)"
        );
    }

    /// Task 10 (spec §10): a partial batch on the button path proceeds and
    /// spends the SAME shared counter the other writers use.
    #[test]
    fn reconcile_lost_librarian_inferred_spends_shared_budget_on_partial_batch() {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status)
             VALUES ('documents/a.md', 'h', 'user_doc', 'indexed')",
            [],
        )
        .unwrap();
        insert_wiki_entry(&conn, "live", "librarian_inferred", "documents/a.md", None);
        insert_wiki_entry(
            &conn,
            "lost",
            "librarian_inferred",
            "documents/vanished.md",
            None,
        );

        let tmp = tempfile::TempDir::new().unwrap();
        let updated = reconcile_lost_librarian_inferred(&conn, tmp.path()).unwrap();
        assert_eq!(updated, 1, "partial batch proceeds");
        let spent: i64 = conn
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM llm_wiki_meta WHERE key = 'breaker_spent'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            spent, 1,
            "the button path spends the same shared counter as reconcile/regrade"
        );
    }

    // ── Spec section 7: embedding sweep trigger ──────────────────────────────
    // The sweep is the sole recovery path for a write-time embed that failed.
    // `run_embedding_sweep` is wired at startup and on `run_wiki_reconcile`; this
    // test pins the contract — given two live NULL-blob entries, it returns
    // `SweepReport { filled: 2, remaining_null: 0 }` and writes 32-byte blobs
    // (8 dims from the `constant8` stub).

    /// Build a `DbState` backed by an in-memory-style file DB at `tmp`, then
    /// point the resolver env vars at that temp dir so `run_embedding_sweep`
    /// finds the same config. The stub (set by the caller via
    /// `temp_env::with_vars`) determines the embedding shape; the profile
    /// itself only needs to load cleanly.
    fn build_test_db_state_with_brain_paths() -> (DbState, TempDir) {
        let tmp = TempDir::new().unwrap();
        let config_path = tmp.path().join("config.json");
        let db_path = tmp.path().join("brain.db");
        // Touch config.json with a minimal vault so `get_embed_profile` has
        // something to read. The default `EmbedProfile` Local is fine — the
        // `CURATED_EMBED_STUB` env overrides `embed_batch` regardless.
        let cfg = crate::vault::VaultConfig::new(config_path.clone());
        let _ = cfg.set_vault_path(tmp.path().to_str().unwrap());

        let db = crate::db::AppDb::open_with_config(&db_path, &config_path).unwrap();
        let db_state = DbState(std::sync::Mutex::new(db));
        (db_state, tmp)
    }

    #[test]
    fn run_embedding_sweep_fills_null_blobs_against_the_live_connection() {
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        // Redirect the brain dir: this test resolved the LIVE ~/.brain
        // without a guard (issue #178).
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                // Explicitly clear CONFIG: an inherited value would override the
                // redirected brain dir and make the test non-hermetic (#178).
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
            ],
            || {
                let (db_state, tmp) = build_test_db_state_with_brain_paths();
                let brain_dir = tmp.path().to_str().unwrap().to_string();
                let config_path = tmp.path().join("config.json");
                let db_path = tmp.path().join("brain.db");

                temp_env::with_vars(
                    [
                        ("CURATED_EMBED_STUB", Some("constant8")),
                        ("CURATED_BRAIN_DIR", Some(brain_dir.as_str())),
                        ("CURATED_BRAIN_CONFIG", Some(config_path.to_str().unwrap())),
                        ("CURATED_BRAIN_DB", Some(db_path.to_str().unwrap())),
                    ],
                    || {
                        {
                            let guard = db_state.0.lock().unwrap();
                            insert_wiki_entry_ms(
                                &guard.0,
                                "fact_a",
                                "librarian_inferred",
                                "documents/a.md",
                                None,
                            );
                            insert_wiki_entry_ms(
                                &guard.0,
                                "fact_b",
                                "librarian_inferred",
                                "documents/b.md",
                                None,
                            );
                        }

                        let report = run_embedding_sweep(&db_state).unwrap();

                        assert_eq!(report.filled, 2);
                        assert_eq!(report.remaining_null, 0);

                        let guard = db_state.0.lock().unwrap();
                        let sql =
                        "SELECT length(embedding_blob) FROM llm_wiki_entries WHERE id = 'fact_a'";
                        let blob_len: i64 = guard.0.query_row(sql, [], |r| r.get(0)).unwrap();
                        assert_eq!(blob_len, 32, "constant8 gives 8 dims -> 32 bytes");
                    },
                );
            },
        );
    }
}

#[cfg(all(test, feature = "test-utils"))]
mod ingest_document_command_tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tauri::Listener;
    use tempfile::TempDir;

    // `pipeline::ingest_document` reads `CURATED_EMBED_STUB` to bypass Ollama,
    // and so do tests elsewhere in this crate — `embed_sweep` in particular
    // sets `constant8_short` and unsets the var entirely. Env is process-wide,
    // so those must not run interleaved with this one.
    //
    // This used to be a private `EMBED_STUB_GUARD: Mutex<()>` taken by a
    // `lock_stub()` helper — but the helper bound the guard to a local, so it
    // was dropped on return and the mutex protected nothing. That is why this
    // test failed intermittently under the full suite. `temp_env::with_vars`
    // holds one global lock shared by every other caller in the crate, which
    // is the property the static mutex was reaching for; use it instead of
    // reintroducing a second, unshared lock.

    #[test]
    fn ingest_document_command_emits_progress_and_proposal_ready() {
        let brain_tmp = tempfile::TempDir::new().unwrap();
        let brain = brain_tmp.path().to_string_lossy().into_owned();
        // Redirect the brain dir: this test resolved the LIVE ~/.brain
        // without a guard (issue #178).
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                // Explicitly clear CONFIG: an inherited value would override the
                // redirected brain dir and make the test non-hermetic (#178).
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
                ("CURATED_EMBED_STUB", Some("constant8")),
            ],
            || {
                let tmp = TempDir::new().expect("tempdir");
                let db_path = tmp.path().join("brain.db");
                let db = db::AppDb::open_with_config(&db_path, tmp.path().join("config.json"))
                    .expect("open test db");
                let config = vault::VaultConfig::new(tmp.path().join("config.json"));

                // Real markdown doc with enough words for chunk_autodetect to produce
                // at least one chunk — without a chunk, `ingest_document` returns Ok(())
                // but the embedding leg still runs the same code path so we still emit
                // both progress events.
                let doc_path = tmp.path().join("note.md");
                std::fs::write(
                    &doc_path,
                    "# Test Note\n\n".to_owned() + &"word ".repeat(40),
                )
                .expect("write doc");

                // Real `tauri::App<MockRuntime>` (the limitation in the brief is about
                // `AppHandle` as a *command argument*; emitting on an `AppHandle` you
                // already hold works fine and listeners observe the events).
                let app = tauri::test::mock_builder()
                    .manage(DbState(Mutex::new(db)))
                    .manage(VaultConfigState(Mutex::new(config)))
                    .manage(EmbedProfileState(Mutex::new(
                        crate::embedder::EmbedProfile::default(),
                    )))
                    .manage(PipelineHolder(Mutex::new(None)))
                    .build(tauri::test::mock_context(tauri::test::noop_assets()))
                    .expect("build mock app");

                // Capture emitted events into a shared vector. We don't care about the
                // payload of `ingest-error` here — the happy-path event shapes are what
                // we lock in.
                let captured: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));

                let progress_cap = captured.clone();
                app.listen("ingest-progress", move |event| {
                    progress_cap
                        .lock()
                        .unwrap()
                        .push(("ingest-progress".into(), event.payload().into()));
                });

                let ready_cap = captured.clone();
                app.listen("ingest-proposal-ready", move |event| {
                    ready_cap
                        .lock()
                        .unwrap()
                        .push(("ingest-proposal-ready".into(), event.payload().into()));
                });

                // Extract the state via `app.state::<T>()` — the same path the Tauri
                // command argument extractor uses — and call the helper directly with
                // the inner locks.
                let db_state = app.state::<DbState>();
                let profile_state = app.state::<EmbedProfileState>();
                run_ingest_with_app(
                    app.handle(),
                    &db_state.0,
                    &profile_state.0,
                    doc_path.to_string_lossy().into_owned(),
                )
                .expect("run_ingest_with_app");

                // Allow Tauri's event loop to deliver the listen notifications before
                // we read the buffer.
                std::thread::sleep(std::time::Duration::from_millis(100));

                let events = captured.lock().unwrap();
                let names: Vec<&str> = events.iter().map(|(n, _)| n.as_str()).collect();
                assert!(
                    names.contains(&"ingest-progress"),
                    "expected at least one ingest-progress event, got: {events:?}",
                );
                assert!(
                    events
                        .iter()
                        .any(|(n, p)| n == "ingest-progress" && p.contains("\"chunking\"")),
                    "expected ingest-progress with phase=chunking, got: {events:?}",
                );
                assert!(
                    events
                        .iter()
                        .any(|(n, p)| n == "ingest-progress" && p.contains("\"embedding\"")),
                    "expected ingest-progress with phase=embedding, got: {events:?}",
                );
                assert!(
                    names.contains(&"ingest-proposal-ready"),
                    "expected at least one ingest-proposal-ready event, got: {events:?}",
                );
                // The test document doesn't produce a pending proposal (synthesis is
                // async), so `proposalId` must serialize as JSON `null` — not `""`,
                // which the wizard would otherwise route to as a nonexistent id.
                let ready_payload = events
                    .iter()
                    .find(|(n, _)| n == "ingest-proposal-ready")
                    .map(|(_, p)| p.clone())
                    .expect("ingest-proposal-ready payload");
                let payload: serde_json::Value = serde_json::from_str(&ready_payload)
                    .expect("parse ingest-proposal-ready payload");
                assert_eq!(
                    payload.get("proposalId"),
                    Some(&serde_json::Value::Null),
                    "expected proposalId to be JSON null for the no-proposal case, got: {payload}",
                );
            },
        );
    }
}

/// #393 W5.1 / W6.2 — Strict-gate behaviour of the desktop commands.
#[cfg(all(test, feature = "test-utils"))]
mod strict_embed_command_tests {
    use super::*;
    use tauri::Manager;

    const BASE_URL: &str = "http://127.0.0.1:9";

    /// Mock app over a temp brain whose config is `mode` + an External
    /// profile at a closed loopback port, with the embed stub unset.
    fn with_external_brain(mode: &str, f: impl FnOnce(&tauri::App<tauri::test::MockRuntime>)) {
        let dir = tempfile::TempDir::new().unwrap();
        let config = serde_json::json!({
            "privacy": {"mode": mode, "chosen": true},
            "embed_profile": {"type": "external", "model": "secret-model-name",
                              "base_url": BASE_URL, "api_key": "sk-test-secret-embed-42"},
        });
        std::fs::write(dir.path().join("config.json"), config.to_string()).unwrap();
        let brain = dir.path().to_string_lossy().into_owned();
        temp_env::with_vars(
            [
                ("CURATED_BRAIN_DIR", Some(brain.as_str())),
                ("CURATED_BRAIN_CONFIG", None::<&str>),
                ("CURATED_BRAIN_DB", None::<&str>),
                ("CURATED_EMBED_STUB", None::<&str>),
            ],
            || f(&make_test_app(dir.path())),
        );
    }

    /// AC5.1
    #[test]
    fn search_vault_returns_exactly_the_refusal_constant() {
        with_external_brain("strict", |app| {
            let err = search_vault("q".into(), 5, app.state(), app.state()).unwrap_err();
            assert_eq!(err, crate::embedder::EMBED_PRIVACY_REFUSAL_MSG);
        });
    }

    /// AC6.5
    #[test]
    fn embedding_privacy_status_reports_gate_and_counts_without_credentials() {
        with_external_brain("strict", |app| {
            {
                let db_state = app.state::<DbState>();
                let guard = db_state.0.lock().unwrap();
                guard
                    .0
                    .execute_batch(
                        "INSERT INTO documents (id, path, hash, tier, status)
                             VALUES (1, 'documents/a.md', 'h', 'user_doc', 'indexed');
                         INSERT INTO chunks (id, doc_id, chunk_text, position)
                             VALUES (1, 1, 'a', 0), (2, 1, 'b', 1), (3, 1, 'c', 2);
                         INSERT INTO embeddings (chunk_id, vector) VALUES (1, x'00000000');
                         INSERT INTO llm_wiki_entries
                             (id, entity_id, title, body, created_at, updated_at, deleted_at)
                             VALUES ('live', 'tier_fact', 't', 'b', 1, 1, NULL),
                                    ('gone', 'tier_fact', 't', 'b', 1, 1, 2);",
                    )
                    .unwrap();
            }
            let status = get_embedding_privacy_status(app.state()).unwrap();
            let json = serde_json::to_value(&status).unwrap();
            assert_eq!(
                json,
                serde_json::json!({
                    "profile_kind": "external",
                    "gated": true,
                    "fastembed_gated": false,
                    "unembedded_chunks": 2,
                    "unembedded_entries": 1,
                })
            );
        });
    }
}

#[cfg(test)]
mod cloud_bridge_ctx_tests {
    use super::{bridge_no_curated_tools_db_path, build_cloud_bridge_ctx};
    use crate::tool_dispatch::dispatch_tool_call;
    use tempfile::TempDir;

    /// `build_cloud_bridge_ctx` resolves brain paths from the environment; a
    /// temp `CURATED_BRAIN_DIR` with an empty brain.db (no config.json ->
    /// default embed profile) keeps the guard against the live `~/.brain`
    /// happy (issue #178) while exercising the real constructor.
    fn bridge_ctx_in_temp_brain() -> (TempDir, crate::tool_dispatch::ToolDispatchContext) {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("brain.db"), b"").unwrap();
        let dir_str = dir.path().to_string_lossy().to_string();
        let ctx = temp_env::with_vars([("CURATED_BRAIN_DIR", Some(dir_str.as_str()))], || {
            build_cloud_bridge_ctx().expect("build_cloud_bridge_ctx")
        });
        (dir, ctx)
    }

    /// Regression (hotfix for #185): the cloud bridge context must carry the
    /// sentinel db_path, never the real brain path, so curated memory tools
    /// cannot lazily open an RW connection from a bridge session.
    #[test]
    fn bridge_ctx_db_path_is_sentinel() {
        let (_dir, ctx) = bridge_ctx_in_temp_brain();
        assert_eq!(
            ctx.db_path,
            bridge_no_curated_tools_db_path(),
            "bridge ctx must point at the sentinel db_path, got: {}",
            ctx.db_path.display()
        );
        assert!(!ctx.db_path.exists(), "sentinel path must never exist");
    }

    /// Regression (hotfix for #185): dispatching a curated WRITE tool through
    /// the bridge context fails closed — `with_rw` cannot open the sentinel
    /// path (opens never create the file) and the write is rejected.
    #[tokio::test]
    async fn curated_write_tool_fails_closed_through_bridge_ctx() {
        let (_dir, ctx) = bridge_ctx_in_temp_brain();
        let params = serde_json::json!({
            "entity_id": "tier_fact",
            "body": "bridge sessions must not write wisdom",
        });
        let err = dispatch_tool_call(&ctx, "curated_add_wisdom", params)
            .await
            .expect_err("curated_add_wisdom must fail closed for bridge sessions");
        let msg = format!("{err:#}");
        // The capability gate fires BEFORE any connection attempt (PR #187
        // review: authorization must not depend on filesystem nonexistence).
        assert!(
            msg.contains("not available to cloud-bridge sessions"),
            "expected capability-gate denial, got: {msg}"
        );
    }

    /// Regression (PR #187 review): filesystem nonexistence is NOT the
    /// authorization boundary. Even when a valid brain DB exists at the
    /// context's db_path, bridge sessions must be rejected by the explicit
    /// curated_* capability gate in `dispatch_tool_call` — and the eight
    /// legacy tools must remain available.
    #[tokio::test]
    async fn bridge_curated_tools_denied_even_when_db_exists() {
        let (dir, mut ctx) = bridge_ctx_in_temp_brain();
        // Point the context at an EXISTING, schema-valid brain DB — exactly
        // the scenario CodeRabbit flagged for the sentinel approach.
        let real_db = dir.path().join("real-brain.db");
        let db = crate::db::connection::open_app_db(&real_db, None).unwrap();
        drop(db);
        assert!(real_db.exists(), "test setup: RW DB now exists");
        ctx.db_path = real_db;

        for tool in [
            "curated_recall_context",
            "curated_get_wiki_entry",
            "curated_search_code",
            "curated_add_wisdom",
            "curated_update_wisdom",
            "curated_archive_wisdom",
        ] {
            let err = dispatch_tool_call(&ctx, tool, serde_json::json!({}))
                .await
                .expect_err("curated tool must be denied for bridge sessions");
            let msg = format!("{err:#}");
            assert!(
                msg.contains("not available to cloud-bridge sessions"),
                "{tool}: expected capability-gate denial, got: {msg}"
            );
            assert!(
                !msg.contains("read-write brain open failed"),
                "{tool}: must be denied BEFORE any RW open attempt, got: {msg}"
            );
        }

        // The capability gate is scoped to curated tools: a legacy tool still
        // dispatches (this one errors on missing tables in the empty temp
        // brain, NOT with the capability-denial message).
        let legacy_err =
            dispatch_tool_call(&ctx, "wiki_search", serde_json::json!({ "query": "x" }))
                .await
                .expect_err("legacy tool error is fine; the denial must not cover it");
        let legacy_msg = format!("{legacy_err:#}");
        assert!(
            !legacy_msg.contains("not available to cloud-bridge sessions"),
            "capability gate must be scoped to curated_* tools, got: {legacy_msg}"
        );
    }
}

/// #414 I10 — the stub swap and the bench/maintenance bins are not brains:
/// they must open through `open_with_config_without_activation`.
#[cfg(test)]
mod i10_stub_swap_tests {
    use crate::db::AppDb;
    use crate::embed_scheme::{read_scheme, Scheme};
    use crate::embedder::{EmbedProfile, ExternalEmbedProfile};
    use crate::vault::VaultConfig;
    use tempfile::TempDir;

    fn meta_rows(conn: &rusqlite::Connection) -> Vec<(String, String)> {
        let mut stmt = conn
            .prepare("SELECT key, value FROM llm_wiki_meta ORDER BY key")
            .unwrap();
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        rows
    }

    #[test]
    // Structural guard: pins the stub swap on the NON-activating path. The
    // positive control (the same setup flips through the activating host
    // path) is integration test I1(b), landed with Task 6 per the spec's
    // test plan — not in this task's scope.
    fn i10_stub_swap_stays_raw() {
        let tmp = TempDir::new().unwrap();
        let config_path = tmp.path().join("config.json");
        VaultConfig::new(config_path.clone())
            .set_embed_profile(EmbedProfile::External {
                profile: ExternalEmbedProfile {
                    base_url: "http://localhost".into(),
                    model: "qwen/qwen3-embedding-4b".into(),
                    api_key: None,
                },
            })
            .unwrap();
        let stub_path = tmp.path().join("stub.db");
        let stub = AppDb::open_with_config_without_activation(&stub_path, &config_path)
            .expect("stub open");
        assert_eq!(read_scheme(&stub.0).unwrap(), Scheme::Raw);
        let before = meta_rows(&stub.0);
        drop(stub);
        let again = AppDb::open_with_config_without_activation(&stub_path, &config_path)
            .expect("stub reopen");
        assert_eq!(read_scheme(&again.0).unwrap(), Scheme::Raw);
        assert_eq!(meta_rows(&again.0), before, "meta must be unchanged");
    }

    #[test]
    // Text-based structural guard (include_str! + contains): catches direct
    // call-site drift, not refactors through a helper. Deliberate — the
    // behavior guards live in the I-tests.
    fn i10_inventory_without_activation() {
        let lib = include_str!("lib.rs");
        let start = lib.find("fn release_global_db_lock").expect("fn present");
        let end = lib
            .find("fn cleanup_temp_stub_db")
            .expect("next fn present");
        let body = &lib[start..end];
        assert!(body.contains("open_with_config_without_activation("));
        assert!(!body.contains("open_with_config("));
        for (name, src) in [
            (
                "semantic_search_bench",
                include_str!("../../tools/src/bin/semantic_search_bench.rs"),
            ),
            (
                "semantic_search_profile",
                include_str!("../../tools/src/bin/semantic_search_profile.rs"),
            ),
            (
                "bulk_reindex",
                include_str!("../../tools/src/bin/bulk_reindex.rs"),
            ),
        ] {
            assert!(
                src.contains("open_with_config_without_activation("),
                "{name}"
            );
            assert!(!src.contains("AppDb::open_with_config("), "{name}");
        }
    }
}

#[cfg(test)]
mod i2_i3_reopen_tests {
    use super::switch_reopen_paths;
    use crate::db::connection::open_app_db;
    use crate::db::AppDb;
    use crate::embed_scheme::{read_scheme, Scheme, WRITE_SCHEME};
    use crate::embedder::{EmbedProfile, ExternalEmbedProfile};
    use crate::vault::VaultConfig;
    use rusqlite::Connection;
    use std::path::Path;
    use tempfile::TempDir;

    const STUB_VEC: [f32; 8] = [1e-4, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];

    fn calibrated_config(dir: &Path) -> std::path::PathBuf {
        let config_path = dir.join("config.json");
        VaultConfig::new(config_path.clone())
            .set_embed_profile(EmbedProfile::External {
                profile: ExternalEmbedProfile {
                    base_url: "http://127.0.0.1:9".into(),
                    model: "qwen/qwen3-embedding-4b".into(),
                    api_key: None,
                },
            })
            .unwrap();
        config_path
    }

    fn meta_rows(conn: &Connection) -> Vec<(String, String)> {
        let mut stmt = conn
            .prepare("SELECT key, value FROM llm_wiki_meta ORDER BY key")
            .unwrap();
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        rows
    }

    fn insert_row(conn: &Connection, id: &str, scheme: &str) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (id, entity_id, title, body, tags, confidence,
                source_type, created_at, updated_at, access_count, embedding_blob, embed_scheme)
             VALUES (?1, 'ent', ?2, ?2, '[]', 'inferred', 'librarian_inferred',
                     100, 100, 0, ?3, ?4)",
            rusqlite::params![
                id,
                format!("T {id}"),
                crate::wiki_graph::f32_vec_to_blob(&STUB_VEC),
                scheme
            ],
        )
        .unwrap();
    }

    #[test]
    fn i2_clear_branch_vault_switch_fires_again() {
        temp_env::with_vars([("CURATED_EMBED_STUB", None::<&str>)], || {
            let tmp = TempDir::new().unwrap();
            let config_path = calibrated_config(tmp.path());
            let db_path = tmp.path().join("brain.db");
            drop(AppDb::open_with_config_without_activation(&db_path, &config_path).unwrap());
            {
                let conn = Connection::open(&db_path).unwrap();
                insert_row(&conn, "fact_raw", "raw");
            }

            // Leg 1: H1 leaves the live-raw brain on `raw`; meta unchanged.
            let before = {
                let conn = Connection::open(&db_path).unwrap();
                meta_rows(&conn)
            };
            let db = AppDb::open_with_config(&db_path, &config_path).unwrap();
            assert_eq!(read_scheme(&db.0).unwrap(), Scheme::Raw);
            assert_eq!(meta_rows(&db.0), before, "meta unchanged by H1");
            drop(db);

            // Leg 2: the clear branch, then the REAL reopen the switch uses.
            {
                let mut conn = Connection::open(&db_path).unwrap();
                crate::db::queries::clear_vault_tables(&mut conn, 1_000).unwrap();
            }
            let db = switch_reopen_paths(&db_path, &config_path).unwrap();
            assert_eq!(read_scheme(&db.0).unwrap(), Scheme::Instr1);
            let after = meta_rows(&db.0);
            assert_eq!(after.len(), before.len(), "no new meta key: {after:?}");
            let keys = |v: &[(String, String)]| v.iter().map(|r| r.0.clone()).collect::<Vec<_>>();
            assert_eq!(keys(&after), keys(&before));
        });
    }

    #[test]
    fn i3_bak_restore_of_prefix_populated_brain_flips_and_delivers() {
        temp_env::with_vars([("CURATED_EMBED_STUB", Some("constant8"))], || {
            let tmp = TempDir::new().unwrap();
            let config_path = calibrated_config(tmp.path());

            // Pre-fix populated brain: raw-seeded, instr1 rows, built with no hook.
            let src = tmp.path().join("src.db");
            drop(open_app_db(&src, None).unwrap());
            {
                let conn = Connection::open(&src).unwrap();
                insert_row(&conn, "fact_bak", WRITE_SCHEME);
                conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
                    .unwrap();
            }
            let backup = tmp.path().join("brain.db.bak");
            std::fs::copy(&src, &backup).unwrap();
            let bak_bytes = std::fs::read(&backup).unwrap();

            // The current brain the restore replaces.
            let db_path = tmp.path().join("brain.db");
            drop(AppDb::open_with_config_without_activation(&db_path, &config_path).unwrap());

            // The restore branch's stage + commit helpers (switch_vault).
            let staged = crate::db::restore_sync::stage_backup(&backup, &db_path).unwrap();
            crate::db::restore_sync::write_install_marker(&db_path, "~/vault").unwrap();
            crate::db::restore_sync::clear_staged_rederive_stamp(&staged).unwrap();
            crate::db::restore_sync::commit_staged_backup(&staged, &db_path).unwrap();

            let db = switch_reopen_paths(&db_path, &config_path).unwrap();
            assert_eq!(read_scheme(&db.0).unwrap(), Scheme::Instr1);
            let profile = VaultConfig::new(config_path.clone())
                .get_embed_profile()
                .unwrap();
            let key = crate::wisdom_match::gate_model_key(&profile, Some("constant8"));
            let m = crate::wisdom_match::wisdom_match(&db.0, &STUB_VEC, &key, 5, &[], 1_000_000)
                .unwrap();
            assert_eq!(m.entries.len(), 1, "gate delivers the restored fact");
            assert_eq!(m.entries[0].id, "fact_bak");
            assert_eq!(
                std::fs::read(&backup).unwrap(),
                bak_bytes,
                ".bak bytes unchanged"
            );
        });
    }
}
