//! `ct wisdom areas check` — findings (a) + (b): the capped, gitignore-aware
//! walk (spec §5.1a–5.1b, lane 4 task 5) and finding (c): the stored-area
//! exact compare over the hub's merge group (spec §5.1c, lane 4 task 6),
//! plus the `Serialize` report structs (§5.3) and the exit-code mapping
//! (clean/findings/refusal → 0/3/1).
//!
//! The walk roots at `canonicalize_lenient(checkout_root)` (the same form
//! `match_area` strips at match time, `hub_resolver.rs`), so a symlinked
//! configured path agrees between finding (a) and matching. It honors
//! `.gitignore` through the `ignore` crate and ALWAYS hard-skips `.git/`,
//! `.cargo-shared-target/`, `node_modules/`, `target/`, and the areas file
//! itself, regardless of gitignore — and NOTHING else: the walk must be the
//! same file universe `match_area` routes over (T5 delta M1: dot-file
//! pruning made patterns targeting dot-files report dead while the matcher
//! still routed them). Each path matches RELATIVE to the root.
//!
//! Finding (a): files matching NO area pattern. Finding (b): patterns
//! matching NOTHING on disk (a pattern matching only ignored/skipped files
//! is dead). Finding (b) compiles each pattern SEPARATELY from
//! `AreasFile.areas` in file order — this is matching, not resolution; no
//! `match_area` reuse (it answers per-path, not per-pattern). Overlap does
//! not un-cover: a file matched by two areas is covered (first-match-wins
//! assigns it).

use anyhow::{anyhow, bail, Context, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use rusqlite::Connection;
use serde::Serialize;

use crate::config::canonicalize_lenient;
use crate::config::hub_resolver::{
    checkout_root, configured_survivors, detect_collision, live_survivor, load_areas_file,
};
use crate::config::WisdomConfig;
use crate::db::entities::{cluster_ids, in_placeholders};

/// Directories ALWAYS excluded from the walk, whether or not gitignored
/// (spec §5.1a). Matched as a path component at any depth (nested `.git/`
/// in submodules stays excluded). No dot-FILE filtering: the walk must be
/// the same file universe `match_area` routes over, or patterns targeting
/// dot-files report dead while the matcher still routes them (T5 delta M1 —
/// the delegated dot-file-invisibility ruling was REVERTED for exactly that
/// disagreement; reviving it needs a spec amendment + matcher-side design).
const HARD_SKIP_DIRS: [&str; 4] = [".git", ".cargo-shared-target", "node_modules", "target"];

/// Default walk cap (§5.1a): past the cap the walk stops and the report
/// carries `truncated: true` — never unbounded.
pub const DEFAULT_WALK_CAP: usize = 50_000;

/// One dead pattern (finding (b)), reported per area name with its pattern.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeadPattern {
    /// The area name exactly as spelled in the file.
    pub area: String,
    /// The glob pattern exactly as spelled in the file.
    pub pattern: String,
}

/// Findings (a) + (b) for one hub's checkout walk (task 5 scope; the full
/// report struct with finding (c) lands in task 6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreasWalkFindings {
    /// (a) Files under the checkout matching NO area pattern, as paths
    /// RELATIVE to the checkout root.
    pub uncovered_files: Vec<String>,
    /// (b) Patterns matching nothing in the walked file set.
    pub dead_patterns: Vec<DeadPattern>,
    /// Set when the walk hit the cap and stopped early.
    pub truncated: bool,
}

/// Walk the hub's checkout with the default cap and report findings (a)+(b).
pub fn areas_check_walk(areas_path: &std::path::Path) -> Result<AreasWalkFindings> {
    areas_check_walk_capped(areas_path, DEFAULT_WALK_CAP)
}

/// The capped core: load the areas file (loud on unloadable — §5.4), root
/// the walk at the canonicalized checkout root, collect relative file paths,
/// then compute (a) and (b). `areas_check_walk_parsed` is the single-load
/// form for callers that already parsed the file (T6 review m2: the check's
/// two halves must not read different parses if the file changes mid-check).
pub fn areas_check_walk_capped(
    areas_path: &std::path::Path,
    cap: usize,
) -> Result<AreasWalkFindings> {
    let file = load_areas_file(areas_path)?;
    areas_check_walk_parsed(areas_path, &file, cap)
}

