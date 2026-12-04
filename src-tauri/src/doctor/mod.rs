//! `--doctor` subcommand implementation.
//!
//! Reports the current config path, parse status, and required block presence.
//! Returns distinct exit codes that map to remediation actions:
//!   0: config OK (required blocks present)
//!   1: config missing (run --onboard)
//!   2: malformed JSON (hand-repair or --onboard --force)
//!   3: required blocks absent (run --onboard to fill)
//!
//! Never echoes credential material.

use crate::retrieval::resolve_brain_paths;
use anyhow::Result;
use std::io::Write;

/// Run the doctor report against stdout.
pub fn run_doctor() -> Result<u32> {
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    run_doctor_to(&mut handle)
}

/// Run the doctor report, writing to `out`.
///
/// Split out from [`run_doctor`] so tests can capture the full report and
/// assert that no credential material is ever echoed.
pub fn run_doctor_to(out: &mut dyn Write) -> Result<u32> {
    let paths = resolve_brain_paths();

    writeln!(out, "Config path: {}", paths.config_path.display())?;
    writeln!(out, "Brain dir: {}", paths.brain_dir.display())?;
    writeln!(out, "DB path: {}", paths.db_path.display())?;
    writeln!(out)?;

    // Check if file exists. File-missing is reported by the path-exists check
    // below (exit 1); a missing file causes `load_lenient` to return Ok with
    // all *_missing flags set, which is the correct "needs onboarding" signal.
    if !paths.config_path.exists() {
        writeln!(out, "ERROR: config.json not found")?;
        writeln!(out, "Remediation: run `curated-thoughts --onboard`")?;
        return Ok(1); // Exit code 1
    }

    // Fatal load errors (malformed JSON, non-object root, non-string
    // vault_path) are reported as exit code 2 with a typed error message.
    // load_lenient's typed Result removed the previous string-match on
    // "malformed" inside diagnostics.
    let report = match crate::config::BrainConfig::load_lenient(&paths) {
        Ok(r) => r,
        Err(e) => {
            writeln!(out, "ERROR: config.json could not be loaded: {}", e)?;
            writeln!(
                out,
                "Remediation: hand-repair the file, or run `curated-thoughts --onboard --force` (backs up to config.json.bak)"
            )?;
            return Ok(2); // Exit code 2
        }
    };

    // Check for required blocks
    if report.generation_missing || report.embedding_missing {
        writeln!(out, "ERROR: required config blocks missing")?;
        if report.generation_missing {
            writeln!(out, "  - generation block absent")?;
        }
        if report.embedding_missing {
            writeln!(out, "  - embedding block absent")?;
        }
        writeln!(
            out,
            "Remediation: run `curated-thoughts --onboard` to fill missing blocks"
        )?;
        return Ok(3); // Exit code 3
    }

    // Check vault exists
    if let Some(vault_str) = &report.config.vault_path {
        // Expand a leading `~` so `~/vault` is resolved against the user's home
        // directory instead of being treated as a literal directory name.  This
        // mirrors onboarding's `expand_tilde` policy and prevents a spurious
        // "vault path does not exist" warning on a valid home-relative path.
        let expanded = if let Some(rest) = vault_str.strip_prefix("~/") {
            dirs::home_dir()
                .map(|h| h.join(rest).to_string_lossy().into_owned())
                .unwrap_or_else(|| vault_str.clone())
        } else {
            vault_str.clone()
        };
        let vault_path = std::path::PathBuf::from(&expanded);
        if !vault_path.exists() {
            writeln!(out, "WARNING: vault path does not exist: {}", vault_str)?;
        }
    }

    // Check DB exists
    if !paths.db_path.exists() {
        writeln!(
            out,
            "WARNING: brain.db not found at {}",
            paths.db_path.display()
        )?;
    }

    // All good
    writeln!(out, "Config OK")?;
    writeln!(out, "  Generation: configured")?;
    writeln!(out, "  Embedding: configured")?;

    // Check for legacy plaintext keys (warn without printing)
    if let Ok(gen_api_key) = std::env::var("GENERATION_API_KEY") {
        if !gen_api_key.is_empty() {
            writeln!(
                out,
                "NOTE: generation API key in environment (good practice)"
            )?;
        }
    }

    // Surface any legacy plaintext keys still living in config.json so the
    // operator can migrate them to env vars and reduce disk exposure.
    if report
        .config
        .generation
        .api_key
        .as_deref()
        .is_some_and(|s| !s.is_empty())
    {
        writeln!(
            out,
            "WARNING: generation.api_key found in config.json — migrate to GENERATION_API_KEY env var"
        )?;
    }
    if let Some(profile) = &report.config.embed_profile {
        let key_present = match profile {
            crate::embedder::EmbedProfile::Cloud { api_key, .. } => !api_key.is_empty(),
            crate::embedder::EmbedProfile::External { profile } => {
                profile.api_key.as_deref().is_some_and(|s| !s.is_empty())
            }
            crate::embedder::EmbedProfile::Local { .. } => false,
        };
        if key_present {
            writeln!(
                out,
                "WARNING: embed_profile.api_key found in config.json — migrate to EMBED_API_KEY env var"
            )?;
        }
    }

    // Wisdom floor check (spec §8.1–§8.3): warn when the active embed model
    // has no calibrated floor for the brain's current read scheme. Only
    // reached on the exit-0 path (after the exit-1/2/3 early exits above), so
    // it runs on a fully onboarded config. The warning never changes the exit
    // code and never prints credential material (the gate key carries no
    // api_key). T4 Fable m2 fold (Errata E4): the stub is PASSED THROUGH
    // instead of suppressing the check — the documented stub (`constant8`)
    // is calibrated under both schemes and stays silent; a stray value warns
    // with its stub key instead of the doctor going quiet while recall
    // abstains.
    let stub_env = crate::embedder::active_embed_stub();
    {
        // Absent key resolves to the default, mirroring `get_embed_profile`
        // (`vault/config.rs`): a fresh install legitimately defaults.
        let profile = report
            .config
            .embed_profile
            .clone()
            .unwrap_or_else(crate::embedder::EmbedProfile::default);
        // Read-only scheme read; T1.5 r1 MINOR fold: the in-memory fallback
        // applies ONLY when brain.db is absent (§8.1 step 3 raw fallback).
        // When the DB exists but cannot be opened, SKIP the check — an
        // in-memory connection would resolve raw and print the wrong
        // (scheme-less) key for an instr1-active brain.
        let conn = if paths.db_path.exists() {
            crate::retrieval::open_brain_readonly(&paths.db_path).ok()
        } else {
            rusqlite::Connection::open_in_memory().ok()
        };
        if let Some(conn) = conn {
            match crate::wisdom_match::wisdom_floor_state(&profile, stub_env.as_deref(), &conn) {
                crate::wisdom_match::WisdomFloorState::Uncalibrated { gate_key } => {
                    writeln!(
                        out,
                        "WARNING: embed model \"{gate_key}\" has no calibrated wisdom floor — automatic fact delivery (wisdom match) will abstain. See docs/benchmarks/ for calibrated models."
                    )?;
                }
                crate::wisdom_match::WisdomFloorState::SchemeUnreadable => {
                    // Distinct fail-closed text (T1.5 r1 delta fold): the
                    // scheme state itself is unreadable, so naming a gate key
                    // here could print a key that IS calibrated under its raw
                    // row — misleading. The abstention fact is what matters.
                    writeln!(
                        out,
                        "WARNING: embed scheme state unreadable — automatic fact delivery (wisdom match) will abstain. Check llm_wiki_meta.wisdom_active_scheme."
                    )?;
                }
                crate::wisdom_match::WisdomFloorState::Calibrated => {}
            }
        } else if paths.db_path.exists() {
            // brain.db exists but cannot be opened (permissions, lock): the
            // lane's whole defect is SILENT abstention, so this path must not
            // be silent either (T3 delta MINOR fold). DISTINCT text (T4
            // Fable m3): the scheme meta is not the problem here — the
            // database itself is unreachable.
            writeln!(
                out,
                "WARNING: brain.db could not be opened — automatic fact delivery (wisdom match) will abstain."
            )?;
        }
    }

    // Strict blocks the configured external embedder (#393 W6.3). Warning
    // only: the exit code is unchanged and neither URL nor key is printed.
    let gate = crate::embedder::embedding_gate_status(&paths);
    // #393 W8.5: a Local profile with nothing cached is blocked too, and
    // would otherwise see no warning.
    if gate.fastembed_gated {
        writeln!(
            out,
            "WARNING: strict privacy mode blocks the local vector model download and it is not cached — new facts are saved without an embedding."
        )?;
        writeln!(
            out,
            "Remediation: choose Ephemeral or Connected mode and restart the app so the model can download, then switch back if you wish."
        )?;
    }
    if gate.gated {
        writeln!(
            out,
            "WARNING: strict privacy mode blocks non-loopback embedding endpoints — semantic search and wisdom match run degraded."
        )?;
        // The counts line needs a readable brain.db; without one it is left out.
        let counts = crate::retrieval::open_brain_readonly(&paths.db_path).and_then(|conn| {
            Ok((
                crate::embed_sweep::count_unembedded_chunks(&conn)?,
                crate::embed_sweep::count_null_entries(&conn)?,
            ))
        });
        if let Ok((chunks, entries)) = counts {
            writeln!(
                out,
                "  {chunks} document chunks and {entries} facts have no embedding."
            )?;
        }
        writeln!(
            out,
            "Remediation: switch to a local (on-device) embed profile, point a local Ollama profile at a loopback host, or choose Ephemeral or Connected mode; then run Maintenance → Re-embed or `ct reindex repair-embed-key --stale`."
        )?;
    }

    Ok(0) // Exit code 0
}
