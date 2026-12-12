//! `ct wisdom areas set` — candidate validation, refusals, preview, and the
//! atomic write (spec §4.3.1–4.3.7 rev 2, lane 4 tasks 2–3). The single
//! entry point is [`areas_set`]; there is no separate validator.
//!
//! Order (spec §4.3): resolve the hub FIRST (exact `wisdom.areas_paths`
//! key, §3.3 collision fail-closed, chain walk + liveness), THEN validate
//! the FULL candidate through `parse_areas_file` before any write could
//! happen. Case-only near-duplicate names refuse loudly (§6.5 NOCASE
//! union; the file defines the spelling). Refusals, never degrade;
//! refusal texts reuse the `areas_rename.rs` / `cmds.rs` precedents
//! reworded to "set refused".

use anyhow::{anyhow, bail, Result};
use rusqlite::Connection;

use crate::config::hub_resolver::{
    configured_survivors, detect_collision, live_survivor, parse_areas_file,
};
use crate::config::{absolute_normalized, BrainConfig, WisdomConfig};
use crate::retrieval::BrainPaths;

// ---------------------------------------------------------------------------
// Task 3 (spec §4.3.3–4.3.7, §12.5): preview, atomic write, `--force`
// branching, decision-5 registration. LIB-SIDE ONLY — clap wiring, `tools/`
// dispatch, and the real overlap walk are Task 4/5 (walk landed in CR#8).
// ---------------------------------------------------------------------------

/// One area's preview line: name + pattern count (§4.3 step 6).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AreasSetAreaPreview {
    pub name: String,
    pub pattern_count: usize,
}

/// The decision-5 registration preview: `wisdom.areas_paths[<hub>] =
/// <abs path>` would be recorded through `BrainConfig::write` on `--yes`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AreasSetRegistrationPreview {
    pub hub: String,
    pub path: std::path::PathBuf,
}

/// The dry-run preview (§4.3 step 6): data only — a dry run writes NOTHING
/// (no areas file, no config.json, no db). `Serialize` for Task 4's `--json`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AreasSetPreview {
    pub hub: String,
    pub target_path: std::path::PathBuf,
    pub areas: Vec<AreasSetAreaPreview>,
    pub would_overwrite: bool,
    pub registration: Option<AreasSetRegistrationPreview>,
    /// One line per detected overlap (§4.3 step-2 tail). Overlap is LEGAL.
    /// Detection is WALK-based (§4.3.2, CR#8): a file under the checkout,
    /// via the §5.1a walk, matched by patterns of two different areas.
    pub overlap_warnings: Vec<String>,
}

/// The execute summary (§4.3 step 3): names the hub, the file path, and the
/// area count. `Serialize` for Task 4's `--json`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AreasSetSummary {
    pub hub: String,
    pub path: std::path::PathBuf,
    pub area_count: usize,
    /// True when the decision-5 registration write actually happened.
    pub registered_path: bool,
    pub overlap_warnings: Vec<String>,
}

impl AreasSetSummary {
    /// The ONE summary line (§4.3 step 3): hub, file path, area count.
    pub fn summary_line(&self) -> String {
        format!(
            "set {} area(s) for hub `{}` at {}",
            self.area_count,
            self.hub,
            self.path.display()
        )
    }
}

/// The outcome: a dry run previews (writes nothing); `--yes` executes.
#[derive(Debug, Clone, PartialEq)]
pub enum AreasSetOutcome {
    Preview(AreasSetPreview),
    Executed(AreasSetSummary),
}

/// The `set` request parameters (Task 4's clap surface maps 1:1 onto these):
/// `hub` + already-validated-input `candidate_yaml` (stdin bytes verbatim or
/// the canonical inline render — the split is Task 4's CLI surface), the
/// `--file <abs-path>` equivalent, and the `--yes`/`--force` switches.
pub struct AreasSetRequest<'a> {
    pub hub: &'a str,
    pub candidate_yaml: &'a str,
    pub explicit_path: Option<&'a std::path::Path>,
    pub yes: bool,
    pub force: bool,
}

