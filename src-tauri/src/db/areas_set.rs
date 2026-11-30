//! `ct wisdom areas set` — candidate VALIDATION + REFUSALS ONLY
//! (spec §4.3.1–4.3.2 rev 2, lane 4 task 2). No write, no preview
//! structure, no `--force` branching, no CLI wiring here — those are
//! task 3.
//!
//! Order (spec §4.3): resolve the hub FIRST (exact `wisdom.areas_paths`
//! key, §3.3 collision fail-closed, chain walk + liveness), THEN validate
//! the FULL candidate through `parse_areas_file` before any write could
//! happen. Case-only near-duplicate names refuse loudly (§6.5 NOCASE
//! union; the file defines the spelling). Refusals, never degrade;
//! refusal texts reuse the `areas_rename.rs` / `cmds.rs` precedents
//! reworded to "set refused".

use anyhow::{anyhow, bail, Result};
use rusqlite::{Connection, OpenFlags};

use crate::config::hub_resolver::{configured_survivors, detect_collision, live_survivor, parse_areas_file};
use crate::config::WisdomConfig;

/// What one validated candidate would set (validation output only —
/// the write/preview fields come with task 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreasSetValidation {
    /// The hub id exactly as configured (and passed via `--hub`).
    pub hub: String,
    /// The areas-file path named by the configured key.
    pub areas_path: std::path::PathBuf,
    /// The validated candidate's ordered (name, patterns) list.
    pub areas: Vec<(String, Vec<String>)>,
}

/// Validate a `set` candidate for `hub_id`, opening `db_path` READ-ONLY.
/// The missing-`brain.db` refusal belongs HERE (the entry fn that resolves
/// the db path), following the `wisdom_areas_rename_cmd` shell pattern
/// (`tools/src/cmds.rs:2066-2071`, the "run ingest first" hint). This task
/// writes NOTHING — not the file, not the brain, not the config.
pub fn areas_set_validate(
    db_path: &std::path::Path,
    cfg: &WisdomConfig,
    hub_id: &str,
    candidate_yaml: &str,
) -> Result<AreasSetValidation> {
    if !db_path.exists() {
        bail!(
            "brain.db not found at {} — run ingest first",
            db_path.display()
        );
    }
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| anyhow!("open {}: {e}", db_path.display()))?;
    areas_set_validate_conn(&conn, cfg, hub_id, candidate_yaml)
}