/// The ONE §5.1a checkout walk, shared by `check` (findings (a)/(b)) and
/// `set` (walk-based overlap warnings, spec §4.3.2 — "using the same walk as
/// section 5.1a"). Roots at the canonicalized checkout root (the areas
/// file's parent directory), is gitignore-aware but NOT `.ignore`-aware,
/// hard-skips [`HARD_SKIP_DIRS`] subtrees and the areas file itself, never
/// follows links, and returns files in path-sorted order capped at `cap`.
/// Returns `(relative-path pairs, truncated)`; a missing root is a walk
/// error — callers that tolerate it (`set`) test the directory first.
pub(crate) fn walk_checkout_files(
    areas_path: &std::path::Path,
    cap: usize,
) -> Result<(Vec<(String, std::path::PathBuf)>, bool)> {
    let root = canonicalize_lenient(&checkout_root(areas_path).to_string_lossy());
    let root_path = std::path::PathBuf::from(&root);
    // The areas file itself is always skipped; compare in the same
    // canonicalized form the walk produces.
    let areas_file_abs = canonicalize_lenient(&areas_path.to_string_lossy());
    // Delta review minor #1: the cap guard lives HERE, in the shared
    // pub(crate) walk — a `cap = 0` caller must error, not silently get an
    // empty "truncated" walk (the guard previously sat only in the check
    // wrapper, so the `set` overlap pass bypassed it).
    if cap == 0 {
        bail!("walk cap must be at least 1");
    }

    // Capped, gitignore-aware walk. Hard skips apply as a filter entry so a
    // skipped DIRECTORY prunes its whole subtree before it is descended.
    let mut walked: Vec<std::path::PathBuf> = Vec::new();
    let mut truncated = false;
    for entry in WalkBuilder::new(&root_path)
        .hidden(false) // git tracks dotfiles; only the spec's skip list applies
        .require_git(false) // honor .gitignore even in a non-git scratch tree
        // §5.1a follows GIT's view of the tree: .gitignore, the global
        // excludes and .git/info/exclude stay honored, but the `ignore`
        // crate also honors ripgrep-only `.ignore` files by default — those
        // are NOT git, so they must not hide files from the check.
        .ignore(false)
        // T5 delta m1: links are NOT followed (WalkBuilder default, made
        // explicit) — the walk stays inside the checkout; a symlink's
        // file_type is neither dir nor file, so symlinked files are not
        // enumerated and symlinked dirs are not descended.
        .follow_links(false)
        // CR#19: sort siblings by path so WHICH files the cap keeps is
        // stable across readdir order. (The T4 fold already made the
        // `truncated` flag order-independent; this stabilizes the sample.)
        .sort_by_file_path(|a, b| a.cmp(b))
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                if let Some(name) = e.file_name().to_str() {
                    if HARD_SKIP_DIRS.contains(&name) {
                        return false;
                    }
                }
            }
            true
        })
        .build()
    {
        let entry = entry.context("checkout walk failed")?;
        // CodeRabbit re-review N1: a per-entry read error (an UNREADABLE
        // nested `.gitignore` is the real case — the `ignore` crate yields
        // the directory entry as Ok with the error attached) must fail the
        // walk LOUDLY, not silently drop that directory's ignore rules:
        // otherwise git-ignored files surface as false uncovered findings,
        // false overlap warnings, or false LIVE patterns (a false clean,
        // §5.4).
        if let Some(err) = entry.error() {
            // T4 cycle-1 fold m2: `entry.error()` carries ignore-file PARSE
            // errors as well as unreadable files/entries — the message names
            // both causes. Fail-loud behavior is unchanged (§5.4).
            bail!("checkout walk hit an unreadable or unparseable ignore rule: {err}");
        }
        if entry.depth() == 0 {
            continue;
        }
        let Some(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_file() {
            continue;
        }
        let abs = entry.into_path();
        if abs == std::path::Path::new(&areas_file_abs) {
            continue;
        }
        // T4 fold (review M2): the cap check sits AFTER the is_file and
        // areas-file filters, just before the push — checking it earlier let
        // a skipped entry (a directory, the areas file) trip `truncated` at
        // exactly-at-cap, reporting a truncation that never happened (and
        // making the exactly-at-cap test depend on readdir order).
        if walked.len() >= cap {
            truncated = true;
            break;
        }
        walked.push(abs);
    }

    // Every path matches RELATIVE to the root (§5.1a).
    let mut rel_paths: Vec<(String, std::path::PathBuf)> = Vec::with_capacity(walked.len());
    for abs in walked {
        let rel = abs
            .strip_prefix(&root_path)
            .with_context(|| format!("walked path {} is not under root {}", abs.display(), root))?
            .to_path_buf();
        rel_paths.push((rel.to_string_lossy().to_string(), rel));
    }

    Ok((rel_paths, truncated))
}

/// The walk over an ALREADY-PARSED areas file (T6 review m2 single-load).
/// `pub(crate)`: the task-7 shell goes through `areas_check_hub`, not this.
pub(crate) fn areas_check_walk_parsed(
    areas_path: &std::path::Path,
    file: &crate::config::hub_resolver::AreasFile,
    cap: usize,
) -> Result<AreasWalkFindings> {
    // Finding (b) compiles each pattern SEPARATELY, in FILE ORDER, from
    // `AreasFile.areas` — matching only, not resolution.
    let mut pattern_sets: Vec<(String, String, GlobSet)> = Vec::new();
    for (name, patterns) in &file.areas {
        for p in patterns {
            // Areas glob semantics (#367 item 5): plain `Glob::new` keeps
            // globset's default `literal_separator(false)`, so `*` matches `/`
            // (`src/*` matches `src/a/b.rs`). Every areas build site must use
            // the same default; tests in hub_resolver.rs pin it.
            let g = Glob::new(p)
                .with_context(|| format!("invalid glob pattern {p:?} in area {name:?}"))?;
            let set = GlobSetBuilder::new()
                .add(g)
                .build()
                .context("globset build failed")?;
            pattern_sets.push((name.clone(), p.clone(), set));
        }
    }

    let (rel_paths, truncated) = walk_checkout_files(areas_path, cap)?;

    // (b): a pattern matching only ignored/skipped files is dead — the
    // matched set is exactly the walked files.
    let mut dead_patterns = Vec::new();
    let mut pattern_matched = vec![false; pattern_sets.len()];
    for (_, rel) in &rel_paths {
        for (i, (_, _, set)) in pattern_sets.iter().enumerate() {
            if set.is_match(rel) {
                pattern_matched[i] = true;
            }
        }
    }
    for (i, (area, pattern, _)) in pattern_sets.iter().enumerate() {
        if !pattern_matched[i] {
            dead_patterns.push(DeadPattern {
                area: area.clone(),
                pattern: pattern.clone(),
            });
        }
    }

    // (a): a file matched by NO pattern is uncovered. Overlap does not
    // un-cover — first-match-wins assigns a twice-matched file (§3.2), so
    // coverage is a plain "any pattern matches" test.
    let uncovered_files: Vec<String> = rel_paths
        .into_iter()
        .filter(|(_, rel)| !pattern_sets.iter().any(|(_, _, set)| set.is_match(rel)))
        .map(|(s, _)| s)
        .collect();

    Ok(AreasWalkFindings {
        uncovered_files,
        dead_patterns,
        truncated,
    })
}

// ---------------------------------------------------------------------------
// Task 6 — finding (c), report structs (§5.3), exit-code mapping (§5.3/§6)
// ---------------------------------------------------------------------------

/// One stored-area finding (c) (§5.1c): a stored `llm_wiki_entries.area`
/// value across the hub's merge group that is NOT byte-equal to any area
/// defined by the hub's areas file. `fact_rows` counts ALL rows with that
/// stored value, INCLUDING soft-deleted ones (`deleted_at` is not filtered —
/// the remedy `areas rename` rewrites all rows, so count and remedy agree).
/// `case_only` is true when a defined area differs from the stored value by
/// ASCII case only (`Deploy` stored vs `deploy` defined) — the §6.6 compare
/// is EXACT, so such a value never delivers in SCOPED mode and rename cannot
/// reach it; the label makes the remedy obvious.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnknownStoredArea {
    /// The stored area value, byte-exact as stored.
    pub area: String,
    /// Rows carrying the value across the merge group (soft-deleted included).
    pub fact_rows: i64,
    /// A defined area matches ignoring ASCII case (case-only mismatch).
    pub case_only: bool,
}

