//! `ct proposals harvest`: read-only export of resolved proposals as label
//! packs (spec `specs/2026-12-01-label-harvest/spec.md` §4).
//!
//! The harvest opens `brain.db` with `SQLITE_OPEN_READ_ONLY`, never migrates,
//! and reads everything inside one `BEGIN DEFERRED` snapshot. A pack holds
//! private text and must never enter git (spec §6).

use anyhow::{Context, Result};
use rusqlite::Connection;
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// Open `brain.db` read-only for the harvest (spec §4.2).
///
/// Uses the same opener as `cli_common::open_ro` (`write.rs`), then sets a
/// 5 s busy timeout, because `open_brain_readonly` sets none (r2-m1). Never
/// calls `migrate_brain_db` or any schema function.
pub fn open_snapshot(db_path: &Path) -> Result<Connection> {
    let conn = tauri_app_lib::retrieval::open_brain_readonly(db_path)?;
    conn.busy_timeout(Duration::from_secs(5))
        .context("set busy_timeout on harvest connection")?;
    Ok(conn)
}

/// A schema object the harvest reads is absent (spec §4.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingObject {
    /// `table` or `table.column`.
    pub object: String,
}

impl fmt::Display for MissingObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "brain.db is missing {}; open the app once to migrate (the harvest never migrates)",
            self.object
        )
    }
}

impl std::error::Error for MissingObject {}

/// Tables the harvest reads, checked in `sqlite_master` by name.
const REQUIRED_TABLES: &[&str] = &[
    "curated_proposals",
    "curated_proposal_items",
    "curated_proposal_sources",
    "curated_proposal_deleted_sources",
    "documents",
    "chunks",
    "llm_wiki_entries",
    "llm_wiki_events",
];

/// Columns added by later migrations, checked through `pragma_table_info`.
const REQUIRED_COLUMNS: &[(&str, &str)] = &[
    ("curated_proposals", "reviewed_by"),
    ("chunks", "content_hash"),
];

/// Check every object the harvest reads, by name only (spec §4.2, r2-m3).
///
/// Never reads `user_version` or `schema_version`: the V23 table's DDL runs
/// on every migrate, so a version stamp can disagree with the objects. A
/// failed lookup counts as missing: the harvest cannot prove the object is
/// there, so it refuses.
pub fn schema_gate(conn: &Connection) -> Result<(), MissingObject> {
    for table in REQUIRED_TABLES {
        let found: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                [table],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !found {
            return Err(MissingObject {
                object: (*table).to_string(),
            });
        }
    }
    for (table, column) in REQUIRED_COLUMNS {
        let found: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
                [table, column],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !found {
            return Err(MissingObject {
                object: format!("{table}.{column}"),
            });
        }
    }
    Ok(())
}

/// Run `f` inside one `BEGIN DEFERRED` read snapshot (spec §4.2; precedent
/// `tools/src/bin/export_okf_bundle.rs`). The transaction ends on both paths.
pub fn with_snapshot<T>(conn: &Connection, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
    conn.execute_batch("BEGIN DEFERRED")
        .context("begin harvest snapshot")?;
    let out = f(conn);
    let end = if out.is_ok() { "COMMIT" } else { "ROLLBACK" };
    let ended = conn.execute_batch(end).context("end harvest snapshot");
    let value = out?;
    ended?;
    Ok(value)
}

/// Which `--out` guard rule refused (spec §6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardRule {
    /// Step 2: the not-yet-existing tail holds a `..` component.
    DotDotTail,
    /// Step 4: an ancestor holds a `.git` entry (directory or worktree file).
    GitTree,
    /// Step 5: the path lies inside the canonical vault root.
    InsideVault,
}

impl GuardRule {
    fn name(self) -> &'static str {
        match self {
            Self::DotDotTail => "no-dotdot-tail",
            Self::GitTree => "outside-git-tree",
            Self::InsideVault => "outside-vault",
        }
    }
}

/// A refused `--out` path: the rule and the offending ancestor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardRefusal {
    pub rule: GuardRule,
    pub ancestor: PathBuf,
}

