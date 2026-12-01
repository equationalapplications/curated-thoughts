//! `ct wisdom areas check` — findings (a) + (b): the capped, gitignore-aware
//! walk (spec §5.1a–5.1b, lane 4 task 5). Finding (c), report structs and
//! exit-code mapping are task 6 — nothing here reads the database.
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

use anyhow::{bail, Context, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;

use crate::config::canonicalize_lenient;
use crate::config::hub_resolver::{checkout_root, load_areas_file};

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
#[derive(Debug, Clone, PartialEq, Eq)]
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
/// then compute (a) and (b).
pub fn areas_check_walk_capped(
    areas_path: &std::path::Path,
    cap: usize,
) -> Result<AreasWalkFindings> {
    let file = load_areas_file(areas_path)?;
    let root = canonicalize_lenient(&checkout_root(areas_path).to_string_lossy());
    let root_path = std::path::PathBuf::from(&root);
    // The areas file itself is always skipped; compare in the same
    // canonicalized form the walk produces.
    let areas_file_abs = canonicalize_lenient(&areas_path.to_string_lossy());

    // Finding (b) compiles each pattern SEPARATELY, in FILE ORDER, from
    // `AreasFile.areas` — matching only, not resolution.
    let mut pattern_sets: Vec<(String, String, GlobSet)> = Vec::new();
    if cap == 0 {
        bail!("walk cap must be at least 1");
    }
    for (name, patterns) in &file.areas {
        for p in patterns {
            let g = Glob::new(p)
                .with_context(|| format!("invalid glob pattern {p:?} in area {name:?}"))?;
            let set = GlobSetBuilder::new()
                .add(g)
                .build()
                .context("globset build failed")?;
            pattern_sets.push((name.clone(), p.clone(), set));
        }
    }

    // Capped, gitignore-aware walk. Hard skips apply as a filter entry so a
    // skipped DIRECTORY prunes its whole subtree before it is descended.
    let mut walked: Vec<std::path::PathBuf> = Vec::new();
    let mut truncated = false;
    for entry in WalkBuilder::new(&root_path)
        .hidden(false) // git tracks dotfiles; only the spec's skip list applies
        .require_git(false) // honor .gitignore even in a non-git scratch tree
        // T5 delta m1: links are NOT followed (WalkBuilder default, made
        // explicit) — the walk stays inside the checkout; a symlink's
        // file_type is neither dir nor file, so symlinked files are not
        // enumerated and symlinked dirs are not descended.
        .follow_links(false)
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
    /// (open question logged in LEDGER.md alongside the dot-file one).
    #[test]
    fn symlinked_files_not_enumerated() {
        let dir = tempfile::tempdir().unwrap();

        // Case 1: the symlink is NOT an uncovered finding.
        let path = fixture(dir.path(), YAML_SRC_ONLY, &["src/a.rs"], None);
        std::os::unix::fs::symlink(
            "src/a.rs",
            path.parent().unwrap().join("lnk.txt"),
        )
        .unwrap();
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
        std::os::unix::fs::symlink(
            "src/a.rs",
            path2.parent().unwrap().join("lnk.txt"),
        )
        .unwrap();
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
}