/// The full `set` flow over an ALREADY-VALIDATED-INPUT contract: the caller
/// passes the raw candidate text (stdin bytes verbatim, or the canonical
/// inline render — the stdin-vs-inline split is Task 4's CLI surface); this
/// fn validates it, branches on FILE EXISTENCE (`Path::exists`, §6.3 —
/// `load_areas_file`'s "areas file not found" is NOT the signal), and on
/// `--yes`/`--force`:
///
/// - dry run (default, `yes = false`): returns [`AreasSetOutcome::Preview`]
///   and writes NOTHING.
/// - `--yes` + new file: writes the candidate bytes VERBATIM (comments
///   survive, §4.3 step 7) via write-to-temp + rename.
/// - `--yes` + existing file without `force`: refuses — never merge,
///   never edit in place (Decision 2).
/// - `--yes --force`: replaces the WHOLE file; an atomic-write failure
///   leaves the old file intact.
///
/// Decision 5 (option (i), SETTLED): when `explicit_path` (the `--file
/// <abs-path>` parameter) names an UNREGISTERED hub, the execute path
/// records `wisdom.areas_paths[<hub>] = <abs path>` through
/// [`BrainConfig::write`]; a dry run only previews it. Key already exists
/// AND matches → no config write. Unregistered hub with NO path parameter
/// → refuse (never infer a path).
///
/// Writes NO brain state: no db write, no audit row (spec §7) — the
/// connection stays read-only (collision/dead-hub guards only).
pub fn areas_set(
    conn: &Connection,
    brain_cfg: &mut BrainConfig,
    paths: &BrainPaths,
    req: AreasSetRequest<'_>,
) -> Result<AreasSetOutcome> {
    let AreasSetRequest {
        hub: hub_id,
        candidate_yaml,
        explicit_path,
        yes,
        force,
    } = req;
    // B1 (task-3 fold): a DEGRADED wisdom load (`raw_wisdom` set — the
    // loader refused the on-disk block, e.g. duplicate checkout-root) means
    // `write()` would replace the whole on-disk `wisdom` object and
    // permanently delete every other registration. Registration and re-point
    // therefore REFUSE with the loader's diagnostic (re-derived by
    // round-tripping the captured raw block through `WisdomConfig::from_value`
    // — the ingest precedent: "the guard here is the backstop", callers
    // check the flag first; `write()`'s leave-untouched guard is second).
    // Degraded ⇒ `wisdom` is `None`. Fold 2 (m-a): the guard no longer keys
    // on the explicit path — BOTH callers get the same honest refusal. A
    // no-path caller with degraded wisdom would otherwise sail past this
    // guard, fail the (None, None) unregistered refusal (or worse, a
    // mis-keyed arm) with a message that hides the real problem: the
    // on-disk wisdom block is broken.
    if brain_cfg.raw_wisdom.is_some() {
        let reason = brain_cfg
            .raw_wisdom
            .as_ref()
            .and_then(|raw| WisdomConfig::from_value(raw).err())
            .map(|e| e.to_string())
            .unwrap_or_else(|| "wisdom block unusable".to_string());
        bail!(
            "set refused: the on-disk wisdom block is degraded and was left \
             UNSCOPED: {reason} — fix config.json by hand; set never writes \
             over a degraded wisdom block"
        );
    }
    // §4.3.1 guards: the unconfigured-map / unknown-key refusals come FIRST (spec §9 set-2 /
    // set-3 contract texts: the unknown-hub refusal LISTS the configured
    // keys; the empty-map refusal uses the rename text form). Without this
    // ordering an unregistered hub never reaches the decision-5 branch —
    // the later liveness check pre-empts it with "survivor … not live",
    // which names the wrong problem for a hub that is simply not a
    // configured key. Registration (`--file`) skips both: an unregistered
    // hub is registration's PREMISE. Then ONE `configured_survivors` walk
    // for the §3.3 fail-closed collision check, then chain walk + liveness
    // for THIS hub. Read-only db use only (§7).
    let wisdom = brain_cfg.wisdom.clone().unwrap_or_default();
    if explicit_path.is_none() {
        if wisdom.areas_paths.is_empty() {
            bail!(
                "set refused: wisdom.areas_paths is not configured — there is no hub \
                 to set against"
            );
        }
        if wisdom.areas_paths.iter().all(|(id, _)| id != hub_id) {
            let keys = wisdom
                .areas_paths
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            bail!(
                "set refused: hub `{hub_id}` is not a configured wisdom.areas_paths key; \
                 configured keys: {keys} — pass --file <abs-path> to register it; \
                 set never infers a path"
            );
        }
    }
    let survivors = configured_survivors(conn, &wisdom);
    if let Some(reason) = detect_collision(&survivors) {
        bail!("set refused: configured hubs collide: {reason}");
    }
    let hub_survivor = live_survivor(conn, hub_id)
        .map_err(|reason| anyhow!("set refused: hub {hub_id} unresolvable: {reason}"))?;

    // Target-path resolution + the decision-5 branch (§4.3.7, Decision 5 =
    // option (i)): the configured key wins; an explicit path (`--file
    // <abs-path>`) registers an UNREGISTERED hub; a registered hub is never
    // re-pointed; no path + unregistered refuses (never infer).
    let configured = wisdom
        .areas_paths
        .iter()
        .find(|(id, _)| id == hub_id)
        .map(|(_, p)| p.clone());
    // m-b (fold 2): the decision-5 candidate `WisdomConfig`, built and
    // round-trip-validated ONCE in the (None, Some) arm above and carried —
    // the SAME instance — into the registration write, so validated config
    // == written config. `None` on every other branch (registration_due
    // is then false and this stays unused).
    let mut candidate_wisdom: Option<WisdomConfig> = None;
    let (target, registration_due) = match (configured, explicit_path) {
        (Some(configured), Some(explicit)) => {
            // m1 (task-3 fold): compare the absolute-NORMALIZED forms, not
            // raw `PathBuf` equality — `./x/.ct-areas.yaml` and `x/.ct-areas.yaml`
            // are the same registration (the load-time comparison form, §3.3).
            if absolute_normalized(&configured) != absolute_normalized(explicit) {
                bail!(
                    "set refused: wisdom.areas_paths[{hub_id}] is {}; refusing to re-point \
                     it to {} — edit the configuration instead (set never re-points a \
                     registered hub)",
                    configured.display(),
                    explicit.display()
                );
            }
            (configured, false)
        }
        (Some(configured), None) => (configured, false),
        (None, Some(explicit)) => {
            if !explicit.is_absolute() {
                bail!(
                    "set refused: --file path must be absolute; got {}",
                    explicit.display()
                );
            }
            // M1 (task-3 fold) + m-b (fold 2): never write a config the next
            // load REJECTS — build the candidate (existing entries + this
            // one) and round-trip it through `WisdomConfig::from_value`
            // before writing. A duplicate normalized parent would otherwise
            // pass the `is_absolute` check and fail closed on the next load
            // (`WISDOM_DUP_DROP_PREFIX`) → every hub UNSCOPED. The SAME
            // instance is carried into the registration write below
            // (validated config == written config; no rebuild to drift).
            let mut candidate = brain_cfg.wisdom.clone().unwrap_or_default();
            candidate
                .areas_paths
                .push((hub_id.to_string(), explicit.to_path_buf()));
            if let Err(e) = WisdomConfig::from_value(
                // m-c (fold 2): `?` on the anyhow path — a serialization
                // failure of a typed struct is an error, not a panic.
                &serde_json::to_value(&candidate)?,
            ) {
                bail!(
                    "set refused: registering `{hub_id}` at {} would make the wisdom \
                     block fail closed on the next load: {e}",
                    explicit.display()
                );
            }
            candidate_wisdom = Some(candidate);
            (explicit.to_path_buf(), true)
        }
        (None, None) => bail!(
            "set refused: hub `{hub_id}` is not registered in wisdom.areas_paths and no \
             --file <abs-path> was provided — set never infers a path"
        ),
    };

    // CR#9 (§3.3 / §6.5): same-survivor collision is fail-closed for BOTH
    // commands. The check above covers the LOADED config only; a
    // registration that would CREATE a collision (this hub resolving to the
    // survivor of an already-configured key) would make the wisdom block
    // fail closed on the next load. It sits in the validation phase —
    // before the preview returns and before any write — so preview and
    // `--yes` both refuse.
    if registration_due {
        if let Some((other, _)) = survivors.iter().find(|(_, sur)| *sur == hub_survivor) {
            bail!(
                "set refused: registering `{hub_id}` would create a same-survivor \
                 collision with configured key `{other}` (both resolve to \
                 `{hub_survivor}`)"
            );
        }
    }

    // §4.3.2 (validation order step 2): validate the FULL candidate BEFORE
    // anything is written — same parse + §6.5 case-dup guard as validation.
    let file = parse_areas_file(candidate_yaml)
        .map_err(|e| anyhow!("set refused: candidate areas file is invalid: {e}"))?;
    refuse_case_only_duplicates(&file.areas)?;
    // T4 cycle-1 fold M1: an area with an EMPTY pattern list can never match
    // anything — refuse it at AUTHORING time only. The shared parser stays
    // permissive (runtime loads of existing files must not change).
    if let Some((name, _)) = file.areas.iter().find(|(_, pats)| pats.is_empty()) {
        bail!(
            "set refused: area `{name}` has an empty pattern list — remove the area or \
             give it at least one pattern"
        );
    }

    // §4.3 step-2 tail: overlap warnings — overlap is LEGAL, one warning
    // line per detection, WALK-based over the target's checkout (CR#8).
    let overlap_warnings = overlap_warnings(&target, &file.areas);

    // §6.3: existence branching tests FILE EXISTENCE first — `Path::exists`
    // on the target; `load_areas_file`'s "areas file not found" is NOT the
    // signal.
    let exists = target.exists();

    // §4.3 step 6: dry-run default — preview data only, writes NOTHING.
    if !yes {
        return Ok(AreasSetOutcome::Preview(AreasSetPreview {
            hub: hub_id.to_string(),
            target_path: target.clone(),
            areas: file
                .areas
                .iter()
                .map(|(name, patterns)| AreasSetAreaPreview {
                    name: name.clone(),
                    pattern_count: patterns.len(),
                })
                .collect(),
            would_overwrite: exists,
            registration: registration_due.then(|| AreasSetRegistrationPreview {
                hub: hub_id.to_string(),
                path: target.clone(),
            }),
            overlap_warnings,
        }));
    }

    // §4.3 steps 3–5: execute. Existing file without `--force` refuses
    // (Decision 2: never merge, never in-place); otherwise the whole file
    // is replaced with the candidate bytes VERBATIM (step 7 — comments
    // survive, no re-render) via write-to-temp + rename.
    // m3 (task-3 fold): known TOCTOU gap — the `exists` check above and the
    // rename inside `atomic_write` are not atomic together: a concurrent
    // writer can create or remove the target between the check and the
    // rename (POSIX rename replaces unconditionally, so the check gates the
    // refusal UX, not data loss). Closing the gap needs
    // renameat2/RENAME_NOREPLACE — out of scope for this fold (controller).
    if exists && !force {
        bail!(
            "set refused: {} already exists — pass --force to replace the whole file \
             (never merge)",
            target.display()
        );
    }
    atomic_write(&target, candidate_yaml.as_bytes())?;

    // Decision-5 registration (option (i)): record the unregistered hub's
    // path through `BrainConfig::write`. Key already exists AND matches →
    // no config write (handled by `registration_due == false` above).
    let mut registered_path = false;
    if registration_due {
        // m2 (task-3 fold): operate on a candidate CLONE — a failed config
        // write must not leave the in-memory `brain_cfg.wisdom` mutated
        // (the caller's handle would then disagree with what is actually on
        // disk). Fold 2 (m-b): the candidate is the instance ALREADY built
        // and validated above — rebuilt-with-push removed.
        let mut candidate = brain_cfg.clone();
        // Minor 2 (fold 3): a REAL guard, not a debug_assert — release
        // builds must never write a `None` wisdom on an unexpected path.
        // Controller compile fix: the guard unwraps to `WisdomConfig`; the
        // field is `Option<WisdomConfig>` — re-wrap in `Some`.
        candidate.wisdom = Some(
            candidate_wisdom
                .take()
                .ok_or_else(|| anyhow!("internal: registration candidate missing"))?,
        );
        candidate.write(paths).map_err(|e| {
            anyhow!(
                "set partially applied: areas file written to {}, but the \
             wisdom.areas_paths registration write failed: {e} — the areas file is \
             NOT rolled back; re-run with `--force --yes --file {}` to rewrite it \
             and retry registration",
                target.display(),
                target.display()
            )
        })?;
        brain_cfg.wisdom = candidate.wisdom;
        registered_path = true;
    }

    Ok(AreasSetOutcome::Executed(AreasSetSummary {
        hub: hub_id.to_string(),
        path: target,
        area_count: file.areas.len(),
        registered_path,
        overlap_warnings,
    }))
}

