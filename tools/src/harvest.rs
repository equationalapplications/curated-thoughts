//! `ct proposals harvest`: read-only export of resolved proposals as label
//! packs (spec `specs/2026-12-01-label-harvest/spec.md` §4).
//!
//! The harvest opens `brain.db` with `SQLITE_OPEN_READ_ONLY`, never migrates,
//! and reads everything inside one `BEGIN DEFERRED` snapshot. A pack holds
//! private text and must never enter git (spec §6).

use anyhow::{Context, Result};
use rusqlite::Connection;
use std::fmt;
use std::path::Path;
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
}
