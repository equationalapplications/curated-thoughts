//! tools/src/cmds.rs
//!
//! Write-side command bodies for the `ct` headless CLI.
//!
//! Phase 2 of the headless CLI split (see
//! `docs/superpowers/specs/2026-08-25-ct-headless-cli-phase2-watch.md`).
//! This module owns the *write* subcommand fns that used to live in
//! `cli_common.rs`:
//!
//!   - `ingest_run`       — full ingest_vault_once flow
//!   - `librarian_run`    — full run_librarian_once flow (force / model)
//!   - `librarian_run_on` — testable inner loop over an open connection
//!   - `enqueue_vault_event` — vault filesystem event → brain DB row
//!   - `watch_run`        — long-running vault watcher (`ct watch`)
//!
//! Internal helpers (`run_librarian_docs`, `format_progress`,
//! `format_run_summary`, `LibrarianRunSummary`, and the
//! `ingest_run` exclusion / walker helpers) live here too so the write
//! flow stays self-contained.
//!
//! Read-side command fns (`status`, `search`, `recall`, `code`, `graph`,
//! `wiki_*`) continue to live in `crate::queries`.
//!
//! Path-level helpers (`BrainPaths`, `resolve_brain_paths`, `print_json`,
//! `vault_contains`) live in `crate::paths`.

use std::collections::HashSet;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use rusqlite::Connection;

use tauri_app_lib::db::connection::AppDb;
use tauri_app_lib::db::proposals::get_proposal_detail;
use tauri_app_lib::indexer::linker::run_linker;
use tauri_app_lib::retrieval;
// Re-export walker types so `curated_thoughts_tools::cmds::WalkedFile` (and
// friends) remain reachable from external callers and tests.
pub use tauri_app_lib::walk_vault::{
    collect_files, walk_vault, DeniedLink, PendingLink, WalkOutcome, WalkedFile, MAX_VIRTUAL_DEPTH,
};
use tauri_app_lib::{entity_id_for_virtual_path, ingest_document_virtual, IngestRefused};

/// Default `once` mode watchdog: exit after this many seconds even if no
/// SIGINT arrives. The plan suggested 60s; using a named constant (per the
/// "no magic numbers" rule) keeps the value discoverable and testable.
pub const DEFAULT_ONCE_TIMEOUT: Duration = Duration::from_secs(60);

/// Poll interval for the SIGINT loop in `watch_run`. Short enough to feel
/// responsive to Ctrl-C, long enough to avoid burning CPU.
const WATCH_SIGNAL_POLL: Duration = Duration::from_millis(200);

// ---------------------------------------------------------------------------
// Ingest
// ---------------------------------------------------------------------------

// Walker types and the `collect_files` / `walk_vault` entry points live in
// `tauri_app_lib::walk_vault` so the app crate's Tauri commands can call
// them directly without depending on `curated_thoughts_tools`. The imports
// at the top of this file re-export those symbols through `curated_thoughts_tools::cmds`.

/// Merge `newly_trusted` into `ledger`, replacing (not appending to) any
/// existing entry for the same `link`. A repointed symlink that was
/// previously approved would otherwise leave a stale row with the old
/// `target` sitting alongside the fresh one — same `link`, two rows — which
/// splits `classify_link`'s exact-pair matching across both and can trigger
/// an `AncestorOfTrusted` denial sourced from the stale target. Mirrors
/// `approve_into`'s `retain`-then-push pattern (`src-tauri/src/trusted_links.rs`)
/// so the CLI's scripted-trust path and the interactive approval path agree.
pub(crate) fn replace_trusted_links(
    ledger: &mut Vec<tauri_app_lib::trusted_links::TrustedLink>,
    newly_trusted: Vec<tauri_app_lib::trusted_links::TrustedLink>,
) {
    let replace_links: std::collections::HashSet<&str> =
        newly_trusted.iter().map(|e| e.link.as_str()).collect();
    ledger.retain(|e| !replace_links.contains(e.link.as_str()));
    ledger.extend(newly_trusted);
}

/// Full ingest_vault_once flow: resolve brain paths + embed profile, open the
/// brain DB, walk the vault honoring the exclusion rules AND the trusted-links
/// ledger, ingest every ingestible file, then run the linker over each touched
/// entity. Extracted from `ingest_vault_once.rs`; behavior identical to the
/// original bin main plus the ledger gate.
///
/// When `trust_new_links` is set, every `Pending` link from the first pass
/// is auto-approved through `classify_link` (so non-approvable denials still
/// refuse), persisted to config, and then a second `walk_vault` runs to
/// collect their content. This is the scripted-setup escape hatch for the
/// trust-on-first-use flow — never bypasses Denied rules.
pub fn ingest_run(trust_new_links: bool) -> Result<()> {
    let paths_b = retrieval::resolve_brain_paths();
    let profile =
        retrieval::load_embed_profile(&paths_b.config_path).context("read embed profile")?;
    let db = AppDb::open_with_config(&paths_b.db_path, &paths_b.config_path)
        .context("open brain database")?;
    let conn = &db.0;

    // Walk assembly (root resolution, trust re-walk, surfacing, sort/dedup)
    // is shared with `ct drift` — see walk_list.rs (issue #241, spec M4).
    let (vault_root, files, surfacing) =
        crate::walk_list::build_ingest_file_list(&paths_b, trust_new_links)?;

    // Reconcile offline moves before ingesting. A file that was `git mv`'d while
    // the app was closed otherwise leaves its old row -- and every chunk
    // hanging off it -- pointing at a path that no longer exists, so
    // provenance in search results cites a dead file (issue #159).
    //
    // This must run BEFORE the ingest loop: a re-pointed row is already at
    // its new path when the loop reaches that file, so the unchanged-hash
    // check short-circuits instead of duplicating work.
    match tauri_app_lib::reconcile::reconcile_vault(conn, &files, &vault_root) {
        Ok(rec) => {
            for (old, new) in &rec.repointed {
                println!("reconcile: moved {old} -> {new}");
            }
            for p in &rec.deleted {
                println!("reconcile: removed {p} (file is gone)");
            }
            for p in &rec.ambiguous {
                eprintln!(
                    "reconcile: {p} vanished but its content matches several \
                     files; left unchanged"
                );
            }
            if !rec.repointed.is_empty() || !rec.deleted.is_empty() {
                println!(
                    "reconcile: {} moved, {} removed",
                    rec.repointed.len(),
                    rec.deleted.len()
                );
            }
        }
        Err(e) => {
            // Reconciliation is a reconciling pass, not a precondition for
            // ingesting. Report and continue.
            eprintln!("warn: reconciliation failed: {e}");
        }
    }

    let mut failed = surfacing.errors.len() + surfacing.pending.len() + surfacing.denied.len();
    println!(
        "ingesting {} file(s) from {}",
        files.len(),
        vault_root.display()
    );

    let vault_root_str = vault_root.to_str().unwrap();
    let mut entity_ids = HashSet::new();
    for (i, f) in files.iter().enumerate() {
        // File names come from the user's vault and can be non-UTF-8 on
        // Linux/macOS. Skip with a recorded failure rather than panicking
        // on `to_str().unwrap()` — one odd file must not abort the whole
        // ingest run.
        let (virtual_str, read_str) = match (f.virtual_path.to_str(), f.read_path.to_str()) {
            (Some(v), Some(r)) => (v, r),
            _ => {
                failed += 1;
                eprintln!(
                    "[{}/{}] FAILED {}: path is not valid UTF-8",
                    i + 1,
                    files.len(),
                    f.virtual_path.display()
                );
                continue;
            }
        };
        match ingest_document_virtual(
            conn,
            &profile,
            virtual_str,
            read_str,
            true,
            Some(vault_root_str),
        ) {
            Ok(_) => {
                // Linker routes by entity; the document is stored under
                // virtual_path, so derive the entity from that — not from
                // the canonical-target read_path that never reaches the DB.
                entity_ids.insert(entity_id_for_virtual_path(
                    virtual_str,
                    Some(vault_root_str),
                ));
                println!(
                    "[{}/{}] ok: {}",
                    i + 1,
                    files.len(),
                    f.virtual_path.display()
                );
            }
            // §8(c) caller contract (Task 9): a typed refusal is SKIP
            // accounting — exit 0, no `failed += 1`, and the file's entity
            // STAYS in the linker set. Downcast FIRST in the Err arm.
            Err(e) if e.downcast_ref::<IngestRefused>().is_some() => {
                entity_ids.insert(entity_id_for_virtual_path(
                    virtual_str,
                    Some(vault_root_str),
                ));
                eprintln!(
                    "[{}/{}] skipped: {} (refused: {e})",
                    i + 1,
                    files.len(),
                    f.virtual_path.display()
                );
            }
            Err(e) => {
                failed += 1;
                eprintln!(
                    "[{}/{}] FAILED {}: {}",
                    i + 1,
                    files.len(),
                    f.virtual_path.display(),
                    e
                );
                let mut src = e.source();
                while let Some(s) = src {
                    eprintln!("    caused by: {s}");
                    src = s.source();
                }
            }
        }
    }

    for entity_id in &entity_ids {
        if let Err(e) = run_linker(conn, entity_id, 0) {
            eprintln!("[linker] {}: {}", entity_id, e);
        }
    }
    let summary = format!(
        "done: {} docs, {} entities, {} failed",
        files.len(),
        entity_ids.len(),
        failed
    );
    if failed > 0 {
        // Spec Risks: headless `ct ingest` runs must surface remediation so
        // the operator does not see a clean exit code while files were
        // skipped (pending or denied links) or errors occurred. Print the
        // summary to stderr before bailing so CI / systemd / cron see both
        // the diagnostic line and a non-zero exit code.
        eprintln!("{summary}");
        for p in &surfacing.pending {
            eprintln!("  approve with: ct trust {}", p.link);
        }
        bail!("ingest completed with {failed} failure(s)");
    }
    println!("{summary}");
    Ok(())
}

// ---------------------------------------------------------------------------
// Reconcile
// ---------------------------------------------------------------------------

/// `ct reconcile` body (spec 2026-09-24 §6 + D14): run the invalid-source
/// reconcile core over the brain DB through the SAME
/// `db::reconcile::reconcile_invalid_sources_conn` the GUI scheduler uses, then print
/// ONE JSON object on stdout — the flattened `ReconcileSummary`
/// (`evaluated`/`soft_deleted`/`edges_purged`, keys byte-compatible with the
/// former combined `ct reconcile` output). The ontology repair section lives on
/// its own subcommand (`ct ontology-repair`, D14 split); `ct reconcile` remains a
/// deprecated alias that runs BOTH sections for script compatibility.
/// Human-readable drift/census text goes to STDERR from inside the pass; a
/// stray `println!` here would break every `ct reconcile --yes | jq` script.
/// The write gate lives in the caller (bin/ct.rs), mirroring `Ingest`.
///
/// Returns the process exit code: 0 on success. Source-sweep errors
/// propagate as `Err`.
///
/// Concurrency: `open_rw` sets a 5s busy timeout, matching every other
/// concurrent-writer participant (desktop per-event connections, watchdog).
///
/// Task 10 (spec §10): with `reset_breaker` the function runs ONLY the
/// breaker reset — deletes the epoch timestamp, the shared spent counter and
/// both `breaker_L_*` keys in ONE IMMEDIATE transaction — prints the reason
/// to stderr, and returns WITHOUT running the reconcile (an operator
/// resetting the breaker is resolving a trip, not asking for a deletion
/// pass).
///
/// The drift flags stay parse-identical (D14 keeps `ct reconcile` taking the
/// same flags the combined command took) but the drift gate scopes to the
/// ONTOLOGY repair section only — accepted here and unused by the sweep,
/// which never consulted it.
pub fn reconcile_run(
    confirm_drift: Option<String>,
    waive_drift: Option<String>,
    reset_breaker: bool,
    allow_bulk: bool,
) -> Result<i32> {
    use tauri_app_lib::db::ontology_repair::DriftFlag;

    if reset_breaker {
        let brain = crate::write::resolve()?;
        let conn = crate::write::open_rw(&brain)?;
        tauri_app_lib::db::breaker::breaker_reset(&conn)?;
        eprintln!(
            "breaker reset: cleared the epoch timestamp, the shared spent counter and both breaker_L_* keys in {} — the next reconcile/regrade pass starts a fresh epoch",
            brain.paths.db_path.display()
        );
        return Ok(0);
    }

    let flag = match (confirm_drift, waive_drift) {
        (Some(h), None) => DriftFlag::Confirm(h),
        (None, Some(h)) => DriftFlag::Waive(h),
        (None, None) => DriftFlag::None,
        (Some(_), Some(_)) => bail!("--confirm-drift and --waive-drift are mutually exclusive"),
    };
    let _ = flag; // drift gate scopes to the ontology repair section (D14)
    let mut conn = open_rw_migrated()?;
    // The `vault` parameter is unused by the core today, but pass the
    // CONFIGURED VAULT ROOT (not the brain dir) so a future grounding check
    // that reads it sees the same directory the GUI scheduler passes
    // (final fresh-eyes review, m2).
    let vault = {
        let cfg =
            tauri_app_lib::vault::VaultConfig::new(retrieval::resolve_brain_paths().config_path);
        cfg.get_vault_path()
            .ok()
            .flatten()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| retrieval::resolve_brain_paths().brain_dir)
    };
    let summary = tauri_app_lib::db::reconcile::reconcile_invalid_sources_conn_opts(
        &mut conn,
        vault,
        tauri_app_lib::db::reconcile::ReconcileOpts { allow_bulk },
    )?;
    println!("{}", serde_json::to_string(&summary)?);
    Ok(0)
}

/// `ct ontology-repair` body (D14 split): run the ontology repair pass ALONE
/// — census + drift gate + ontology writes, exactly the section the former
/// combined `ct reconcile` ran after the source sweep. Prints ONE JSON object on
/// stdout — `{"ontology": <OntologyRepairReport>}`, the same `ontology`
/// section shape (and key) the combined output used. Human-readable
/// drift/census text goes to STDERR from inside the pass. The write gate
/// lives in the caller (bin/ct.rs).
///
/// Returns the process exit code: 0 on success (including a waived drift
/// report), 1 when the section was refused/skipped for a reason the
/// operator must act on (unconfirmed drift, degraded config, census fault).
pub fn ontology_repair_run(
    confirm_drift: Option<String>,
    waive_drift: Option<String>,
) -> Result<i32> {
    use tauri_app_lib::db::ontology_repair::DriftFlag;

    let flag = match (confirm_drift, waive_drift) {
        (Some(h), None) => DriftFlag::Confirm(h),
        (None, Some(h)) => DriftFlag::Waive(h),
        (None, None) => DriftFlag::None,
        (Some(_), Some(_)) => bail!("--confirm-drift and --waive-drift are mutually exclusive"),
    };
    let mut conn = open_rw_migrated()?;
    // The pass catches its own faults into `ontology.error` (plan-p8-m1) so
    // the single JSON object below ALWAYS prints.
    let ontology = tauri_app_lib::db::ontology_repair::ontology_repair_pass(&mut conn, flag, true);
    let out = OntologyRepairOutput {
        ontology: ontology.clone(),
    };
    println!("{}", serde_json::to_string(&out)?);
    let exit = if ontology.error.is_some()
        || matches!(
            ontology.skipped_reason.as_deref(),
            Some("unconfirmed_drift") | Some("degraded_config")
        ) {
        1
    } else {
        0
    };
    Ok(exit)
}

/// DEPRECATED `ct reconcile` alias body (D14): the pre-split combined behavior —
/// source sweep, then the ontology repair pass, then ONE JSON object on
/// stdout with the exact former `ct reconcile` shape (flattened `ReconcileSummary` +
/// `ontology` section, keys byte-compatible). The deprecation notice itself
/// is printed by the caller (bin/ct.rs) BEFORE the write gate so it reaches
/// stderr even on the refusal path.
pub fn reconcile_alias_run(
    confirm_drift: Option<String>,
    waive_drift: Option<String>,
    reset_breaker: bool,
    allow_bulk: bool,
) -> Result<i32> {
    use tauri_app_lib::db::ontology_repair::DriftFlag;

    if reset_breaker {
        let brain = crate::write::resolve()?;
        let conn = crate::write::open_rw(&brain)?;
        tauri_app_lib::db::breaker::breaker_reset(&conn)?;
        eprintln!(
            "breaker reset: cleared the epoch timestamp, the shared spent counter and both breaker_L_* keys in {} — the next reconcile/regrade pass starts a fresh epoch",
            brain.paths.db_path.display()
        );
        return Ok(0);
    }

    let flag = match (confirm_drift, waive_drift) {
        (Some(h), None) => DriftFlag::Confirm(h),
        (None, Some(h)) => DriftFlag::Waive(h),
        (None, None) => DriftFlag::None,
        (Some(_), Some(_)) => bail!("--confirm-drift and --waive-drift are mutually exclusive"),
    };
    let mut conn = open_rw_migrated()?;
    let vault = {
        let cfg =
            tauri_app_lib::vault::VaultConfig::new(retrieval::resolve_brain_paths().config_path);
        cfg.get_vault_path()
            .ok()
            .flatten()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| retrieval::resolve_brain_paths().brain_dir)
    };
    let summary = tauri_app_lib::db::reconcile::reconcile_invalid_sources_conn_opts(
        &mut conn,
        vault,
        tauri_app_lib::db::reconcile::ReconcileOpts { allow_bulk },
    )?;
    // Ontology pass COMPOSES after the source-reconcile (plan-p1-M3): the drift
    // gate and the degraded-config refusal scope to the ONTOLOGY section
    // only, so source-reconcile mutations above stand either way. The pass
    // catches its own faults into `ontology.error` (plan-p8-m1) so the
    // single JSON object below ALWAYS prints.
    let ontology = tauri_app_lib::db::ontology_repair::ontology_repair_pass(&mut conn, flag, true);
    let out = CtReconcileOutput {
        summary,
        ontology: ontology.clone(),
    };
    println!("{}", serde_json::to_string(&out)?);
    let exit = if ontology.error.is_some()
        || matches!(
            ontology.skipped_reason.as_deref(),
            Some("unconfirmed_drift") | Some("degraded_config")
        ) {
        1
    } else {
        0
    };
    Ok(exit)
}

/// Shared by `ct reconcile`, `ct ontology-repair` and the deprecated `ct
/// reconcile` alias: resolve the brain, open it read-write and bring it up to the
/// current schema.
///
/// `/fix-pr` PRRT_kwDOSVmXas6lvgUV: `open_rw` is migration-free by design
/// (it is the cheap-per-event connection the watcher uses), but the
/// reconcile entry points are one-shot CLI entry points that run SELECTs
/// against tables the headless binary may be the FIRST thing to open after a
/// schema bump. Bring the DB up to the current schema on the same connection
/// — the migrate is ungated (CREATE TABLE IF NOT EXISTS / CREATE INDEX IF
/// NOT EXISTS) so it's a no-op on an already-current brain and idempotent
/// across repeated invocations. Mirrors the watcher probe's
/// `migrate_open_db` pattern (cmds.rs ~line 1190, same review finding
/// applied there for the V23 repair).
fn open_rw_migrated() -> Result<rusqlite::Connection> {
    let brain = crate::write::resolve()?;
    let conn = crate::write::open_rw(&brain)?;
    tauri_app_lib::db::connection::migrate_open_db(&conn, brain.paths.db_path.parent())?;
    Ok(conn)
}

/// The `ct reconcile --yes` stdout shape (D14): the flattened `ReconcileSummary`
/// itself — `evaluated`/`soft_deleted`/`edges_purged` stay top-level keys,
/// byte-compatible with the former combined output's summary section.
/// (`ReconcileSummary` stays `Copy` with three `usize` fields — the GUI/scheduler
/// path returns it directly.)
///
/// `CtReconcileOutput` is the DEPRECATED `ct reconcile` alias stdout shape
/// (plan-p8-MAJOR-1): the flattened summary plus the `ontology` section,
/// exactly the pre-split combined object.
#[derive(serde::Serialize)]
pub struct CtReconcileOutput {
    #[serde(flatten)]
    pub summary: tauri_app_lib::db::reconcile::ReconcileSummary,
    pub ontology: tauri_app_lib::db::ontology_repair::OntologyRepairReport,
}

/// The `ct ontology-repair` stdout shape (D14 split): the same `ontology`
/// section the combined output carried, under the same key.
#[derive(serde::Serialize)]
pub struct OntologyRepairOutput {
    pub ontology: tauri_app_lib::db::ontology_repair::OntologyRepairReport,
}

// ---------------------------------------------------------------------------
// Ontology set (spec 2026-10-03 §2.11)
// ---------------------------------------------------------------------------

/// The `ct ontology set` stdout shape: one JSON object per invocation.
#[derive(serde::Serialize)]
pub struct OntologySetOutput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback: Option<String>,
    /// The entity the write landed on (`--entity` resolved through any
    /// merge redirect to its survivor).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_entity: Option<String>,
    pub optout_written: bool,
    pub optout_deleted: bool,
    pub manifest_row_written: bool,
    pub fallback_written: bool,
    pub config_written: bool,
    /// The §2.11 warning when the brain carries no manifest rows at all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