/// The full check report for one hub (§5.3 JSON shape — `hub`, `file`,
/// `clean`, `truncated`, `uncovered_files`, `dead_patterns`,
/// `unknown_stored_areas`). `uncovered_files`/`dead_patterns` keep the
/// task-5 walk shapes; `truncated` is the §5.1a cap marker (T6 review M1:
/// a truncated walk is NEVER clean — §5.4 forbids a false clean — and the
/// §5.3 example gained the key to match; ruling recorded in spec §13 erratum 3,
/// owner-confirmable).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AreasCheckReport {
    /// The hub id exactly as configured (and passed via `--hub`).
    pub hub: String,
    /// The hub's areas-file path, absolute as configured.
    pub file: String,
    /// True when NO finding of class (a), (b) or (c) exists AND the walk
    /// was not truncated (§5.4: a capped walk is never a false clean).
    pub clean: bool,
    /// §5.1a cap marker: set when the walk stopped at DEFAULT_WALK_CAP.
    pub truncated: bool,
    /// (a) Files matching no area pattern, relative to the checkout root.
    pub uncovered_files: Vec<String>,
    /// (b) Patterns matching nothing in the walked file set.
    pub dead_patterns: Vec<DeadPattern>,
    /// (c) Stored areas not byte-equal to any defined area, with row counts.
    pub unknown_stored_areas: Vec<UnknownStoredArea>,
}

/// The refusal/error object printed by the caller in JSON mode (§5.3): every
/// refusal and self-detected runtime failure becomes `Ok(1)` with one of
/// these on stdout — never an `Err` to the dispatcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AreasCheckError {
    pub error: String,
}

/// Build the JSON refusal object for one refusal/error message (§5.3).
pub fn areas_check_error_object(message: &str) -> AreasCheckError {
    AreasCheckError {
        error: message.to_string(),
    }
}

/// The three check outcomes (§5.3): refusal, findings, clean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreasCheckOutcome {
    Clean,
    Findings,
    Refusal,
}

impl AreasCheckOutcome {
    /// Classify an `Ok` report: findings of any class mean NOT clean, and a
    /// truncated walk is never clean either (T6 review M1 — the classifier
    /// stays correct even if a caller builds the struct by hand).
    pub fn from_report(report: &AreasCheckReport) -> Self {
        if report.clean && !report.truncated {
            AreasCheckOutcome::Clean
        } else {
            AreasCheckOutcome::Findings
        }
    }

    /// Every refusal and self-detected failure (unconfigured + surfaced drop
    /// diagnostic, unknown hub, unloadable file, schema too old, collision,
    /// dead hub, missing `brain.db`, config load failure) maps here; the
    /// task-7 caller catches it and returns `Ok(1)` with the JSON error
    /// object — never an `Err` to the dispatcher (§5.3).
    pub fn from_refusal() -> Self {
        AreasCheckOutcome::Refusal
    }
}

/// The exit-code mapping (§5.3): clean → 0, findings → 3, refusal → 1.
/// 3 avoids the house meanings of 1 (error) and 2 (no results) so a crash
/// can never masquerade as drift.
pub fn areas_check_exit_code(outcome: AreasCheckOutcome) -> i32 {
    match outcome {
        AreasCheckOutcome::Clean => 0,
        AreasCheckOutcome::Findings => 3,
        AreasCheckOutcome::Refusal => 1,
    }
}

/// The upgrade hint carried by the pre-V30 refusal (§6.4): `check` never
/// migrates; the brain is upgraded by a normal `ct`/desktop open.
const UPGRADE_HINT: &str =
    "run `ct` (or the desktop app) once to migrate the brain — areas check never migrates";

/// Refuse on a pre-V30 brain (§6.4): without the `area` column finding (c)
/// cannot run. A plain PRAGMA probe — no migration, no write; the task-7
/// caller opens the database READ-ONLY so this path cannot migrate either.
pub fn require_area_column(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(llm_wiki_entries)")?;
    let columns: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .collect::<rusqlite::Result<_>>()?;
    if !columns.iter().any(|c| c == "area") {
        bail!(
            "check refused: brain schema is too old (pre-V30): \
             `llm_wiki_entries.area` is missing — {UPGRADE_HINT}"
        );
    }
    Ok(())
}