impl fmt::Display for GuardRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rule = self.rule.name();
        let anc = self.ancestor.display();
        match self.rule {
            GuardRule::DotDotTail => write!(
                f,
                "--out refused (rule {rule}): the part of the path below {anc} does not exist yet \
                 and contains a `..` component; pass a path without `..`"
            ),
            GuardRule::GitTree => write!(
                f,
                "--out refused (rule {rule}): {anc} holds a .git entry, so a pack there is one \
                 `git add` away from a commit. Packs hold private text and must stay outside \
                 every git working tree. Choose a directory outside every git tree, for example \
                 under /tmp or on another volume (a dotfiles-repo home refuses every path under \
                 $HOME; this is intended). No flag disables this guard."
            ),
            GuardRule::InsideVault => write!(
                f,
                "--out refused (rule {rule}): the path lies inside the vault root {anc}; a pack \
                 there would be ingested as a new document. Choose a directory outside the vault."
            ),
        }
    }
}

impl std::error::Error for GuardRefusal {}

/// The `--out` path guard (spec §6.2). Pure: reads the filesystem, writes
/// nothing, and runs before the database opens. Returns the absolute target
/// directory (canonical existing ancestor + the not-yet-existing tail).
///
/// `vault_root` is the configured vault path; the caller canonicalizes it.
/// `None` (no vault configured) leaves step 5 nothing to refuse (plan E3).
pub fn check_out_dir(
    dir: &Path,
    cwd: &Path,
    vault_root: Option<&Path>,
) -> Result<PathBuf, GuardRefusal> {
    // 1. Absolute against the current directory.
    let abs = if dir.is_absolute() {
        dir.to_path_buf()
    } else {
        cwd.join(dir)
    };

    // 3 (located first). Nearest existing ancestor. `exists` resolves `..`
    // and symlinks through the OS, so an existing `x/..` counts as existing.
    let existing = abs
        .ancestors()
        .find(|a| a.exists())
        .unwrap_or_else(|| Path::new("/"));
    let tail = abs.strip_prefix(existing).unwrap_or(Path::new(""));

    // 2. No `..` in the not-yet-existing tail.
    let canon = existing
        .canonicalize()
        .unwrap_or_else(|_| existing.to_path_buf());
    if tail.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(GuardRefusal {
            rule: GuardRule::DotDotTail,
            ancestor: canon,
        });
    }

    // 4. Walk to the root; any `.git` entry (directory or file) refuses.
    for anc in canon.ancestors() {
        if std::fs::symlink_metadata(anc.join(".git")).is_ok() {
            return Err(GuardRefusal {
                rule: GuardRule::GitTree,
                ancestor: anc.to_path_buf(),
            });
        }
    }

    // 5. Refuse inside the canonical vault root.
    let target = canon.join(tail);
    if let Some(vault) = vault_root {
        let vault = vault.canonicalize().unwrap_or_else(|_| vault.to_path_buf());
        if target.starts_with(&vault) {
            return Err(GuardRefusal {
                rule: GuardRule::InsideVault,
                ancestor: vault,
            });
        }
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    /// Scratch brain on a temp file: create the file first, because
    /// `migrate_brain_db` returns early when `brain.db` does not exist.
    fn scratch_brain() -> (TempDir, PathBuf) {
        let dir = TempDir::new().unwrap();
        let db = dir.path().join("brain.db");
        drop(Connection::open(&db).unwrap());
        tauri_app_lib::db::connection::migrate_brain_db(&db);
        (dir, db)
    }

    fn user_version(db: &Path) -> i64 {
        let conn = Connection::open(db).unwrap();
        conn.query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap()
    }

    /// Raw SQL: a dropped table or column is a state the real API cannot
    /// reach (plan "Raw SQL" allow-list).
    fn mutate(db: &Path, sql: &str) {
        let conn = Connection::open(db).unwrap();
        conn.execute_batch(sql).unwrap();
    }

    fn gate_result(db: &Path) -> Result<(), MissingObject> {
        let conn = open_snapshot(db).unwrap();
        schema_gate(&conn)
    }

    fn assert_gate_names(db: &Path, object: &str) {
        let before = std::fs::read(db).unwrap();
        let err = gate_result(db).expect_err("schema gate must refuse");
        assert_eq!(err.object, object);
        let msg = err.to_string();
        assert!(msg.contains(object), "{msg}");
        assert!(msg.contains("open the app once to migrate"), "{msg}");
        assert_eq!(std::fs::read(db).unwrap(), before, "bytes changed");
    }

    #[test]
    fn harvest_open_sets_busy_timeout_and_keeps_bytes() {
        let (_dir, db) = scratch_brain();
        let before = std::fs::read(&db).unwrap();
        let version = user_version(&db);
        {
            let conn = open_snapshot(&db).unwrap();
            let timeout: i64 = conn
                .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
                .unwrap();
            assert_eq!(timeout, 5000);
            schema_gate(&conn).unwrap();
            with_snapshot(&conn, |c| {
                let n: i64 =
                    c.query_row("SELECT COUNT(*) FROM curated_proposals", [], |r| r.get(0))?;
                Ok(n)
            })
            .unwrap();
            let write = conn.execute_batch("CREATE TABLE harvest_probe (x INTEGER)");
            assert!(write.is_err(), "harvest connection must be read-only");
        }
        assert_eq!(std::fs::read(&db).unwrap(), before);
        assert_eq!(user_version(&db), version);
    }

    #[test]
    fn harvest_schema_gate_names_missing_reviewed_by() {
        let (_dir, db) = scratch_brain();
        mutate(
            &db,
            "ALTER TABLE curated_proposals DROP COLUMN reviewed_by;",
        );
        assert_gate_names(&db, "curated_proposals.reviewed_by");
    }

    #[test]
    fn harvest_schema_gate_names_missing_deleted_sources() {
        let (_dir, db) = scratch_brain();
        mutate(&db, "DROP TABLE curated_proposal_deleted_sources;");
        assert_gate_names(&db, "curated_proposal_deleted_sources");
    }

    #[test]
    fn harvest_schema_gate_names_missing_chunks_content_hash() {
        let (_dir, db) = scratch_brain();
        let conn = Connection::open(&db).unwrap();
        // Indexes and triggers that name the column must go first, or SQLite
        // refuses the DROP COLUMN.
        let dependents: Vec<(String, String)> = conn
            .prepare(
                "SELECT type, name FROM sqlite_master
                 WHERE type IN ('index','trigger') AND tbl_name = 'chunks'
                   AND sql LIKE '%content_hash%'",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        for (kind, name) in dependents {
            conn.execute_batch(&format!("DROP {} \"{}\";", kind.to_uppercase(), name))
                .unwrap();
        }
        conn.execute_batch("ALTER TABLE chunks DROP COLUMN content_hash;")
            .unwrap();
        drop(conn);
        assert_gate_names(&db, "chunks.content_hash");
    }

    #[test]
    fn harvest_schema_gate_names_missing_wiki_tables() {
        for table in ["llm_wiki_entries", "llm_wiki_events"] {
            let (_dir, db) = scratch_brain();
            mutate(&db, &format!("DROP TABLE {table};"));
            assert_gate_names(&db, table);
        }
    }

    #[test]
    fn harvest_schema_gate_ignores_user_version_stamp() {
        // A full schema with a wrong stamp passes.
        let (_dir, db) = scratch_brain();
        mutate(&db, "PRAGMA user_version = 1;");
        gate_result(&db).expect("objects present; stamp must not matter");

        // A missing object with a current stamp fails.
        let (_dir2, db2) = scratch_brain();
        let version = user_version(&db2);
        mutate(&db2, "DROP TABLE llm_wiki_events;");
        assert_eq!(user_version(&db2), version);
        assert_gate_names(&db2, "llm_wiki_events");
    }

    // ---- Task 2: `--out` path guard (spec §6.2, §8.1 #9) ----

    /// A fresh temp root that is provably outside every git tree.
    ///
    /// Tries the host temp dir first, then `/tmp` on Unix (some hosts point
    /// `TMPDIR` into a git-tracked home). Fails loud when neither is clean,
    /// since every acceptance assertion would then be meaningless.
    fn clean_root() -> (TempDir, PathBuf) {
        fn git_ancestor(p: &Path) -> Option<PathBuf> {
            p.ancestors()
                .find(|a| std::fs::symlink_metadata(a.join(".git")).is_ok())
                .map(Path::to_path_buf)
        }
        let mut candidates = vec![std::env::temp_dir()];
        if cfg!(unix) {
            candidates.push(PathBuf::from("/tmp"));
        }
        let mut seen = Vec::new();
        for base in candidates {
            let Ok(canon_base) = base.canonicalize() else {
                continue;
            };
            match git_ancestor(&canon_base) {
                None => {
                    let dir = TempDir::new_in(&canon_base).unwrap();
                    let canon = dir.path().canonicalize().unwrap();
                    return (dir, canon);
                }
                Some(g) => seen.push(format!(
                    "{} (git tree at {})",
                    canon_base.display(),
                    g.display()
                )),
            }
        }
        panic!(
            "every host temp dir sits inside a git tree; path-guard tests cannot run here: {}",
            seen.join("; ")
        );
    }

    fn refusal(dir: &Path, cwd: &Path, vault: Option<&Path>) -> GuardRefusal {
        check_out_dir(dir, cwd, vault).expect_err("path guard must refuse")
    }

    #[test]
    fn path_guard_refuses_git_dir_ancestor() {
        let (_t, root) = clean_root();
        std::fs::create_dir_all(root.join("repo/.git")).unwrap();
        std::fs::create_dir_all(root.join("repo/sub")).unwrap();
        let r = refusal(&root.join("repo/sub/packs"), &root, None);
        assert_eq!(r.rule, GuardRule::GitTree);
        assert_eq!(r.ancestor, root.join("repo"));
    }

    #[test]
    fn path_guard_refuses_git_file_ancestor() {
        let (_t, root) = clean_root();
        std::fs::create_dir_all(root.join("wt")).unwrap();
        std::fs::write(
            root.join("wt/.git"),
            "gitdir: /elsewhere/.git/worktrees/wt\n",
        )
        .unwrap();
        let r = refusal(&root.join("wt/packs"), &root, None);
        assert_eq!(r.rule, GuardRule::GitTree);
        assert_eq!(r.ancestor, root.join("wt"));
    }

    #[cfg(unix)]
    #[test]
    fn path_guard_refuses_symlink_into_git_tree() {
        let (_t, root) = clean_root();
        std::fs::create_dir_all(root.join("repo/.git")).unwrap();
        std::fs::create_dir_all(root.join("repo/inner")).unwrap();
        std::os::unix::fs::symlink(root.join("repo/inner"), root.join("link")).unwrap();
        let r = refusal(&root.join("link/packs"), &root, None);
        assert_eq!(r.rule, GuardRule::GitTree);
        assert_eq!(r.ancestor, root.join("repo"));
    }

    #[test]
    fn path_guard_refuses_inside_vault_root() {
        let (_t, root) = clean_root();
        std::fs::create_dir_all(root.join("vault/notes")).unwrap();
        let vault = root.join("vault");
        let r = refusal(&root.join("vault/notes/packs"), &root, Some(&vault));
        assert_eq!(r.rule, GuardRule::InsideVault);
        assert_eq!(r.ancestor, vault);
        // The vault root itself is refused too.
        let r = refusal(&vault, &root, Some(&vault));
        assert_eq!(r.rule, GuardRule::InsideVault);
    }

    #[test]
    fn path_guard_refuses_dotdot_tail() {
        let (_t, root) = clean_root();
        let r = refusal(Path::new("missing/../packs"), &root, None);
        assert_eq!(r.rule, GuardRule::DotDotTail);
        assert_eq!(r.ancestor, root);
    }

    #[test]
    fn path_guard_accepts_plain_temp_dir() {
        let (_t, root) = clean_root();
        std::fs::create_dir_all(root.join("vault")).unwrap();
        let vault = root.join("vault");
        let got = check_out_dir(&root.join("packs/run1"), &root, Some(&vault)).unwrap();
        assert_eq!(got, root.join("packs/run1"));
        // Relative to cwd, existing directory, and no vault configured (E3).
        std::fs::create_dir_all(root.join("existing")).unwrap();
        let got = check_out_dir(Path::new("existing"), &root, None).unwrap();
        assert_eq!(got, root.join("existing"));
    }

    #[test]
    fn path_guard_message_names_rule_and_ancestor() {
        let (_t, root) = clean_root();
        std::fs::create_dir_all(root.join("repo/.git")).unwrap();
        let msg = refusal(&root.join("repo/packs"), &root, None).to_string();
        assert!(msg.contains("outside-git-tree"), "{msg}");
        assert!(
            msg.contains(&root.join("repo").display().to_string()),
            "{msg}"
        );
        assert!(
            msg.contains("/tmp") && msg.contains("another volume"),
            "{msg}"
        );

        std::fs::create_dir_all(root.join("vault")).unwrap();
        let vault = root.join("vault");
        let msg = refusal(&root.join("vault/p"), &root, Some(&vault)).to_string();
        assert!(msg.contains("outside-vault"), "{msg}");
        assert!(msg.contains(&vault.display().to_string()), "{msg}");

        let msg = refusal(Path::new("gone/../p"), &root, None).to_string();
        assert!(msg.contains("no-dotdot-tail"), "{msg}");
        assert!(msg.contains(&root.display().to_string()), "{msg}");
    }
}