/// §6.5 NOCASE collision guard — THE implementation (T3 cycle-1 fold 1: the
/// former test-only validator's inline copy is gone): two names differing only by ASCII case
/// collide in the NOCASE union — refuse loudly; the file defines the
/// spelling.
fn refuse_case_only_duplicates(areas: &[(String, Vec<String>)]) -> Result<()> {
    let mut seen: std::collections::HashMap<String, &str> = std::collections::HashMap::new();
    for (name, _) in areas {
        // ASCII-only: SQLite NOCASE folds ASCII letters only (§6.5;
        // `classify.rs` precedent).
        let lower = name.to_ascii_lowercase();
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
    Ok(())
}

/// §4.3.2 / step-2 tail: one warning line per overlap, WALK-based. Overlap
/// means a file on disk under the checkout — USING THE SAME WALK AS §5.1a
/// (`walk_checkout_files`) — matched by patterns of two different areas
/// (first match in file order still wins; overlap is legal). One line per
/// (area-a, area-b, pattern-of-a) for every pattern of `a` that matches a
/// file also matched by `b`; dedup via `BTreeSet` so many overlapping files
/// still yield ONE line per triple. Truncation at the default cap is
/// surfaced as ONE trailing note (never a silent drop — delta review
/// minor #3) but is not a refusal. A missing checkout (nothing on disk to
/// overlap) yields no warnings; a failed walk degrades to one explicit
/// "skipped" line — never a silent drop, never a refusal.
fn overlap_warnings(target: &std::path::Path, areas: &[(String, Vec<String>)]) -> Vec<String> {
    use globset::{Glob, GlobSet, GlobSetBuilder};
    let root = crate::config::hub_resolver::checkout_root(target);
    if !root.is_dir() || areas.len() < 2 {
        return Vec::new();
    }
    // Per area, per pattern: the compiled matcher. Defensive recompile —
    // the patterns already passed `parse_areas_file` (this is the third
    // compile alongside parse and check's finding (b) — delta review
    // minor #4 notes it is intentional hardening for direct callers); a
    // failure here degrades like a walk failure.
    let mut compiled: Vec<Vec<(&str, GlobSet)>> = Vec::with_capacity(areas.len());
    for (_, patterns) in areas {
        let mut per_area = Vec::with_capacity(patterns.len());
        for p in patterns {
            // Areas glob semantics (#367 item 5): plain `Glob::new` keeps
            // globset's default `literal_separator(false)`, so `*` matches `/`
            // (`src/*` matches `src/a/b.rs`). Every areas build site must use
            // the same default; tests in hub_resolver.rs pin it.
            let set = Glob::new(p)
                .map_err(anyhow::Error::from)
                .and_then(|g| Ok(GlobSetBuilder::new().add(g).build()?));
            match set {
                Ok(set) => per_area.push((p.as_str(), set)),
                Err(e) => {
                    return vec![format!(
                        "warning: overlap detection skipped — pattern `{p}` did not compile: {e}"
                    )]
                }
            }
        }
        compiled.push(per_area);
    }
    let (files, truncated) =
        match super::areas_check::walk_checkout_files(target, super::areas_check::DEFAULT_WALK_CAP)
        {
            Ok((files, truncated)) => (files, truncated),
            Err(e) => {
                return vec![format!(
                    "warning: overlap detection skipped — checkout walk failed: {e:#}"
                )]
            }
        };
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (_, rel) in &files {
        // Patterns of each area that match THIS file (file order).
        let matched: Vec<Vec<&str>> = compiled
            .iter()
            .map(|per_area| {
                per_area
                    .iter()
                    .filter(|(_, set)| set.is_match(rel))
                    .map(|(p, _)| *p)
                    .collect()
            })
            .collect();
        for (i, pats_a) in matched.iter().enumerate() {
            if pats_a.is_empty() {
                continue;
            }
            for (j, pats_b) in matched.iter().enumerate().skip(i + 1) {
                if pats_b.is_empty() {
                    continue;
                }
                let (a, b) = (&areas[i].0, &areas[j].0);
                for pat in pats_a {
                    if seen.insert((a.clone(), b.clone(), (*pat).to_string())) {
                        // Delta review minor #2: the line must not claim
                        // area `b` matches THIS pattern — `b` often matches
                        // the same file through a different pattern. State
                        // the overlap from `a`'s pattern outward.
                        out.push(format!(
                            "warning: files matched by pattern `{pat}` of area \
                             `{a}` are also matched by area `{b}` — first match \
                             in file order wins (overlap is legal)"
                        ));
                    }
                }
            }
        }
    }
    if truncated {
        out.push(format!(
            "warning: overlap detection covered only the first {} files — overlaps \
             beyond the walk cap are not reported",
            files.len()
        ));
    }
    out
}

/// §4.3 step 5: never in-place — write-to-temp + rename into place. A temp
/// write failure (e.g. unwritable directory) removes the temp sibling and
/// leaves the OLD file intact; a rename failure also removes the temp
/// sibling and leaves the old file intact. fs writes go ONLY to the target
/// file + its temp sibling. An existing target's permissions are carried
/// over (best-effort); a symlinked target is REPLACED by a regular file
/// (rename does not follow links — spec §13 erratum 4).
fn atomic_write(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    // m4 (task-3 fold): UUID nonce in the temp name, matching
    // `BrainConfig::write` (~:2573) — two concurrent `set` runs in one
    // process (same pid) must not clobber each other's temp sibling.
    let tmp = dir.join(format!(
        "{}.ct-set-tmp-{}-{}",
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "areas".to_string()),
        std::process::id(),
        uuid::Uuid::new_v4()
    ));
    // m4 (task-3 fold): sync_data BEFORE the rename — the rename alone does
    // not flush file contents, so a crash right after rename could leave a
    // truncated target (the `BrainConfig::write` shape).
    // CodeRabbit CR#7 fold: a staging closure owns the temp sibling from
    // creation — ANY staging failure (create/write/sync) removes it, so a
    // failed run never leaves a partial temp file behind.
    let staged = (|| -> anyhow::Result<()> {
        let mut file = std::fs::File::create(&tmp).map_err(|e| {
            anyhow!(
                "set refused: cannot write temp sibling {}: {e}",
                tmp.display()
            )
        })?;
        file.write_all(bytes).map_err(|e| {
            anyhow!(
                "set refused: cannot write temp sibling {}: {e}",
                tmp.display()
            )
        })?;
        file.sync_data().map_err(|e| {
            anyhow!(
                "set refused: cannot sync temp sibling {}: {e}",
                tmp.display()
            )
        })?;
        Ok(())
    })();
    if let Err(e) = staged {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    // T3 cycle-1 fold 3a: the temp sibling is created with default
    // permissions, so replacing an existing target would silently lose its
    // mode (e.g. 0600 -> 0644). Copy the target's permissions onto the temp
    // file before the rename. BEST-EFFORT: a target that does not exist yet,
    // or any failure reading/applying its permissions, proceeds with the
    // defaults — a perms problem must never become a set refusal.
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(anyhow!(
            "set refused: atomic rename into {} failed: {e} — the previous file is \
             untouched",
            path.display()
        ));
    }
    Ok(())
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

    /// T3 cycle-1 fold 1: validation tests go through the SHIPPED
    /// [`areas_set`] in DRY-RUN mode (`yes: false` → `Preview`, writes
    /// NOTHING — no areas file, no config, no db), so they pin the ship
    /// path's guards and refusal texts, not a test-only copy. The
    /// `BrainConfig` is built in memory (no `write`): a dry run never reads
    /// `paths`, and the collision fixture's two same-parent keys would not
    /// survive a config round-trip.
    fn dry_run(
        conn: &Connection,
        dir: &std::path::Path,
        cfg: &WisdomConfig,
        hub: &str,
        candidate_yaml: &str,
    ) -> Result<AreasSetOutcome> {
        let mut bc = BrainConfig::default();
        if !cfg.areas_paths.is_empty() {
            bc.wisdom = Some(cfg.clone());
        }
        let paths = BrainPaths {
            brain_dir: dir.join("brain"),
            config_path: dir.join("config.json"),
            db_path: dir.join("brain.db"),
        };
        areas_set(
            conn,
            &mut bc,
            &paths,
            AreasSetRequest {
                hub,
                candidate_yaml,
                explicit_path: None,
                yes: false,
                force: false,
            },
        )
    }

    /// Test 1: a valid candidate passes.
    #[test]
    fn valid_candidate_passes() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_with_hub(dir.path(), VALID_YAML);
        seed_entity(&conn, "ent-hub");
        let out = dry_run(&conn, dir.path(), &cfg, "ent-hub", VALID_YAML).unwrap();
        let AreasSetOutcome::Preview(p) = out else {
            panic!("dry run must Preview, got {out:?}");
        };
        assert_eq!(p.hub, "ent-hub");
        assert_eq!(
            p.areas,
            vec![
                AreasSetAreaPreview {
                    name: "old".to_string(),
                    pattern_count: 1
                },
                AreasSetAreaPreview {
                    name: "new".to_string(),
                    pattern_count: 1
                },
            ]
        );
    }

    /// Test 2 (spec §9 set-13): a duplicate YAML key fed to
    /// `parse_areas_file` ERRORS — pins the serde_yaml behavior.
    #[test]
    fn duplicate_yaml_key_errors_in_parse_areas_file() {
        let dup = "areas:\n  deploy:\n    - \"src/**\"\n  deploy:\n    - \"lib/**\"\n";
        assert!(
            parse_areas_file(dup).is_err(),
            "serde_yaml must refuse duplicate keys"
        );
        // set-13 through the full `set` path too: the wrapper refusal text
        // carries the parse error (spec §4.3.2 step 2).
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_with_hub(dir.path(), VALID_YAML);
        seed_entity(&conn, "ent-hub");
        let err = format!(
            "{}",
            dry_run(&conn, dir.path(), &cfg, "ent-hub", dup).unwrap_err()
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
        let candidate = "areas:\n  Deploy:\n    - \"src/**\"\n  deploy:\n    - \"lib/**\"\n";
        let err = format!(
            "{}",
            dry_run(&conn, dir.path(), &cfg, "ent-hub", candidate).unwrap_err()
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
        let candidate = "areas:\n  Ärea:\n    - \"src/**\"\n  ärea:\n    - \"lib/**\"\n";
        let v = dry_run(&conn, dir.path(), &cfg, "ent-hub", candidate);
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
            dry_run(&conn, dir.path(), &cfg, "ent-hub", candidate).unwrap_err()
        );
        assert!(
            err.contains("set refused") && err.contains("invalid glob"),
            "{err}"
        );
    }

    /// T4 cycle-1 fold M1: the AUTHORING path refuses an area with an empty
    /// pattern list (it could never match anything). The refusal lives here,
    /// NOT in the shared parser — runtime loads of pre-existing files with
    /// `docs: []` must keep working (spec: no new validation vocabulary).
    #[test]
    fn empty_pattern_list_refuses() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cfg = cfg_with_hub(dir.path(), VALID_YAML);
        seed_entity(&conn, "ent-hub");
        let candidate = "areas:\n  src:\n    - \"src/**\"\n  docs: []\n";
        let err = format!(
            "{}",
            dry_run(&conn, dir.path(), &cfg, "ent-hub", candidate).unwrap_err()
        );
        assert!(
            err.contains("set refused")
                && err.contains("`docs`")
                && err.contains("empty pattern list"),
            "{err}"
        );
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
            dry_run(&conn, dir.path(), &cfg, "ent-nope", VALID_YAML).unwrap_err()
        );
        assert!(err.contains("set refused"), "{err}");
        assert!(
            err.contains("ent-hub") && err.contains("ent-second"),
            "{err}"
        );
    }

    /// Test 6: empty/unconfigured `wisdom.areas_paths` refuses with the
    /// `cmds.rs:2095` precedent text reworded to the "set refused" form — read
    /// from the SHIPPED `areas_set` path (spec §9 set-2).
    #[test]
    fn unconfigured_areas_paths_refuses() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cfg = WisdomConfig {
            areas_paths: Vec::new(),
            org_entity_id: None,
        };
        let err = format!(
            "{}",
            dry_run(&conn, dir.path(), &cfg, "ent-hub", VALID_YAML).unwrap_err()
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
            dry_run(&conn, dir.path(), &cfg, "ent-hub", VALID_YAML).unwrap_err()
        );
        assert!(
            err.contains("set refused: configured hubs collide"),
            "{err}"
        );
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
            dry_run(&conn, dir.path(), &cfg, "ent-hub", VALID_YAML).unwrap_err()
        );
        assert!(
            err.contains("set refused: hub ent-hub unresolvable: survivor ent-hub not live"),
            "{err}"
        );
    }

    // -----------------------------------------------------------------------
    // Task 3 (RED-first): preview, atomic write, --force, decision-5
    // registration — the 9 plan-pinned unit tests.
    // -----------------------------------------------------------------------

    use crate::retrieval::BrainPaths;

    /// Brain-config fixture: `entries` become `wisdom.areas_paths` in a real
    /// `config.json` written through `BrainConfig::write` (round-trip, so the
    /// bytes snapshot is meaningful). The areas files themselves are NOT
    /// created — FILE EXISTENCE is the branch signal (§6.3).
    fn brain_fixture(
        dir: &std::path::Path,
        entries: Vec<(String, std::path::PathBuf)>,
    ) -> (BrainPaths, BrainConfig) {
        let mut bc = BrainConfig::default();
        if !entries.is_empty() {
            bc.wisdom = Some(WisdomConfig {
                areas_paths: entries,
                org_entity_id: None,
            });
        }
        let paths = BrainPaths {
            brain_dir: dir.join("brain"),
            config_path: dir.join("config.json"),
            db_path: dir.join("brain.db"),
        };
        bc.write(&paths).unwrap();
        (paths, bc)
    }

    /// Test 1 (§4.3 step 6): dry-run preview output correct AND writes
    /// nothing — target absent, `config.json` bytes unchanged.
    #[test]
    fn dry_run_preview_writes_nothing() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("checkout/.ct-areas.yaml");
        let (paths, mut bc) =
            brain_fixture(dir.path(), vec![("ent-hub".to_string(), target.clone())]);
        seed_entity(&conn, "ent-hub");
        let before = std::fs::read(&paths.config_path).unwrap();

        let out = areas_set(
            &conn,
            &mut bc,
            &paths,
            AreasSetRequest {
                hub: "ent-hub",
                candidate_yaml: VALID_YAML,
                explicit_path: None,
                yes: false,
                force: false,
            },
        )
        .unwrap();
        let AreasSetOutcome::Preview(p) = out else {
            panic!("expected Preview, got {out:?}");
        };
        assert_eq!(p.hub, "ent-hub");
        assert_eq!(p.target_path, target);
        assert_eq!(
            p.areas,
            vec![
                AreasSetAreaPreview {
                    name: "old".to_string(),
                    pattern_count: 1
                },
                AreasSetAreaPreview {
                    name: "new".to_string(),
                    pattern_count: 1
                },
            ]
        );
        assert!(!p.would_overwrite);
        assert!(
            p.registration.is_none(),
            "registered hub → no registration due"
        );
        assert!(p.overlap_warnings.is_empty(), "{:?}", p.overlap_warnings);

        assert!(!target.exists(), "dry run must not write the areas file");
        assert_eq!(
            std::fs::read(&paths.config_path).unwrap(),
            before,
            "dry run must not touch config.json"
        );
    }

    /// Test 2 (§4.3 step 3): `--yes` on a new file writes parseable bytes
    /// verbatim + the summary struct fields.
    #[test]
    fn yes_new_file_writes_bytes_and_summary() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("checkout/.ct-areas.yaml");
        let (paths, mut bc) =
            brain_fixture(dir.path(), vec![("ent-hub".to_string(), target.clone())]);
        seed_entity(&conn, "ent-hub");

        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        let out = areas_set(
            &conn,
            &mut bc,
            &paths,
            AreasSetRequest {
                hub: "ent-hub",
                candidate_yaml: VALID_YAML,
                explicit_path: None,
                yes: true,
                force: false,
            },
        )
        .unwrap();
        let AreasSetOutcome::Executed(s) = out else {
            panic!("expected Executed, got {out:?}");
        };
        assert_eq!(s.hub, "ent-hub");
        assert_eq!(s.path, target);
        assert_eq!(s.area_count, 2);
        assert!(
            !s.registered_path,
            "hub already registered → no registration"
        );
        assert!(s.overlap_warnings.is_empty());
        let line = s.summary_line();
        assert!(
            line.contains("ent-hub") && line.contains("2 area(s)"),
            "{line}"
        );

        let bytes = std::fs::read(&target).unwrap();
        assert_eq!(
            bytes,
            VALID_YAML.as_bytes(),
            "candidate bytes written VERBATIM"
        );
        parse_areas_file(&String::from_utf8(bytes).unwrap()).unwrap();
    }

    /// Test 3 (§4.3 step 5 + step 7): `--yes --force` replaces the WHOLE
    /// file bytes verbatim — a comment in the candidate survives (no
    /// re-render). Also pins the overlap warning (§4.3 step-2 tail): the
    /// duplicated pattern across two areas yields ONE warning line, not an
    /// error.
    #[test]
    fn yes_force_replaces_verbatim_preserving_comment() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("checkout/.ct-areas.yaml");
        let (paths, mut bc) =
            brain_fixture(dir.path(), vec![("ent-hub".to_string(), target.clone())]);
        seed_entity(&conn, "ent-hub");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, "areas:\n  old:\n    - \"**\"\n").unwrap();
        // CR#8: overlap is WALK-based — a real file both areas match.
        std::fs::create_dir_all(target.parent().unwrap().join("src")).unwrap();
        std::fs::write(target.parent().unwrap().join("src/a.rs"), b"x").unwrap();

        let candidate = "# replaced — comments survive\nareas:\n  deploy:\n    - \"src/**\"\n  lib:\n    - \"src/**\"\n";
        let out = areas_set(
            &conn,
            &mut bc,
            &paths,
            AreasSetRequest {
                hub: "ent-hub",
                candidate_yaml: candidate,
                explicit_path: None,
                yes: true,
                force: true,
            },
        )
        .unwrap();
        let AreasSetOutcome::Executed(s) = out else {
            panic!("expected Executed, got {out:?}");
        };
        let bytes = std::fs::read(&target).unwrap();
        assert_eq!(
            bytes,
            candidate.as_bytes(),
            "whole-file replace, bytes verbatim"
        );
        assert!(
            String::from_utf8(bytes)
                .unwrap()
                .contains("# replaced — comments survive"),
            "comment must survive"
        );
        assert_eq!(s.overlap_warnings.len(), 1, "{:?}", s.overlap_warnings);
        let w = &s.overlap_warnings[0];
        assert!(
            w.contains("deploy") && w.contains("lib") && w.contains("src/**"),
            "{w}"
        );
    }

    /// CR#8 unit pins for the walk-based `overlap_warnings`.
    fn overlap_checkout(files: &[&str]) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let checkout = dir.path().join("checkout");
        std::fs::create_dir_all(&checkout).unwrap();
        for f in files {
            let p = checkout.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let target = checkout.join(".ct-areas.yaml");
        (dir, target)
    }

    fn areas_of(spec: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
        spec.iter()
            .map(|(n, ps)| (n.to_string(), ps.iter().map(|p| p.to_string()).collect()))
            .collect()
    }

    /// Non-identical patterns that both match one real file DO warn (the
    /// old string-equality form missed this).
    #[test]
    fn overlap_walk_detects_distinct_patterns_matching_one_file() {
        let (_d, target) = overlap_checkout(&["docs/b.md"]);
        let areas = areas_of(&[("a", &["docs/**/*.md"]), ("b", &["**/b.md"])]);
        let w = overlap_warnings(&target, &areas);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(
            w[0].contains("`docs/**/*.md`") && w[0].contains("`a`") && w[0].contains("`b`"),
            "{w:?}"
        );
    }

    /// An IDENTICAL pattern in two areas that matches no real file is NOT an
    /// overlap (the old string-equality form falsely warned).
    #[test]
    fn overlap_walk_no_warning_when_no_file_matches_both() {
        let (_d, target) = overlap_checkout(&["src/a.rs"]);
        let areas = areas_of(&[("a", &["docs/**/*.md"]), ("b", &["docs/**/*.md"])]);
        assert!(overlap_warnings(&target, &areas).is_empty());
    }

    /// Many overlapping files still yield ONE line per (a, b, pattern);
    /// a missing checkout yields none.
    #[test]
    fn overlap_walk_dedups_per_triple_and_tolerates_missing_checkout() {
        let (_d, target) = overlap_checkout(&["src/a.rs", "src/b.rs", "src/c.rs"]);
        let areas = areas_of(&[("a", &["src/**"]), ("b", &["**/*.rs"])]);
        assert_eq!(overlap_warnings(&target, &areas).len(), 1);
        let missing = std::path::Path::new("/nonexistent-ct-overlap/checkout/.ct-areas.yaml");
        assert!(overlap_warnings(missing, &areas).is_empty());
    }

    /// Test 4 (§4.3 step 4 / Decision 2): existing file without `--force`
    /// refuses — never merge — and nothing is written.
    #[test]
    fn existing_without_force_refuses_nothing_written() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("checkout/.ct-areas.yaml");
        let (paths, mut bc) =
            brain_fixture(dir.path(), vec![("ent-hub".to_string(), target.clone())]);
        seed_entity(&conn, "ent-hub");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        let old = "areas:\n  old:\n    - \"**\"\n";
        std::fs::write(&target, old).unwrap();

        let err = format!(
            "{}",
            areas_set(
                &conn,
                &mut bc,
                &paths,
                AreasSetRequest {
                    hub: "ent-hub",
                    candidate_yaml: VALID_YAML,
                    explicit_path: None,
                    yes: true,
                    force: false,
                }
            )
            .unwrap_err()
        );
        assert!(err.contains("set refused"), "{err}");
        assert!(err.contains("--force"), "{err}");
        assert_eq!(
            std::fs::read(&target).unwrap(),
            old.as_bytes(),
            "old bytes intact"
        );
    }

    /// Test 5 (§4.3 step 5): an atomic-write failure (unwritable temp
    /// target: read-only parent dir) leaves the OLD file intact.
    #[cfg(unix)]
    #[test]
    fn atomic_write_failure_leaves_old_file_intact() {
        use std::os::unix::fs::PermissionsExt;
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let checkout = dir.path().join("checkout");
        std::fs::create_dir_all(&checkout).unwrap();
        let target = checkout.join(".ct-areas.yaml");
        let (paths, mut bc) =
            brain_fixture(dir.path(), vec![("ent-hub".to_string(), target.clone())]);
        seed_entity(&conn, "ent-hub");
        let old = "areas:\n  old:\n    - \"**\"\n";
        std::fs::write(&target, old).unwrap();

        std::fs::set_permissions(&checkout, std::fs::Permissions::from_mode(0o555)).unwrap();
        // m5 (task-3 fold): root (CAP_DAC_OVERRIDE) ignores the read-only
        // mode — skip rather than panic in CI-root containers, detected by an
        // EFFECTIVE probe (a write succeeds despite 0o555), not euid.
        let probe = checkout.join(".ct-write-probe");
        if std::fs::write(&probe, b"").is_ok() {
            let _ = std::fs::remove_file(&probe);
            std::fs::set_permissions(&checkout, std::fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }
        let result = areas_set(
            &conn,
            &mut bc,
            &paths,
            AreasSetRequest {
                hub: "ent-hub",
                candidate_yaml: VALID_YAML,
                explicit_path: None,
                yes: true,
                force: true,
            },
        );
        std::fs::set_permissions(&checkout, std::fs::Permissions::from_mode(0o755)).unwrap();
        let err = format!("{}", result.unwrap_err());
        assert!(!err.is_empty(), "{err}");
        assert_eq!(
            std::fs::read(&target).unwrap(),
            old.as_bytes(),
            "old bytes must survive"
        );
    }

    /// T3 cycle-1 fold 3a: an existing target's permission bits survive a
    /// forced overwrite (the temp sibling is created with default perms and
    /// would otherwise silently replace e.g. 0600 with 0644 via the rename).
    #[cfg(unix)]
    #[test]
    fn atomic_write_preserves_existing_target_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join(".ct-areas.yaml");
        std::fs::write(&target, "old\n").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600)).unwrap();
        atomic_write(&target, b"new\n").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new\n");
        let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            mode, 0o600,
            "target mode preserved across replace: {mode:o}"
        );
    }

    /// T3 cycle-1 fold 3b (spec §13 erratum 4): a SYMLINKED target is
    /// REPLACED by a regular file (rename over the link; the link is not
    /// followed) — the link's former destination is left untouched.
    #[cfg(unix)]
    #[test]
    fn atomic_write_replaces_symlinked_target_with_regular_file() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.yaml");
        std::fs::write(&real, "real\n").unwrap();
        let link = dir.path().join(".ct-areas.yaml");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        atomic_write(&link, b"new\n").unwrap();
        let meta = std::fs::symlink_metadata(&link).unwrap();
        assert!(
            meta.file_type().is_file(),
            "link replaced by a regular file"
        );
        assert_eq!(std::fs::read(&link).unwrap(), b"new\n");
        assert_eq!(
            std::fs::read(&real).unwrap(),
            b"real\n",
            "old destination untouched"
        );
    }

    /// Test 6 (Decision 5): an unregistered hub WITHOUT the path parameter
    /// refuses — `set` never infers a path.
    #[test]
    fn unregistered_hub_without_path_refuses() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("other/.ct-areas.yaml");
        let (paths, mut bc) = brain_fixture(dir.path(), vec![("ent-other".to_string(), other)]);
        seed_entity(&conn, "ent-hub");
        seed_entity(&conn, "ent-other");

        let err = format!(
            "{}",
            areas_set(
                &conn,
                &mut bc,
                &paths,
                AreasSetRequest {
                    hub: "ent-hub",
                    candidate_yaml: VALID_YAML,
                    explicit_path: None,
                    yes: false,
                    force: false,
                }
            )
            .unwrap_err()
        );
        assert!(err.contains("set refused"), "{err}");
        assert!(
            err.contains("--file") && err.contains("never infer"),
            "{err}"
        );
    }

    /// Test 7 (Decision 5, option (i)): the `--file`-equivalent parameter
    /// registers `wisdom.areas_paths[<hub>]` through `BrainConfig::write`
    /// ONLY on execute; the dry run previews the registration and leaves
    /// `config.json` bytes untouched.
    #[test]
    fn explicit_path_registers_only_on_execute() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("other/.ct-areas.yaml");
        let (paths, mut bc) = brain_fixture(dir.path(), vec![("ent-other".to_string(), other)]);
        seed_entity(&conn, "ent-hub");
        seed_entity(&conn, "ent-other");
        let explicit = dir.path().join("newrepo/.ct-areas.yaml");
        std::fs::create_dir_all(explicit.parent().unwrap()).unwrap();
        let before = std::fs::read(&paths.config_path).unwrap();

        let out = areas_set(
            &conn,
            &mut bc,
            &paths,
            AreasSetRequest {
                hub: "ent-hub",
                candidate_yaml: VALID_YAML,
                explicit_path: Some(&explicit),
                yes: false,
                force: false,
            },
        )
        .unwrap();
        let AreasSetOutcome::Preview(p) = out else {
            panic!("expected Preview, got {out:?}");
        };
        assert_eq!(p.target_path, explicit);
        assert!(!p.would_overwrite);
        assert_eq!(
            p.registration,
            Some(AreasSetRegistrationPreview {
                hub: "ent-hub".to_string(),
                path: explicit.clone(),
            }),
            "registration must be PREVIEWED"
        );
        assert_eq!(
            std::fs::read(&paths.config_path).unwrap(),
            before,
            "dry run must not touch config.json"
        );

        let out = areas_set(
            &conn,
            &mut bc,
            &paths,
            AreasSetRequest {
                hub: "ent-hub",
                candidate_yaml: VALID_YAML,
                explicit_path: Some(&explicit),
                yes: true,
                force: false,
            },
        )
        .unwrap();
        let AreasSetOutcome::Executed(s) = out else {
            panic!("expected Executed, got {out:?}");
        };
        assert!(s.registered_path, "execute must register");
        assert!(explicit.exists(), "areas file written");
        let cfg_json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&paths.config_path).unwrap()).unwrap();
        assert_eq!(
            cfg_json["wisdom"]["areas_paths"]["ent-hub"],
            serde_json::Value::String(explicit.to_string_lossy().into_owned()),
            "decision-5 registration recorded"
        );
    }

    /// Test 8 (Decision 5): the key already exists AND matches → NO config
    /// write (`config.json` bytes unchanged), while the areas file itself
    /// is written.
    #[test]
    fn key_already_matches_no_config_write() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("checkout/.ct-areas.yaml");
        let (paths, mut bc) =
            brain_fixture(dir.path(), vec![("ent-hub".to_string(), target.clone())]);
        seed_entity(&conn, "ent-hub");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        let before = std::fs::read(&paths.config_path).unwrap();

        let out = areas_set(
            &conn,
            &mut bc,
            &paths,
            AreasSetRequest {
                hub: "ent-hub",
                candidate_yaml: VALID_YAML,
                explicit_path: Some(&target),
                yes: true,
                force: false,
            },
        )
        .unwrap();
        let AreasSetOutcome::Executed(s) = out else {
            panic!("expected Executed, got {out:?}");
        };
        assert!(!s.registered_path, "key already matches → no config write");
        assert!(target.exists(), "areas file still written");
        assert_eq!(
            std::fs::read(&paths.config_path).unwrap(),
            before,
            "config.json bytes must be unchanged"
        );
    }

    /// Test 9 (plan CONTROLLER RESOLUTION 3, partial success): a config
    /// write failure after the areas-file write surfaces the config error
    /// honestly; the areas file stays written (NOT rolled back).
    #[test]
    fn config_write_failure_reports_partial_success() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let paths = BrainPaths {
            brain_dir: dir.path().join("brain"),
            config_path: dir.path().join("config.json"),
            db_path: dir.path().join("brain.db"),
        };
        std::fs::write(&paths.config_path, "{ not json").unwrap(); // malformed → write must fail
        let mut bc = BrainConfig::default();
        seed_entity(&conn, "ent-hub");
        let explicit = dir.path().join("newrepo/.ct-areas.yaml");
        std::fs::create_dir_all(explicit.parent().unwrap()).unwrap();

        let err = format!(
            "{}",
            areas_set(
                &conn,
                &mut bc,
                &paths,
                AreasSetRequest {
                    hub: "ent-hub",
                    candidate_yaml: VALID_YAML,
                    explicit_path: Some(&explicit),
                    yes: true,
                    force: false,
                }
            )
            .unwrap_err()
        );
        assert!(err.contains("partially applied"), "{err}");
        // m6 (task-3 fold): assert on the UNDERLYING error text alone — the
        // `|| err.contains("registration write failed")` alternative always
        // matched the wrapper text, so it proved nothing.
        assert!(
            err.contains("malformed config.json"),
            "config error surfaced honestly: {err}"
        );
        // T3 cycle-1 fold 4: the refusal names the recovery step.
        assert!(
            err.contains("NOT rolled back")
                && err.contains("--force --yes --file")
                && err.contains(&explicit.display().to_string())
                && err.contains("retry registration"),
            "recovery step named: {err}"
        );
        assert!(
            explicit.exists(),
            "areas file must remain written (partial success, no rollback)"
        );
    }

    // -----------------------------------------------------------------------
    // Task-3 fold (B1/M1/M2) regression tests.
    // -----------------------------------------------------------------------

    /// B1 (fold): a config whose `wisdom` block trips `WISDOM_DUP_DROP_PREFIX`
    /// (two entries sharing a parent dir) loads DEGRADED (`raw_wisdom` set,
    /// `wisdom` None); `set <id> --file <yaml> --yes` refuses, the on-disk
    /// `wisdom` object stays byte-unchanged, and a reload still sees BOTH
    /// original entries.
    #[test]
    fn degraded_wisdom_registration_refuses_and_leaves_config_untouched() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let paths = BrainPaths {
            brain_dir: dir.path().join("brain"),
            config_path: dir.path().join("config.json"),
            db_path: dir.path().join("brain.db"),
        };
        let shared = dir.path().join("repoA");
        let wisdom = serde_json::json!({
            "wisdom": {
                "areas_paths": {
                    "ent-a": shared.join("a.yaml").to_string_lossy(),
                    "ent-b": shared.join("b.yaml").to_string_lossy(),
                }
            }
        });
        std::fs::write(
            &paths.config_path,
            serde_json::to_string_pretty(&wisdom).unwrap(),
        )
        .unwrap();
        let before = std::fs::read(&paths.config_path).unwrap();

        let report = BrainConfig::load_lenient(&paths).unwrap();
        let mut bc = report.config;
        assert!(bc.wisdom.is_none(), "degraded load → wisdom None");
        assert!(
            bc.raw_wisdom.is_some(),
            "degraded load → raw_wisdom marker set"
        );
        seed_entity(&conn, "ent-hub");
        let explicit = dir.path().join("newrepo/.ct-areas.yaml");
        std::fs::create_dir_all(explicit.parent().unwrap()).unwrap();

        let err = format!(
            "{}",
            areas_set(
                &conn,
                &mut bc,
                &paths,
                AreasSetRequest {
                    hub: "ent-hub",
                    candidate_yaml: VALID_YAML,
                    explicit_path: Some(&explicit),
                    yes: true,
                    force: false,
                }
            )
            .unwrap_err()
        );
        assert!(err.contains("set refused"), "{err}");
        assert!(
            err.contains("duplicate areas-file directory"),
            "refusal must surface the loader diagnostic: {err}"
        );
        assert_eq!(
            std::fs::read(&paths.config_path).unwrap(),
            before,
            "on-disk wisdom object byte-unchanged"
        );
        assert!(
            !explicit.exists(),
            "refusal happens BEFORE the areas-file write"
        );

        // Reload: both original entries still on disk, still degraded.
        let again = BrainConfig::load_lenient(&paths).unwrap();
        assert!(again.config.wisdom.is_none());
        assert!(again.config.raw_wisdom.is_some());
        let on_disk: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&paths.config_path).unwrap()).unwrap();
        let ap = on_disk["wisdom"]["areas_paths"].as_object().unwrap();
        assert_eq!(ap.len(), 2, "both original entries survive: {ap:?}");
        assert!(ap.contains_key("ent-a") && ap.contains_key("ent-b"));
    }

    /// Minor 4 (fold 3): regression for the m-a unification — a degraded
    /// wisdom load (duplicate-parent block) + `set` with NO explicit path
    /// must surface the degraded refusal (the loader diagnostic), NOT the
    /// generic "not registered … no path" hint. The guard no longer keys
    /// on the explicit path: BOTH callers get the same honest refusal.
    #[test]
    fn degraded_wisdom_no_path_surfaces_degraded_refusal() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let paths = BrainPaths {
            brain_dir: dir.path().join("brain"),
            config_path: dir.path().join("config.json"),
            db_path: dir.path().join("brain.db"),
        };
        let shared = dir.path().join("repoA");
        let wisdom = serde_json::json!({
            "wisdom": {
                "areas_paths": {
                    "ent-a": shared.join("a.yaml").to_string_lossy(),
                    "ent-b": shared.join("b.yaml").to_string_lossy(),
                }
            }
        });
        std::fs::write(
            &paths.config_path,
            serde_json::to_string_pretty(&wisdom).unwrap(),
        )
        .unwrap();

        let report = BrainConfig::load_lenient(&paths).unwrap();
        let mut bc = report.config;
        assert!(
            bc.raw_wisdom.is_some(),
            "degraded load → raw_wisdom marker set"
        );

        let err = format!(
            "{}",
            areas_set(
                &conn,
                &mut bc,
                &paths,
                AreasSetRequest {
                    hub: "ent-hub",
                    candidate_yaml: VALID_YAML,
                    explicit_path: None,
                    yes: true,
                    force: false,
                }
            )
            .unwrap_err()
        );
        assert!(
            err.contains("the on-disk wisdom block is degraded"),
            "no-path caller must hit the degraded guard: {err}"
        );
        assert!(
            err.contains("duplicate areas-file directory"),
            "refusal must surface the loader diagnostic: {err}"
        );
        assert!(
            !err.contains("no path"),
            "the generic unregistered/no-path hint must NOT surface: {err}"
        );
    }

    /// M1 (fold): registering a hub whose file's PARENT duplicates an
    /// existing entry's parent refuses (the next load would fail closed →
    /// every hub UNSCOPED) and the config file is unchanged.
    #[test]
    fn duplicate_parent_registration_refuses_config_unchanged() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("repoA");
        std::fs::create_dir_all(&shared).unwrap();
        let existing = shared.join(".ct-areas.yaml");
        let (paths, mut bc) = brain_fixture(dir.path(), vec![("ent-other".to_string(), existing)]);
        seed_entity(&conn, "ent-hub");
        seed_entity(&conn, "ent-other");
        let explicit = shared.join("other.yaml"); // SAME parent as ent-other
        let before = std::fs::read(&paths.config_path).unwrap();

        let err = format!(
            "{}",
            areas_set(
                &conn,
                &mut bc,
                &paths,
                AreasSetRequest {
                    hub: "ent-hub",
                    candidate_yaml: VALID_YAML,
                    explicit_path: Some(&explicit),
                    yes: true,
                    force: false,
                }
            )
            .unwrap_err()
        );
        assert!(err.contains("set refused"), "{err}");
        assert!(
            err.contains("fail closed"),
            "refusal names the next-load failure: {err}"
        );
        assert_eq!(
            std::fs::read(&paths.config_path).unwrap(),
            before,
            "config file unchanged"
        );
        assert!(!explicit.exists(), "nothing written");
    }

    /// M2 (fold): an unknown key hand-added inside `wisdom`
    /// (`wisdom.some_future_key`) survives a decision-5 registration write —
    /// typed `areas_paths` is preserved, unknown nested keys merge back.
    #[test]
    fn wisdom_unknown_nested_key_survives_registration() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let paths = BrainPaths {
            brain_dir: dir.path().join("brain"),
            config_path: dir.path().join("config.json"),
            db_path: dir.path().join("brain.db"),
        };
        let other = dir.path().join("other/.ct-areas.yaml");
        let cfg = serde_json::json!({
            "wisdom": {
                "areas_paths": { "ent-other": other.to_string_lossy() },
                "some_future_key": { "a": 1 },
            }
        });
        std::fs::write(
            &paths.config_path,
            serde_json::to_string_pretty(&cfg).unwrap(),
        )
        .unwrap();
        let bc = BrainConfig::load_lenient(&paths).unwrap().config;
        assert!(bc.wisdom.is_some());
        seed_entity(&conn, "ent-hub");
        seed_entity(&conn, "ent-other");
        let explicit = dir.path().join("newrepo/.ct-areas.yaml");
        std::fs::create_dir_all(explicit.parent().unwrap()).unwrap();

        let out = areas_set(
            &conn,
            &mut bc.clone(),
            &paths,
            AreasSetRequest {
                hub: "ent-hub",
                candidate_yaml: VALID_YAML,
                explicit_path: Some(&explicit),
                yes: true,
                force: false,
            },
        )
        .unwrap();
        let AreasSetOutcome::Executed(s) = out else {
            panic!("expected Executed, got {out:?}");
        };
        assert!(s.registered_path);

        let after: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&paths.config_path).unwrap()).unwrap();
        assert_eq!(
            after["wisdom"]["some_future_key"],
            serde_json::json!({ "a": 1 }),
            "unknown nested wisdom key survives"
        );
        assert_eq!(
            after["wisdom"]["areas_paths"]["ent-hub"],
            serde_json::Value::String(explicit.to_string_lossy().into_owned()),
            "decision-5 registration recorded"
        );
        assert!(
            after["wisdom"]["areas_paths"].get("ent-other").is_some(),
            "original entry preserved"
        );
    }
}