/// The connection-taking core (db-layer shape, like `areas_rename`):
/// hub resolution, then full-candidate validation.
pub fn areas_set_validate_conn(
    conn: &Connection,
    cfg: &WisdomConfig,
    hub_id: &str,
    candidate_yaml: &str,
) -> Result<AreasSetValidation> {
    // §4.3.1 (validation order step 1): resolve the hub FIRST — the exact
    // `wisdom.areas_paths` key, no path resolution, no fuzzy lookup. An
    // unconfigured/empty map refuses with the `cmds.rs:2093-2099` text
    // reworded to the "set refused" form.
    if cfg.areas_paths.is_empty() {
        bail!(
            "set refused: wisdom.areas_paths is not configured — there is no hub \
             to set against"
        );
    }
    let Some((_, areas_path)) = cfg.areas_paths.iter().find(|(id, _)| id == hub_id) else {
        let keys = cfg
            .areas_paths
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        bail!(
            "set refused: hub `{hub_id}` is not a configured wisdom.areas_paths key; \
             configured keys: {keys}"
        );
    };

    // §3.3 fail-closed: a same-survivor collision fails the whole block —
    // the ONE `configured_survivors` walk, no inline duplicate.
    let survivors = configured_survivors(conn, cfg);
    if let Some(reason) = detect_collision(&survivors) {
        bail!("set refused: configured hubs collide: {reason}");
    }

    // Dead/unresolvable hub refuses (chain walk + liveness, reused).
    live_survivor(conn, hub_id)
        .map_err(|reason| anyhow!("set refused: hub {hub_id} unresolvable: {reason}"))?;

    // §4.3.2 (validation order step 2): validate the FULL candidate BEFORE
    // any write. YAML through the existing `parse_areas_file` — string
    // names, non-empty names, string patterns, valid globs; serde_yaml
    // itself refuses duplicate keys. No new validation vocabulary.
    let file = parse_areas_file(candidate_yaml).map_err(|e| {
        // The refusal line CARRIES the parse error (glob/names/patterns
        // detail stays visible) instead of masking it with a bare context.
        anyhow!("set refused: candidate areas file is invalid: {e}")
    })?;

    // §6.5 NOCASE collision: two names differing only by ASCII case would
    // collide in the NOCASE union — refuse loudly; the file defines the
    // spelling.
    let mut seen: std::collections::HashMap<String, &str> = std::collections::HashMap::new();
    for (name, _) in &file.areas {
        let lower = name.to_ascii_lowercase(); // ASCII-only: SQLite NOCASE folds ASCII letters only (§6.5; `classify.rs` precedent)
        if let Some(prev) = seen.get(&lower) {
            // Defensive: serde_yaml already rejects duplicate keys, so an
            // exact (identical-spelling) repeat can never reach here.
            if *prev != name.as_str() {
                bail!(
                    "set refused: case-only near-duplicate area names `{prev}` and \
                     `{name}` collide in the NOCASE union; the file defines the spelling"
                );
            }
        }
        seen.insert(lower, name);
    }

    Ok(AreasSetValidation {
        hub: hub_id.to_string(),
        areas_path: areas_path.clone(),
        areas: file.areas,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connection::open_in_memory;

    /// WisdomConfig pointing `ent-hub` at a real areas file under `dir`
    /// (the `areas_rename.rs` fixture shape; the file itself is NOT read
    /// for validation — the candidate comes in as bytes — but the key
    /// must exist).
    fn cfg_with_hub(dir: &std::path::Path, areas_yaml: &str) -> WisdomConfig {
        let checkout = dir.join("checkout");
        std::fs::create_dir_all(&checkout).unwrap();
        let path = checkout.join(".ct-areas.yaml");
        std::fs::write(&path, areas_yaml).unwrap();
        WisdomConfig {
            areas_paths: vec![("ent-hub".to_string(), path.clone())],
            org_entity_id: None,
        }
    }

    fn seed_entity(conn: &Connection, id: &str) {
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES (?1, ?1, 'concept', 'summary', 100, 100)",
            [id],
        )
        .unwrap();
    }

    const VALID_YAML: &str = "areas:\n  old:\n    - \"**\"\n  new:\n    - \"src/**\"\n";

    /// Test 1: a valid candidate passes.
    #[test]
    fn valid_candidate_passes() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_with_hub(dir.path(), VALID_YAML);
        seed_entity(&conn, "ent-hub");
        let v = areas_set_validate_conn(&conn, &cfg, "ent-hub", VALID_YAML).unwrap();
        assert_eq!(v.hub, "ent-hub");
        assert_eq!(
            v.areas,
            vec![
                ("old".to_string(), vec!["**".to_string()]),
                ("new".to_string(), vec!["src/**".to_string()]),
            ]
        );
    }

    /// Test 2 (spec §9 set-13): a duplicate YAML key fed to
    /// `parse_areas_file` ERRORS — pins the serde_yaml behavior.
    #[test]
    fn duplicate_yaml_key_errors_in_parse_areas_file() {
        let dup = "areas:\n  deploy:\n    - \"src/**\"\n  deploy:\n    - \"lib/**\"\n";
        assert!(parse_areas_file(dup).is_err(), "serde_yaml must refuse duplicate keys");
        // set-13 through the full `set` path too: the wrapper refusal text
        // carries the parse error (spec §4.3.2 step 2).
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_with_hub(dir.path(), VALID_YAML);
        seed_entity(&conn, "ent-hub");
        let err = format!(
            "{}",
            areas_set_validate_conn(&conn, &cfg, "ent-hub", dup).unwrap_err()
        );
        assert!(
            err.contains("set refused: candidate areas file is invalid:"),
            "{err}"
        );
    }

    /// Test 3 (spec §6.5): case-only near-duplicate names refuse loudly.
    #[test]
    fn case_only_near_duplicate_names_refuse() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_with_hub(dir.path(), VALID_YAML);
        seed_entity(&conn, "ent-hub");
        let candidate =
            "areas:\n  Deploy:\n    - \"src/**\"\n  deploy:\n    - \"lib/**\"\n";
        let err = format!(
            "{}",
            areas_set_validate_conn(&conn, &cfg, "ent-hub", candidate).unwrap_err()
        );
        assert!(err.contains("set refused"), "{err}");
        assert!(err.contains("Deploy") && err.contains("deploy"), "{err}");
    }

    /// Delta-minor-1 guard (§6.5: NOCASE folds ASCII letters ONLY): two
    /// names differing by NON-ASCII case (`Ärea`/`ärea`) do NOT collide —
    /// the fold is `to_ascii_lowercase`, so this pair stays two distinct
    /// areas. Pins the M1 fix against a quiet revert to Unicode
    /// `to_lowercase` (which WOULD refuse here).
    #[test]
    fn non_ascii_case_pair_does_not_collide() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_with_hub(dir.path(), VALID_YAML);
        seed_entity(&conn, "ent-hub");
        let candidate =
            "areas:\n  Ärea:\n    - \"src/**\"\n  ärea:\n    - \"lib/**\"\n";
        let v = areas_set_validate_conn(&conn, &cfg, "ent-hub", candidate);
        assert!(v.is_ok(), "{v:?}");
    }

    /// Test 4: an invalid glob pattern refuses.
    #[test]
    fn invalid_glob_pattern_refuses() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_with_hub(dir.path(), VALID_YAML);
        seed_entity(&conn, "ent-hub");
        let candidate = "areas:\n  deploy:\n    - \"[bad\"\n";
        let err = format!(
            "{}",
            areas_set_validate_conn(&conn, &cfg, "ent-hub", candidate).unwrap_err()
        );
        assert!(err.contains("set refused") && err.contains("invalid glob"), "{err}");
    }

    /// Test 5: unknown hub refuses, ALL configured keys listed.
    #[test]
    fn unknown_hub_refuses_listing_all_configured_keys() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = cfg_with_hub(dir.path(), VALID_YAML);
        cfg.areas_paths.push((
            "ent-second".to_string(),
            std::path::PathBuf::from("/nonexistent/.ct-areas.yaml"),
        ));
        let err = format!(
            "{}",
            areas_set_validate_conn(&conn, &cfg, "ent-nope", VALID_YAML).unwrap_err()
        );
        assert!(err.contains("set refused"), "{err}");
        assert!(err.contains("ent-hub") && err.contains("ent-second"), "{err}");
    }

    /// Test 6: empty/unconfigured `wisdom.areas_paths` refuses with the
    /// `cmds.rs:2095` precedent text reworded to the "set refused" form.
    #[test]
    fn unconfigured_areas_paths_refuses() {
        let conn = open_in_memory().unwrap();
        let cfg = WisdomConfig {
            areas_paths: Vec::new(),
            org_entity_id: None,
        };
        let err = format!(
            "{}",
            areas_set_validate_conn(&conn, &cfg, "ent-hub", VALID_YAML).unwrap_err()
        );
        assert!(err.contains("set refused"), "{err}");
        assert!(err.contains("not configured"), "{err}");
    }

    /// Test 7b (spec §3.3): two configured keys resolving to the same
    /// survivor refuse the whole set (fail-closed collision).
    #[test]
    fn same_survivor_collision_refuses() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = cfg_with_hub(dir.path(), VALID_YAML);
        cfg.areas_paths.push((
            "ent-second".to_string(),
            cfg.areas_paths[0].1.clone(), // SAME areas file
        ));
        seed_entity(&conn, "ent-hub");
        seed_entity(&conn, "ent-second");
        conn.execute(
            "INSERT INTO entity_redirects (entity_id, merged_into, created_at) VALUES ('ent-second', 'ent-hub', 1)",
            [],
        )
        .unwrap();
        let err = format!(
            "{}",
            areas_set_validate_conn(&conn, &cfg, "ent-hub", VALID_YAML).unwrap_err()
        );
        assert!(err.contains("set refused: configured hubs collide"), "{err}");
    }

    /// Test 7c: a configured key whose entity row is missing refuses with
    /// the reworded unresolvable text (guards the wording against drift).
    /// The `survivor … not live` wording comes from the reused liveness
    /// helper, not this module — that coupling is INTENTIONAL (the guard
    /// exists to catch wording drift at the user-facing seam).
    #[test]
    fn missing_hub_entity_refuses_unresolvable() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_with_hub(dir.path(), VALID_YAML);
        // NOTE: no seed_entity for "ent-hub" — the row is missing.
        let err = format!(
            "{}",
            areas_set_validate_conn(&conn, &cfg, "ent-hub", VALID_YAML).unwrap_err()
        );
        assert!(
            err.contains(
                "set refused: hub ent-hub unresolvable: survivor ent-hub not live"
            ),
            "{err}"
        );
    }

    /// Test 8 (spec §9 test 12): missing `brain.db` refuses with the
    /// "run ingest first" form — the ENTRY fn that resolves the db path.
    #[test]
    fn missing_brain_db_refuses_with_run_ingest_first() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_with_hub(dir.path(), VALID_YAML);
        let db_path = dir.path().join("brain.db"); // never created
        let err = format!(
            "{}",
            areas_set_validate(&db_path, &cfg, "ent-hub", VALID_YAML).unwrap_err()
        );
        assert!(err.contains("run ingest first"), "{err}");
    }
}