/// `ct ontology set` body (spec §2.11). Config-side targets (bare `--mode`
/// → `ingest.ontology_default`; `--dir` → the `ingest.folder_ontology` map)
/// are edited through config like `folder_tiers`; entity-side targets go
/// through `db::ontology_set` (D8 opt-out row / r13-MAJOR-2 strict-row
/// reversal / the `--fallback` §2.4.4 key write).
///
/// Degraded-config refusal (r3-M3): the SAME detection the reconcile pass uses —
/// a config whose ontology keys were dropped at load refuses the whole
/// command (writing into a half-loaded config could persist the loss).
///
/// Every check that can refuse (`--dir` shape, `--fallback` target row and
/// declared type, `--entity` existence) runs BEFORE the first write, so a
/// refusal never leaves a partial, unreported change behind.
pub fn ontology_set_run(
    mode: Option<&str>,
    entity: Option<&str>,
    dir: Option<&str>,
    fallback: Option<&str>,
) -> Result<i32> {
    use tauri_app_lib::config::OntologyMode;
    use tauri_app_lib::db::ontology_set;

    let mode = match mode {
        None => None,
        Some("off") => Some(OntologyMode::Off),
        Some("strict") => Some(OntologyMode::Strict),
        Some(other) => bail!("--mode must be `off` or `strict`, got {other:?}"),
    };
    if mode.is_none() && fallback.is_none() {
        bail!("nothing to set — pass --mode, --fallback, or both");
    }
    if entity.is_some() && dir.is_some() {
        bail!("--entity and --dir are mutually exclusive — one target per invocation (§2.11)");
    }
    if dir.is_some() && mode.is_none() {
        bail!("--dir sets a folder's mode — pass --mode with it");
    }
    if entity.is_some() && mode == Some(OntologyMode::Off) && fallback.is_some() {
        bail!(
            "--fallback has no effect on an opted-out entity (`--mode off` skips the \
             gate entirely) — nothing was written"
        );
    }
    let dir_key = dir.map(|d| validated_folder_key(d, "--dir")).transpose()?;

    let paths = retrieval::resolve_brain_paths();
    if !paths.db_path.exists() {
        bail!(
            "brain.db not found at {} — run ingest first",
            paths.db_path.display()
        );
    }
    // Degraded-config refusal (r3-M3), detected exactly as the reconcile pass
    // detects it (same policy loader, same degraded-state predicate) — PLUS
    // the tie half of the documented refuse predicate
    // (`ontology_degraded_or_tied`): a `folder_ontology` map with two keys
    // normalizing to the same prefix is ambiguous, and writing a THIRD key
    // through it would persist a config the reconcile pass refuses to interpret.
    let policy = tauri_app_lib::config::ingest_policy_for_db(paths.db_path.to_str());
    let ties = tauri_app_lib::config::ontology_ties(&policy.tiers);
    if policy.ontology_degraded_state().is_degraded() || !ties.is_empty() {
        let detail = if policy.ontology_degraded_state().is_degraded() {
            "the brain config loaded DEGRADED (dropped ontology keys)".to_string()
        } else {
            format!(
                "folder_ontology has ambiguous (same-normalized-key) entries: {}",
                ties.iter()
                    .map(|(k, _)| k.clone())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        eprintln!(
            "refusing: {detail} — fix the config before running \
             `ct ontology set` (r3-M3 / ontology_degraded_or_tied)"
        );
        return Ok(1);
    }

    let brain = crate::write::resolve()?;
    let mut conn = crate::write::open_rw(&brain)?;
    // Same migration-free-open caveat as reconcile_run: this is a one-shot CLI
    // entry point that may be the first thing to open a bumped schema.
    tauri_app_lib::db::connection::migrate_open_db(&conn, brain.paths.db_path.parent())?;

    let mut out = OntologySetOutput {
        mode: mode.map(mode_str),
        entity: entity.map(str::to_string),
        dir: dir_key.clone(),
        fallback: fallback.map(str::to_string),
        resolved_entity: None,
        optout_written: false,
        optout_deleted: false,
        manifest_row_written: false,
        fallback_written: false,
        config_written: false,
        warning: None,
    };

    // §2.11: warn when operating on a brain with no manifest rows at all
    // (no `tier_fact` row → SKIP for both edges and nodes; the ensure has
    // not run yet).
    if ontology_set::manifest_row_count(&conn)? == 0 {
        let warning = "this brain has NO manifest rows — the gate SKIPs until \
             the wiki engine seeds `tier_fact` (open the app once; CT cannot \
             create it, §1.6); the write below is recorded but gates nothing yet"
            .to_string();
        eprintln!("warning: {warning}");
        out.warning = Some(warning);
    }

    // Pre-write validation. `--entity X --mode strict --fallback F` is
    // validated inside its own single transaction (the row it writes is the
    // fallback's target); every other `--fallback` target must already
    // exist and declare the type.
    let entity_target = entity
        .map(|id| ontology_set::resolve_target_entity(&conn, id))
        .transpose()?;
    let separate_fallback = fallback.filter(|_| !(entity.is_some() && mode.is_some()));
    let fallback_target = entity_target
        .clone()
        .unwrap_or_else(|| ontology_set::TIER_FACT.to_string());
    if let Some(fb) = separate_fallback {
        ontology_set::validate_fallback(&conn, &fallback_target, fb)?;
    }

    match (entity, mode) {
        (Some(id), Some(mode)) => {
            let outcome = ontology_set::set_entity_mode(&mut conn, id, mode, fallback)?;
            out.resolved_entity = Some(outcome.entity_id);
            out.optout_written = outcome.optout_written;
            out.optout_deleted = outcome.optout_deleted;
            out.manifest_row_written = outcome.manifest_row_written;
            out.fallback_written = fallback.is_some();
        }
        (Some(_), None) => out.resolved_entity = entity_target,
        (None, Some(mode)) => {
            // Bare `--mode` → host-wide default in config (explicitly NOT a
            // manifest row); `--dir` → the folder map.
            write_config_mode(&paths, dir_key.as_deref(), mode)?;
            out.config_written = true;
        }
        (None, None) => {}
    }
    if let Some(fb) = separate_fallback {
        ontology_set::write_fallback(&conn, &fallback_target, fb)?;
        out.fallback_written = true;
    }

    println!("{}", serde_json::to_string(&out)?);
    Ok(0)
}

fn mode_str(mode: tauri_app_lib::config::OntologyMode) -> String {
    use tauri_app_lib::config::OntologyMode;
    match mode {
        OntologyMode::Off => "off".to_string(),
        OntologyMode::Strict => "strict".to_string(),
    }
}

/// Validate and normalize a `--dir`/`--tier` prefix into a folder-map key.
/// An absolute path or an unmatchable key (empty, leading `./`, `.`/`..`
/// segments) would be written INERT — the resolver skips it, so the folder
/// the user meant to mark stays gated (the D8 harm) while the command
/// reports success. `flag` is the flag the caller actually used (`--dir`
/// for guidance/ontology prefixes, `--tier` for tiers) so the refusal names
/// it (fold T3-1a m5). Fold T3-1d m3: only `*` is REFUSED — a `*` folder
/// prefix can never match a real path key (prefixes match LITERALLY,
/// deepest prefix wins), so writing one would silently gate nothing.
/// `?` and `[` only draw a one-line stderr warning: they are suspicious but
/// a folder literally named `a?` or `a[b` is a real (if unusual) key, and
/// refusing it broke `ct ontology set --dir '[Archive]'` on genuine
/// literal-named folders.
fn validated_folder_key(prefix: &str, flag: &str) -> Result<String> {
    use tauri_app_lib::config::{key_is_matchable, normalize_key};
    if prefix.contains('*') {
        bail!(
            "{flag} {prefix:?} contains `*` — folder prefixes match \
             literally (deepest prefix wins), so a glob can never match \
             anything; pass the plain prefix (e.g. `src`) — nothing was written"
        );
    }
    if prefix.chars().any(|c| matches!(c, '?' | '[')) {
        eprintln!(
            "note: {flag} {prefix:?} contains a glob-like character (`?` or `[`) — \
             matching is literal, so only a folder literally named {prefix:?} matches"
        );
    }
    let looks_absolute = std::path::Path::new(prefix).is_absolute()
        || prefix.starts_with('/')
        || prefix.starts_with('\\')
        || prefix.as_bytes().get(1) == Some(&b':');
    if looks_absolute || !key_is_matchable(prefix) {
        bail!(
            "{flag} {prefix:?} is not a vault-relative folder prefix (e.g. `ops` or \
             `notes/work`; no leading `/`, `./`, `.` or `..` segments) — nothing was written"
        );
    }
    Ok(normalize_key(prefix))
}

/// Shared IN-MEMORY mutation step (M-2 fold): the ONE code path that edits a
/// `BrainConfig`'s ontology mode target — `None` → `ingest.ontology_default`,
/// `Some(key)` → the `ingest.folder_ontology` map (spec §2.11). `key` is
/// already normalized ([`validated_folder_key`]); any existing key that
/// normalizes to the same prefix is REPLACED, never left beside it — two
/// such keys are a tie the reconcile pass refuses to interpret.
///
/// It performs NO I/O: both [`ontology_set_run`] (via
/// [`write_config_mode`]) and `librarian_set_run --schema` call this, then
/// each does exactly ONE [`BrainConfig::write`] — a combined invocation can
/// never leave a half-applied config behind.
fn apply_config_mode(
    cfg: &mut tauri_app_lib::config::BrainConfig,
    key: Option<&str>,
    mode: tauri_app_lib::config::OntologyMode,
) {
    use tauri_app_lib::config::normalize_key;
    match key {
        Some(key) => {
            cfg.ingest
                .folder_ontology
                .retain(|existing, _| normalize_key(existing) != key);
            cfg.ingest.folder_ontology.insert(key.to_string(), mode);
        }
        None => cfg.ingest.ontology_default = Some(mode),
    }
}

/// Load → [`apply_config_mode`] → ONE write. Loads with
/// [`BrainConfig::load`] (not `load_lenient`): its fallback keeps
/// generation/embedding/privacy blocks this binary cannot parse verbatim
/// through the write, where `load_lenient` would reset them to defaults.
fn write_config_mode(
    paths: &retrieval::BrainPaths,
    key: Option<&str>,
    mode: tauri_app_lib::config::OntologyMode,
) -> Result<()> {
    use tauri_app_lib::config::BrainConfig;
    let mut cfg = if paths.config_path.exists() {
        BrainConfig::load(paths).map_err(|e| {
            anyhow::anyhow!("load brain config {}: {e}", paths.config_path.display())
        })?
    } else {
        BrainConfig::default()
    };
    apply_config_mode(&mut cfg, key, mode);
    cfg.write(paths)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// `ct librarian set` (spec 2026-11-28-deposit-kind-guidance §D)
// ---------------------------------------------------------------------------

/// One guidance entry in the `ct librarian set` output: length, source and a
/// hash — NEVER the text (privacy rule, spec §D + §Privacy).
#[derive(serde::Serialize)]
struct GuidanceEntryOut {
    /// `default` or `folders:<normalized key>`.
    target: String,
    /// `text`, `file:<path>`, or `cleared`.
    source: String,
    /// UTF-16 code units of the written text (0 when cleared) — the same
    /// unit the §C cap counts.
    length: usize,
    /// SHA-256 (hex) of the written text; `None` when cleared. A hash is
    /// NOT the text.
    #[serde(skip_serializing_if = "Option::is_none")]
    hash: Option<String>,
}

/// Flag bundle for [`librarian_set_run`] (kept as a struct: the flag
/// surface is 8-wide and clippy's `too_many_arguments` binds this writer to
/// the same discipline as its siblings).
pub struct LibrarianSetArgs<'a> {
    pub guidance: Option<&'a str>,
    pub guidance_file: Option<&'a str>,
    pub dir: Option<&'a str>,
    pub clear: bool,
    pub tiers: &'a [String],
    pub schema: Option<&'a str>,
    pub json: bool,
    pub yes: bool,
}

/// `ct librarian set` body (spec §D, test-plan 11). One command sets
/// Librarian guidance (`--guidance`/`--guidance-file`, optionally scoped to
/// a folder with `--dir`), clears it (`--clear`), writes `folder_tiers`
/// (`--tier`, repeatable) and selects the ontology schema (`--schema`,
/// spec §D fold T3-1a M3: writes top-level `ontology.schema` — the same
/// target the Desktop `set_ontology_selection` writer uses — under the
/// SAME one-writer discipline as [`ontology_set_run`], so two writers
/// cannot drift).
///
/// MUST rules (spec §D): every value is validated BEFORE the first write;
/// any refusal leaves config.json byte-unchanged; a degraded or tied config
/// refuses exactly like [`ontology_set_run`] (r3-M3 /
/// `ontology_degraded_or_tied`); prefixes go through
/// [`validated_folder_key`]; the ONLY write path is [`BrainConfig::write`];
/// no diagnostic ever echoes guidance text (length + source only).
///
/// `--yes` confirms the write; without it the plan is printed and nothing
/// is written. Empty/whitespace-only guidance counts as unset (spec §C)
/// and is refused as a no-op.
pub fn librarian_set_run(
    LibrarianSetArgs {
        guidance,
        guidance_file,
        dir,
        clear,
        tiers,
        schema,
        json,
        yes,
    }: LibrarianSetArgs<'_>,
) -> Result<i32> {
    use tauri_app_lib::config::{
        normalize_key, BrainConfig, IngestTier, GUIDANCE_TOO_LONG_CODE,
        LIBRARIAN_GUIDANCE_MAX_UTF16_UNITS,
    };
    // UTF-16 code units — the unit the §C cap counts (Q4).
    let units = |s: &str| -> usize { s.chars().map(char::len_utf16).sum() };

    // ---- validation: everything that can refuse runs before any write ----
    if guidance.is_some() && guidance_file.is_some() {
        bail!("--guidance and --guidance-file are mutually exclusive — one text source per invocation");
    }
    if clear && (guidance.is_some() || guidance_file.is_some()) {
        bail!("--clear cannot be combined with --guidance/--guidance-file — one intent per invocation");
    }
    let schema = match schema {
        None => None,
        Some(s @ ("schema-org" | "schema-software-org" | "emergent" | "off")) => {
            Some(s.to_string())
        }
        Some(other) => bail!(
            "--schema must be `schema-org`, `schema-software-org`, `emergent` or \
             `off`, got {other:?}"
        ),
    };
    let dir_key = dir.map(|d| validated_folder_key(d, "--dir")).transpose()?;
    let mut tier_pairs: Vec<(String, IngestTier)> = Vec::new();
    for spec in tiers {
        let Some((prefix, value)) = spec.rsplit_once('=') else {
            bail!("--tier must be <prefix>=<full|chunks-only|none>, got {spec:?}");
        };
        let tier = match value {
            "full" => IngestTier::Full,
            "chunks-only" => IngestTier::ChunksOnly,
            "none" => IngestTier::None,
            other => bail!("--tier value must be `full`, `chunks-only` or `none`, got {other:?}"),
        };
        let key = validated_folder_key(prefix, "--tier")?;
        if tier_pairs
            .iter()
            .any(|(existing, _)| normalize_key(existing) == normalize_key(&key))
        {
            bail!(
                "two --tier prefixes normalize to the same key {key:?} — that would write a tie; one entry per prefix"
            );
        }
        tier_pairs.push((key, tier));
    }

    // Text form resolution. Empty/whitespace-only counts as unset (§C) and
    // is refused as a no-op; the diagnostic carries length + source, never
    // the text.
    let mut guidance_out: Option<(String, String)> = None; // (trimmed text, source)
    match (guidance, guidance_file) {
        (Some(text), _) => {
            let text = text.trim();
            if text.is_empty() {
                eprintln!(
                    "refusing: --guidance is empty or whitespace-only — counts as unset \
                     (0 units, source text); nothing was written"
                );
                return Ok(1);
            }
            guidance_out = Some((text.to_string(), "text".to_string()));
        }
        (_, Some(path)) => {
            let raw = std::fs::read_to_string(path)
                .with_context(|| format!("read --guidance-file {path}"))?;
            let text = raw.trim();
            if text.is_empty() {
                eprintln!(
                    "refusing: --guidance-file {path} holds only whitespace — counts as \
                     unset (0 units, source file:{path}); nothing was written"
                );
                return Ok(1);
            }
            guidance_out = Some((text.to_string(), format!("file:{path}")));
        }
        (None, None) => {}
    }
    if dir.is_some() && guidance_out.is_none() && !clear {
        bail!("--dir scopes a guidance text (--guidance/--guidance-file) or a --clear — pass one of them");
    }
    if guidance_out.is_none() && !clear && tier_pairs.is_empty() && schema.is_none() {
        bail!("nothing to set — pass --guidance/--guidance-file, --clear, --tier, or --schema");
    }

    let paths = retrieval::resolve_brain_paths();
    if !paths.db_path.exists() {
        bail!(
            "brain.db not found at {} — run ingest first",
            paths.db_path.display()
        );
    }
    // Degraded/tied-config refusal, detected exactly as `ontology_set_run`
    // detects it (same policy loader, same predicates) — spec §D binds the
    // two verbs to one refuse behavior.
    let policy = tauri_app_lib::config::ingest_policy_for_db(paths.db_path.to_str());
    let ties = tauri_app_lib::config::ontology_ties(&policy.tiers);
    if policy.ontology_degraded_state().is_degraded() || !ties.is_empty() {
        let detail = if policy.ontology_degraded_state().is_degraded() {
            "the brain config loaded DEGRADED (dropped ontology keys)".to_string()
        } else {
            format!(
                "folder_ontology has ambiguous (same-normalized-key) entries: {}",
                ties.iter()
                    .map(|(k, _)| k.clone())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        eprintln!(
            "refusing: {detail} — fix the config before running \
             `ct librarian set` (r3-M3 / ontology_degraded_or_tied)"
        );
        return Ok(1);
    }

    // Degraded-INGEST refusal (fold T3-1a M1): the lenient loader parks the
    // on-disk `ingest` value in `raw_ingest` when it had to drop malformed
    // keys (e.g. `librarian_guidance: {"default": 7}`), and
    // `BrainConfig::write` then leaves the WHOLE on-disk ingest block
    // untouched (config/mod.rs `raw_ingest` guard). Writing through that
    // config would print `wrote:`/`config_written: true` while the ingest
    // keys this command targets were never persisted — refuse and name the
    // fact instead. Checked on the LENIENT load (the strict `load` used by
    // writers falls back to the lenient parse, so the same malformed value
    // surfaces here, not as a strict-load error).
    if paths.config_path.exists() {
        let lenient = tauri_app_lib::config::BrainConfig::load_lenient(&paths).map_err(|e| {
            anyhow::anyhow!("load brain config {}: {e}", paths.config_path.display())
        })?;
        if lenient.config.raw_ingest.is_some() {
            eprintln!(
                "refusing: the ingest block loaded DEGRADED (malformed keys were \
                 dropped and the on-disk block is preserved verbatim) — a write \
                 here would skip the whole ingest block while reporting success; \
                 fix or remove the malformed keys by hand first, then rerun"
            );
            return Ok(1);
        }
    }

    // Load with `BrainConfig::load` (not `load_lenient`) for the same
    // reason `write_config_mode` does; the degraded check above has already
    // refused a config that cannot load strictly.
    let mut cfg = if paths.config_path.exists() {
        BrainConfig::load(&paths).map_err(|e| {
            anyhow::anyhow!("load brain config {}: {e}", paths.config_path.display())
        })?
    } else {
        BrainConfig::default()
    };

    // Assembled-cap check (Q4): a written folder value plus the existing
    // default must each fit; the joined text is joined at resolution time
    // with one newline.
    if let Some((text, _)) = &guidance_out {
        if units(text) > LIBRARIAN_GUIDANCE_MAX_UTF16_UNITS {
            eprintln!(
                "refusing: guidance value is {} UTF-16 units, over the \
                 {}-unit cap (code {GUIDANCE_TOO_LONG_CODE}); all guidance refused \
                 (not truncated); nothing was written",
                units(text),
                LIBRARIAN_GUIDANCE_MAX_UTF16_UNITS
            );
            return Ok(1);
        }
        if dir_key.is_some() {
            if let Some(default) = cfg
                .ingest
                .librarian_guidance
                .as_ref()
                .and_then(|g| g.default.as_deref().map(str::trim))
                .filter(|t| !t.is_empty())
            {
                let assembled = units(default) + 1 + units(text);
                if assembled > LIBRARIAN_GUIDANCE_MAX_UTF16_UNITS {
                    eprintln!(
                        "refusing: default ({units_d} units) + folder value ({units_f} units) \
                         assemble to {assembled} UTF-16 units, over the {}-unit cap \
                         (code {GUIDANCE_TOO_LONG_CODE}); nothing was written",
                        LIBRARIAN_GUIDANCE_MAX_UTF16_UNITS,
                        units_d = units(default),
                        units_f = units(text),
                    );
                    return Ok(1);
                }
            }
        } else {
            // Symmetric check (m-2 fold): a NEW default must also fit with
            // every EXISTING folder value, or resolution time would refuse
            // what write time accepted.
            if let Some(g) = cfg.ingest.librarian_guidance.as_ref() {
                for (k, value) in &g.folders {
                    let Some(value) = Some(value.trim()).filter(|t| !t.is_empty()) else {
                        continue;
                    };
                    let assembled = units(text) + 1 + units(value);
                    if assembled > LIBRARIAN_GUIDANCE_MAX_UTF16_UNITS {
                        eprintln!(
                            "refusing: default ({units_d} units) + folder {k:?} value \
                             ({units_f} units) assemble to {assembled} UTF-16 units, \
                             over the {}-unit cap (code {GUIDANCE_TOO_LONG_CODE}); \
                             nothing was written",
                            LIBRARIAN_GUIDANCE_MAX_UTF16_UNITS,
                            units_d = units(text),
                            units_f = units(value),
                        );
                        return Ok(1);
                    }
                }
            }
        }
    }

    // Plan output entries (no --yes prints the same shape, applied=false).
    let mut entries: Vec<GuidanceEntryOut> = Vec::new();
    if let Some((text, source)) = &guidance_out {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(text.as_bytes());
        entries.push(GuidanceEntryOut {
            target: dir_key
                .as_deref()
                .map(|k| format!("folders:{k}"))
                .unwrap_or_else(|| "default".to_string()),
            source: source.clone(),
            length: units(text),
            hash: Some(hex::encode(h.finalize())),
        });
    }
    if clear {
        entries.push(GuidanceEntryOut {
            // m-3 ruling: `--clear` WITHOUT `--dir` removes ALL librarian
            // guidance (default AND every folder entry) and says so; with
            // `--dir` it removes only that folder's entry.
            target: dir_key
                .as_deref()
                .map(|k| format!("folders:{k}"))
                .unwrap_or_else(|| "all".to_string()),
            source: "cleared".to_string(),
            length: 0,
            hash: None,
        });
    }

    // n-1 (cycle-2): warning parity. The NO-manifest-rows warning is
    // computed BEFORE the plan-only early return so BOTH surfaces carry it:
    // the plan JSON gets the same `"warning"` key (null when none) and the
    // human plan path eprints it, exactly like the applied path. The
    // computation is a READ-ONLY DB open (row count only — M1, Fable delta
    // c2: the old hoist used `open_rw` + `migrate_open_db` even on the plan
    // path, writing to brain.db without `--yes`); the write-side config
    // mutation stays below the plan return so a plan still writes nothing,
    // and the migration now runs ONLY on the apply path (below), never on a
    // plan.
    use tauri_app_lib::ontology_config::{OntologyConfigBlock, OntologySelection};
    let mut schema_warning: Option<String> = None;
    let mut schema_parsed: Option<OntologySelection> = None;
    if let Some(selection) = &schema {
        let parsed: OntologySelection = serde_json::from_value(serde_json::json!(selection))
            .unwrap_or_else(|e| unreachable!("--schema validated above: {e}"));
        let brain = crate::write::resolve()?;
        // Read-only handle for the row count (merge-duplicates precedent,
        // cmds.rs merge_duplicates_run): no migration, no write side effects
        // — a plan-only run must leave brain.db byte-unchanged.
        let ro = crate::write::open_ro(&brain)?;
        if tauri_app_lib::db::ontology_set::manifest_row_count(&ro)? == 0 {
            let warning = "this brain has NO manifest rows — the gate SKIPs until \
                 the wiki engine seeds `tier_fact` (open the app once; CT cannot \
                 create it, §1.6); the write below is recorded but gates nothing yet"
                .to_string();
            eprintln!("warning: {warning}");
            schema_warning = Some(warning);
        }
        if yes {
            // Migration lives on the APPLY path only: a one-shot CLI entry
            // point may be the first thing to open a bumped schema, but a
            // plan must not run it (M1). The handle is dropped immediately —
            // the apply path's only DB work is this migration.
            let conn = crate::write::open_rw(&brain)?;
            tauri_app_lib::db::connection::migrate_open_db(&conn, brain.paths.db_path.parent())?;
        }
        schema_parsed = Some(parsed);
    }

    if !yes {
        if json {
            println!(
                "{}",
                serde_json::to_string(&serde_json::json!({
                    "applied": false,
                    "config_written": false,
                    "guidance": entries,
                    "tiers": tier_pairs
                        .iter()
                        .map(|(k, t)| (k.clone(), serde_json::to_value(t).unwrap()))
                        .collect::<serde_json::Map<String, serde_json::Value>>(),
                    "schema": schema,
                    "warning": &schema_warning,
                }))?
            );
        } else {
            for e in &entries {
                if e.source == "cleared" && e.target == "all" {
                    println!("plan: removed all librarian guidance");
                } else {
                    println!(
                        "plan: guidance {} — {} units (source {})",
                        e.target, e.length, e.source
                    );
                }
            }
            for (k, t) in &tier_pairs {
                println!("plan: tier {k} = {t:?}");
            }
            if let Some(s) = &schema {
                println!(
                    "plan: schema {s} — writes top-level ontology.schema (enters \
                     the ontology drift watermark unless `ingest.ontology_default` \
                     is set; spec §D)"
                );
            }
            println!("plan only — pass --yes to write");
        }
        return Ok(0);
    }

    // `--schema` implements spec §D (fold T3-1a M3): it selects the
    // ontology schema and writes TOP-LEVEL `ontology.schema` — the same
    // target `set_ontology_selection` (Desktop settings) writes via
    // `BrainConfig::replace_ontology`, and the input the rung-3 resolver +
    // `ontology_config_watermark_hash` read LIVE when `ontology_default` is
    // absent (spec §D: the write enters the watermark and fires a drift
    // report; docs must say so). The DEFECT this replaces routed the
    // selection into `ingest.ontology_default` via `apply_config_mode`,
    // which Q5 never approved. The shared surface with `ontology_set_run`
    // is the one-writer discipline: same refuse predicates above, same
    // `validated_folder_key`, same single `BrainConfig::load` → mutate →
    // ONE `BrainConfig::write` — no second writer path (M-2 fold; stdout
    // carries ONLY the JSON object when `--json` is set, M-1 fold).
    //
    // In-memory mirror of `replace_ontology`'s degrade-clearing steps
    // (clear `raw_ontology`, purge a parked `preserved_keys["ontology"]`)
    // so an unparseable on-disk ontology block is REPLACED by the
    // deliberate change instead of preserved over it by the write guard.
    // `schema` was validated to the four real `OntologySelection` values
    // above; NO-manifest-rows warning fires like `ontology_set_run`.
    // The warning + manifest read for the deliberate schema change were
    // hoisted ABOVE the plan-only return (n-1 parity); only the write-side
    // in-memory mirror of `replace_ontology`'s degrade-clearing steps
    // happens here — after the plan path has already returned, so a plan
    // still writes nothing.
    if let Some(parsed) = schema_parsed {
        cfg.raw_ontology = None;
        if let Some(pk) = cfg.preserved_keys.as_mut() {
            if let Some(map) = pk.as_object_mut() {
                map.remove("ontology");
            }
        }
        cfg.ontology = OntologyConfigBlock {
            schema: Some(parsed),
        };
    }

    // Apply guidance/tier edits and write ONCE via BrainConfig::write.
    match (&guidance_out, clear) {
        (Some((text, _)), false) => {
            let g = cfg
                .ingest
                .librarian_guidance
                .get_or_insert_with(Default::default);
            match &dir_key {
                Some(key) => {
                    g.folders
                        .retain(|existing, _| normalize_key(existing) != *key);
                    g.folders.insert(key.clone(), text.clone());
                }
                None => g.default = Some(text.clone()),
            }
        }
        (None, true) => match &dir_key {
            Some(key) => {
                if let Some(g) = cfg.ingest.librarian_guidance.as_mut() {
                    g.folders
                        .retain(|existing, _| normalize_key(existing) != *key);
                    if g.default.is_none() && g.folders.is_empty() {
                        cfg.ingest.librarian_guidance = None;
                    }
                }
            }
            None => cfg.ingest.librarian_guidance = None,
        },
        _ => {}
    }
    for (key, tier) in &tier_pairs {
        cfg.ingest
            .folder_tiers
            .retain(|existing, _| normalize_key(existing) != *key);
        cfg.ingest.folder_tiers.insert(key.clone(), *tier);
    }
    cfg.write(&paths)?;

    if json {
        println!(
            "{}",
            serde_json::to_string(&serde_json::json!({
                "applied": true,
                "config_written": true,
                "guidance": entries,
                "tiers": tier_pairs
                    .iter()
                    .map(|(k, t)| (k.clone(), serde_json::to_value(t).unwrap()))
                    .collect::<serde_json::Map<String, serde_json::Value>>(),
                "schema": schema,
                "warning": schema_warning,
            }))?
        );
    } else {
        for e in &entries {
            if e.source == "cleared" && e.target == "all" {
                println!("wrote: removed all librarian guidance");
            } else {
                println!(
                    "wrote: guidance {} — {} units (source {})",
                    e.target, e.length, e.source
                );
            }
        }
        for (k, t) in &tier_pairs {
            println!("wrote: tier {k} = {t:?}");
        }
        if let Some(s) = &schema {
            println!(
                "wrote: schema {s} — top-level ontology.schema (enters the \
                 ontology drift watermark unless `ingest.ontology_default` is \
                 set; spec §D)"
            );
        }
    }
    Ok(0)
}

/// `ct wiki merge-duplicates` body (spec R2.7.1: REPORT first, destructive
/// pass behind `--yes`). The one-time merge command over the Task 6 library
/// pass — the same `--confirm-drift`/`--waive-drift` FINAL-RULE flags as
/// `ct reconcile`; the merge NEVER writes the watermark (reconcile is the sole
/// writer). Prints ONE JSON report object on stdout; human-readable notes
/// come from inside the library pass on STDERR.
///
/// Exit code: 0 on a clean destructive pass, 1 when the pass was refused
/// (`alias_remap_not_run`, unconfirmed drift, mismatched hash) or faulted —
/// the report arm (no `--yes`) also exits 1 after printing the read-only
/// report, mirroring `ct reconcile`'s refusal contract.
pub fn merge_duplicates_run(
    confirm_drift: Option<String>,
    waive_drift: Option<String>,
    yes: bool,
) -> Result<i32> {
    use tauri_app_lib::db::ontology_repair::DriftFlag;

    let flag = match (confirm_drift, waive_drift) {
        (Some(h), None) => DriftFlag::Confirm(h),
        (None, Some(h)) => DriftFlag::Waive(h),
        (None, None) => DriftFlag::None,
        (Some(_), Some(_)) => bail!("--confirm-drift and --waive-drift are mutually exclusive"),
    };
    let brain = crate::write::resolve()?;
    if !brain.paths.db_path.exists() {
        bail!(
            "brain.db not found at {} — run ingest first",
            brain.paths.db_path.display()
        );
    }
    // The report arm (no `--yes`) writes NOTHING — not even a migration —
    // so it opens read-only like `ct reconcile` / `ct wiki sweep`'s refusal arms
    // (an old schema reports "schema pending (read-only)"). Only the apply
    // arm opens read-write and brings the schema current.
    let mut conn = if yes {
        let conn = crate::write::open_rw(&brain)?;
        tauri_app_lib::db::connection::migrate_open_db(&conn, brain.paths.db_path.parent())?;
        conn
    } else {
        tauri_app_lib::retrieval::open_brain_readonly(&brain.paths.db_path)?
    };
    // `apply == false` computes the FULL report (groups, dispositions, drift
    // echo) and writes nothing — the report arm is the no-`--yes` behavior,
    // so the operator can read the echoed old hash to feed `--confirm-drift`.
    let report = tauri_app_lib::db::merge_duplicates::merge_duplicates_pass(&mut conn, flag, yes);
    println!("{}", serde_json::to_string(&report)?);
    if !yes {
        eprintln!(
            "refusing: `ct wiki merge-duplicates` without --yes is the read-only \
             report above; pass --yes (after `ct ontology-repair --yes` has run the alias \
             remap, and with --confirm-drift/--waive-drift if drift is echoed) \
             to apply"
        );
        return Ok(1);
    }
    let exit = if report.error.is_some() || report.skipped_reason.is_some() {
        1
    } else {
        0
    };
    Ok(exit)
}

// ---------------------------------------------------------------------------
// Librarian
// ---------------------------------------------------------------------------

/// Full run_librarian_once flow over already-ingested documents with the
/// given fallback model (bin default: "llama3.2:3b"; config overrides it in
/// sidecar mode). Extracted from `run_librarian_once.rs`.
pub fn librarian_run(model: &str, force: bool) -> Result<()> {
    let paths = retrieval::resolve_brain_paths();
    if !paths.db_path.is_file() {
        anyhow::bail!(
            "brain database not found at {} — run the app (or ingest_vault_once) first",
            paths.db_path.display()
        );
    }
    // Honor split CURATED_BRAIN_DB / CURATED_BRAIN_CONFIG: resolve the vault
    // root from the resolved config path, not from db_path's parent.
    let mut db = AppDb::open_with_config(&paths.db_path, &paths.config_path)
        .with_context(|| format!("open brain database {}", paths.db_path.display()))?;
    // The errors.log watched for growth lives beside the config file. Writers
    // use `<root>/.brain/errors.log`, so it is the same file only when the
    // brain dir is `<vault>/.brain` (#324).
    let error_log_dir = paths.config_path.parent();
    // CLI callers pass a bin-default fallback (e.g. "llama3.2:3b"); the
    // watermark/provenance model must be what the brain config actually
    // resolves to, or the dirty-doc gate never stabilizes against labels.
    let active = tauri_app_lib::librarian::active_generation_model(model);
    librarian_run_on(&mut db.0, error_log_dir, active.as_str(), force)
}

/// Dirty-doc selection + run loop over an open connection (testable core of
/// [`librarian_run`]). Without `force`, only dirty documents are selected:
/// indexed docs whose watermark doesn't match the current content hash and
/// active model (`synth_hash IS NULL OR synth_hash != hash OR synth_model !=
/// ?model`). `--force` selects every document and bypasses the watermark gate.
pub fn librarian_run_on(
    conn: &mut rusqlite::Connection,
    error_log_dir: Option<&std::path::Path>,
    model: &str,
    force: bool,
) -> Result<()> {
    let docs: Vec<(i64, String)> = if force {
        let mut stmt = conn.prepare("SELECT id, path FROM documents ORDER BY path")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<std::result::Result<Vec<_>, _>>()?
    } else {
        let mut stmt = conn.prepare(
            "SELECT id, path FROM documents
             WHERE status = 'indexed'
               AND (
                   synth_hash IS NULL
                   OR synth_hash != hash
                   OR synth_model IS NULL
                   OR synth_model != ?1
               )
             ORDER BY path",
        )?;
        let rows = stmt.query_map([model], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<std::result::Result<Vec<_>, _>>()?
    };

    let scope = if force { "all" } else { "dirty" };
    println!(
        "running librarian over {} {scope} document(s) with fallback model {model}",
        docs.len()
    );

    // Since #298 generate_summary returns a typed SynthesisFailure, which the
    // Err arm below prints and counts. No synthesis writer still logs and
    // returns Ok, so the Ok-arm log-growth check guards nothing and is slated
    // for removal (#324).
    let error_log = error_log_dir.map(|dir| dir.join("errors.log"));
    let paths: Vec<String> = docs.into_iter().map(|(_, p)| p).collect();

    run_librarian_docs(
        &paths,
        |path| {
            tauri_app_lib::librarian::generate_summary(conn, path, model, force)
                .map_err(|e| format!("{e:#}"))
        },
        &mut std::io::stderr(),
        error_log.as_deref(),
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Librarian observability helpers (private)
// ---------------------------------------------------------------------------

/// End-of-run totals for [`run_librarian_docs`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LibrarianRunSummary {
    pub attempted: usize,
    pub ok: usize,
    pub error: usize,
    /// Phase-1 synthesis-watermark gate counter. Dirty-doc selection has
    /// landed, but skipped docs are filtered out of the run loop *before* this
    /// counter is incremented — so this stays 0 in practice today. The field
    /// is reserved for a future phase that counts (rather than drops) them.
    pub skipped_by_watermark: usize,
    pub elapsed_secs: u64,
}

pub(crate) fn format_progress(
    n: usize,
    total: usize,
    path: &str,
    status: &str,
    elapsed_secs: u64,
) -> String {
    format!("[{n}/{total}] {path} {status} ({elapsed_secs}s)")
}

pub(crate) fn format_run_summary(summary: &LibrarianRunSummary) -> String {
    format!(
        "librarian run summary: attempted={} ok={} error={} \
         skipped_by_watermark={} elapsed={}s",
        summary.attempted,
        summary.ok,
        summary.error,
        summary.skipped_by_watermark,
        summary.elapsed_secs
    )
}

fn errors_log_len(path: Option<&Path>) -> u64 {
    path.and_then(|p| std::fs::metadata(p).ok())
        .map(|m| m.len())
        .unwrap_or(0)
}

/// First line of whatever was appended to the errors log at `from` offset.
fn errors_log_tail(path: &Path, from: u64) -> Option<String> {
    use std::io::{Read, Seek};
    let mut f = std::fs::File::open(path).ok()?;
    f.seek(std::io::SeekFrom::Start(from)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    let line = text.lines().next()?.trim().to_string();
    if line.is_empty() {
        None
    } else {
        Some(line)
    }
}

/// Per-doc librarian loop with stderr observability. One `[n/total] <path>
/// ok|error (<elapsed>s)` line per doc plus a final run-summary line, all
/// written (flushed) to `err`. Synthesis failures come back as `Err`
/// (`SynthesisFailure`, #298) and print from the Err arm; the Ok-arm
/// log-growth check no longer guards any synthesis writer (#324).
pub(crate) fn run_librarian_docs<F>(
    docs: &[String],
    mut synthesize: F,
    err: &mut dyn std::io::Write,
    error_log: Option<&Path>,
) -> LibrarianRunSummary
where
    F: FnMut(&str) -> std::result::Result<(), String>,
{
    let start = std::time::Instant::now();
    let total = docs.len();
    let mut summary = LibrarianRunSummary {
        attempted: total,
        ..Default::default()
    };

    for (i, path) in docs.iter().enumerate() {
        let log_before = errors_log_len(error_log);
        let doc_start = std::time::Instant::now();
        let result = synthesize(path);
        let elapsed = doc_start.elapsed().as_secs();

        let mut status = "ok";
        match result {
            Ok(()) => {
                if let Some(log) = error_log {
                    // TODO(pr-followup): errors_log_len/tail reads the shared
                    // error log without coordinating with concurrent writers.
                    // If the librarian pipeline is writing errors.log at the
                    // same moment this check runs (e.g. during a parallel
                    // librarian --force + watcher ingest), the > log_before
                    // check can misattribute an unrelated writer's entry to
                    // the doc currently being synthesized. Flagged by
                    // aws-cloud-agent-pr-review on PR #84 as a minor
                    // concurrency concern; not blocking this PR. Filed in
                    // procedures/curated-thoughts-improvement-backlog.md.
                    if errors_log_len(error_log) > log_before {
                        status = "error";
                        let detail = errors_log_tail(log, log_before).unwrap_or_default();
                        let _ = writeln!(
                            err,
                            "error: synthesis failed for {path} — recorded in {}: {detail}",
                            log.display()
                        );
                    }
                }
            }
            Err(e) => {
                status = "error";
                let _ = writeln!(err, "error: synthesis failed for {path}: {e}");
            }
        }
        if status == "ok" {
            summary.ok += 1;
        } else {
            summary.error += 1;
        }

        let _ = writeln!(
            err,
            "{}",
            format_progress(i + 1, total, path, status, elapsed)
        );
        let _ = err.flush();
    }

    summary.elapsed_secs = start.elapsed().as_secs();
    let _ = writeln!(err, "{}", format_run_summary(&summary));
    let _ = err.flush();
    summary
}

// ---------------------------------------------------------------------------
// enqueue_vault_event (vault filesystem event → brain DB row)
// ---------------------------------------------------------------------------

/// Enqueue a vault filesystem event into the brain DB.
///
/// Thin delegating wrapper around
/// [`tauri_app_lib::db::queue::enqueue_vault_event`] (moved into
/// `src-tauri/src/db/queue.rs` in Task 5b to resolve the cargo dep-cycle
/// that would otherwise block Task 7 calling the same logic from
/// `src-tauri/src/lib.rs`). Identical contract — see spec §6 for the
/// 4-stage path hardening + sha256 + upsert semantics:
///
/// 1. `std::path::absolute()` — defensive (notify v6 already absolute).
/// 2. `std::fs::canonicalize()` — resolves symlinks (e.g. macOS /var → /private/var).
///    Falls back to absolute path on failure (typical for Delete events).
/// 3. `canonical.starts_with(vault_root)` guard — rejects out-of-vault events.
///    The vault root is read from `CURATED_VAULT_ROOT`. If unset (the watcher
///    runs with it set; tests may not), the guard is skipped. Excluded-directory
///    gate (step 3b): rejects `.brain` and other EXCLUDED_DIRS content on the
///    vault-RELATIVE virtual path. `vault_root` is the explicit root; `None`
///    falls back to `CURATED_VAULT_ROOT`, which is the established mechanism
///    for `ct watch`.
/// 4. sha256 the bytes; upsert documents row with status='pending'.
///
/// For Delete: skip step 4 (file is gone); DELETE the documents row.
/// chunks cascade-delete via FK ON DELETE CASCADE.
pub fn enqueue_vault_event(
    conn: &mut Connection,
    event_kind: notify::EventKind,
    raw_path: &Path,
    vault_root: Option<&Path>,
) -> Result<()> {
    tauri_app_lib::db::queue::enqueue_vault_event(conn, event_kind, raw_path, vault_root)
}

// ---------------------------------------------------------------------------
// watch_run (headless vault watcher)
// ---------------------------------------------------------------------------

/// Format a single JSON event line for `ct watch --json` (spec §6).
///
/// Pure helper (no I/O) so tests can pin the wire format without spawning
/// the binary. Field order is `kind`, `path`, `ts_ms` — the canonical order
/// documented in `docs/superpowers/specs/2026-08-25-ct-headless-cli-phase2-watch.md`
/// §6. The returned string has no trailing newline; the caller is
/// responsible for emitting it on stdout (so the writer controls flushing).
pub fn format_event(kind: &str, path: &str, ts_ms: i64) -> String {
    serde_json::json!({
        "kind": kind,
        "path": path,
        "ts_ms": ts_ms,
    })
    .to_string()
}

/// Resolve an anchored `source_ref` prefix to the exact refs it matches.
///
/// The prefix is bound as `prefix%`, never interpolated. `%` and `_` are
/// rejected outright so the selector stays a literal anchored prefix and
/// cannot silently widen into a substring scan — an incident tool that
/// deletes more than the operator typed is worse than one that refuses.
pub fn resolve_refs_by_prefix(conn: &Connection, prefix: &str) -> Result<Vec<String>> {
    if prefix.is_empty() {
        anyhow::bail!(
            "--like must not be empty: an empty prefix matches every non-NULL \
             source_ref via LIKE '%'. Use repeated --ref for an explicit set."
        );
    }
    if prefix.contains('%') || prefix.contains('_') {
        anyhow::bail!(
            "--like must be a literal anchored prefix; `%` and `_` are not allowed \
             (got {prefix:?}). Use repeated --ref for an explicit set."
        );
    }

    let mut stmt = conn.prepare(
        "SELECT DISTINCT source_ref FROM llm_wiki_entries
          WHERE source_ref IS NOT NULL AND source_ref LIKE ?1",
    )?;
    let mut rows = stmt.query([format!("{prefix}%")])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(row.get::<_, String>(0)?);
    }
    Ok(out)
}

/// `ct wiki forget` — hard-delete wiki entries by `source_ref`.
///
/// Delegates to `forget_entries_by_source_refs`, which owns a single
/// transaction that: selects the doomed `(id, entity_id)` pairs *before*
/// deleting so each outbox row carries the right entity partition; pushes one
/// `OutboxOperation::Delete` per entry (PR #132); hard-deletes; then calls
/// `purge_edges_for_hard_deleted`. Rollback is automatic. The caller adds
/// selection and confirmation only.
///
/// Note: the production function does NOT filter on `deleted_at`, so this
/// hard-deletes live *and* already-soft-deleted matches. That is intended for
/// incident cleanup.
pub fn wiki_forget_cmd(
    refs: Vec<String>,
    like: Option<String>,
    dry_run: bool,
    yes: bool,
) -> Result<i32> {
    // Exactly one selector. Supporting both at once invites a union whose
    // semantics nobody agrees on under incident pressure.
    match (refs.is_empty(), like.is_none()) {
        (true, true) => {
            eprintln!("error: pass --ref <REF> (repeatable) or --like <PREFIX>");
            return Ok(1);
        }
        (false, false) => {
            eprintln!("error: --ref and --like are mutually exclusive");
            return Ok(1);
        }
        _ => {}
    }

    let brain = crate::write::resolve()?;

    let resolved: Vec<String> = if let Some(prefix) = like {
        let ro = crate::write::open_ro(&brain)?;
        resolve_refs_by_prefix(&ro, &prefix)?
    } else {
        let mut r = refs;
        r.sort();
        r.dedup();
        r
    };

    if resolved.is_empty() {
        eprintln!("no entries matched");
        return Ok(crate::write::EXIT_NO_RESULTS);
    }

    // Count before acting so dry-run and the refusal message agree.
    let doomed: i64 = {
        let ro = crate::write::open_ro(&brain)?;
        let ph: String = std::iter::repeat_n("?", resolved.len())
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!("SELECT COUNT(*) FROM llm_wiki_entries WHERE source_ref IN ({ph})");
        let params: Vec<&dyn rusqlite::types::ToSql> = resolved
            .iter()
            .map(|s| s as &dyn rusqlite::types::ToSql)
            .collect();
        ro.query_row(&sql, params.as_slice(), |r| r.get(0))?
    };

    if dry_run {
        println!(
            "dry-run: {doomed} entr(ies) across {} distinct ref(s):",
            resolved.len()
        );
        for r in &resolved {
            println!("  {}", redact_home(r));
        }
        println!("dry-run: no changes written");
        return Ok(0);
    }

    if !yes {
        eprintln!(
            "refusing: `ct wiki forget` would hard-delete {doomed} entr(ies) across {} ref(s) \
             in {} and replicate the deletion to outbox consumers. \
             Pass --yes to proceed, or --dry-run to preview.",
            resolved.len(),
            brain.paths.db_path.display()
        );
        return Ok(1);
    }

    let conn = crate::write::open_rw(&brain)?;
    let removed =
        tauri_app_lib::db::wiki_forget::forget_entries_by_source_refs(&conn, &resolved, now_ms())?;
    println!("forgot: {removed}");
    Ok(0)
}

// ---------------------------------------------------------------------------
// redact_home — home-directory path redaction
//
// Moved here from `tools/src/bin/ct.rs` so `cmds::wiki_forget_cmd` (and any
// other `cmds` body that echoes home-rooted input) can re-use it via
// `crate::cli_common::redact_home` without the `ct` binary needing to also
// define it. The previous public-test surface (tests in ct.rs's `mod tests`)
// moved with the implementation. PR #163.
// ---------------------------------------------------------------------------

/// Compare two path prefixes, treating the verbatim (`\\?\`) forms that
/// `std::fs::canonicalize` emits on Windows as equal to the plain forms
/// `dirs::home_dir` returns. Without this, a canonicalized
/// `\\?\C:\Users\me\.ssh` fails to match a `C:\Users\me` home prefix —
/// `Prefix::VerbatimDisk(b'C')` and `Prefix::Disk(b'C')` are distinct values —
/// so the absolute path would print verbatim, which is the exact leak
/// `redact_home` exists to prevent. Drive letters and share names compare
/// ASCII-case-insensitively, matching Windows' own path semantics.
///
/// `std::path::Prefix` is available on every platform even though
/// `Path::components` only ever yields one on Windows, so this stays compiled
/// and unit-testable on Unix (see `prefix_eq_*` tests).
fn prefix_eq(a: std::path::Prefix<'_>, b: std::path::Prefix<'_>) -> bool {
    use std::path::Prefix::{Disk, VerbatimDisk, VerbatimUNC, UNC};
    match (a, b) {
        (Disk(x) | VerbatimDisk(x), Disk(y) | VerbatimDisk(y)) => x.eq_ignore_ascii_case(&y),
        (
            UNC(server_a, share_a) | VerbatimUNC(server_a, share_a),
            UNC(server_b, share_b) | VerbatimUNC(server_b, share_b),
        ) => server_a.eq_ignore_ascii_case(server_b) && share_a.eq_ignore_ascii_case(share_b),
        _ => a == b,
    }
}

/// Compare one component of the home prefix. `Prefix` components go through
/// [`prefix_eq`] so path *representation* differences do not defeat the match.
/// On Windows the remaining components compare ASCII-case-insensitively,
/// because `canonicalize` returns the on-disk casing while `dirs::home_dir`
/// returns `%USERPROFILE%`'s and NTFS treats the two as the same directory; on
/// Unix they keep exact comparison, so `/Users/Me` and `/users/me` stay the
/// distinct directories they really are.
fn component_eq(a: &std::path::Component<'_>, b: &std::path::Component<'_>) -> bool {
    use std::path::Component;
    match (a, b) {
        (Component::Prefix(a), Component::Prefix(b)) => prefix_eq(a.kind(), b.kind()),
        _ if cfg!(windows) => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
        _ => a == b,
    }
}

/// Substitute the user's home directory with `~` so absolute paths that
/// include it (e.g. `/Users/me/.ssh`) do not get logged verbatim when stdout
/// is captured (CI logs, system journals). Component-aware so it accepts
/// native Windows path separators (`\` on Windows, `/` on Unix) and the
/// verbatim prefixes `canonicalize` produces there, without a `#[cfg]` branch
/// in this crate. No-op outside the home directory.
pub fn redact_home(target: &str) -> String {
    let Some(home) = dirs::home_dir() else {
        return target.to_string();
    };
    // Component-wise comparison: walk the home prefix and require every
    // component to match in order. `Path::components` handles both `/` and
    // `\` separators, and `component_eq` absorbs the Windows verbatim-prefix
    // and casing differences, so this works on Windows and Unix without a #cfg.
    let home_components: Vec<_> = home.components().collect();
    let target_path = std::path::Path::new(target);
    let target_components: Vec<_> = target_path.components().collect();
    if target_components.len() < home_components.len()
        || !home_components
            .iter()
            .zip(&target_components)
            .all(|(h, t)| component_eq(h, t))
    {
        return target.to_string();
    }
    // Re-join the tail using the target's OS path semantics so the
    // displayed separator matches what the caller gave us (no slash
    // normalization mid-output).
    let mut tail = std::path::PathBuf::new();
    for comp in target_path.components().skip(home_components.len()) {
        tail.push(comp.as_os_str());
    }
    if tail.as_os_str().is_empty() {
        "~".to_string()
    } else {
        // Prefix with the platform's preferred separator so the rendered
        // string always parses on the host that produced it.
        let sep = std::path::MAIN_SEPARATOR;
        format!("~{sep}{}", tail.display())
    }
}

/// Current wall-clock time in unix milliseconds.
///
/// Uses `std::time::SystemTime` (no `chrono` dep — keeping the dependency
/// surface tiny per the phase 2 spec's "no new deps" rule). If the system
/// clock is somehow before the epoch we fall back to 0 rather than panicking
/// — a negative `ts_ms` is meaningless for downstream consumers and we
/// never want the watcher to crash on a bad clock read.
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Knobs for [`watch_run`]. `once` switches the SIGINT-blocking loop into a
/// bounded watchdog (`once_timeout`, default 60s). `background` is reserved
/// for a future systemd-style mode; v1 always foregrounds.
pub struct WatchOpts {
    pub once: bool,
    pub json_mode: bool,
    pub background: bool,
    /// Maximum time to wait in `once` mode before exiting cleanly. Defaults
    /// to `DEFAULT_ONCE_TIMEOUT` when `None`.
    pub once_timeout: Option<Duration>,
}

/// Distinct failure modes for `watch_run`. Each variant maps to a
/// distinct exit code per spec §5 ("0 ok / 1 config / 2 lock / 3
/// DB-schema / 4 notify init"). Anything that does not match a
/// specific bucket becomes [`WatchError::Other`], which bubbles to
/// `main()` and exits 1 (preserves the historic "default everything
/// else to exit 1" behavior for unclassified faults).
#[derive(Debug)]
pub enum WatchError {
    /// Vault lock could not be acquired — another watcher holds it.
    /// → exit 2.
    LockConflict(anyhow::Error),
    /// Brain DB open / schema / migration failure.
    /// → exit 3.
    Db(anyhow::Error),
    /// `notify` watcher could not be initialized (non-directory vault
    /// root, or `spawn_vault_watcher` returned an error).
    /// → exit 4.
    NotifyInit(anyhow::Error),
    /// Any other failure. Bubbles to main() → exit 1.
    Other(anyhow::Error),
}

impl WatchError {
    /// Stable exit code per the spec §5 contract.
    pub fn exit_code(&self) -> i32 {
        match self {
            WatchError::LockConflict(_) => 2,
            WatchError::Db(_) => 3,
            WatchError::NotifyInit(_) => 4,
            WatchError::Other(_) => 1,
        }
    }
}

impl std::fmt::Display for WatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WatchError::LockConflict(e) => write!(f, "vault lock conflict: {e}"),
            WatchError::Db(e) => write!(f, "brain.db error: {e}"),
            WatchError::NotifyInit(e) => write!(f, "notify init failure: {e}"),
            WatchError::Other(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for WatchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            WatchError::LockConflict(e)
            | WatchError::Db(e)
            | WatchError::NotifyInit(e)
            | WatchError::Other(e) => Some(e.as_ref()),
        }
    }
}

impl From<anyhow::Error> for WatchError {
    /// Any unclassified error becomes `Other`. Specific buckets are
    /// populated via the explicit constructor paths inside `run()` —
    /// do NOT rely on this From for `WatchError::Db` etc., because we
    /// want the call-site to be explicit about *why* an error belongs
    /// in a particular exit-code bucket (the spec distinguishes them).
    fn from(e: anyhow::Error) -> Self {
        WatchError::Other(e)
    }
}

/// Run the headless vault watcher.
///
/// Returns:
/// - `Ok(0)` on clean shutdown (SIGINT received in foreground mode, or
///   timeout elapsed in `--once` mode).
/// - `Ok(2)` when the vault lock could not be acquired (another watcher
///   already holds it).
/// - `Ok(3)` when the brain DB cannot be opened / its schema is bad.
/// - `Ok(4)` when the `notify` watcher cannot be initialized (vault
///   root missing or non-directory, or inotify/readdir/kqueue backend
///   refused).
/// - `Err(_)` for any other failure (config error, signal-thread
///   failure, etc.) — `main()` turns that into exit 1.
///
/// **JSON event contract (spec §6 — CodeRabbit review on PR #96 pass 3,
/// comment #12):** when `opts.json_mode` is true, this function emits
/// a `shutdown` event on EVERY outcome — clean (exit 0), classified
/// (exit 2/3/4), and unclassified (Err(_)). The pre-start classified
/// failures (lock conflict → 2, missing vault root → 4, non-directory
/// vault root → 4) emit `error` + `shutdown` with `path` carrying the
/// same brain/vault/pid summary as the start event would have (so
/// downstream consumers can pair them). This means a `start` event
/// never appears for pre-start failures — see the spec §6 consumer
/// contract for the trio (start → error → shutdown OR just error →
/// shutdown).
pub fn watch_run(opts: WatchOpts) -> Result<i32> {
    // Resolve brain/vault/pid identity up-front so the shutdown event
    // can carry the same summary as the start event. We do this even
    // when CURATED_VAULT_ROOT is unset so the failure-mode shutdown is
    // still meaningful (we render "vault=<unset>" in that case).
    // Capture `opts.json_mode` locally because `opts` is moved into
    // `run(opts)` below.
    let json_mode = opts.json_mode;
    let brain = crate::paths::resolve_brain_paths();
    let vault_root = std::env::var("CURATED_VAULT_ROOT").unwrap_or_else(|_| "<unset>".to_string());
    let pid = std::process::id();

    let summary = format!(
        "brain={} vault={} pid={}",
        brain.brain_dir.display(),
        vault_root,
        pid,
    );

    let result = run(opts);
    let (exit_code, final_err) = match result {
        Ok(()) => (0i32, None),
        Err(e @ WatchError::LockConflict(_))
        | Err(e @ WatchError::Db(_))
        | Err(e @ WatchError::NotifyInit(_)) => {
            eprintln!("{}", e);
            (e.exit_code(), None)
        }
        Err(WatchError::Other(e)) => (1, Some(e)),
    };

    if json_mode {
        // Emit shutdown on every outcome — see the docstring above.
        // For unclassified errors the "path" carries the same
        // brain/vault/pid summary; consumers match the error+shutdown
        // pair to identify the run.
        println!("{}", format_event("shutdown", &summary, now_ms()));
    }

    match final_err {
        Some(e) => Err(e),
        None => Ok(exit_code),
    }
}

/// Internal worker for [`watch_run`]. Returns `Result<(), WatchError>`
/// so the public entry point can translate the variant into a stable
/// exit code per spec §5.
fn run(opts: WatchOpts) -> Result<(), WatchError> {
    use crate::lock::VaultLock;

    let brain = crate::paths::resolve_brain_paths();
    let vault_root = std::env::var("CURATED_VAULT_ROOT").map_err(|e| {
        WatchError::Other(
            anyhow::Error::new(e).context("CURATED_VAULT_ROOT must be set to the vault root"),
        )
    })?;

    let vault_path = PathBuf::from(&vault_root);
    if !vault_path.exists() {
        return Err(WatchError::NotifyInit(anyhow::anyhow!(
            "configured vault path does not exist: {}",
            vault_path.display()
        )));
    }
    if !vault_path.is_dir() {
        // notify backends differ on whether they refuse a non-directory
        // upfront (Windows/macOS do; Linux inotify happens to allow it
        // for single files but can't recursively enumerate). Treat a
        // non-directory vault root as a notify-init failure so callers
        // see a deterministic exit-4 regardless of platform.
        return Err(WatchError::NotifyInit(anyhow::anyhow!(
            "vault root must be a directory (got non-directory): {}",
            vault_path.display()
        )));
    }

    // Probe the brain DB up-front so a corrupt or unreadable file surfaces
    // as exit 3 instead of being swallowed inside the per-event callback.
    // The watcher loop will reopen on every event regardless; this is
    // purely a fail-fast gate. Execute a trivial `SELECT 1` against the
    // freshly opened connection so corruption in the file header (SQLite
    // accepts an open-with-create against garbage bytes without complaint;
    // it only surfaces the error when you try to read) is caught here.
    let brain_for_cb = crate::write::Brain {
        paths: brain.clone(),
    };
    {
        let probe = crate::write::open_rw(&brain_for_cb)
            .map_err(|e| WatchError::Db(e.context("open brain.db for watcher startup")))?;
        probe.execute_batch("SELECT 1;").map_err(|e| {
            WatchError::Db(
                anyhow::Error::new(e).context("brain.db schema probe failed at watcher startup"),
            )
        })?;
        // Issue #211 (final-review finding): the per-event connections
        // opened in the callback below are raw — `open_rw` never migrates,
        // by design (cheap reopen per event). But their Remove/NotFound
        // branches now run `queries::delete_document`, whose FIRST
        // statement inserts into the V23 `curated_proposal_deleted_sources`
        // table. On a brain.db last touched by a pre-V23 build that table
        // doesn't exist yet, so the first Remove/vanished event after an
        // upgrade would fail with "no such table" and the delete would be
        // dropped until some migrating open touched the file. Run the
        // rootless migrate on the probe connection: the V23 DDL is ungated
        // (CREATE TABLE IF NOT EXISTS on every migrate), so it lands the
        // table without needing a vault root — exactly the pattern the V23
        // design prescribes. The other `open_rw` callers (`ct wiki forget`,
        // `ct evidence regrade`) never touch the V23 table and fail loudly
        // on error, so the watcher — the only caller that swallows
        // per-event errors — is the fix point.
        //
        // Pass the brain.db directory, never `None`: a watcher can be the
        // first migrating open of an old brain, and `db_dir` gates the V18
        // repair's `repair-export-186/` backup and the V20 regrade export.
        // Same argument the MCP server passes (`mcp_server.rs`).
        tauri_app_lib::db::connection::migrate_open_db(&probe, brain.db_path.parent()).map_err(
            |e| WatchError::Db(e.context("brain.db migration failed at watcher startup")),
        )?;
        // Activate the instr1 embed scheme on open so the watcher's
        // instr1-stamped writes are visible to scheme-filtered readers
        // (#414). Errors are logged inside the
        // helper and must not fail startup.
        let _ = tauri_app_lib::db::connection::activate_scheme_on_open(&probe, &brain.config_path);
    }

    let lock = match VaultLock::acquire(&brain.brain_dir) {
        Ok(l) => l,
        Err(e) => return Err(WatchError::LockConflict(e)),
    };

    if opts.json_mode {
        // Start-event "path" is a synthetic context string per the
        // drift-fixups plan step 1.5: the original {event, brain, vault,
        // pid} payload collapses into the spec §6 {kind, path, ts_ms}
        // schema by reusing the `path` slot for a human-readable
        // brain/vault/pid summary. `kind=start`, `ts_ms=now_ms()`.
        println!(
            "{}",
            format_event(
                "start",
                &format!(
                    "brain={} vault={} pid={}",
                    brain.brain_dir.display(),
                    vault_root,
                    std::process::id()
                ),
                now_ms()
            )
        );
    } else {
        eprintln!(
            "ct watch v0.2.0 | brain={} | vault={} | lock={}/.curated_thoughts.lock (held)",
            brain.brain_dir.display(),
            vault_root,
            brain.brain_dir.display()
        );
    }

    let handle = crate::watcher::spawn_vault_watcher(vault_path.clone(), move |event| {
        let conn = match crate::write::open_rw(&brain_for_cb) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("[watch] db open failed: {}", e);
                return;
            }
        };
        let mut conn = conn;
        let path = match &event {
            crate::watcher::VaultEvent::Added(p)
            | crate::watcher::VaultEvent::Modified(p)
            | crate::watcher::VaultEvent::Deleted(p) => p,
        };
        let event_kind = match &event {
            crate::watcher::VaultEvent::Added(_) => {
                notify::EventKind::Create(notify::event::CreateKind::Any)
            }
            crate::watcher::VaultEvent::Modified(_) => {
                notify::EventKind::Modify(notify::event::ModifyKind::Any)
            }
            crate::watcher::VaultEvent::Deleted(_) => {
                notify::EventKind::Remove(notify::event::RemoveKind::Any)
            }
        };
        // `None`: `watch_run` requires CURATED_VAULT_ROOT (line 1086) and
        // the env fallback is the established mechanism for `ct watch`.
        if let Err(e) = enqueue_vault_event(&mut conn, event_kind, Path::new(path), None) {
            eprintln!("[watch] enqueue failed for {}: {}", path, e);
            return;
        }
        if opts.json_mode {
            // JSON event line → stdout (cron-friendly). The spec §6
            // vocabulary maps Deleted → "removed" (the watcher enum
            // uses "deleted" but the spec wire vocabulary uses
            // "removed" — see plan step 1.5 ruling). All other kinds
            // pass through unchanged.
            let kind = match event {
                crate::watcher::VaultEvent::Added(_) => "added",
                crate::watcher::VaultEvent::Modified(_) => "modified",
                crate::watcher::VaultEvent::Deleted(_) => "removed",
            };
            println!("{}", format_event(kind, path, now_ms()));
        } else {
            eprintln!(
                "[watch] {} {}",
                match event {
                    crate::watcher::VaultEvent::Added(_) => "+",
                    crate::watcher::VaultEvent::Modified(_) => "~",
                    crate::watcher::VaultEvent::Deleted(_) => "-",
                },
                path
            );
        }
    })
    .map_err(|e| WatchError::NotifyInit(e.context("spawn vault watcher")))?;

    if opts.once {
        let timeout = opts.once_timeout.unwrap_or(DEFAULT_ONCE_TIMEOUT);
        let started = std::time::Instant::now();
        loop {
            if started.elapsed() >= timeout {
                break;
            }
            std::thread::sleep(WATCH_SIGNAL_POLL);
        }
    } else {
        // Foreground: block until SIGINT. We use tokio::signal::ctrl_c() via
        // a tiny dedicated thread + atomic flag — see `wait_for_sigint`.
        // CodeRabbit review on PR #96 (review pass 2): the previous
        // `let term = wait_for_sigint()?; let _ = term;` was dead — the
        // Arc<AtomicBool> returned has no other readers once the
        // signal-thread has set and exited. We just call for its
        // side-effect (block until SIGINT) and let the value drop on
        // the next line.
        wait_for_sigint()?;
    }

    // IMPORTANT ordering: stop the watcher BEFORE releasing the lock.
    // CodeRabbit review on PR #96 (pass 3 comment #13): the previous
    // `drop(lock); handle.stop();` sequence released the lock first,
    // letting a second process acquire it while the watcher thread was
    // still alive and enqueueing events. Rust drops bindings in REVERSE
    // declaration order (handle is declared at line 826, lock at 793),
    // so the natural scope-end drop would also drop the lock first —
    // wrapping the join in an inner scope fixes that.
    {
        handle.stop();
        drop(lock);
    }
    // NOTE: the `shutdown` JSON event is emitted by the public
    // `watch_run` wrapper (line ~780), NOT here — emitting in both
    // places would double-fire. The wrapper runs once per `ct watch`
    // invocation, regardless of the outcome (clean / classified /
    // unclassified). CodeRabbit review on PR #96 pass 3, comment #12.
    Ok(())
}

/// Spawn a background thread that waits for SIGINT (Ctrl-C) via
/// `tokio::signal::ctrl_c()`, flipping an `AtomicBool` that the caller can
/// poll. Returns the flag (already flipped to `true` once SIGINT arrives).
///
/// We can't block the main thread directly on `tokio::signal::ctrl_c().await`
/// without a tokio runtime handle, and `watch_run` is intentionally
/// synchronous (clap dispatch is sync). This shim keeps the dependency
/// surface tiny — just `tokio::signal` — instead of pulling in `ctrlc` or a
/// dedicated `signal-hook` runtime.
///
/// **Failure-mode contract (CodeRabbit review on PR #96):** if the
/// signal-thread spawn fails, the runtime fails to build, or `ctrl_c()`
/// itself returns an error, the `fatal` flag is set to `Some(msg)` so the
/// caller surfaces the failure as an exit-1 (`Other`) instead of hanging
/// forever. The previous implementation swallowed those errors via
/// `eprintln!` + `return;` and then polled `term` indefinitely — meaning
/// any signal-stack init failure made `ct watch` a non-responding
/// foreground daemon.
fn wait_for_sigint() -> Result<Arc<AtomicBool>> {
    let term = Arc::new(AtomicBool::new(false));
    let term_signal = term.clone();
    // Fatal flag: written from the signal thread on startup failure, read
    // from the main thread's poll loop. `None` means "still starting or
    // SIGINT not yet fired"; `Some(msg)` means "fatal — surface to user".
    let fatal: Arc<std::sync::Mutex<Option<String>>> = Arc::new(std::sync::Mutex::new(None));
    let fatal_signal = fatal.clone();
    std::thread::Builder::new()
        .name("ct-watch-sigint".into())
        .spawn(move || {
            // Build a one-off current-thread runtime just for the signal
            // future. The runtime is dropped when this closure returns,
            // but the signal future has already completed by then.
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    *fatal_signal.lock().unwrap() =
                        Some(format!("failed to start signal runtime: {e}"));
                    return;
                }
            };
            rt.block_on(async {
                if let Err(e) = tokio::signal::ctrl_c().await {
                    *fatal_signal.lock().unwrap() = Some(format!("ctrl_c failed: {e}"));
                    return;
                }
                term_signal.store(true, Ordering::SeqCst);
            });
        })
        .context("spawn sigint watcher thread")?;

    // Spin on the flag until the watcher thread sets it (or, in practice,
    // until Ctrl-C fires). Same poll cadence as the once-mode loop.
    while !term.load(Ordering::SeqCst) {
        std::thread::sleep(WATCH_SIGNAL_POLL);
        if let Some(msg) = fatal.lock().unwrap().clone() {
            // Surface as `WatchError::Other` so main() exits 1 with the
            // signal-thread diagnostic instead of hanging forever.
            return Err(anyhow::anyhow!(msg));
        }
    }
    Ok(term)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

// TempDir is referenced in tests; we use the `tempfile` crate already in
// dev-dependencies. Imported here so the use-statement doesn't have to live
// in every test fn.
// ---------------------------------------------------------------------------
// `ct evidence regrade` (issue #186 §2.4) — idempotent manual recovery for
// the V20 migration. Calls the SAME lib fn the migration gate calls, so the
// manual path can never drift from the automatic one.
// ---------------------------------------------------------------------------

/// `ct evidence regrade` — re-run the V20 re-grade on demand.
///
/// `--yes` gates the destructive phase (export + purge); without it, the
/// command refuses with a summary of what WOULD run. On success prints the
/// same `report line` shape the migration gate prints so grepping a brain's
/// history finds both runs.
///
/// `allow_bulk` (Task 10, spec §10): skips the bulk-deletion breaker for this
/// ONE run — the only sanctioned way to exceed the budget after an operator
/// has verified the deletion is intended.
pub fn evidence_regrade_cmd(yes: bool, allow_bulk: bool) -> Result<i32> {
    if !yes {
        let brain = crate::write::resolve()?;
        eprintln!(
            "refusing: `ct evidence regrade` would re-grade, export and purge \
             unanchored librarian facts in {} (a destructive write). Pass --yes \
             to proceed.",
            brain.paths.db_path.display()
        );
        return Ok(1);
    }
    let brain = crate::write::resolve()?;
    let conn = crate::write::open_rw(&brain)?;
    // Migrate-first (PR #336 T4 M3): the regrade purge scan names
    // `adjudication_hold` (V29); a pre-V29 brain must be brought current
    // before the scan prepares (same pattern as the graph reanchor cmd).
    tauri_app_lib::db::connection::migrate_open_db(&conn, brain.paths.db_path.parent())?;
    let now_ms = tauri_app_lib::db::commit::ms_now();
    let report = tauri_app_lib::db::evidence_regrade::regrade_unanchored_opts(
        &conn,
        Some(
            brain
                .paths
                .db_path
                .parent()
                .unwrap_or(std::path::Path::new(".")),
        ),
        now_ms,
        tauri_app_lib::db::evidence_regrade::RegradeOpts { allow_bulk },
    )?;
    println!(
        "[ct::regrade] #186 V20: regraded_anchored={} exported={} purged={} skipped_destructive={}",
        report.regraded_anchored, report.exported, report.purged, report.skipped_destructive
    );
    // A skipped destructive phase is a FAILURE for scripting purposes (PR
    // #201 review finding 5): this command is the documented, idempotent
    // recovery every V20 skip WARN names, and cron/scripts treat exit 0 as
    // "the purge ran". Exit non-zero so the doomed rows' survival is
    // discoverable without parsing stderr.
    if report.skipped_destructive {
        eprintln!(
            "refusing to report success: the destructive phase was SKIPPED \
             (blocked export dir, pathless DB, or brain-incomplete) — doomed \
             rows survive un-exported; fix the cause and re-run"
        );
        return Ok(1);
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// `ct evidence re-anchor` — quote-text recovery for boundary-shift orphaned
// evidence hashes. Non-destructive by construction (rows are UPDATED, never
// deleted; no breaker interaction) but still a brain write, so it follows the
// regrade gating convention: without --yes, a dry-run summary and exit 1.
// ---------------------------------------------------------------------------

/// `ct evidence re-anchor` — re-anchor dead evidence hashes to current chunks.
pub fn evidence_reanchor_cmd(yes: bool) -> Result<i32> {
    let brain = crate::write::resolve()?;
    // Migrate-first, DELIBERATELY split by arm (PR #336 T4 delta M2, refined
    // delta-2 M1): both evidence scans name `adjudication_hold` (V29), and
    // `COALESCE` does not rescue a missing column — so every arm ensures the
    // V29 column. But NEITHER arm may run the full ladder up front: the V20
    // block export-then-purges `unanchored = 1 AND hold = 0` stock, and this
    // command is the pre-purge RESCUE — spec §2 orders re-anchor BEFORE any
    // purge. The `--yes` arm therefore runs the full ladder only AFTER the
    // re-anchor apply returns, so the V20 purge sees the post-rescue stock.
    //
    // T4 delta-3 m5: the dry run is a read-only command, so the ensure takes
    // the write lock ONLY when the column is actually missing (read-only
    // probe first — the same unlocked-pre-check → lock-only-when-pending
    // house pattern V29 itself uses). A steady-state dry run is now fully
    // read-only; a pre-V29 brain still gets its one-time idempotent DDL, and
    // a pre-V18 brain gets ensure's clear "nothing to rescue yet" error.
    let probe_conn = crate::write::open_ro(&brain)?;
    let column_present = tauri_app_lib::db::connection::v29_hold_column_present(&probe_conn)?;
    drop(probe_conn);
    if !column_present {
        let mw = crate::write::open_rw(&brain)?;
        tauri_app_lib::db::connection::ensure_v29_adjudication_hold(&mw)?;
    }
    if !yes {
        let conn = crate::write::open_ro(&brain)?;
        let report = tauri_app_lib::db::evidence_reanchor::re_anchor(&conn, false, None)?;
        eprintln!(
            "refusing: `ct evidence re-anchor` would rewrite evidence hashes in {} \
             (a brain write). Dry-run: examined={} already_anchored={} dead_items={} \
             reanchored={} straddle_rescued={} ambiguous={} unresolved={} hash_mismatch={} \
             regrounded={} still_unanchored={} \
             flag_writes: {} handoff(s), {} clear(s); hold_writes: {} set(s), {} clear(s). \
             Pass --yes to apply.",
            brain.paths.db_path.display(),
            report.entries_examined,
            report.entries_already_anchored,
            report.items_dead,
            report.items_reanchored,
            report.items_straddle_rescued,
            report.items_ambiguous,
            report.items_unresolved,
            report.items_hash_mismatch,
            report.entries_regrounded,
            report.entries_still_unanchored,
            report.flag_handoffs_planned,
            report.flag_clears_planned,
            report.hold_sets_planned,
            report.hold_clears_planned
        );
        if !report.items_flagged_detail.is_empty() {
            eprintln!("[ct::reanchor] dry-run adjudication queue (entry_id kind #item):");
            for (entry_id, kind, item_idx) in &report.items_flagged_detail {
                eprintln!("  {} {} #{}", entry_id, kind, item_idx);
            }
        }
        if !report.items_straddle_detail.is_empty() {
            eprintln!(
                "[ct::reanchor] straddle rescues (entry_id #item) — anchored to the prefix chunk:"
            );
            for (entry_id, item_idx) in &report.items_straddle_detail {
                eprintln!("  {} #{}", entry_id, item_idx);
            }
        }
        return Ok(1);
    }
    let conn = crate::write::open_rw(&brain)?;
    let report =
        tauri_app_lib::db::evidence_reanchor::re_anchor(&conn, true, Some(&brain.paths.db_path))?;
    // Post-rescue ladder (PR #336 T4 delta-2 M1): NOW that re-anchor has
    // rescued everything recoverable, bring the schema fully current — the
    // V20 block's purge (if this brain was still below 20) sees only the
    // post-rescue stock, preserving the spec §2 ordering.
    tauri_app_lib::db::connection::migrate_open_db(&conn, brain.paths.db_path.parent())?;
    if let Some(b) = &report.backup_path {
        eprintln!("[ct::reanchor] backup={}", b);
    }
    println!(
        "[ct::reanchor] entries_examined={} already_anchored={} reanchored_items={} \
         straddle_rescued={} ambiguous={} unresolved={} hash_mismatch={} regrounded={} still_unanchored={} \
         race_skipped={} flag_handoffs={} flag_clears={} hold_sets={} hold_clears={}",
        report.entries_examined,
        report.entries_already_anchored,
        report.items_reanchored,
        report.items_straddle_rescued,
        report.items_ambiguous,
        report.items_unresolved,
        report.items_hash_mismatch,
        report.entries_regrounded,
        report.entries_still_unanchored,
        report.entries_race_skipped,
        report.flag_handoffs_planned,
        report.flag_clears_planned,
        report.hold_sets_planned,
        report.hold_clears_planned
    );
    if !report.items_flagged_detail.is_empty() {
        eprintln!("[ct::reanchor] items left flagged (entry_id kind #item) — adjudication queue:");
        for (entry_id, kind, item_idx) in &report.items_flagged_detail {
            eprintln!("  {} {} #{}", entry_id, kind, item_idx);
        }
    }
    if !report.items_straddle_detail.is_empty() {
        eprintln!(
            "[ct::reanchor] straddle rescues (entry_id #item) — anchored to the prefix chunk:"
        );
        for (entry_id, item_idx) in &report.items_straddle_detail {
            eprintln!("  {} #{}", entry_id, item_idx);
        }
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// hvg Task 5: `ct proposals review` — the interactive review loop
// ---------------------------------------------------------------------------

use tauri_app_lib::db::commit::{log_agent_access_checked_with_summary, ResolveAudit};
use tauri_app_lib::db::proposals_review::{
    os_account, pending_review_queue, review_approve_with, review_reject_with, ReviewOptions,
};

/// Default reason recorded when a reviewer rejects without typing one.
/// Re-exported from the review core so the CLI and the MCP decide tool cannot
/// drift to different wording for the same decision.
pub use tauri_app_lib::db::proposals_review::DEFAULT_REJECT_REASON;

/// Reviewer identity: the operator's OS account, or a stable fallback for
/// headless environments that name none.
pub fn cli_reviewer() -> String {
    os_account().unwrap_or_else(|| "cli-operator".to_string())
}

/// The CLI review audit record (PR #441 §7.4): every CLI resolution —
/// approve or reject — writes ONE in-transaction `curated_agent_log` row,
/// so an agent-tier queue drain is visible and reviewable after the fact.
/// The `ct wisdom areas rename` single-row precedent is the sanctioned CLI
/// writer shape; the row rides the resolution transaction.
fn review_resolve_audit() -> ResolveAudit {
    ResolveAudit {
        client: "cli".to_string(),
        tool: "proposals_review".to_string(),
        operation: "write".to_string(),
    }
}

/// Run one review decision through the shared resolver with the CLI audit
/// attached. Split out of the TTY-gated loop so tests can drive a decision
/// without a terminal: `y` approves (agent tier + reviewed_by + audit row,
/// with the caller-preloaded embed profile), `n` rejects with the default
/// reason (same audit row). Any other decision is a loop-contract violation.
/// Public only for the integration tests; the interactive loop is the sole
/// production caller and stays behind the Human Verification Gate.
pub fn run_review_decision(
    conn: &mut rusqlite::Connection,
    decision: &str,
    pid: &str,
    reviewer: &str,
    embed_profile: Option<tauri_app_lib::embedder::EmbedProfile>,
) -> Result<tauri_app_lib::db::proposals_review::ReviewOutcome> {
    let audit = review_resolve_audit();
    match decision {
        "y" => review_approve_with(
            conn,
            pid,
            reviewer,
            ReviewOptions {
                embed_profile,
                audit: Some(audit),
                ..Default::default()
            },
        ),
        "n" => review_reject_with(
            conn,
            pid,
            reviewer,
            DEFAULT_REJECT_REASON,
            ReviewOptions {
                audit: Some(audit),
                ..Default::default()
            },
        ),
        other => {
            anyhow::bail!("unknown review decision {other:?} — review loop contract violation")
        }
    }
}

/// The Human Verification Gate refusal — byte-identical contract (spec
/// §9.1): tests and any message-matching depend on this exact string, and
/// it is what the operator sees on EVERY refused path, regardless of
/// whether the audit row could be written.
pub(crate) const PROPOSALS_REVIEW_REFUSAL: &str = "ct proposals review requires an interactive terminal (the Human Verification Gate is human-at-keyboard); piped/redirected stdin is refused";

/// `ct proposals review` — walk the pending queue oldest-first, render one
/// compact card per proposal, and read a decision from stdin:
///
/// - `y` approve  (resolves at AGENT tier and stamps reviewed_by — the
///   `user_confirmed` human stamp is app-only, spec §3.7-A)
/// - `n` reject   (review_reject_with the default reason)
/// - `d` show     (render the full detail card — the extended `show` render)
/// - `s` skip     (leave pending, move to the next proposal; skipped ids are
///   remembered for this session so the loop cannot re-prompt on the same head)
/// - `q` quit     (leave the remaining queue pending; exit 0)
///
/// EOF is treated as `q`. An empty queue prints `0 pending` and exits 0 —
/// review is a success even when there is nothing to do. A queue emptied only
/// by skips reports the skipped count instead (those rows are still pending).
pub fn proposals_review_cmd() -> Result<()> {
    // Human Verification Gate: human-at-keyboard by definition. Fail-closed
    // against piped stdin (`yes y | ct proposals review`). Hygiene, not
    // authentication — a PTY-allocating agent defeats is_terminal(); the
    // real boundary is INTENT rule 1 (agent conduct) plus the audit trail.
    // Bounded harm (PR #441, D12): a bypassing agent gets agent-tier
    // resolutions attributed to the OS account — it can NEVER stamp
    // `user_confirmed` (app-only, spec §3.7-A) and, since the guardrail-2a
    // decoupling, can never clear the app's `signature_list`. Every refusal
    // and every resolution below writes a `curated_agent_log` row
    // (D12: "log refused attempts") — best-effort, with the audit failure
    // disclosed on stderr (§7.3 as amended); routed-guard refusals are
    // NOT logged (spec §7.6 item 5).
    if !std::io::stdin().is_terminal() {
        let paths = retrieval::resolve_brain_paths();
        // Precondition: never CREATE a brain from a refusal. If the DB file
        // does not exist yet there is nothing to audit into, and opening a
        // fresh path here would litter a brand-new brain.db (owner-approved
        // edge case, PR #441 review note 2). An existing file opens as-is.
        //
        // The audit write is BEST-EFFORT with loud disclosure (spec §7.3,
        // as amended on T1.5 rung-1 review): an unmigrated brain (no
        // `curated_agent_log` table) or a locked DB must NOT replace the
        // operator-facing refusal with an insert error — the GATE stays
        // fail-closed with the byte-identical message, only the log row is
        // lost, and the loss is named on stderr.
        if paths.db_path.exists() {
            let audit_result = (|| {
                let conn = rusqlite::Connection::open(&paths.db_path)?;
                log_agent_access_checked_with_summary(
                    &conn,
                    "cli",
                    "proposals_review_gate",
                    None,
                    "write",
                    Some("piped/redirected stdin refused (is_terminal=false)"),
                )
            })();
            if let Err(audit_error) = audit_result {
                eprintln!("warning: refused-attempt audit row not written ({audit_error:#})");
            }
        }
        anyhow::bail!(PROPOSALS_REVIEW_REFUSAL);
    }
    let paths = retrieval::resolve_brain_paths();
    let mut db = AppDb::open_with_config(&paths.db_path, &paths.config_path)?;
    let reviewer = cli_reviewer();
    let mut skipped: std::collections::HashSet<String> = std::collections::HashSet::new();
    loop {
        let queue = pending_review_queue(&db.0, "pending", 1_000)?;
        // Skip-advance: `s` mutates nothing, so re-taking queue.first()
        // forever would re-prompt on the same proposal. Select the first
        // queue item this session has not skipped yet; when every remaining
        // item was skipped, the session is done.
        let Some(head) = queue
            .iter()
            .find(|item| !skipped.contains(&item.proposal_id))
        else {
            // Distinguish "the queue is empty" from "every remaining proposal
            // was skipped this session": the latter leaves rows pending in the
            // database, so reporting `0 pending` there would be a lie.
            if skipped.is_empty() {
                println!("0 pending");
            } else {
                println!(
                    "0 unskipped proposals left this session ({} skipped, still pending)",
                    skipped.len()
                );
            }
            return Ok(());
        };
        let pid = head.proposal_id.clone();
        print_review_card(head);
        let decision = loop {
            print!("Review {pid} [y/n/d/s/q]? ");
            use std::io::Write;
            std::io::stdout().flush()?;
            let mut line = String::new();
            if std::io::stdin().read_line(&mut line)? == 0 {
                println!("(eof) leaving the remaining queue pending");
                return Ok(());
            }
            match line.trim() {
                "y" | "n" | "d" | "s" | "q" => break line.trim().to_string(),
                other => {
                    println!("unrecognized answer {other:?} — use y/n/d/s/q");
                }
            }
        };
        match decision.as_str() {
            "y" | "n" => {
                // Write-time entry embedding on approve, best-effort and
                // matching `approve_one_on`: without it an approved `fact_add`
                // lands with a NULL blob and stays invisible to semantic
                // retrieval until an unrelated sweep runs.
                let embed_profile = if decision == "y" {
                    retrieval::load_embed_profile(&paths.config_path).ok()
                } else {
                    None
                };
                match run_review_decision(&mut db.0, &decision, &pid, &reviewer, embed_profile) {
                    Ok(outcome) => print_review_outcome(&outcome),
                    Err(e) => {
                        let verb = if decision == "y" { "approve" } else { "reject" };
                        report_decision_error(&pid, verb, &e, &mut skipped)
                    }
                }
            }
            "d" => match get_proposal_detail(&db.0, &pid) {
                Ok(Some(detail)) => print_proposal_detail(&detail),
                Ok(None) => println!("(detail unavailable)"),
                // A failed read must not end the session either — the queue
                // head is still reviewable without its detail card.
                Err(e) => println!("(detail unavailable: {e})"),
            },
            "s" => {
                skipped.insert(pid.clone());
                println!("skipped {pid} (still pending)");
            }
            "q" => {
                println!("leaving the remaining queue pending");
                return Ok(());
            }
            _ => unreachable!("decision validated above"),
        }
    }
}

/// Report a failed decision and advance past its proposal.
///
/// One proposal failing must not end the review session: a concurrent desktop
/// or ingest process can resolve or supersede the queue head between the card
/// being printed and the keypress landing, and the operator still has the rest
/// of the queue to get through. The failed id joins the session's skip set so
/// the loop moves on instead of re-prompting on a head it cannot resolve.
fn report_decision_error(
    proposal_id: &str,
    action: &str,
    err: &anyhow::Error,
    skipped: &mut std::collections::HashSet<String>,
) {
    println!("could not {action} {proposal_id}: {err}");
    // Neutral wording (PR #201 review): the error may BE "no longer pending"
    // (a concurrent desktop/ingest process resolved or superseded the queue
    // head between the card printing and the keypress landing), so asserting
    // the row was left pending can contradict the database.
    println!("(decision not applied by this command; moving on)");
    skipped.insert(proposal_id.to_string());
}

fn print_review_card(item: &tauri_app_lib::db::proposals_review::PendingReviewItem) {
    println!("================================================================");
    println!("{}\t{}\t{}", item.proposal_id, item.kind, item.created_at);
    // PR #441 T4 review item 3: routed rows are undecidable off-app — say
    // so BEFORE the operator presses y/n and hits the refusal.
    if item.routed {
        println!(
            "ROUTED CORRECTION — a person's decision: review and sign it in the Curated Thoughts desktop app (approve/reject here will refuse)"
        );
    }
    println!(
        "proposed_name: {}",
        item.proposed_name.as_deref().unwrap_or("-")
    );
    println!(
        "items: {}  evidence chunks: {}",
        item.item_count, item.evidence_chunks
    );
    for doc in &item.source_docs {
        println!("source: {doc}");
    }
    for doc in &item.deleted_source_docs {
        println!("deleted source: {doc}");
    }
    // Spec D3 (#211): the stranded condition is the empty LIVE source list
    // alone — it also fires for pre-V23 proposals with no recorded names.
    // The operator must see the skip-facts consequence before choosing `y`.
    if item.source_docs.is_empty() {
        println!("{STRANDED_WARNING}");
    }
}

/// Spec D3 (#211) stranded-proposal warning. Same copy as the Review desk's
/// `STRANDED_MARKER` (`src/lib/reviewQueue.ts`).
const STRANDED_WARNING: &str =
    "All sources deleted — approving will skip facts unless a source returns at its original path.";

/// Report the PERSISTED outcome, never the requested decision: an approval
/// whose items hit the summary-update conflict path lands as `partial` (or
/// `rejected`), and printing a hard-coded verb would contradict the database.
fn print_review_outcome(outcome: &tauri_app_lib::db::proposals_review::ReviewOutcome) {
    // NOT a `// codeql[...]` suppression: inline suppression does NOT work
    // for Rust (see ct.rs revoke_link — "do not re-add it"), and the CodeQL
    // alert this statement raises is a known false positive to be dismissed
    // post-merge, like wisdom.rs #8. Rationale for keeping the print:
    // `reviewed_by` is the operator's own OS account echoed to that same
    // operator's terminal — displaying reviewer attribution is the entire
    // purpose of the Human Verification Gate (`curated_proposals.reviewed_by`).
    println!(
        "{} {}: committed={} conflicts={} reviewed_by={}",
        outcome.status,
        outcome.proposal_id,
        outcome.committed,
        outcome.conflicts.len(),
        outcome.reviewed_by
    );
    for item_id in &outcome.conflicts {
        println!("conflict: {item_id}");
    }
}

/// Render a full [`tauri_app_lib::db::proposals::ProposalDetail`] — the
/// extended card shared by `proposals show` (text mode) and the review
/// loop's `d` verb. Per item: payload plus each hydrated evidence chunk's
/// quote, line range and source doc path.
pub fn print_proposal_detail(detail: &tauri_app_lib::db::proposals::ProposalDetail) {
    println!("{}\t{}", detail.id, detail.created_at);
    println!(
        "kind: {}",
        serde_json::to_value(detail.kind)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| format!("{:?}", detail.kind))
    );
    println!(
        "proposed_name: {}",
        detail.proposed_name.as_deref().unwrap_or("-")
    );
    for p in &detail.source_doc_paths {
        println!("source: {p}");
    }
    for p in &detail.deleted_source_paths {
        println!("deleted source: {p}");
    }
    // Spec D3 (#211): the review loop's `d` verb reaches this card before
    // `y`, so it repeats `print_review_card`'s warning. Only a pending
    // proposal can still be approved; `show` also renders resolved ones.
    if detail.status == "pending" && detail.source_doc_paths.is_empty() {
        println!("{STRANDED_WARNING}");
    }
    println!("{} item(s)", detail.items.len());
    for item in &detail.items {
        println!(
            "  {}\t{}",
            item.id,
            serde_json::to_string(&item.payload).unwrap_or_else(|_| "<payload>".into())
        );
        for ev in &item.evidence {
            match (&ev.start_line, &ev.end_line) {
                (Some(s), Some(e)) => println!(
                    "    evidence: L{s}-{e} {}",
                    ev.doc_path.as_deref().unwrap_or("(deleted source)")
                ),
                _ => println!(
                    "    evidence: {}",
                    ev.doc_path.as_deref().unwrap_or("(deleted source)")
                ),
            }
            println!("    quote: {}", ev.quote);
        }
    }
}

// ---------------------------------------------------------------------------
// Task 9 (spec 2026-11-14-areas §12, rev 12): `ct wisdom areas rename`
// ---------------------------------------------------------------------------

/// `ct wisdom areas rename --hub <entity id> <old> <new> [--yes]`.
///
/// Dry-run DEFAULT: without `--yes`, the preview (hub, old → new, affected
/// row count) prints and NOTHING is written; `--yes` executes. All guardrails
/// (unknown hub listing every configured key, dead/colliding hub, `new` not
/// defined by the hub's areas file, zero matching rows) live in
/// `tauri_app_lib::db::areas_rename::areas_rename` — the CLI is the thin
/// open-brain + config-load + print shell. Errors exit nonzero (refuse,
/// never degrade).
pub fn wisdom_areas_rename_cmd(hub: &str, old: &str, new: &str, yes: bool) -> Result<i32> {
    use tauri_app_lib::config::BrainConfig;
    use tauri_app_lib::db::areas_rename::areas_rename;

    let paths = tauri_app_lib::retrieval::resolve_brain_paths();
    if !paths.db_path.exists() {
        anyhow::bail!(
            "brain.db not found at {} — run ingest first",
            paths.db_path.display()
        );
    }
    // Gauntlet fix 8: a DRY RUN must not mutate the database — that includes
    // the SCHEMA. `migrate_brain_db` writes (user_version bumps, ALTERs), so
    // it runs ONLY on the execute path. The preview opens the db READ-ONLY
    // and inspects it as-is; a schema too old to answer the preview bails
    // with an actionable error instead of being silently migrated.
    if yes {
        tauri_app_lib::db::connection::migrate_brain_db(&paths.db_path);
    }
    let flags = if yes {
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let conn = rusqlite::Connection::open_with_flags(&paths.db_path, flags)
        .map_err(|e| anyhow::anyhow!("open {}: {e}", paths.db_path.display()))?;
    let _ = conn.busy_timeout(std::time::Duration::from_secs(5));

    // #367 item 2: the LENIENT loader is safe here. This command never
    // writes the config back: it reads `wisdom` only, and `areas_rename`
    // writes database rows only. So a block the lenient loader resets to
    // its default cannot persist. The lenient report keeps the reason the
    // strict loader's fallback discards.
    let cfg_report = BrainConfig::load_lenient(&paths)
        .map_err(|e| anyhow::anyhow!("load brain config {}: {e}", paths.config_path.display()))?;
    for d in &cfg_report.diagnostics {
        eprintln!(
            "config: {}",
            tauri_app_lib::config::redact_wisdom_dup_drop_dir(d)
        );
    }
    let Some(wisdom) = cfg_report.config.wisdom.as_ref() else {
        if cfg_report.config.raw_wisdom.is_some() {
            anyhow::bail!(
                "rename refused: the wisdom block in {} did not load (see the config: \
                 lines above); fix the block, then retry",
                paths.config_path.display()
            );
        }
        anyhow::bail!(
            "rename refused: wisdom.areas_paths is not configured in {} — there is no hub \
             to rename against",
            paths.config_path.display()
        );
    };

    let report = match areas_rename(&conn, wisdom, hub, old, new, yes) {
        Ok(r) => r,
        // Gauntlet fix 8: dry-run on a pre-V30 (or otherwise too-old) db
        // cannot be answered — bail with the actionable upgrade hint rather
        // than migrating underneath the preview.
        Err(e)
            if !yes
                && (format!("{e:#}").contains("no such table")
                    || format!("{e:#}").contains("no such column")) =>
            anyhow::bail!(
                "rename preview impossible: {} schema is too old for the areas preview \
                 (missing tables or columns) — run `ct ingest --yes` (or migrate) to bring brain.db \
                 up to date, then retry",
                paths.db_path.display()
            ),
        Err(e) => return Err(e),
    };
    if report.executed {
        println!(
            "renamed {} fact row(s) on hub {}: {} -> {}",
            report.rows, report.hub, report.old, report.new
        );
    } else {
        println!(
            "dry-run: hub {}: {} -> {} would rename {} fact row(s); pass --yes to execute",
            report.hub, report.old, report.new, report.rows
        );
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// Task T2 (spec 2026-12-06-lane5-kind-tagging §A): `ct wisdom kind set`
// ---------------------------------------------------------------------------

/// `ct wisdom kind set --id <fact_id>… (--kind <slug> | --clear) [--yes] [--json]`.
///
/// Thin shell in the `wisdom_areas_rename_cmd` pattern (gauntlet fix 8): a
/// DRY RUN must not mutate the database — including SCHEMA — so
/// `migrate_brain_db` runs ONLY on the execute path, and the preview opens
/// the db READ-ONLY; a schema too old to answer the preview bails with an
/// upgrade hint instead of being silently migrated. Target validation
/// (case-sensitive KIND_VOCAB) and the 50-distinct-id cap (on the DEDUPED
/// id list — a repeated `--id` names the same row, disclosed policy) run
/// BEFORE any file/db touch. All-or-nothing (Q8): under `--yes` one
/// refused id refuses the run — the full classification + refusal reasons
/// print and the exit is non-zero. Exit codes: 0 dry-run preview / commit
/// (including the all-unchanged nothing-to-write no-op), 1 any refusal.
pub fn wisdom_kind_set_cmd(
    ids: &[String],
    kind: Option<&str>,
    clear: bool,
    yes: bool,
    json: bool,
) -> Result<i32> {
    use tauri_app_lib::db::kind_retag::{kind_retag, refusal_reason_text, KindSetAllRefused};
    use tauri_app_lib::wisdom_kind::{KindTarget, Outcome};

    // Door check BEFORE any file/db touch: the slug is validated against
    // KIND_VOCAB here (case-sensitive), so `--kind Fact` fails even with no
    // brain.db at all.
    let target = match (kind, clear) {
        (Some(slug), false) => KindTarget::Set(slug.to_string()),
        (None, true) => KindTarget::Clear,
        // clap's required single-member group makes other shapes unparseable.
        _ => anyhow::bail!("kind set refused: exactly one of --kind <slug> / --clear"),
    };
    tauri_app_lib::wisdom_kind::validate_target(&target)?;

    // Dedupe BEFORE the cap check (disclosed policy: a repeated `--id`
    // names the same row) and BEFORE any db open — the cap refusal must not
    // need the database. kind_retag re-checks both doors internally.
    let mut seen = std::collections::HashSet::new();
    let deduped: Vec<String> = ids
        .iter()
        .filter(|id| seen.insert(id.as_str()))
        .cloned()
        .collect();
    if tauri_app_lib::wisdom_kind::batch_too_large(&deduped) {
        anyhow::bail!(
            "kind set refused: at most {} ids per run; got {} distinct (--id repeats are \
             deduped before the cap check)",
            tauri_app_lib::wisdom_kind::KIND_MAX_BATCH_IDS,
            deduped.len()
        );
    }
    let ids: &[String] = &deduped;

    let paths = tauri_app_lib::retrieval::resolve_brain_paths();
    if !paths.db_path.exists() {
        anyhow::bail!(
            "brain.db not found at {} — run ingest first",
            paths.db_path.display()
        );
    }
    if yes {
        tauri_app_lib::db::connection::migrate_brain_db(&paths.db_path);
    }
    let flags = if yes {
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let conn = rusqlite::Connection::open_with_flags(&paths.db_path, flags)
        .map_err(|e| anyhow::anyhow!("open {}: {e}", paths.db_path.display()))?;
    let _ = conn.busy_timeout(std::time::Duration::from_secs(5));

    let run = |conn: &rusqlite::Connection| -> anyhow::Result<
        tauri_app_lib::db::kind_retag::KindRetagReport,
    > {
        // F4 (ladder c2): ONE code path — the library computes the dry-run
        // partition itself (`execute = false`), so the CLI cannot drift from
        // it. Output rendering below is unchanged.
        kind_retag(conn, ids, &target, yes)
    };

    let to_label = match &target {
        KindTarget::Set(slug) => slug.clone(),
        KindTarget::Clear => "null".to_string(),
    };
    let report = match run(&conn) {
        Ok(r) => r,
        // Gauntlet fix 8: a dry run on a too-old db bails with the upgrade
        // hint rather than migrating underneath the preview.
        Err(e)
            if !yes
                && (format!("{e:#}").contains("no such table")
                    || format!("{e:#}").contains("no such column")
                    // F3 (ladder c2): `entry_recall_arms` fails CLOSED on a
                    // probe without an `id` column — a no-entries-table brain
                    // surfaces THIS text, not "no such table", and a raw
                    // error instead of the upgrade hint helps nobody.
                    || format!("{e:#}").contains("no `id` column")) =>
        {
            anyhow::bail!(
                "kind set preview impossible: {} schema is too old for the kind preview \
                 (missing tables or columns) — run `ct ingest --yes` (or migrate) to bring brain.db \
                 up to date, then retry",
                paths.db_path.display()
            )
        }
        Err(e) => {
            // All-or-nothing refusal under --yes: print the FULL
            // in-transaction classification carried by the typed error,
            // then exit non-zero. F5 (Fable T4): the rendered report is the
            // classification the refusal was decided on (downcast from the
            // error) — NEVER a second classify after rollback, which a
            // concurrent writer could make differ (e.g. `"refused": []`
            // with exit 1). Branch selection is the typed downcast; the
            // error TEXT keeps the literal "all-or-nothing" for grep-compat
            // with existing tests that assert it. With `--json` the machine
            // reader gets ONE parseable object with the per-id reasons
            // (F1, ladder c2), then exit 1 — the same exit code, JSON-only
            // stdout. Non-refusal errors (SQLITE_BUSY on BEGIN IMMEDIATE,
            // count-mismatch bail, audit-insert failure) still surface as
            // `Err(e)` (F2, ladder c3).
            if let Some(refusal) = e.downcast_ref::<KindSetAllRefused>() {
                let report = &refusal.report;
                if json {
                    crate::paths::print_json(&serde_json::json!({
                        "executed": false,
                        "to": to_label,
                        "would_write": report.written,
                        "unchanged": report.unchanged,
                        "refused": report
                            .refused
                            .iter()
                            .map(|(id, reason)| serde_json::json!({
                                "id": id,
                                "reason": reason,
                            }))
                            .collect::<Vec<_>>(),
                    }));
                    return Ok(1);
                }
                for c in &report.classifications {
                    match &c.outcome {
                        Outcome::Eligible { .. } => {
                            println!("would-write {} -> {}", c.id, to_label)
                        }
                        Outcome::Unchanged => println!("unchanged {}", c.id),
                        Outcome::Refused(r) => {
                            println!("refused {} {}", c.id, refusal_reason_text(r))
                        }
                    }
                }
                println!("summary: nothing written (run refused)");
            }
            return Err(e);
        }
    };

    if json {
        crate::paths::print_json(&serde_json::json!({
            "executed": report.executed,
            "to": to_label,
            "would_write": report.written,
            "unchanged": report.unchanged,
            "refused": report
                .refused
                .iter()
                .map(|(id, reason)| serde_json::json!({"id": id, "reason": reason}))
                .collect::<Vec<_>>(),
        }));
        return Ok(if report.refused.is_empty() { 0 } else { 1 });
    }

    for c in &report.classifications {
        match &c.outcome {
            // F7 (Fable T4): a COMMITTED run labels the per-id line
            // "written", not "would-write" — label by `report.executed`.
            Outcome::Eligible { .. } => {
                let label = if report.executed {
                    "written"
                } else {
                    "would-write"
                };
                println!("{label} {} -> {to_label}", c.id)
            }
            Outcome::Unchanged => println!("unchanged {}", c.id),
            Outcome::Refused(r) => {
                println!("refused {} {}", c.id, refusal_reason_text(r))
            }
        }
    }
    if report.written.is_empty() && report.refused.is_empty() {
        println!(
            "nothing to write: all {} id(s) already hold the target",
            report.unchanged.len()
        );
    } else {
        // F6 (ladder c2): a committed run labels the count "written", not
        // "would-write ... (written)".
        let count_label = if report.executed {
            "written"
        } else {
            "would-write"
        };
        println!(
            "summary: {} {count_label}, {} unchanged, {} refused",
            report.written.len(),
            report.unchanged.len(),
            report.refused.len(),
        );
    }
    if !report.refused.is_empty() {
        anyhow::bail!(
            "kind set refused: {} of {} id(s) refused — all-or-nothing run wrote nothing \
             (--yes requires every id to pass)",
            report.refused.len(),
            report.classifications.len()
        );
    }
    if report.executed && !report.written.is_empty() {
        println!(
            "wrote kind {to_label} to {} fact row(s)",
            report.written.len()
        );
    } else if !report.executed {
        println!("dry-run: pass --yes to execute");
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// Task 4 (spec 2026-11-28-wisdom-areas-cli §4): `ct wisdom areas set`
// ---------------------------------------------------------------------------

/// `ct wisdom areas set --hub <id> (--stdin | --area <n> --pattern <glob>…)
/// [--force] [--yes] [--json] [--file <abs-path>]`.
///
/// Thin shell in the `wisdom_areas_rename_cmd` pattern: open the brain db
/// READ-ONLY (set writes NO brain state — the db serves the collision /
/// dead-hub guards only; set never migrates), load the brain config, and hand
/// everything to `tauri_app_lib::db::areas_set::areas_set`, which owns the
/// validation, existence branching, atomic write, and decision-5
/// registration. `--json` prints the preview/summary via `print_json`.
/// Errors exit nonzero (refuse, never degrade).
///
/// Clippy `too_many_arguments` (fold, controller): the CLI surface carries
/// 8 knobs, so they travel as one struct — built at the `ct.rs` match arm,
/// destructured here so the body reads exactly as before.
pub struct AreasSetCli<'a> {
    pub hub: &'a str,
    pub stdin: bool,
    /// Inline input: the ordered `--area`/`--pattern` pairing, already
    /// reconstructed from the raw argument indices by the clap layer
    /// (`ct.rs::areas_set_inline_pairs`) — each pattern list binds to the
    /// named area in file order.
    pub pairs: &'a [(String, Vec<String>)],
    pub force: bool,
    pub yes: bool,
    pub json: bool,
    pub file: Option<&'a str>,
}

/// Local lexical path normalization for the `set` shell's `--file` vs
/// configured-path comparison (T4 cycle-1 fold m3). Mirrors the engine's
/// `absolute_normalized` (`src-tauri/src/config/mod.rs`, `pub(crate)` — NOT
/// callable across the crate boundary, hence this local copy): resolve
/// against the cwd (`std::path::absolute`), drop `.` components, and fold
/// `..` lexically (symlinks deliberately NOT resolved). Raw `Path ==` does
/// not fold `..` or resolve relative spellings, so an equivalent
/// differently-spelled registered path would skip the parent-dir pre-check.
fn lexically_normalized(path: &std::path::Path) -> std::path::PathBuf {
    use std::path::Component;
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut out = std::path::PathBuf::new();
    for comp in abs.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub fn wisdom_areas_set_cmd(cli: AreasSetCli<'_>) -> Result<i32> {
    let AreasSetCli {
        hub,
        stdin,
        pairs,
        force,
        yes,
        json,
        file,
    } = cli;
    use tauri_app_lib::config::BrainConfig;
    use tauri_app_lib::db::areas_set::{areas_set, AreasSetOutcome, AreasSetRequest};

    // Inline input render: each `--pattern` binds to the most recent
    // `--area`; a `--pattern` before any `--area` is a usage error (refused
    // by the clap layer before we get here). The candidate renders
    // canonically in file order (first-match-wins order is the typed
    // order).
    let candidate_yaml = if stdin {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut s)
            .map_err(|e| anyhow::anyhow!("read --stdin: {e}"))?;
        s
    } else {
        if pairs.is_empty() {
            anyhow::bail!("set refused: provide --stdin or at least one --area/--pattern pair");
        }
        // Serialize through serde_yaml (T4 fold, review m1): hand-built
        // string interpolation emitted unescaped YAML — a pattern containing
        // `"` or `\`, or an area name containing `: ` / `#` / a leading
        // indicator character, could parse to something other than what was
        // typed. The round-trip validation below stays as the backstop.
        // Duplicate area names refuse loudly here (a serde_yaml Mapping
        // would otherwise silently collapse them where parse_areas_file
        // refuses a duplicate key in the `--stdin` form — same contract).
        use serde_yaml::{Mapping, Sequence, Value};
        let mut areas_map = Mapping::new();
        for (name, pats) in pairs {
            // T4 delta fold (review M1): an area with NO patterns parses
            // fine (`parse_areas_file` only checks the value is a list) but
            // can never match anything — a typo must refuse loudly, same
            // posture as the duplicate-name refusal below.
            if pats.is_empty() {
                anyhow::bail!(
                    "set refused: area {name:?} has no --pattern — each area needs at least one pattern"
                );
            }
            let key = Value::String(name.clone());
            if areas_map.contains_key(&key) {
                anyhow::bail!(
                    "set refused: duplicate area name {name:?} — area names must be unique"
                );
            }
            let mut seq = Sequence::new();
            for p in pats {
                seq.push(Value::String(p.clone()));
            }
            areas_map.insert(key, Value::Sequence(seq));
        }
        let mut root = Mapping::new();
        root.insert(Value::String("areas".into()), Value::Mapping(areas_map));
        serde_yaml::to_string(&root)
            .map_err(|e| anyhow::anyhow!("render inline areas yaml: {e}"))?
    };

    let paths = tauri_app_lib::retrieval::resolve_brain_paths();
    if !paths.db_path.exists() {
        anyhow::bail!(
            "brain.db not found at {} — run ingest first",
            paths.db_path.display()
        );
    }
    // Set writes NO brain state and NEVER migrates: read-only open, always.
    let conn = rusqlite::Connection::open_with_flags(
        &paths.db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(|e| anyhow::anyhow!("open {}: {e}", paths.db_path.display()))?;
    let _ = conn.busy_timeout(std::time::Duration::from_secs(5));

    let mut cfg = BrainConfig::load(&paths)
        .map_err(|e| anyhow::anyhow!("load brain config {}: {e}", paths.config_path.display()))?;

    // Contract-test guard (spec §9 set-11): refuse a target whose parent
    // directory is missing, NAMING the directory — the engine's atomic-write
    // io error does not carry the path, so the shell surfaces it here before
    // the engine runs (same refusal semantics, better text).
    // T3 cycle-1 fold 2: the pre-check applies only to a path the engine
    // would actually WRITE. A hub that is already a configured
    // `wisdom.areas_paths` key + a DIFFERENT `--file` is the engine's
    // re-point refusal (never re-point a registered hub) — that real
    // problem must not be masked by a parent-dir complaint about the
    // rejected path, so the pre-check is skipped there and the engine speaks.
    let configured = cfg
        .wisdom
        .as_ref()
        .and_then(|w| w.areas_paths.iter().find(|(id, _)| id == hub))
        .map(|(_, p)| p.as_path());
    let write_target: Option<&std::path::Path> = match (file, configured) {
        // Unregistered hub + absolute `--file`: registration target.
        (Some(f), None) => Some(std::path::Path::new(f)).filter(|p| p.is_absolute()),
        // Registered hub + `--file` at the SAME path: writes the configured path.
        (Some(f), Some(c))
            if lexically_normalized(std::path::Path::new(f)) == lexically_normalized(c) =>
        {
            Some(c)
        }
        // Registered hub + a different `--file`: engine re-point refusal.
        (Some(_), Some(_)) => None,
        // No `--file`: the configured path (if any) is the target.
        (None, c) => c,
    };
    if let Some(parent) = write_target.and_then(std::path::Path::parent) {
        if !parent.exists() {
            anyhow::bail!(
                "set refused: parent directory {} does not exist",
                parent.display()
            );
        }
    }

    let outcome = areas_set(
        &conn,
        &mut cfg,
        &paths,
        AreasSetRequest {
            hub,
            candidate_yaml: &candidate_yaml,
            explicit_path: file.map(std::path::Path::new),
            yes,
            force,
        },
    )?;

    if json {
        match &outcome {
            AreasSetOutcome::Preview(p) => crate::paths::print_json(p),
            AreasSetOutcome::Executed(s) => crate::paths::print_json(s),
        }
        return Ok(0);
    }
    match &outcome {
        AreasSetOutcome::Preview(p) => {
            println!(
                "dry-run: hub {} -> {} ({} area(s){}); pass --yes to write",
                p.hub,
                p.target_path.display(),
                p.areas.len(),
                if p.would_overwrite {
                    ", would overwrite"
                } else {
                    ""
                }
            );
            for a in &p.areas {
                println!("  {} ({} pattern(s))", a.name, a.pattern_count);
            }
            if let Some(r) = &p.registration {
                println!(
                    "  would register wisdom.areas_paths[{}] = {}",
                    r.hub,
                    r.path.display()
                );
            }
        }
        AreasSetOutcome::Executed(s) => {
            println!("{}", s.summary_line());
            if s.registered_path {
                println!("registered wisdom.areas_paths[{}]", s.hub);
            }
        }
    }
    for w in match &outcome {
        AreasSetOutcome::Preview(p) => &p.overlap_warnings,
        AreasSetOutcome::Executed(s) => &s.overlap_warnings,
    } {
        println!("{w}");
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// Issue #440: `ct wisdom contradictions` / `ct wisdom signatures`
// ---------------------------------------------------------------------------

/// The shared shell of the two #440 reads: open `brain.db` read-only (never
/// migrates), run the library read, print. A refusal or failure prints the
/// JSON error object (`--json`) or its hint on stdout and returns `Ok(1)`.
fn wisdom_read_cmd<T: serde::Serialize>(
    json: bool,
    read: impl FnOnce(
        &rusqlite::Connection,
    )
        -> std::result::Result<Vec<T>, tauri_app_lib::db::contradiction_read::ReadError>,
    line: impl Fn(&T) -> String,
) -> Result<i32> {
    use tauri_app_lib::db::contradiction_read::ReadError;

    fn failed(json: bool, code: &str, hint: String) -> Result<i32> {
        if json {
            crate::paths::print_json(&serde_json::json!({ "error": code, "hint": hint }));
        } else {
            println!("{hint}");
        }
        Ok(1)
    }

    let paths = tauri_app_lib::retrieval::resolve_brain_paths();
    if !paths.db_path.exists() {
        return failed(
            json,
            "read_failed",
            format!(
                "brain.db not found at {} — run ingest first",
                paths.db_path.display()
            ),
        );
    }
    let conn = match rusqlite::Connection::open_with_flags(
        &paths.db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    ) {
        Ok(c) => c,
        Err(e) => {
            return failed(
                json,
                "read_failed",
                format!("open {}: {e}", paths.db_path.display()),
            );
        }
    };
    let _ = conn.busy_timeout(std::time::Duration::from_secs(5));

    match read(&conn) {
        Ok(rows) => {
            if json {
                crate::paths::print_json(&rows);
            } else {
                for row in &rows {
                    println!("{}", line(row));
                }
                println!("{} row(s)", rows.len());
            }
            Ok(0)
        }
        Err(ReadError::Refused(r)) => failed(json, r.code, r.hint),
        Err(ReadError::Failed(e)) => failed(json, "read_failed", format!("{e:#}")),
    }
}

/// `ct wisdom contradictions`: the contradiction report, newest first.
pub fn wisdom_contradictions_cmd(
    filter: tauri_app_lib::db::contradiction::ReportFilter,
    json: bool,
) -> Result<i32> {
    wisdom_read_cmd(
        json,
        |conn| tauri_app_lib::db::contradiction_read::run_contradictions_read(conn, &filter),
        |r| {
            format!(
                "{}  {}  {} ({})  target: {} {:?}  incoming: {} {:?}",
                r.created_at,
                r.id,
                r.verdict,
                r.reason,
                r.target_id,
                r.target_title.as_deref().unwrap_or(""),
                r.incoming_id.as_deref().unwrap_or("-"),
                r.incoming_title.as_deref().unwrap_or(""),
            )
        },
    )
}

/// `ct wisdom signatures`: corrections waiting for a person's signature.
/// Listing only; signing stays in the desktop app.
pub fn wisdom_signatures_cmd(json: bool) -> Result<i32> {
    wisdom_read_cmd(json, tauri_app_lib::db::queue::run_signatures_read, |r| {
        let id = r.fact_id.as_deref().or(r.proposal_id.as_deref());
        format!("{}  {:?}: {:?}", id.unwrap_or("-"), r.title, r.body)
    })
}

// ---------------------------------------------------------------------------
// Task 7 (spec 2026-11-28-wisdom-areas-cli §5): `ct wisdom areas check`
// ---------------------------------------------------------------------------

/// `ct wisdom areas check --hub <id> [--json]`.
///
/// Thin shell in the `wisdom_areas_set_cmd` pattern with ONE difference that
/// is the whole §5.3 contract: this shell catches its OWN refusals and
/// detectable runtime failures (missing `brain.db`, config load failure, the
/// engine's whole refusal ladder) and returns `Ok(1)` itself — never `Err`
/// to the dispatcher, whose stderr-only path would hide the JSON error
/// object a `--json` caller parses. Read-only everywhere: the db opens
/// SQLITE_OPEN_READ_ONLY, there is no `--yes`, and the check never migrates
/// (a pre-V30 db refuses with the engine's UPGRADE_HINT instead).
pub fn wisdom_areas_check_cmd(hub: &str, json: bool) -> Result<i32> {
    // A caught refusal (§5.3): the JSON error object goes to STDOUT in JSON
    // mode; the refusal text goes to stderr in text mode. Always Ok(1).
    // Fully-qualified engine paths are a style choice, not a requirement:
    // a nested fn item DOES resolve the enclosing block's `use`
    // declarations (items are order-independent — verified by rustc probe,
    // T7 delta review m1); only local `let` bindings are invisible to it.
    fn refused(json: bool, message: &str) -> Result<i32> {
        if json {
            crate::paths::print_json(&tauri_app_lib::db::areas_check::areas_check_error_object(
                message,
            ));
        } else {
            eprintln!("{message}");
        }
        Ok(tauri_app_lib::db::areas_check::areas_check_exit_code(
            tauri_app_lib::db::areas_check::AreasCheckOutcome::Refusal,
        ))
    }

    use tauri_app_lib::config::BrainConfig;
    use tauri_app_lib::db::areas_check::{
        areas_check_exit_code, areas_check_hub, AreasCheckOutcome,
    };

    let paths = tauri_app_lib::retrieval::resolve_brain_paths();
    if !paths.db_path.exists() {
        return refused(
            json,
            &format!(
                "brain.db not found at {} — run ingest first",
                paths.db_path.display()
            ),
        );
    }
    // Check READS only and never migrates: read-only open, always (the set
    // precedent) — so even a buggy downstream probe could not write, and a
    // pre-V30 db refuses from the engine instead of being migrated.
    let conn = match rusqlite::Connection::open_with_flags(
        &paths.db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    ) {
        Ok(c) => c,
        Err(e) => {
            return refused(json, &format!("open {}: {e}", paths.db_path.display()));
        }
    };
    let _ = conn.busy_timeout(std::time::Duration::from_secs(5));

    let cfg = match BrainConfig::load(&paths) {
        Ok(c) => c,
        Err(e) => {
            return refused(
                json,
                &format!("load brain config {}: {e}", paths.config_path.display()),
            );
        }
    };

    // CR#12 (§6.1): `wisdom` present with an EMPTY `areas_paths` map is the
    // same UNCONFIGURED row as an absent block — never the check-7
    // unknown-hub refusal. (No drop diagnostic: nothing was dropped.) Mirrors
    // the engine's set flow (`areas_set.rs`).
    if cfg
        .wisdom
        .as_ref()
        .is_some_and(|w| w.areas_paths.is_empty())
    {
        return refused(
            json,
            &format!(
                "check refused: wisdom.areas_paths is not configured in {} \
                 — there is no hub to check against",
                paths.config_path.display()
            ),
        );
    }

    let Some(wisdom) = cfg.wisdom.as_ref() else {
        // §6.1: a wisdom block DROPPED fail-closed at load must never
        // masquerade as plain "unconfigured" — surface the drop alongside,
        // carrying the ACTUAL parse error (CR#14: re-parsed through the same
        // typed path the engine uses; the set flow's degraded-block reason
        // has the same shape). Re-parse unexpectedly SUCCEEDING keeps a
        // plain fallback — never a panic.
        let dropped = match cfg.raw_wisdom.as_ref() {
            Some(raw) => {
                let reason = match tauri_app_lib::config::WisdomConfig::from_value(raw) {
                    Err(e) => format!("{e:#}"),
                    Ok(_) => "wisdom block unusable".to_string(),
                };
                format!(" (the on-disk `wisdom` block was dropped fail-closed at load: {reason})")
            }
            None => String::new(),
        };
        return refused(
            json,
            &format!(
                "check refused: wisdom.areas_paths is not configured in {}{dropped} \
                 — there is no hub to check against",
                paths.config_path.display()
            ),
        );
    };

    // Everything below is the engine's refusal ladder or the report itself;
    // every Err is a caught refusal. `{:#}` is BINDING (T6 review m3): the
    // parse causes (e.g. the unloadable-file context chain) must survive.
    let report = match areas_check_hub(&conn, wisdom, hub) {
        Ok(r) => r,
        Err(e) => return refused(json, &format!("{e:#}")),
    };

    let outcome = AreasCheckOutcome::from_report(&report);
    let code = areas_check_exit_code(outcome);
    if json {
        crate::paths::print_json(&report);
        return Ok(code);
    }
    // Text mode: one typed block per class (doctor convention), one indented
    // line per finding, the `(N)` header line EVEN for an empty class, then
    // the summary line; the count is the total across all three classes.
    // Rendered by `render_check_text` (unit-pinned in `mod tests` — T7
    // review M1: a truncated walk must NEVER read as clean in text).
    print!("{}", render_check_text(&report));
    Ok(code)
}

/// The text-mode rendering of one check report (§5.3): hub/file lines, one
/// typed block per finding class with the `(N)` header EVEN when empty, a
/// truncation marker when the walk hit the cap, then the summary line.
/// Factored out of `wisdom_areas_check_cmd` so the truncation contract is
/// unit-testable (the cap seam `areas_check_hub_capped` is not reachable
/// from the binary — T7 review M1).
fn render_check_text(report: &tauri_app_lib::db::areas_check::AreasCheckReport) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "hub: {}", report.hub);
    let _ = writeln!(out, "file: {}", report.file);
    let _ = writeln!(out, "uncovered ({}):", report.uncovered_files.len());
    for f in &report.uncovered_files {
        let _ = writeln!(out, "  {f}");
    }
    let _ = writeln!(out, "dead patterns ({}):", report.dead_patterns.len());
    for d in &report.dead_patterns {
        let _ = writeln!(out, "  {}: {}", d.area, d.pattern);
    }
    let _ = writeln!(
        out,
        "unknown stored areas ({}):",
        report.unknown_stored_areas.len()
    );
    for u in &report.unknown_stored_areas {
        let _ = writeln!(
            out,
            "  {} ({} fact rows){}",
            u.area,
            u.fact_rows,
            if u.case_only { " [case-only]" } else { "" }
        );
    }
    // T7 review M1 (§5.4): a capped walk is never clean — the engine already
    // refuses `clean` and maps it to exit 3 even at zero findings; the text
    // surface must say WHY the exit is 3.
    let truncated = if report.truncated {
        let _ = writeln!(out, "walk truncated at cap — results incomplete");
        ", walk truncated"
    } else {
        ""
    };
    let total = report.uncovered_files.len()
        + report.dead_patterns.len()
        + report.unknown_stored_areas.len();
    let _ = writeln!(out, "check: {total} finding(s){truncated}");
    out
}

#[cfg(test)]
use tempfile::TempDir;

#[cfg(test)]
mod tests {
    use super::*;
    use tauri_app_lib::db::queries::upsert_document;

    // ---- T7 review M1: a truncated walk never reads as clean in text ----

    /// The text renderer must carry the truncation marker (§5.4, T6 M1):
    /// the engine maps truncated → exit 3 even at ZERO findings, so a plain
    /// `check: 0 finding(s)` line in text would contradict the exit code.
    /// The CLI cannot reach the cap seam (`areas_check_hub_capped` is
    /// private), so the contract is pinned here on the factored renderer.
    #[test]
    fn check_text_truncated_walk_is_marked_never_clean() {
        use tauri_app_lib::db::areas_check::{AreasCheckReport, DeadPattern, UnknownStoredArea};
        let report = AreasCheckReport {
            hub: "ent-hub".into(),
            file: "/tmp/checkout/.ct-areas.yaml".into(),
            clean: false,
            truncated: true,
            uncovered_files: vec![],
            dead_patterns: vec![DeadPattern {
                area: "deploy".into(),
                pattern: "docs/**".into(),
            }],
            unknown_stored_areas: vec![UnknownStoredArea {
                area: "Rust".into(),
                fact_rows: 2,
                case_only: false,
            }],
        };
        let text = render_check_text(&report);
        assert!(
            text.contains("walk truncated at cap"),
            "marker line present: {text}"
        );
        assert!(
            text.contains("check: 2 finding(s), walk truncated"),
            "summary carries the truncation suffix: {text}"
        );
        // T7 delta review m2: the ZERO-findings truncated case is the one
        // that motivated M1 — plain text would read `check: 0 finding(s)`
        // next to an exit 3. Pin exactly that shape.
        let zero = AreasCheckReport {
            uncovered_files: vec![],
            dead_patterns: vec![],
            unknown_stored_areas: vec![],
            ..report.clone()
        };
        let text = render_check_text(&zero);
        assert!(
            text.contains("check: 0 finding(s), walk truncated"),
            "zero-findings truncated summary: {text}"
        );
        // An UNtruncated findings report carries no marker at all (T7 delta
        // review m3: renamed + clean:false — the engine never produces a
        // `clean: true` report that carries findings).
        let untruncated = AreasCheckReport {
            clean: false,
            truncated: false,
            ..report.clone()
        };
        let text = render_check_text(&untruncated);
        assert!(
            !text.contains("truncated"),
            "no marker when untruncated: {text}"
        );
        assert!(text.contains("check: 2 finding(s)"), "text={text}");
    }

    // ---- Gauntlet fix 8: dry-run must not migrate ----

    /// `ct wisdom areas rename` (no --yes) on a PRE-V30 brain.db: the preview
    /// must NOT run `migrate_brain_db` — the db file's bytes are untouched,
    /// and the unusable schema surfaces as an actionable error instead.
    #[test]
    fn areas_rename_dry_run_on_pre_v30_db_writes_nothing() {
        let tmp = TempDir::new().unwrap();
        let db = tmp.path().join("brain.db");
        // A pre-V30 db: old-era tables exist (entities + redirects) but the
        // V30 areas tables (`llm_wiki_entries`) do not, so the preview
        // capture cannot be answered without migrating (which the dry run
        // must not do).
        {
            let conn = rusqlite::Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE curated_entities (
                     id TEXT PRIMARY KEY, name TEXT, entity_type TEXT, summary TEXT,
                     created_at INTEGER, updated_at INTEGER, deleted_at INTEGER);
                 CREATE TABLE entity_redirects (entity_id TEXT PRIMARY KEY, merged_into TEXT);
                 CREATE VIEW live_entities AS
                     SELECT ce.* FROM curated_entities ce WHERE NOT EXISTS (
                         SELECT 1 FROM entity_redirects r WHERE r.entity_id = ce.id);
                 INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
                     VALUES ('ent-hub', 'Hub', 'concept', 's', 100, 100);",
            )
            .unwrap();
        }
        // The areas file must parse so the guard failure comes from the
        // capture SELECT, not an earlier refusal.
        std::fs::create_dir_all(tmp.path().join("nowhere")).unwrap();
        std::fs::write(
            tmp.path().join("nowhere/.ct-areas.yaml"),
            "areas:\n  deploy:\n    - \"**\"\n  new-area:\n    - \"**\"\n",
        )
        .unwrap();
        let areas_yaml = tmp.path().join("nowhere/.ct-areas.yaml");
        let cfg_path = tmp.path().join("config.json");
        std::fs::write(
            &cfg_path,
            // Coderabbit follow-up: serialize with serde_json — interpolating
            // `display()` into a string literal produces invalid JSON escapes
            // on Windows-style paths.
            serde_json::json!({
                "vault_path": "/tmp/nowhere-vault",
                "wisdom": { "areas_paths": { "ent-hub": areas_yaml.to_string_lossy() } }
            })
            .to_string(),
        )
        .unwrap();
        let before = std::fs::read(&db).unwrap();
        let db_str = db.to_string_lossy().into_owned();
        let cfg_str = cfg_path.to_string_lossy().into_owned();
        temp_env::with_var("CURATED_BRAIN_DB", Some(&db_str), || {
            temp_env::with_var("CURATED_BRAIN_CONFIG", Some(&cfg_str), || {
                let r = wisdom_areas_rename_cmd("ent-hub", "deploy", "new-area", false);
                let msg = format!("{}", r.expect_err("dry-run on pre-V30 db must error"));
                assert!(
                    msg.contains("too old"),
                    "error must be actionable about the stale schema: {msg}"
                );
                assert!(
                    msg.contains("ingest") || msg.contains("migrate"),
                    "error must name the upgrade path: {msg}"
                );
            });
        });
        let after = std::fs::read(&db).unwrap();
        assert_eq!(
            before, after,
            "dry-run on a pre-V30 db must not modify a single byte (no migration, no write)"
        );
    }

    fn trusted_link(
        link: &str,
        target: &str,
        approved_at: i64,
    ) -> tauri_app_lib::trusted_links::TrustedLink {
        tauri_app_lib::trusted_links::TrustedLink {
            link: link.to_string(),
            target: target.to_string(),
            approved_at,
        }
    }

    #[test]
    fn replace_trusted_links_drops_stale_entry_for_a_repointed_link() {
        let mut ledger = vec![trusted_link("documents/specs", "/old/target", 1)];
        replace_trusted_links(
            &mut ledger,
            vec![trusted_link("documents/specs", "/new/target", 2)],
        );

        assert_eq!(
            ledger.len(),
            1,
            "repointed link must not leave a duplicate row"
        );
        assert_eq!(ledger[0].target, "/new/target");
        assert_eq!(ledger[0].approved_at, 2);
    }

    #[test]
    fn replace_trusted_links_appends_a_link_not_already_in_the_ledger() {
        let mut ledger = vec![trusted_link("documents/specs", "/a", 1)];
        replace_trusted_links(&mut ledger, vec![trusted_link("documents/other", "/b", 2)]);

        assert_eq!(ledger.len(), 2);
        assert!(ledger
            .iter()
            .any(|e| e.link == "documents/specs" && e.target == "/a"));
        assert!(ledger
            .iter()
            .any(|e| e.link == "documents/other" && e.target == "/b"));
    }

    #[test]
    fn replace_trusted_links_leaves_unrelated_entries_untouched() {
        let mut ledger = vec![
            trusted_link("documents/a", "/a", 1),
            trusted_link("documents/b", "/b", 2),
        ];
        replace_trusted_links(&mut ledger, vec![trusted_link("documents/a", "/a-new", 3)]);

        assert_eq!(ledger.len(), 2);
        let a = ledger.iter().find(|e| e.link == "documents/a").unwrap();
        assert_eq!(a.target, "/a-new");
        let b = ledger.iter().find(|e| e.link == "documents/b").unwrap();
        assert_eq!(b.target, "/b");
    }

    // ---- librarian observability tests (moved verbatim from cli_common) -

    use std::io::Cursor;

    fn lines(out: &str) -> Vec<&str> {
        out.lines().collect()
    }

    // ---- ct watch JSON output (drift-fixups Task 1) ----
    //
    // Pin the wire format for `--json` mode. Spec §6 schema:
    //   {"kind": "<start|added|modified|removed|error|shutdown>",
    //    "path": "<absolute or context string>",
    //    "ts_ms": <i64 unix millis>}
    //
    // These are pure-helper tests — no I/O — so they don't depend on spawning
    // a process and remain stable across refactors of `watch_run` itself.

    #[test]
    fn watch_run_json_writes_to_stdout_not_stderr() {
        // Extract the JSON-line formatting into a small
        // `fn format_event(kind, path, ts_ms) -> String` so it's directly
        // testable. Verify the exact wire format (no trailing newline,
        // single-line JSON, field order is kind → path → ts_ms).
        let line = super::format_event("modified", "/abs/path.md", 1_234_567_890_123);
        assert_eq!(
            line,
            r#"{"kind":"modified","path":"/abs/path.md","ts_ms":1234567890123}"#
        );
    }

    #[test]
    fn watch_run_event_kind_values_are_constrained() {
        // Spec §6: kind ∈ {start, added, modified, removed, error, shutdown}.
        // The formatter is a pure string passthrough, but pin the six
        // canonical values so accidental drift in callers is caught.
        for kind in ["start", "added", "modified", "removed", "error", "shutdown"] {
            let line = super::format_event(kind, "/abs", 0);
            assert!(
                line.contains(&format!(r#""kind":"{}""#, kind)),
                "line {line:?} missing kind field {kind:?}"
            );
        }
    }

    #[test]
    fn watch_run_ts_ms_is_unix_millis() {
        // Use std::time::SystemTime (no chrono dep). The value must be
        // post-2024 in unix millis, and must round-trip through format_event
        // exactly so a downstream JSON consumer can parse it.
        use std::time::{SystemTime, UNIX_EPOCH};
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        assert!(now > 1_700_000_000_000, "ts_ms {now} not in 2024+");
        let line = super::format_event("start", "/abs", now);
        assert!(
            line.contains(&format!(r#""ts_ms":{}"#, now)),
            "line {line:?} missing ts_ms value {now}"
        );
    }

    #[test]
    fn progress_line_format_matches_spec() {
        assert_eq!(
            format_progress(3, 10, "docs/a.md", "ok", 12),
            "[3/10] docs/a.md ok (12s)"
        );
        assert_eq!(
            format_progress(4, 10, "docs/b.md", "error", 1),
            "[4/10] docs/b.md error (1s)"
        );
    }

    #[test]
    fn summary_format_includes_reserved_watermark_field() {
        let s = LibrarianRunSummary {
            attempted: 5,
            ok: 4,
            error: 1,
            skipped_by_watermark: 0,
            elapsed_secs: 42,
        };
        assert_eq!(
            format_run_summary(&s),
            "librarian run summary: attempted=5 ok=4 error=1 skipped_by_watermark=0 elapsed=42s"
        );
    }

    #[test]
    fn per_doc_lines_and_counts_all_ok() {
        let docs = vec!["a.md".to_string(), "b.md".to_string()];
        let mut out = Cursor::new(Vec::new());
        let summary = run_librarian_docs(&docs, |_p| Ok(()), &mut out, None);
        let text = String::from_utf8(out.into_inner()).unwrap();
        let ls = lines(&text);
        assert_eq!(ls[0], "[1/2] a.md ok (0s)");
        assert_eq!(ls[1], "[2/2] b.md ok (0s)");
        assert_eq!(
            ls[2],
            "librarian run summary: attempted=2 ok=2 error=0 skipped_by_watermark=0 elapsed=0s"
        );
        assert_eq!(
            summary,
            LibrarianRunSummary {
                attempted: 2,
                ok: 2,
                error: 0,
                skipped_by_watermark: 0,
                elapsed_secs: 0
            }
        );
    }

    #[test]
    fn err_result_counted_and_surfaced() {
        let docs = vec!["ok.md".to_string(), "bad.md".to_string()];
        let mut out = Cursor::new(Vec::new());
        let summary = run_librarian_docs(
            &docs,
            |p| {
                if p == "bad.md" {
                    Err("LLM unreachable".to_string())
                } else {
                    Ok(())
                }
            },
            &mut out,
            None,
        );
        let text = String::from_utf8(out.into_inner()).unwrap();
        assert!(text.contains("error: synthesis failed for bad.md: LLM unreachable"));
        assert!(text.contains("[2/2] bad.md error ("));
        assert_eq!(summary.ok, 1);
        assert_eq!(summary.error, 1);
        assert_eq!(summary.attempted, 2);
    }

    #[test]
    fn swallowed_synthesis_error_via_log_growth_is_surfaced() {
        let dir = tempfile::TempDir::new().unwrap();
        let log = dir.path().join("errors.log");
        std::fs::write(&log, "pre-existing\n").unwrap();

        let docs = vec!["swallow.md".to_string(), "fine.md".to_string()];
        let log_path = log.clone();
        let mut out = Cursor::new(Vec::new());
        let summary = run_librarian_docs(
            &docs,
            move |p| {
                if p == "swallow.md" {
                    // Mirrors write_synthesis_error: append + return Ok.
                    use std::io::Write as _;
                    let mut f = std::fs::OpenOptions::new()
                        .append(true)
                        .open(&log_path)
                        .unwrap();
                    writeln!(
                        f,
                        "[1756123456] synthesis JSON failure for swallow.md: boom"
                    )
                    .unwrap();
                }
                Ok(())
            },
            &mut out,
            Some(&log),
        );
        let text = String::from_utf8(out.into_inner()).unwrap();
        assert!(text.contains("recorded in"));
        assert!(text.contains("errors.log"));
        assert!(text.contains("synthesis JSON failure for swallow.md"));
        assert!(text.contains("[1/2] swallow.md error ("));
        assert!(text.contains("[2/2] fine.md ok ("));
        assert_eq!(summary.error, 1);
        assert_eq!(summary.ok, 1);
    }

    #[test]
    fn empty_run_still_prints_summary() {
        let mut out = Cursor::new(Vec::new());
        let summary = run_librarian_docs(&[], |_p| Ok(()), &mut out, None);
        let text = String::from_utf8(out.into_inner()).unwrap();
        assert_eq!(
            text.trim(),
            "librarian run summary: attempted=0 ok=0 error=0 skipped_by_watermark=0 elapsed=0s"
        );
        assert_eq!(summary.attempted, 0);
    }

    // ---- dirty-doc selection tests (moved verbatim from cli_common) -----

    /// Open a fresh in-memory sqlite connection with only the columns
    /// `enqueue_vault_event` touches applied. The dirty-doc tests live in
    /// `tools` (not `src-tauri/src/db/queue`) but they share this
    /// minimal-schema fixture so the lib doesn't depend on the full
    /// migration stack from inside tools tests.
    fn open_seeded_conn() -> Connection {
        let conn = Connection::open_in_memory().expect("open raw in-memory brain db");
        conn.execute_batch(
            "CREATE TABLE documents (
                id              INTEGER PRIMARY KEY AUTOINCREMENT,
                path            TEXT    NOT NULL UNIQUE,
                hash            TEXT    NOT NULL,
                tier            TEXT    NOT NULL CHECK(tier IN ('user_doc', 'wiki')),
                folder_rules_id INTEGER,
                last_indexed    INTEGER,
                status          TEXT    NOT NULL DEFAULT 'pending'
                                CHECK(status IN ('pending', 'indexed', 'error', 'orphaned')),
                synth_hash      TEXT,
                synth_model     TEXT,
                synth_at        INTEGER
            );",
        )
        .expect("apply minimal documents schema");
        conn
    }

    fn seed_doc(conn: &Connection, path: &str, hash: &str, status: &str) -> i64 {
        let id = upsert_document(conn, path, hash).unwrap();
        conn.execute(
            "UPDATE documents SET status = ?2 WHERE id = ?1",
            rusqlite::params![id, status],
        )
        .unwrap();
        id
    }

    fn dirty_paths(conn: &mut Connection, model: &str) -> Vec<String> {
        let mut stmt = conn
            .prepare(
                "SELECT path FROM documents
                 WHERE status = 'indexed'
                   AND (
                       synth_hash IS NULL
                       OR synth_hash != hash
                       OR synth_model IS NULL
                       OR synth_model != ?1
                   )
                 ORDER BY path",
            )
            .unwrap();
        let rows = stmt
            .query_map([model], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<Vec<_>, _>>()
            .unwrap();
        rows
    }

    #[test]
    fn dirty_select_returns_only_changed_and_new_docs() {
        let mut conn = open_seeded_conn();

        // Indexed docs with current synth_hash == hash + same model → clean.
        seed_doc(&conn, "/v/a.md", "h-a", "indexed");
        conn.execute(
            "UPDATE documents SET synth_hash = 'h-a', synth_model = 'm' WHERE path = '/v/a.md'",
            [],
        )
        .unwrap();
        seed_doc(&conn, "/v/b.md", "h-b", "indexed");
        conn.execute(
            "UPDATE documents SET synth_hash = 'h-b', synth_model = 'm' WHERE path = '/v/b.md'",
            [],
        )
        .unwrap();

        // Indexed doc whose hash has changed since synth → dirty.
        seed_doc(&conn, "/v/c.md", "h-c-new", "indexed");
        conn.execute(
            "UPDATE documents SET synth_hash = 'h-c-old', synth_model = 'm' WHERE path = '/v/c.md'",
            [],
        )
        .unwrap();

        // Indexed doc with no synth record at all → dirty.
        seed_doc(&conn, "/v/d.md", "h-d", "indexed");

        // Indexed doc indexed by a different model → dirty.
        seed_doc(&conn, "/v/e.md", "h-e", "indexed");
        conn.execute(
            "UPDATE documents SET synth_hash = 'h-e', synth_model = 'old-m' WHERE path = '/v/e.md'",
            [],
        )
        .unwrap();

        // Non-indexed doc must never be selected.
        seed_doc(&conn, "/v/f.md", "hash-f", "pending");

        assert_eq!(
            dirty_paths(&mut conn, "m"),
            vec!["/v/c.md", "/v/d.md", "/v/e.md"]
        );
    }

    // ---- ct watch exit codes (drift-fixups Task 2) ----
    //
    // Spec §5 exit-code contract:
    //   0 ok / clean shutdown
    //   1 config error
    //   2 lock conflict
    //   3 DB/schema error
    //   4 notify init failure
    //
    // `watch_run` is a single function; unit tests here cover the four
    // non-zero paths by setting CURATED_VAULT_ROOT / CURATED_BRAIN_DIR
    // per test. All tests use `--once` so the watcher exits after the
    // short `once_timeout` rather than blocking on SIGINT.

    fn watch_run_short_opts() -> WatchOpts {
        WatchOpts {
            once: true,
            json_mode: false,
            background: false,
            once_timeout: Some(Duration::from_millis(200)),
        }
    }

    /// Regression guard: missing CURATED_VAULT_ROOT stays exit 1 (config).
    /// Asserted via the outer `Result::Err` contract — main() turns that
    /// into exit 1 — because the spec classifies missing env var as a
    /// config error rather than a runtime fault.
    #[test]
    fn watch_run_missing_vault_root_returns_err_for_main_to_exit_1() {
        temp_env::with_var("CURATED_VAULT_ROOT", None::<&str>, || {
            let r = watch_run(watch_run_short_opts());
            assert!(
                r.is_err(),
                "missing CURATED_VAULT_ROOT must surface as Err so main() emits exit 1, got {r:?}"
            );
            let msg = format!("{}", r.err().unwrap());
            assert!(
                msg.contains("CURATED_VAULT_ROOT"),
                "error must mention the missing var, got: {msg}"
            );
        });
    }

    /// Lock conflict: another process holds the vault lock → exit 2 (existing
    /// behavior, regression-guarded here as part of the exit-code spec
    /// coverage).
    ///
    /// **Test isolation (CodeRabbit review on PR #96):** the previous
    /// version of this test only set `CURATED_VAULT_ROOT` and let
    /// `resolve_brain_paths()` fall back to `$HOME/.brain`, then
    /// acquired the lock on that real directory. That meant every
    /// run of `cargo test` would briefly create a `.curated_thoughts.lock`
    /// in the developer's actual brain dir — corrupting any concurrent
    /// watcher / making it crash on lock conflict. We now set both
    /// `CURATED_VAULT_ROOT` and `CURATED_BRAIN_DIR` to the same temp
    /// dir so all locks and DB lookups happen inside a throwaway
    /// directory. The `temp_env::with_var` calls serialize the env
    /// mutation (no `temp_env::with_vars` race).
    #[test]
    fn watch_run_lock_conflict_returns_exit_2() {
        let tmp = TempDir::new().unwrap();
        let path_str = tmp.path().to_str().unwrap().to_string();
        // Two sequential `with_var` closures so we never have two
        // env mutations in flight concurrently (the spec at
        // https://docs.rs/temp-env warns that nested `with_var`s are
        // racy on thread-pool executors).
        temp_env::with_var("CURATED_VAULT_ROOT", Some(&path_str), || {
            temp_env::with_var("CURATED_BRAIN_DIR", Some(&path_str), || {
                // Hold the lock for the brain_dir (this is the path
                // `VaultLock::acquire` in `watch_run` actually uses).
                let _held =
                    crate::lock::VaultLock::acquire(&crate::paths::resolve_brain_paths().brain_dir)
                        .expect("first lock acquire should succeed in test");
                let r = watch_run(watch_run_short_opts());
                assert!(
                    matches!(r, Ok(2)),
                    "vault lock conflict must surface as Ok(2), got {r:?}"
                );
            });
        });
    }

    /// Notify init failure: vault root exists but is a regular file (not a
    /// directory) → exit 4. Triggers `spawn_vault_watcher` failure on
    /// platforms where recursive watching requires a directory (and on
    /// Linux inotify it also rejects non-existent paths; we use the
    /// non-directory path because it is portable).
    ///
    /// **Test isolation (CodeRabbit review on PR #96):** this test
    /// previously only set `CURATED_VAULT_ROOT` and let
    /// `resolve_brain_paths()` use the developer's real `$HOME/.brain`
    /// dir for the brain DB probe. We now also set `CURATED_BRAIN_DIR`
    /// to the same temp dir so the probe doesn't touch the real brain.
    /// `open_rw` will create a throwaway `brain.db` file in the temp
    /// dir; the watcher init failure happens later, at the `notify`
    /// backend level.
    #[test]
    fn watch_run_non_directory_vault_root_returns_exit_4() {
        let tmp = TempDir::new().unwrap();
        let file_path = tmp.path().join("not_a_dir.txt");
        std::fs::write(&file_path, "x").unwrap();
        let file_str = file_path.to_str().unwrap().to_string();
        temp_env::with_var("CURATED_VAULT_ROOT", Some(&file_str), || {
            temp_env::with_var(
                "CURATED_BRAIN_DIR",
                Some(tmp.path().to_str().unwrap()),
                || {
                    let r = watch_run(watch_run_short_opts());
                    assert!(
                        matches!(r, Ok(4)),
                        "non-directory vault root must surface as Ok(4) (notify init), got {r:?}"
                    );
                },
            );
        });
    }

    // ---- `ct wiki forget` source_ref resolver (PR #163) ----

    /// Open a fresh, fully-migrated in-memory brain connection. We use the
    /// lib's `open_in_memory` (not `AppDb::open_with_config`) because the
    /// `--like` selector only needs the schema, not the vault_root wiring.
    fn open_in_memory_brain() -> Connection {
        tauri_app_lib::db::connection::open_in_memory().expect("open in-memory brain")
    }

    /// Seed one `llm_wiki_entries` row with the given id and source_ref.
    /// Mirrors the column list in `wiki_forget`'s unit tests so it lines up
    /// with what the production migration produces.
    fn seed_entry_with_source_ref(conn: &Connection, id: &str, source_ref: &str) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embedding
             ) VALUES (?1, 'ent_forget_test', 'T', 'B', '[]', 'inferred', 'librarian_inferred',
                       NULL, ?2, 100, 100, NULL, 0, NULL, NULL, NULL)",
            rusqlite::params![id, source_ref],
        )
        .expect("seed entry");
    }

    #[test]
    fn resolve_refs_by_prefix_is_anchored_and_distinct() {
        let conn = open_in_memory_brain();
        seed_entry_with_source_ref(&conn, "e1", "evidence-alpha");
        seed_entry_with_source_ref(&conn, "e2", "evidence-alpha"); // duplicate ref
        seed_entry_with_source_ref(&conn, "e3", "evidence-beta");
        seed_entry_with_source_ref(&conn, "e4", "not-evidence-gamma"); // must NOT match

        let mut got = resolve_refs_by_prefix(&conn, "evidence-").unwrap();
        got.sort();
        assert_eq!(
            got,
            vec!["evidence-alpha".to_string(), "evidence-beta".to_string()]
        );
    }

    #[test]
    fn resolve_refs_by_prefix_rejects_wildcards() {
        let conn = open_in_memory_brain();
        let err = resolve_refs_by_prefix(&conn, "evid%nce");
        assert!(
            err.is_err(),
            "a `%` must be rejected, not treated as a wildcard"
        );

        let err2 = resolve_refs_by_prefix(&conn, "evid_nce");
        assert!(
            err2.is_err(),
            "an `_` must be rejected, not treated as a wildcard"
        );
    }

    // ---- redact_home (moved from `bin/ct.rs` so wiki_forget_cmd can use it
    //      and tests live with the implementation; PR #163) ----

    /// Exact match on the home directory itself collapses to `~`.
    #[test]
    fn redact_home_collapses_exact_match() {
        let home = "/Users/example-home";
        let _home_guard = HOME_LOCK.lock().unwrap();
        temp_env::with_var("HOME", Some(home), || {
            assert_eq!(redact_home(home), "~");
        });
    }

    /// A path outside the home directory is left verbatim.
    #[test]
    fn redact_home_leaves_non_home_paths_untouched() {
        let _home_guard = HOME_LOCK.lock().unwrap();
        temp_env::with_var("HOME", Some("/Users/example-home"), || {
            let outside = "/var/tmp/repo-docs";
            assert_eq!(redact_home(outside), outside);
        });
    }

    /// A child path under home redacts to `~<sep><rest>` using the
    /// platform's native separator — `Path::components()` is
    /// separator-aware, so on Windows a target using `\` still matches the
    /// home prefix and redacts, whereas the previous `str::strip_prefix` +
    /// `starts_with('/')` implementation only recognized `/` and would
    /// leave a `\`-separated Windows target printed verbatim (CodeRabbit
    /// review on PR #124).
    #[test]
    fn redact_home_redacts_child_path_using_platform_separator() {
        let sep = std::path::MAIN_SEPARATOR;
        let home = format!("{sep}Users{sep}example-home");
        let _home_guard = HOME_LOCK.lock().unwrap();
        temp_env::with_var("HOME", Some(home.as_str()), || {
            let target = format!("{home}{sep}.ssh{sep}id_ed25519");
            assert_eq!(redact_home(&target), format!("~{sep}.ssh{sep}id_ed25519"));
        });
    }

    /// A sibling directory that merely shares the home dir as a string
    /// prefix (e.g. `/Users/example-home-secrets`) must NOT be redacted —
    /// component-wise comparison must not treat it as "inside home".
    #[test]
    fn redact_home_does_not_match_a_string_prefix_sibling() {
        let _home_guard = HOME_LOCK.lock().unwrap();
        temp_env::with_var("HOME", Some("/Users/example-home"), || {
            let sibling = "/Users/example-home-secrets/file.txt";
            assert_eq!(redact_home(sibling), sibling);
        });
    }

    /// `std::fs::canonicalize` returns extended-length (`\\?\C:\...`) paths on
    /// Windows, whose leading component is `Prefix::VerbatimDisk`, while
    /// `dirs::home_dir` returns a plain `Prefix::Disk` path. Before
    /// `prefix_eq`, those compared unequal and a canonicalized home path
    /// printed verbatim — the leak `redact_home` exists to prevent, on a
    /// platform `build.yml` ships (`windows-latest`). `std::path::Prefix` is
    /// constructible on every platform, so this asserts the normalization
    /// itself on the dev's and CI's Unix hosts too (CodeRabbit, PR #129).
    #[test]
    fn prefix_eq_treats_a_verbatim_disk_as_the_plain_disk() {
        use std::path::Prefix::{Disk, VerbatimDisk};
        assert!(prefix_eq(VerbatimDisk(b'C'), Disk(b'C')));
        // Drive letters are case-insensitive on Windows.
        assert!(prefix_eq(VerbatimDisk(b'C'), Disk(b'c')));
        assert!(prefix_eq(Disk(b'c'), VerbatimDisk(b'C')));
        // Different drives must still be different roots.
        assert!(!prefix_eq(VerbatimDisk(b'C'), Disk(b'D')));
    }

    /// The UNC pair normalizes the same way, case-insensitively per share.
    #[test]
    fn prefix_eq_treats_a_verbatim_unc_as_the_plain_unc() {
        use std::ffi::OsStr;
        use std::path::Prefix::{VerbatimUNC, UNC};
        assert!(prefix_eq(
            VerbatimUNC(OsStr::new("server"), OsStr::new("share")),
            UNC(OsStr::new("SERVER"), OsStr::new("Share")),
        ));
        assert!(!prefix_eq(
            VerbatimUNC(OsStr::new("server"), OsStr::new("share")),
            UNC(OsStr::new("server"), OsStr::new("other")),
        ));
    }

    // Task 11 review fix: process-wide `$HOME` reads and writes must not
    // overlap across parallel tests — `temp-env`'s internal lock serializes
    // `with_var` CALLS against each other but does NOT cover a plain
    // `dirs::home_dir()` read (the redact_home canonicalize test), which
    // then saw a sibling's temporary HOME and returned an unredacted path.
    static HOME_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// End-to-end over *actual* `canonicalize` output for the real home dir,
    /// rather than a hand-written string: on Windows this is the
    /// `\\?\`-prefixed form, which must still collapse to `~`.
    ///
    /// Skipped when `canonicalize` resolved a symlink somewhere in `$HOME`
    /// (the two paths then name the same directory by genuinely different
    /// components, which no prefix normalization can bridge — that is the
    /// macOS `/var` → `/private/var` class of problem, handled at the call
    /// site by canonicalizing `vault_root`, not here).
    #[test]
    fn redact_home_collapses_actual_canonicalize_output_for_home() {
        // Hold the HOME lock for the WHOLE read→assert window: redact_home
        // re-reads `$HOME` internally, so a sibling test's temporary
        // with_var("HOME") inside the window redacted against the wrong
        // prefix and the assertion failed spuriously (full-suite-only flake).
        let _home_guard = HOME_LOCK.lock().unwrap();
        let Some(home) = dirs::home_dir() else {
            return;
        };
        let Ok(canonical) = std::fs::canonicalize(&home) else {
            return;
        };
        // Everything below the prefix/root must name the same components; only
        // the *representation* of the root may differ for this to be a fair
        // test of `component_eq`.
        let tail = |p: &std::path::Path| {
            p.components()
                .filter(|c| {
                    !matches!(
                        c,
                        std::path::Component::Prefix(_) | std::path::Component::RootDir
                    )
                })
                .map(|c| c.as_os_str().to_owned())
                .collect::<Vec<_>>()
        };
        if tail(&canonical) != tail(&home) {
            return;
        }
        assert_eq!(
            redact_home(&canonical.display().to_string()),
            "~",
            "canonicalize output for the home dir must redact to `~`; got {}",
            canonical.display()
        );
    }
}

// (TempDir is imported above the test module to satisfy clippy::items_after_test_module)