/// The stored-area counts for one hub survivor's merge group (§5.1c):
/// `SELECT area, COUNT(*) FROM llm_wiki_entries WHERE entity_id IN (<group>)
/// AND area IS NOT NULL GROUP BY area` — the `areas_rename.rs` merge-group
/// precedent (`in_placeholders` + `params_from_iter` over `cluster_ids`).
/// NO `deleted_at` filter: counts include soft-deleted rows.
fn stored_area_counts(conn: &Connection, hub_survivor: &str) -> Result<Vec<(String, i64)>> {
    let group = cluster_ids(conn, hub_survivor)?;
    let placeholders = in_placeholders(&group);
    let sql = format!(
        "SELECT area, COUNT(*) FROM llm_wiki_entries
          WHERE entity_id IN ({placeholders}) AND area IS NOT NULL
          GROUP BY area ORDER BY area"
    );
    let mut stmt = conn.prepare(&sql)?;
    let params: Vec<&str> = group.iter().map(String::as_str).collect();
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// The EXACT byte-equal compare (§5.1c / §6.6): a stored value is unknown
/// unless a defined area equals it BYTE-FOR-BYTE (plain `TEXT`
/// BINARY-collation precedents: SCOPED `e.area = :band`, rename
/// `WHERE area = ?1`). A case-only mismatch IS a finding, labeled as such.
pub fn compare_stored_areas(
    defined_areas: &[String],
    stored: &[(String, i64)],
) -> Vec<UnknownStoredArea> {
    stored
        .iter()
        .filter(|(stored_area, _)| !defined_areas.iter().any(|d| d == stored_area))
        .map(|(stored_area, fact_rows)| UnknownStoredArea {
            area: stored_area.clone(),
            fact_rows: *fact_rows,
            case_only: defined_areas
                .iter()
                .any(|d| d.eq_ignore_ascii_case(stored_area)),
        })
        .collect()
}

/// Run the full check for one hub: the refusal ladder (§6 — schema too old,
/// unconfigured key, collision, dead/unresolvable hub, unloadable file,
/// each `bail!`-ing a message the task-7 caller catches into `Ok(1)` with a
/// JSON error object), then the walk (findings a+b) and the stored-area
/// compare (finding c). Read-only everywhere.
pub fn areas_check_hub(
    conn: &Connection,
    cfg: &WisdomConfig,
    hub_id: &str,
) -> Result<AreasCheckReport> {
    areas_check_hub_capped(conn, cfg, hub_id, DEFAULT_WALK_CAP)
}

/// The capped hub check — T6 delta minor 2 seam: `areas_check_hub` fixes
/// the cap at §5.1a default; this form lets tests drive a small cap so the
/// `!truncated` gate in the clean computation is exercised end-to-end
/// (mirrors `areas_check_walk_capped`).
fn areas_check_hub_capped(
    conn: &Connection,
    cfg: &WisdomConfig,
    hub_id: &str,
    cap: usize,
) -> Result<AreasCheckReport> {
    // §6.4 first: nothing downstream can run without the `area` column, and
    // probing FIRST keeps the pre-V30 refusal deterministic (no fact reads).
    require_area_column(conn)?;

    // Selector is the CONFIGURED KEY, named directly — the rename precedent
    // (no path resolution, no fuzzy lookup); the error lists ALL keys.
    let Some((_, areas_path)) = cfg.areas_paths.iter().find(|(id, _)| id == hub_id) else {
        let keys = if cfg.areas_paths.is_empty() {
            "(none configured)".to_string()
        } else {
            cfg.areas_paths
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        bail!(
            "check refused: hub `{hub_id}` is not a configured wisdom.areas_paths key; \
             configured keys: {keys}"
        );
    };

    // §3.3 / §6.5: a same-survivor collision fails the whole block closed.
    let survivors = configured_survivors(conn, cfg);
    if let Some(reason) = detect_collision(&survivors) {
        bail!("check refused: configured hubs collide: {reason}");
    }

    // §6.6: dead/unresolvable hub refuses (the ONE chain walk + liveness rule).
    let hub_survivor = live_survivor(conn, hub_id)
        .map_err(|reason| anyhow!("check refused: hub {hub_id} unresolvable: {reason}"))?;

    // §5.4 loud-failure rule: an unloadable areas file REFUSES — never a
    // false clean. Loaded ONCE and shared by both halves (T6 review m2).
    let file = load_areas_file(areas_path)
        .with_context(|| format!("check refused: areas file for hub {hub_id} unusable"))?;

    // Findings (a) + (b): the task-5 capped walk over the SAME parse.
    let walk = areas_check_walk_parsed(areas_path, &file, cap)?;

    // Finding (c): exact compare of stored vs defined across the merge group.
    let defined_areas: Vec<String> = file.areas.iter().map(|(name, _)| name.clone()).collect();
    let stored = stored_area_counts(conn, &hub_survivor)?;
    let unknown_stored_areas = compare_stored_areas(&defined_areas, &stored);

    // T6 review M1: a truncated walk is NEVER clean (§5.4) — findings past
    // the cap were never seen, so "no findings found" is not "no findings".
    let clean = !walk.truncated
        && walk.uncovered_files.is_empty()
        && walk.dead_patterns.is_empty()
        && unknown_stored_areas.is_empty();
    Ok(AreasCheckReport {
        hub: hub_id.to_string(),
        file: areas_path.to_string_lossy().to_string(),
        clean,
        truncated: walk.truncated,
        uncovered_files: walk.uncovered_files,
        dead_patterns: walk.dead_patterns,
        unknown_stored_areas,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Scratch fixture (issue-#178 tripwire: NEVER the live brain, never
    /// `~/.brain` — every test runs in its own tempdir). Writes the areas
    /// file `checkout/.ct-areas.yaml` with `yaml`, creates `files` relative
    /// to the checkout, plus optional `.gitignore` content, and returns the
    /// areas-file path.
    fn fixture(
        dir: &std::path::Path,
        yaml: &str,
        files: &[&str],
        gitignore: Option<&str>,
    ) -> std::path::PathBuf {
        let checkout = dir.join("checkout");
        fs::create_dir_all(&checkout).unwrap();
        for f in files {
            let p = checkout.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, b"x").unwrap();
        }
        if let Some(gi) = gitignore {
            fs::write(checkout.join(".gitignore"), gi).unwrap();
        }
        let path = checkout.join(".ct-areas.yaml");
        fs::write(&path, yaml).unwrap();
        path
    }

    const YAML_SRC_ONLY: &str = "areas:\n  src:\n    - \"src/**\"\n";

    /// T4 cycle-1 fold M1: an area with an EMPTY pattern list (legal at
    /// runtime — only `areas set` refuses it) matches nothing: its files
    /// surface as uncovered and it contributes no dead-pattern entries.
    #[test]
    fn empty_pattern_area_matches_nothing_files_uncovered() {
        let dir = tempfile::tempdir().unwrap();
        let yaml = "areas:\n  src:\n    - \"src/**\"\n  docs: []\n";
        let path = fixture(dir.path(), yaml, &["src/a.rs", "docs/readme.md"], None);
        let f = areas_check_walk(&path).unwrap();
        assert_eq!(f.uncovered_files, vec!["docs/readme.md".to_string()]);
        assert!(f.dead_patterns.is_empty());
        assert!(!f.truncated);
    }

    /// Test 1: an uncovered file is reported with its RELATIVE path.
    #[test]
    fn uncovered_file_reported_with_relative_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = fixture(dir.path(), YAML_SRC_ONLY, &["src/a.rs", "loose.txt"], None);
        let f = areas_check_walk(&path).unwrap();
        assert_eq!(f.uncovered_files, vec!["loose.txt".to_string()]);
        assert!(!f.truncated);
        assert!(f.dead_patterns.is_empty());
    }

    /// Test 2: a covered file is not reported.
    #[test]
    fn covered_file_not_reported() {
        let dir = tempfile::tempdir().unwrap();
        let path = fixture(
            dir.path(),
            "areas:\n  all:\n    - \"**\"\n",
            &["src/a.rs", "loose.txt"],
            None,
        );
        let f = areas_check_walk(&path).unwrap();
        assert!(f.uncovered_files.is_empty(), "{:?}", f.uncovered_files);
    }

    /// Test 3: a gitignored directory produces no uncovered findings.
    #[test]
    fn gitignored_dir_not_uncovered() {
        let dir = tempfile::tempdir().unwrap();
        let path = fixture(
            dir.path(),
            YAML_SRC_ONLY,
            &["src/a.rs", "ign/x.txt"],
            Some("ign/\n"),
        );
        let f = areas_check_walk(&path).unwrap();
        // Spec-literal (T5 delta M1 revert): dot-files are walked — the
        // walk must be the same file universe `match_area` routes over — so
        // `.gitignore` IS the entire uncovered list; the gitignored `ign/`
        // dir contributes nothing. (A dot-file-invisibility ruling stays
        // OPEN with the owner: it needs a spec amendment + matcher-side
        // design, not a walk-side filter.)
        assert_eq!(f.uncovered_files, [".gitignore"], "{:?}", f.uncovered_files);
    }

    /// CR#5: the spec (§5.1a) follows GIT's view of the tree. The `ignore`
    /// crate also honors ripgrep-only `.ignore` files, which are not git —
    /// a file listed there must still be walked (and so surface uncovered).
    #[test]
    fn dot_ignore_file_not_honored() {
        let dir = tempfile::tempdir().unwrap();
        let path = fixture(dir.path(), YAML_SRC_ONLY, &["src/a.rs", "secret.txt"], None);
        fs::write(path.parent().unwrap().join(".ignore"), "secret.txt\n").unwrap();
        let f = areas_check_walk(&path).unwrap();
        assert!(
            f.uncovered_files.contains(&"secret.txt".to_string()),
            "a `.ignore`-listed file must still be walked: {:?}",
            f.uncovered_files
        );
    }

    /// Test 4: the hard-skipped `target/` is never uncovered, gitignore or
    /// not.
    #[test]
    fn hard_skipped_target_not_uncovered() {
        let dir = tempfile::tempdir().unwrap();
        let path = fixture(
            dir.path(),
            YAML_SRC_ONLY,
            &["src/a.rs", "target/lib.js", "node_modules/m.js"],
            None,
        );
        let f = areas_check_walk(&path).unwrap();
        assert!(f.uncovered_files.is_empty(), "{:?}", f.uncovered_files);
    }

    /// Test 5: the areas file itself is never uncovered (dotfile, walked
    /// because `hidden(false)` — only the explicit skip covers it).
    /// `non_dot_areas_file_explicitly_skipped` below pins the same skip for
    /// a NON-dot file name.
    #[test]
    fn areas_file_itself_not_uncovered() {
        let dir = tempfile::tempdir().unwrap();
        let path = fixture(dir.path(), YAML_SRC_ONLY, &["src/a.rs"], None);
        let f = areas_check_walk(&path).unwrap();
        assert!(
            !f.uncovered_files
                .iter()
                .any(|p| p.contains(".ct-areas.yaml")),
            "{:?}",
            f.uncovered_files
        );
    }

    /// T5 review m2 fold: a NON-dot areas-file name keeps the explicit
    /// areas-file skip covered — no dot-file filter involved (the T5 delta
    /// M1 revert removed it entirely), so this exercises the explicit skip
    /// path for a name the filter-class reasoning would never touch.
    #[test]
    fn non_dot_areas_file_explicitly_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let checkout = dir.path().join("checkout");
        std::fs::create_dir_all(checkout.join("src")).unwrap();
        std::fs::write(checkout.join("src/a.rs"), b"x").unwrap();
        let path = checkout.join("areas.yaml");
        std::fs::write(&path, YAML_SRC_ONLY).unwrap();
        let f = areas_check_walk(&path).unwrap();
        assert!(
            !f.uncovered_files.iter().any(|p| p.contains("areas.yaml")),
            "{:?}",
            f.uncovered_files
        );
    }

    /// A pattern targeting a DOT-DIRECTORY is live (spec-literal walk —
    /// nothing dot-related is skipped; this also pins the T5-delta-M1
    /// revert: walk and `match_area` agree for dot paths).
    #[test]
    fn dot_dir_pattern_live_not_dead() {
        let dir = tempfile::tempdir().unwrap();
        let path = fixture(
            dir.path(),
            "areas:\n  ci:\n    - \".github/**\"\n",
            &[".github/workflows/x.yml"],
            None,
        );
        let f = areas_check_walk(&path).unwrap();
        assert!(
            f.dead_patterns.is_empty(),
            "dot-dir pattern must not be dead: {:?}",
            f.dead_patterns
        );
        assert!(
            f.uncovered_files.is_empty(),
            "dot-dir file must be covered: {:?}",
            f.uncovered_files
        );
    }

    /// T5 delta m1 fold: the symlink exclusion is PINNED, not just
    /// commented — with `follow_links(false)` a symlink's file_type is
    /// neither dir nor file, so symlinked files are never enumerated.
    /// Consequences (both asserted): a symlink is never reported uncovered,
    /// and a pattern matching ONLY a symlink is reported dead even though
    /// `match_area` would route that path — a KNOWN walk/matcher exclusion
    /// (ruling recorded in spec §13 erratum 2, alongside the dot-file one).
    #[cfg(unix)]
    #[test]
    fn symlinked_files_not_enumerated() {
        let dir = tempfile::tempdir().unwrap();

        // Case 1: the symlink is NOT an uncovered finding.
        let path = fixture(dir.path(), YAML_SRC_ONLY, &["src/a.rs"], None);
        std::os::unix::fs::symlink("src/a.rs", path.parent().unwrap().join("lnk.txt")).unwrap();
        let f = areas_check_walk(&path).unwrap();
        assert!(f.uncovered_files.is_empty(), "{:?}", f.uncovered_files);

        // Case 2: a pattern matching ONLY the symlink is dead.
        let dir2 = tempfile::tempdir().unwrap();
        let path2 = fixture(
            dir2.path(),
            "areas:\n  l:\n    - \"lnk.txt\"\n",
            &["src/a.rs"],
            None,
        );
        std::os::unix::fs::symlink("src/a.rs", path2.parent().unwrap().join("lnk.txt")).unwrap();
        let f2 = areas_check_walk(&path2).unwrap();
        assert!(
            !f2.dead_patterns.is_empty(),
            "symlink-only pattern reports dead (documented exclusion): {:?}",
            f2.dead_patterns
        );
    }

    /// Test 6: a dead pattern is reported per area with its pattern; a live
    /// pattern is not.
    #[test]
    fn dead_pattern_reported_per_area() {
        let dir = tempfile::tempdir().unwrap();
        let path = fixture(
            dir.path(),
            "areas:\n  docs:\n    - \"docs/**\"\n  ghost:\n    - \"nomatch/**\"\n",
            &["docs/d.md"],
            None,
        );
        let f = areas_check_walk(&path).unwrap();
        assert_eq!(
            f.dead_patterns,
            vec![DeadPattern {
                area: "ghost".to_string(),
                pattern: "nomatch/**".to_string(),
            }]
        );
    }

    /// Test 7 (§5.1b): a pattern matching only a hard-skipped file is dead —
    /// skipped files are outside the walk's file set.
    #[test]
    fn pattern_matching_only_skipped_file_is_dead() {
        let dir = tempfile::tempdir().unwrap();
        let path = fixture(
            dir.path(),
            "areas:\n  tgt:\n    - \"target/**\"\n",
            &["target/x.o"],
            None,
        );
        let f = areas_check_walk(&path).unwrap();
        assert_eq!(
            f.dead_patterns,
            vec![DeadPattern {
                area: "tgt".to_string(),
                pattern: "target/**".to_string(),
            }]
        );
    }

    /// Test 8 (§5.1a): past the cap the walk stops and sets `truncated`;
    /// exactly-at-cap does not.
    #[test]
    fn truncated_marker_set_under_small_cap() {
        let dir = tempfile::tempdir().unwrap();
        let path = fixture(
            dir.path(),
            "areas:\n  all:\n    - \"**\"\n",
            &["a.txt", "b.txt", "c.txt"],
            None,
        );
        let over = areas_check_walk_capped(&path, 2).unwrap();
        assert!(over.truncated, "cap 2 over 3 files must truncate");
        let exact = areas_check_walk_capped(&path, 3).unwrap();
        assert!(!exact.truncated, "cap 3 over 3 files must NOT truncate");
        assert!(exact.uncovered_files.is_empty());
    }

    /// CR#19: the capped sample is the path-sorted prefix, not readdir
    /// order — files are created in reverse order and the cap keeps the
    /// lexicographically first.
    #[test]
    fn capped_sample_is_path_sorted() {
        let dir = tempfile::tempdir().unwrap();
        let path = fixture(
            dir.path(),
            YAML_SRC_ONLY,
            &["c.txt", "b.txt", "a.txt"],
            None,
        );
        let f = areas_check_walk_capped(&path, 2).unwrap();
        assert!(f.truncated);
        assert_eq!(
            f.uncovered_files,
            ["a.txt", "b.txt"],
            "{:?}",
            f.uncovered_files
        );
    }

    /// Test 9 (§3.2): overlap does not un-cover — a file matched by two
    /// areas is covered, first-match-wins assigns it; neither pattern is
    /// dead.
    #[test]
    fn overlap_does_not_uncover() {
        let dir = tempfile::tempdir().unwrap();
        let path = fixture(
            dir.path(),
            "areas:\n  first:\n    - \"src/**\"\n  second:\n    - \"src/**\"\n",
            &["src/f.rs"],
            None,
        );
        let f = areas_check_walk(&path).unwrap();
        assert!(f.uncovered_files.is_empty(), "{:?}", f.uncovered_files);
        assert!(f.dead_patterns.is_empty(), "{:?}", f.dead_patterns);
    }

    // -----------------------------------------------------------------------
    // Task 6 — finding (c), report structs, exit-code mapping (§5.1c, §5.3–5.4)
    // -----------------------------------------------------------------------

    use crate::db::connection::open_in_memory;
    use rusqlite::OpenFlags;

    /// Scratch db fixture (issue-#178 tripwire: NEVER the live brain, never
    /// `~/.brain` — in-memory + tempdir only), mirroring the `areas_rename.rs`
    /// / `areas_set.rs` test patterns.
    fn seed_entity(conn: &Connection, id: &str) {
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES (?1, ?1, 'concept', 'summary', 100, 100)",
            [id],
        )
        .unwrap();
    }

    fn seed_fact(
        conn: &Connection,
        id: &str,
        entity_id: &str,
        area: Option<&str>,
        deleted_at: Option<i64>,
    ) {
        conn.execute(
            "INSERT INTO llm_wiki_entries (
                id, entity_id, title, body, tags, confidence, source_type,
                source_hash, source_ref, created_at, updated_at, last_accessed_at,
                access_count, deleted_at, embedding_blob, embedding, area
             ) VALUES (?1, ?2, ?1, ?1, '[]', 'inferred', 'librarian_inferred',
                       NULL, NULL, 100, 100, NULL, 0, ?3, NULL, NULL, ?4)",
            rusqlite::params![id, entity_id, deleted_at, area],
        )
        .unwrap();
    }

    fn merge(conn: &Connection, loser: &str, survivor: &str) {
        conn.execute(
            "INSERT INTO entity_redirects (entity_id, merged_into, created_at)
             VALUES (?1, ?2, 1)",
            rusqlite::params![loser, survivor],
        )
        .unwrap();
    }

    /// WisdomConfig pointing `ent-hub` at a real areas file under `dir`.
    fn cfg_with_hub(dir: &std::path::Path, areas_yaml: &str) -> (WisdomConfig, std::path::PathBuf) {
        let checkout = dir.join("checkout");
        std::fs::create_dir_all(&checkout).unwrap();
        let path = checkout.join(".ct-areas.yaml");
        std::fs::write(&path, areas_yaml).unwrap();
        let cfg = WisdomConfig {
            areas_paths: vec![("ent-hub".to_string(), path.clone())],
            org_entity_id: None,
        };
        (cfg, path)
    }

    const T6_YAML: &str = "areas:\n  deploy:\n    - \"src/**\"\n  docs:\n    - \"docs/**\"\n";

    /// Brief test 1: a stored unknown area is reported with its row count.
    #[test]
    fn stored_unknown_area_counted_with_row_count() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), T6_YAML);
        seed_entity(&conn, "ent-hub");
        seed_entity(&conn, "ent-loser");
        merge(&conn, "ent-loser", "ent-hub");
        seed_fact(&conn, "f1", "ent-hub", Some("ghost"), None);
        seed_fact(&conn, "f2", "ent-hub", Some("ghost"), None);
        seed_fact(&conn, "f3", "ent-hub", Some("ghost"), None);
        // A loser-keyed row inside the merge group counts too (the rename
        // merge-group expansion precedent).
        seed_fact(&conn, "f4", "ent-loser", Some("ghost"), None);
        seed_fact(&conn, "f5", "ent-hub", Some("deploy"), None);
        // An unrelated group's stale value is NOT this hub's finding.
        seed_entity(&conn, "ent-other");
        seed_fact(&conn, "f6", "ent-other", Some("ghost"), None);

        let report = areas_check_hub(&conn, &cfg, "ent-hub").unwrap();
        assert_eq!(
            report.unknown_stored_areas,
            vec![UnknownStoredArea {
                area: "ghost".to_string(),
                fact_rows: 4,
                case_only: false,
            }]
        );
        assert!(!report.clean);
    }

    /// Brief test 2 (§5.1c): `Deploy` stored vs `deploy` defined IS a
    /// finding — the compare is EXACT byte-equal — labeled case-only.
    #[test]
    fn case_only_mismatch_is_a_finding_labeled_case_only() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), T6_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "f1", "ent-hub", Some("Deploy"), None);

        let report = areas_check_hub(&conn, &cfg, "ent-hub").unwrap();
        assert_eq!(report.unknown_stored_areas.len(), 1);
        let u = &report.unknown_stored_areas[0];
        assert_eq!(u.area, "Deploy");
        assert_eq!(u.fact_rows, 1);
        assert!(u.case_only, "case-only mismatch must carry the label");
        assert!(!report.clean);
    }

    /// Brief test 3 (§5.1c): soft-deleted rows are counted — NO
    /// `deleted_at` filter (the remedy `areas rename` rewrites all rows).
    #[test]
    fn soft_deleted_rows_are_counted() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), T6_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "f-live", "ent-hub", Some("ghost"), None);
        seed_fact(&conn, "f-dead", "ent-hub", Some("ghost"), Some(200));

        let report = areas_check_hub(&conn, &cfg, "ent-hub").unwrap();
        assert_eq!(report.unknown_stored_areas.len(), 1);
        assert_eq!(report.unknown_stored_areas[0].fact_rows, 2);
    }

    /// Brief test 4: a clean hub produces `clean: true` and maps to exit 0.
    #[test]
    fn clean_hub_clean_true_and_maps_to_zero() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, path) = cfg_with_hub(dir.path(), T6_YAML);
        // Controller fixup (gate 2093/1): both T6_YAML patterns need a REAL
        // file on disk — an empty src/ dir leaves src/** and docs/** dead.
        let base = path.parent().unwrap().join("src");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(base.join("a.rs"), b"x").unwrap();
        let docs = path.parent().unwrap().join("docs");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("d.md"), b"x").unwrap();
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "f1", "ent-hub", Some("deploy"), None);

        let report = areas_check_hub(&conn, &cfg, "ent-hub").unwrap();
        assert!(report.clean, "{report:?}");
        assert!(report.uncovered_files.is_empty());
        assert!(report.dead_patterns.is_empty());
        assert!(report.unknown_stored_areas.is_empty());
        assert_eq!(
            areas_check_exit_code(AreasCheckOutcome::from_report(&report)),
            0
        );
    }

    /// Brief test 5 (§5.4): an unloadable areas file REFUSES (exit 1) —
    /// never a false clean.
    #[test]
    fn unloadable_areas_file_refuses_never_clean() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, path) = cfg_with_hub(dir.path(), T6_YAML);
        seed_entity(&conn, "ent-hub");
        seed_fact(&conn, "f1", "ent-hub", Some("deploy"), None);
        // Sabotage the file: malformed YAML (tab-indent breaks the parser).
        std::fs::write(&path, "areas:\n\tdeploy: [\n").unwrap();

        let err = format!("{}", areas_check_hub(&conn, &cfg, "ent-hub").unwrap_err());
        assert!(err.contains("refused"), "{err}");
        assert!(err.contains("unusable"), "{err}");
        // T6 review m3 fold: the PARSE CAUSE must survive the context wrap —
        // the task-7 caller formats with `{:#}`. T6 delta minor 1: assert on
        // the exact cause substring `load_areas_file` produces (no length
        // fallback — the pin must fail if the cause is dropped).
        let err_chain = format!("{:#}", areas_check_hub(&conn, &cfg, "ent-hub").unwrap_err());
        assert!(
            err_chain.contains("areas file is not valid YAML"),
            "parse cause must survive the context chain: {err_chain}"
        );
        assert!(
            err_chain.contains(':'),
            "chain separator present: {err_chain}"
        );
        assert!(
            err_chain.len() > err.len(),
            "chain adds the cause: {err_chain}"
        );
        assert_eq!(areas_check_exit_code(AreasCheckOutcome::from_refusal()), 1);
    }

    /// Brief test 6 (§6.4): a pre-V30 db refuses with the upgrade hint and
    /// the db file's bytes are untouched (read-only open, never migrates).
    #[test]
    fn pre_v30_db_refuses_with_upgrade_hint_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("brain.db");
        // A minimal PRE-V30 schema: `llm_wiki_entries` WITHOUT the `area`
        // column. Built by hand on a raw connection (no migrations run).
        {
            let raw = Connection::open(&db_path).unwrap();
            raw.execute_batch(
                "CREATE TABLE llm_wiki_entries (
                     id TEXT PRIMARY KEY, entity_id TEXT, deleted_at INTEGER);
                 CREATE TABLE curated_entities (
                     id TEXT PRIMARY KEY, name TEXT, entity_type TEXT,
                     summary TEXT, deleted_at INTEGER, created_at INTEGER,
                     updated_at INTEGER);
                 CREATE TABLE entity_redirects (
                     entity_id TEXT, merged_into TEXT, created_at INTEGER);",
            )
            .unwrap();
        }
        let before = std::fs::read(&db_path).unwrap();

        let ro = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), T6_YAML);
        let err = format!("{}", areas_check_hub(&ro, &cfg, "ent-hub").unwrap_err());
        assert!(err.contains("refused"), "{err}");
        assert!(err.contains("too old"), "{err}");
        assert!(
            err.contains("never migrates"),
            "must carry the upgrade hint: {err}"
        );

        let after = std::fs::read(&db_path).unwrap();
        assert_eq!(before, after, "pre-V30 db file bytes untouched");
    }

    /// Brief test 7 (§5.3): the refusal JSON error object shape — an object
    /// carrying `error`.
    #[test]
    fn refusal_json_error_object_has_error_key() {
        let obj = areas_check_error_object("check refused: hub `x` unresolvable");
        let v = serde_json::to_value(&obj).unwrap();
        assert!(v.get("error").is_some(), "{v}");
        assert_eq!(v["error"], "check refused: hub `x` unresolvable");
        // And the report object serializes with the §5.3 keys (now including
        // `truncated` — T6 review M1).
        let report = AreasCheckReport {
            hub: "ent-hub".to_string(),
            file: "/tmp/.ct-areas.yaml".to_string(),
            clean: true,
            truncated: false,
            uncovered_files: vec![],
            dead_patterns: vec![],
            unknown_stored_areas: vec![],
        };
        let rv = serde_json::to_value(&report).unwrap();
        for key in [
            "hub",
            "file",
            "clean",
            "truncated",
            "uncovered_files",
            "dead_patterns",
            "unknown_stored_areas",
        ] {
            assert!(rv.get(key).is_some(), "missing {key} in {rv}");
        }
    }

    /// T6 review M1 fold: a TRUNCATED walk is never clean — the classifier
    /// maps it to Findings (3) even if a hand-built report says clean, and
    /// the report struct carries the §5.1a marker.
    #[test]
    fn truncated_walk_is_never_clean() {
        let report = AreasCheckReport {
            hub: "ent-hub".to_string(),
            file: "/tmp/.ct-areas.yaml".to_string(),
            clean: false,
            truncated: true,
            uncovered_files: vec![],
            dead_patterns: vec![],
            unknown_stored_areas: vec![],
        };
        assert_eq!(
            areas_check_exit_code(AreasCheckOutcome::from_report(&report)),
            3,
            "truncated walk must map to findings, never a false clean"
        );
        // The classifier double-checks the marker even against a stale
        // clean flag (defense in depth).
        let mut stale = report.clone();
        stale.clean = true;
        assert_eq!(
            areas_check_exit_code(AreasCheckOutcome::from_report(&stale)),
            3,
            "from_report must not classify truncated as clean"
        );
    }

    /// T6 review m1 fold: the stored-area report is DETERMINISTIC —
    /// `ORDER BY area` pins the order. (Honesty note, T6 delta 4: SQLite's
    /// GROUP BY usually emits sorted keys anyway, so this pins the CONTRACT
    /// more than it discriminates the clause — still worth having.)
    #[test]
    fn stored_area_counts_are_ordered_by_area() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, _) = cfg_with_hub(dir.path(), T6_YAML);
        seed_entity(&conn, "ent-hub");
        // Seeded so insertion order (zeta, alpha) differs from the pinned
        // output order (alpha, zeta).
        seed_fact(&conn, "f1", "ent-hub", Some("zeta"), None);
        seed_fact(&conn, "f2", "ent-hub", Some("alpha"), None);

        let report = areas_check_hub(&conn, &cfg, "ent-hub").unwrap();
        let names: Vec<&str> = report
            .unknown_stored_areas
            .iter()
            .map(|u| u.area.as_str())
            .collect();
        assert_eq!(names, ["alpha", "zeta"], "must be ORDER BY area: {names:?}");
    }

    /// T6 delta minor 2 fold: truncation through the REAL hub gate —
    /// cap 2 over 3 covered files means `truncated: true`, and the clean
    /// computation in `areas_check_hub` must refuse to call that clean
    /// (§5.4): the JSON payload says `clean: false, truncated: true`.
    #[test]
    fn hub_capped_truncated_walk_is_not_clean() {
        let conn = open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (cfg, path) = cfg_with_hub(dir.path(), T6_YAML);
        let base = path.parent().unwrap().join("src");
        std::fs::create_dir_all(&base).unwrap();
        for name in ["a.rs", "b.rs", "c.rs"] {
            std::fs::write(base.join(name), b"x").unwrap();
        }
        let docs = path.parent().unwrap().join("docs");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::write(docs.join("d.md"), b"x").unwrap();
        seed_entity(&conn, "ent-hub");

        let report = areas_check_hub_capped(&conn, &cfg, "ent-hub", 2).unwrap();
        assert!(report.truncated, "cap 2 over 4 files must truncate");
        assert!(
            !report.clean,
            "a truncated walk is NEVER clean (§5.4): {report:?}"
        );
        assert_eq!(
            areas_check_exit_code(AreasCheckOutcome::from_report(&report)),
            3
        );
    }

    /// Brief test 8: the exit mapping function — clean/findings/refusal →
    /// 0/3/1.
    #[test]
    fn exit_mapping_clean_findings_refusal() {
        assert_eq!(areas_check_exit_code(AreasCheckOutcome::Clean), 0);
        assert_eq!(areas_check_exit_code(AreasCheckOutcome::Findings), 3);
        assert_eq!(areas_check_exit_code(AreasCheckOutcome::Refusal), 1);
    }

    /// Brief test 9: the case-only label is NOT applied to a genuinely
    /// different name (`Staging` stored vs `deploy`/`docs` defined).
    #[test]
    fn case_only_label_not_applied_to_genuinely_different_name() {
        let defined = vec!["deploy".to_string(), "docs".to_string()];
        let out = compare_stored_areas(
            &defined,
            &[("Staging".to_string(), 4), ("Deploy".to_string(), 2)],
        );
        assert_eq!(
            out.len(),
            2,
            "both stored values are unknown (exact compare)"
        );
        let staging = out.iter().find(|u| u.area == "Staging").unwrap();
        assert_eq!(staging.fact_rows, 4);
        assert!(
            !staging.case_only,
            "a genuinely different name is not case-only"
        );
        let deploy = out.iter().find(|u| u.area == "Deploy").unwrap();
        assert!(deploy.case_only);
    }
}
