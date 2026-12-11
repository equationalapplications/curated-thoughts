//! `ct proposals harvest`: read-only export of resolved proposals as label
//! packs (spec `specs/2026-12-01-label-harvest/spec.md` §4).
//!
//! The harvest opens `brain.db` with `SQLITE_OPEN_READ_ONLY`, never migrates,
//! and reads everything inside one `BEGIN DEFERRED` snapshot. A pack holds
//! private text and must never enter git (spec §6).

use anyhow::{Context, Result};
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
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

/// Why the schema gate refused (spec §4.2; fix R10). Both arms fail
/// closed with exit 1; only `Missing` carries the migrate remedy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaGateError {
    /// The object is absent: open the app once to migrate.
    Missing(MissingObject),
    /// The lookup itself failed (corrupt, locked or unreadable database).
    Lookup {
        /// The table or `table.column` the failed query was checking.
        target: String,
        /// The underlying SQLite error text.
        error: String,
    },
}

impl fmt::Display for SchemaGateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(m) => m.fmt(f),
            Self::Lookup { target, error } => write!(
                f,
                "brain.db schema check for {target} failed: {error}; the database may be \
                 corrupt, locked or unreadable (the harvest only reads it and never rewrites it)"
            ),
        }
    }
}

impl std::error::Error for SchemaGateError {}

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
    ("llm_wiki_events", "skipped_item_ids"),
];

/// Check every object the harvest reads, by name only (spec §4.2, r2-m3).
///
/// Never reads `user_version` or `schema_version`: the V23 table's DDL runs
/// on every migrate, so a version stamp can disagree with the objects. A
/// failed lookup also refuses (fail closed), but as `Lookup`, carrying the
/// SQLite error and the query target, never the migrate remedy (fix R10).
pub fn schema_gate(conn: &Connection) -> Result<(), SchemaGateError> {
    for table in REQUIRED_TABLES {
        let found: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                [table],
                |r| r.get(0),
            )
            .map_err(|e| SchemaGateError::Lookup {
                target: (*table).to_string(),
                error: e.to_string(),
            })?;
        if !found {
            return Err(SchemaGateError::Missing(MissingObject {
                object: (*table).to_string(),
            }));
        }
    }
    for (table, column) in REQUIRED_COLUMNS {
        let found: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2)",
                [table, column],
                |r| r.get(0),
            )
            .map_err(|e| SchemaGateError::Lookup {
                target: format!("{table}.{column}"),
                error: e.to_string(),
            })?;
        if !found {
            return Err(SchemaGateError::Missing(MissingObject {
                object: format!("{table}.{column}"),
            }));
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
    /// Step 5: the path lies inside a canonical vault root (the config
    /// root or the `CURATED_VAULT_ROOT` root).
    InsideVault,
    /// Step 5 cannot run: the config file exists but its vault root cannot
    /// be read, so the guard cannot verify the path is outside the vault.
    VaultUnreadable,
    /// A path the guard must resolve does not canonicalize (it vanished
    /// mid-guard, or a symlink loops). Step 3: the nearest existing
    /// ancestor. Step 5: the config vault root (Rev 6), or the
    /// `CURATED_VAULT_ROOT` value, which also refuses when it is not
    /// absolute (Rev 7; see `EnvVaultRefusal`).
    Uncanonical,
}

impl GuardRule {
    fn name(self) -> &'static str {
        match self {
            Self::DotDotTail => "no-dotdot-tail",
            Self::GitTree => "outside-git-tree",
            Self::InsideVault => "outside-vault",
            Self::VaultUnreadable => "outside-vault",
            Self::Uncanonical => "canonical-ancestor",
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
            GuardRule::Uncanonical => write!(
                f,
                "--out refused (rule {rule}): {anc} cannot be resolved to a canonical path (it \
                 vanished, or a symlink loops), so the guard cannot verify the target. Retry \
                 with a stable directory."
            ),
            GuardRule::VaultUnreadable => write!(
                f,
                "--out refused (rule {rule}): vault root unreadable; cannot verify the pack is \
                 outside it. The config file {anc} exists but its vault path cannot be read. \
                 Open the app once to repair the config, then retry."
            ),
        }
    }
}

impl std::error::Error for GuardRefusal {}

/// Single-root test wrapper around [`check_out_dir_roots`]: one configured
/// vault root with the default canonicalize (tests exercise refusal shapes
/// against a single root). The guard contract doc lives on
/// `check_out_dir_roots`.
///
/// `vault_root` is the configured vault path; the guard canonicalizes it.
/// `None` (no vault configured) leaves step 5 nothing to refuse (spec §6.2 step 5).
#[cfg(test)]
pub fn check_out_dir(
    dir: &Path,
    cwd: &Path,
    vault_root: Option<&Path>,
) -> Result<PathBuf, GuardRefusal> {
    check_out_dir_with(dir, cwd, vault_root, |p| p.canonicalize())
}

/// The `--out` path guard (spec §6.2). Pure: reads the filesystem, writes
/// nothing, and runs before the database opens. Returns the absolute target
/// directory (canonical existing ancestor + the not-yet-existing tail),
/// refusing containment in any configured vault root.
///
/// Checks every step-5 vault root (spec §6.2 step 5, Rev 7): the config
/// root and the `CURATED_VAULT_ROOT` root. Containment in any root refuses;
/// an empty slice leaves step 5 nothing to refuse.
pub fn check_out_dir_roots(
    dir: &Path,
    cwd: &Path,
    vault_roots: &[&Path],
) -> Result<PathBuf, GuardRefusal> {
    check_out_dir_roots_with(dir, cwd, vault_roots, |p| p.canonicalize())
}

/// `check_out_dir` with an injectable canonicalize (tests simulate an
/// ancestor that vanishes mid-guard, fix R19). Test-only: production goes
/// through `check_out_dir_roots`.
#[cfg(test)]
fn check_out_dir_with(
    dir: &Path,
    cwd: &Path,
    vault_root: Option<&Path>,
    canonicalize: impl Fn(&Path) -> std::io::Result<PathBuf>,
) -> Result<PathBuf, GuardRefusal> {
    check_out_dir_roots_with(dir, cwd, vault_root.as_slice(), canonicalize)
}

fn check_out_dir_roots_with(
    dir: &Path,
    cwd: &Path,
    vault_roots: &[&Path],
    canonicalize: impl Fn(&Path) -> std::io::Result<PathBuf>,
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
    // Fix R19: step 3 needs the canonical ancestor; never fall back to the
    // raw path (fail closed).
    let canon = canonicalize(existing).map_err(|_| GuardRefusal {
        rule: GuardRule::Uncanonical,
        ancestor: existing.to_path_buf(),
    })?;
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

    // 5. Refuse inside any canonical vault root (Rev 7: config and env).
    let target = canon.join(tail);
    for &vault in vault_roots {
        // Fix R24: the vault side fails closed like the target side: a
        // raw (uncanonical) vault path can defeat the prefix match.
        let vault = canonicalize(vault).map_err(|_| GuardRefusal {
            rule: GuardRule::Uncanonical,
            ancestor: vault.to_path_buf(),
        })?;
        if target.starts_with(&vault) {
            return Err(GuardRefusal {
                rule: GuardRule::InsideVault,
                ancestor: vault,
            });
        }
    }
    Ok(target)
}

/// `reviewed_by` stamp of the desktop desk (human surface, owner OQ-5).
///
/// Hard-coded: the source constant lives in the private `mod proposals_api`
/// (`src-tauri/src/proposals_api.rs:21`, `src-tauri/src/lib.rs:33`), so it
/// cannot be imported. Keep the two in step on any rename.
pub const DESKTOP_REVIEWER: &str = "desktop-ui";

/// `--id` / `--since` / `--include-agent-reviews` (spec §4.1).
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub ids: Vec<String>,
    pub since: Option<NaiveDate>,
    pub include_agent_reviews: bool,
}

/// One in-scope `curated_proposals` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalRow {
    pub id: String,
    pub status: String,
    pub created_at: i64,
    pub resolved_at: Option<i64>,
    pub reviewed_by: Option<String>,
    /// `None` when absent or empty (spec §4.3).
    pub reject_reason: Option<String>,
    pub entity_id: Option<String>,
}

/// A scope outcome that ends the run: exit code + message (spec §4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeExit {
    pub code: i32,
    pub message: String,
}

/// Columns of `ProposalRow`, in order.
const ROW_COLUMNS: &str =
    "id, status, created_at, resolved_at, reviewed_by, reject_reason, entity_id";

fn read_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ProposalRow> {
    let reason: Option<String> = r.get(5)?;
    Ok(ProposalRow {
        id: r.get(0)?,
        status: r.get(1)?,
        created_at: r.get(2)?,
        resolved_at: r.get(3)?,
        reviewed_by: r.get(4)?,
        reject_reason: reason.filter(|s| !s.is_empty()),
        entity_id: r.get(6)?,
    })
}

fn db_exit(e: impl fmt::Display) -> ScopeExit {
    ScopeExit {
        code: 1,
        message: format!("harvest: reading curated_proposals failed: {e}"),
    }
}

/// `resolved_at` lower bound for `--since`: 00:00:00 UTC of the date.
fn since_epoch(date: NaiveDate) -> i64 {
    date.and_hms_opt(0, 0, 0)
        .expect("midnight is a valid time")
        .and_utc()
        .timestamp()
}

/// Select the proposals in scope (spec §4.1).
///
/// Default: `status IN ('rejected','partial') AND reviewed_by = 'desktop-ui'`.
/// With `include_agent_reviews`: `reviewed_by IS NOT NULL`. Order:
/// `resolved_at ASC, id ASC`. `--id` values are all checked before any
/// output; the first failing id in argument order sets the exit (spec §4.1).
pub fn select_scope(conn: &Connection, filter: &Filter) -> Result<Vec<ProposalRow>, ScopeExit> {
    let mut rows = Vec::new();
    if !filter.ids.is_empty() {
        let mut seen = std::collections::HashSet::new();
        for id in &filter.ids {
            if !seen.insert(id.as_str()) {
                continue;
            }
            let row = conn
                .query_row(
                    &format!("SELECT {ROW_COLUMNS} FROM curated_proposals WHERE id = ?1"),
                    [id],
                    read_row,
                )
                .optional()
                .map_err(db_exit)?;
            let Some(row) = row else {
                return Err(ScopeExit {
                    code: crate::write::EXIT_NO_RESULTS,
                    message: format!("harvest: no proposal with id {id}"),
                });
            };
            if row.status != "rejected" && row.status != "partial" {
                return Err(ScopeExit {
                    code: 1,
                    message: format!(
                        "harvest: proposal {id} has status {}; only rejected or partial proposals are harvested",
                        row.status
                    ),
                });
            }
            match row.reviewed_by.as_deref() {
                None => {
                    // Spec §4.1 pins "auto-approved, no reviewer": every NULL
                    // reviewer comes from an auto-approve path (§1.2). Run 4
                    // R9: the wording also names the status.
                    let what = if row.status == "rejected" {
                        "was rejected with no reviewer recorded \
                         (auto-approved, no reviewer; status rejected)"
                    } else {
                        "was auto-approved, no reviewer (status partial)"
                    };
                    return Err(ScopeExit {
                        code: 1,
                        message: format!("harvest: proposal {id} {what}; it is never harvested"),
                    });
                }
                Some(DESKTOP_REVIEWER) => {}
                Some(_) if filter.include_agent_reviews => {}
                Some(_) => {
                    return Err(ScopeExit {
                        code: 1,
                        message: format!(
                            "harvest: proposal {id} was reviewed outside the desktop desk (agent tier); \
                             pass --include-agent-reviews to inspect it (never promote it)"
                        ),
                    })
                }
            }
            rows.push(row);
        }
        rows.sort_by(|a, b| (a.resolved_at, &a.id).cmp(&(b.resolved_at, &b.id)));
        return Ok(rows);
    }

    let reviewer = if filter.include_agent_reviews {
        "reviewed_by IS NOT NULL"
    } else {
        "reviewed_by = ?1"
    };
    let since = filter.since.map(since_epoch);
    let since_sql = match (since, filter.include_agent_reviews) {
        (None, _) => "",
        (Some(_), false) => " AND resolved_at >= ?2",
        (Some(_), true) => " AND resolved_at >= ?1",
    };
    let sql = format!(
        "SELECT {ROW_COLUMNS} FROM curated_proposals
         WHERE status IN ('rejected','partial') AND {reviewer}{since_sql}
         ORDER BY resolved_at ASC, id ASC"
    );
    let mut params: Vec<rusqlite::types::Value> = Vec::new();
    if !filter.include_agent_reviews {
        params.push(DESKTOP_REVIEWER.to_string().into());
    }
    if let Some(s) = since {
        params.push(s.into());
    }
    let mut stmt = conn.prepare(&sql).map_err(db_exit)?;
    let found = stmt
        .query_map(rusqlite::params_from_iter(params), read_row)
        .map_err(db_exit)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(db_exit)?;
    rows.extend(found);
    if rows.is_empty() {
        return Err(ScopeExit {
            code: crate::write::EXIT_NO_RESULTS,
            message: "harvest: no proposal in scope matches the filters".to_string(),
        });
    }
    Ok(rows)
}

/// One source document of a proposal (spec §4.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HarvestedSource {
    /// `trigger` | `evidence`.
    pub role: String,
    /// `None` when deleted.
    pub doc_id: Option<i64>,
    /// Local pack only; never promoted.
    pub doc_path: String,
    /// `documents.hash`, or `curated_proposal_deleted_sources.doc_hash`.
    pub doc_hash: String,
    pub deleted: bool,
    pub deleted_at: Option<i64>,
    /// Empty when deleted.
    pub chunks: Vec<HarvestedChunk>,
}

/// One chunk of a live source, in `position` order (spec §4.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HarvestedChunk {
    pub position: i64,
    pub content_hash: String,
    pub text: String,
}

/// Build a proposal's sources (spec §4.3 "Source order"): live trigger
/// sources, then live evidence sources, each by `doc_id` ascending; deleted
/// sources last, by `deleted_at` ascending (then `doc_path`, for a stable
/// order inside one second). Deleted sources carry no chunks.
pub fn build_sources(conn: &Connection, proposal_id: &str) -> Result<Vec<HarvestedSource>> {
    let mut live = conn.prepare(
        "SELECT s.role, d.id, d.path, d.hash
           FROM curated_proposal_sources s
           JOIN documents d ON d.id = s.doc_id
          WHERE s.proposal_id = ?1
          ORDER BY (s.role = 'trigger') DESC, d.id ASC",
    )?;
    let mut chunk_stmt = conn.prepare(
        "SELECT position, content_hash, chunk_text FROM chunks
          WHERE doc_id = ?1 ORDER BY position ASC",
    )?;
    let mut sources = Vec::new();
    let rows = live
        .query_map([proposal_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (role, doc_id, doc_path, doc_hash) in rows {
        let chunks = chunk_stmt
            .query_map([doc_id], |r| {
                Ok(HarvestedChunk {
                    position: r.get(0)?,
                    content_hash: r.get(1)?,
                    text: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        sources.push(HarvestedSource {
            role,
            doc_id: Some(doc_id),
            doc_path,
            doc_hash,
            deleted: false,
            deleted_at: None,
            chunks,
        });
    }
    let mut deleted = conn.prepare(
        "SELECT role, doc_path, doc_hash, deleted_at
           FROM curated_proposal_deleted_sources
          WHERE proposal_id = ?1
          ORDER BY deleted_at ASC, doc_path ASC",
    )?;
    let gone = deleted
        .query_map([proposal_id], |r| {
            Ok(HarvestedSource {
                role: r.get(0)?,
                doc_id: None,
                doc_path: r.get(1)?,
                doc_hash: r.get(2)?,
                deleted: true,
                deleted_at: Some(r.get(3)?),
                chunks: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    sources.extend(gone);
    Ok(sources)
}

/// One hash per source, in pack source order (directive 3).
pub fn doc_hashes(sources: &[HarvestedSource]) -> Vec<String> {
    sources.iter().map(|s| s.doc_hash.clone()).collect()
}

/// Where one evidence entry points (spec §4.3 "evidence_resolution").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EvidenceResolution {
    /// Copied from the entry; may be `""`.
    pub content_hash: String,
    /// Index into `Pack.sources`; `None` = unresolved.
    pub source_index: Option<usize>,
    /// Role of that source.
    pub role: Option<String>,
    /// Position of the matched chunk.
    pub chunk_position: Option<i64>,
}

/// One proposal item (spec §4.3). `payload`, `edited_payload` and
/// `evidence` are copied verbatim.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HarvestedItem {
    pub id: String,
    pub item_type: String,
    /// `accepted` | `rejected` | `pending`.
    pub status: String,
    pub payload: serde_json::Value,
    pub edited_payload: Option<serde_json::Value>,
    /// The stored evidence array, verbatim.
    pub evidence: serde_json::Value,
    /// `system_duplicate` | `system_unanchored` |
    /// `system_unanchored_unverifiable` | `None`.
    pub system_flag: Option<String>,
    /// `leave_out` | `keep` | `None`.
    pub label_class: Option<String>,
    /// One per evidence entry, same order.
    pub evidence_resolution: Vec<EvidenceResolution>,
    pub evidence_current: Option<bool>,
}

/// An item column is not valid JSON (spec §7): the run exits 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidItemJson {
    pub item_id: String,
    pub column: &'static str,
}

impl fmt::Display for InvalidItemJson {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "harvest: item {} has a {} that is not valid JSON",
            self.item_id, self.column
        )
    }
}

impl std::error::Error for InvalidItemJson {}

/// The stored `content_hash` of each evidence entry, `""` when absent.
fn evidence_hashes(evidence: &serde_json::Value) -> Vec<String> {
    evidence
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .map(|e| {
                    e.get("content_hash")
                        .and_then(|h| h.as_str())
                        .unwrap_or("")
                        .to_string()
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Resolve one evidence hash against the live sources' chunks, in pack
/// source order; the first match wins. An empty hash never matches, on
/// either side (r2-m5). Never resolves by `chunk_id`: a rowid can be reused
/// after a re-chunk (spec §4.3).
fn resolve_evidence(hash: &str, sources: &[HarvestedSource]) -> EvidenceResolution {
    let mut res = EvidenceResolution {
        content_hash: hash.to_string(),
        source_index: None,
        role: None,
        chunk_position: None,
    };
    if hash.is_empty() {
        return res;
    }
    for (index, source) in sources.iter().enumerate() {
        if source.deleted {
            continue;
        }
        if let Some(chunk) = source
            .chunks
            .iter()
            .find(|c| !c.content_hash.is_empty() && c.content_hash == hash)
        {
            res.source_index = Some(index);
            res.role = Some(source.role.clone());
            res.chunk_position = Some(chunk.position);
            return res;
        }
    }
    res
}

/// `true` when every non-empty hash resolved, `false` when one did not,
/// `None` when no entry has a non-empty hash (spec §4.3).
fn evidence_current(resolution: &[EvidenceResolution]) -> Option<bool> {
    let mut hashed = resolution.iter().filter(|r| !r.content_hash.is_empty());
    let first = hashed.next()?;
    Some(first.source_index.is_some() && hashed.all(|r| r.source_index.is_some()))
}

fn parse_item_json(item_id: &str, column: &'static str, raw: &str) -> Result<serde_json::Value> {
    serde_json::from_str(raw).map_err(|_| {
        anyhow::Error::new(InvalidItemJson {
            item_id: item_id.to_string(),
            column,
        })
    })
}

/// Build a proposal's items in stored order, with evidence resolution
/// against `sources` (spec §4.3). Flags and label classes are set later.
pub fn build_items(
    conn: &Connection,
    proposal_id: &str,
    sources: &[HarvestedSource],
) -> Result<Vec<HarvestedItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, item_type, status, payload, edited_payload, evidence
           FROM curated_proposal_items
          WHERE proposal_id = ?1
          ORDER BY rowid ASC",
    )?;
    let rows = stmt
        .query_map([proposal_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut items = Vec::with_capacity(rows.len());
    for (id, item_type, status, payload, edited, evidence) in rows {
        let payload = parse_item_json(&id, "payload", &payload)?;
        let edited_payload = edited
            .map(|e| parse_item_json(&id, "edited_payload", &e))
            .transpose()?;
        let evidence = parse_item_json(&id, "evidence", &evidence)?;
        let evidence_resolution: Vec<EvidenceResolution> = evidence_hashes(&evidence)
            .iter()
            .map(|h| resolve_evidence(h, sources))
            .collect();
        let current = evidence_current(&evidence_resolution);
        items.push(HarvestedItem {
            id,
            item_type,
            status,
            payload,
            edited_payload,
            evidence,
            system_flag: None,
            label_class: None,
            evidence_resolution,
            evidence_current: current,
        });
    }
    Ok(items)
}

pub const FLAG_DUPLICATE: &str = "system_duplicate";
pub const FLAG_UNANCHORED: &str = "system_unanchored";
pub const FLAG_UNVERIFIABLE: &str = "system_unanchored_unverifiable";

/// Trim and collapse whitespace. Re-implements the private
/// `normalize_fact_body` at `src-tauri/src/db/commit.rs:2167-2169`; keep the
/// two in step on any change there.
pub fn normalize_fact_body(body: &str) -> String {
    body.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `edited_payload.body` when present, else `payload.body` (r3-MINOR-5).
fn effective_body(item: &HarvestedItem) -> Option<&str> {
    item.edited_payload
        .as_ref()
        .and_then(|e| e.get("body"))
        .and_then(|b| b.as_str())
        .or_else(|| item.payload.get("body").and_then(|b| b.as_str()))
}

/// Every `llm_wiki_entries` body in the brain, live or deleted, normalized.
/// Deliberately wider than the commit's cluster-scoped live check (spec
/// §4.3): a wider match only drops a candidate label.
pub fn wiki_bodies(conn: &Connection) -> Result<std::collections::HashSet<String>> {
    let mut stmt = conn.prepare("SELECT body FROM llm_wiki_entries")?;
    let bodies = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .map(|b| b.map(|b| normalize_fact_body(&b)))
        .collect::<rusqlite::Result<_>>()?;
    Ok(bodies)
}

fn is_fact_item(item: &HarvestedItem) -> bool {
    item.item_type == "fact_add" || item.item_type == "fact_update"
}

/// Set `system_flag` and `label_class` (spec §4.3). Flags apply only to a
/// `rejected` `fact_add`, in order: `system_duplicate`, then the unanchored
/// pair. The unanchored check mirrors the hash path of the commit's
/// `evidence_has_live_chunk` against every chunk in the brain.
///
/// Known over-count (spec §4.3; corpus README): at commit, an empty stored hash is
/// backfilled from the chunk row by `chunk_id` before the anchor check
/// (`commit.rs` `evidence_json_with_hashes`). Such an entry was anchored at
/// commit, but the harvest flags it `system_unanchored_unverifiable`. That
/// inflates `flagged_unanchored`; rows like this are rare. The spec rule is
/// implemented as written.
pub fn classify_items(
    conn: &Connection,
    items: &mut [HarvestedItem],
    wiki_bodies: &std::collections::HashSet<String>,
) -> Result<()> {
    let mut chunk_stmt =
        conn.prepare("SELECT EXISTS(SELECT 1 FROM chunks WHERE content_hash = ?1)")?;
    for item in items.iter_mut() {
        item.system_flag = None;
        if item.status == "rejected" && item.item_type == "fact_add" {
            let duplicate =
                effective_body(item).is_some_and(|b| wiki_bodies.contains(&normalize_fact_body(b)));
            if duplicate {
                item.system_flag = Some(FLAG_DUPLICATE.to_string());
            } else {
                let hashes: Vec<String> = evidence_hashes(&item.evidence)
                    .into_iter()
                    .filter(|h| !h.is_empty())
                    .collect();
                if hashes.is_empty() {
                    item.system_flag = Some(FLAG_UNVERIFIABLE.to_string());
                } else {
                    let mut anchored = false;
                    for h in &hashes {
                        if chunk_stmt.query_row([h], |r| r.get::<_, bool>(0))? {
                            anchored = true;
                            break;
                        }
                    }
                    if !anchored {
                        item.system_flag = Some(FLAG_UNANCHORED.to_string());
                    }
                }
            }
        }
        item.label_class = if item.system_flag.is_some() || !is_fact_item(item) {
            None
        } else {
            match item.status.as_str() {
                "rejected" => Some("leave_out".to_string()),
                "accepted" => Some("keep".to_string()),
                _ => None,
            }
        };
    }
    Ok(())
}

/// One recorded skip on the paired resolution event (#424, spec §3.2): the
/// item id and its reason class (`"unanchored"` | `"duplicate"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedItemRef {
    pub id: String,
    pub reason: String,
}

/// One recorded-skip-to-item pairing (spec §3.2 item 4, RED test b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PairedSkip {
    /// The recorded skip's item id.
    pub item_id: String,
    /// The recorded reason class (`"unanchored"` | `"duplicate"`).
    pub reason: String,
    /// The flagged item's system flag the pairing matched — `Some` only when
    /// the item carrying the recorded id is flagged consistently with the
    /// recorded reason; `None` when it is absent or inconsistent.
    pub matched_flag: Option<String>,
}

/// The commit's resolution-event reconciliation (spec §4.3, r3-MAJOR-1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reconciliation {
    /// `paired` | `none_by_design` | `missing` | `ambiguous`.
    pub event: String,
    /// Parsed from the paired event; `None` otherwise (or when the phrase
    /// repeats or cannot be read).
    pub event_duplicates: Option<u32>,
    pub event_unanchored: Option<u32>,
    /// #424: the paired event's `skipped_item_ids` column — the recorded
    /// skip identity, `[{"id","reason"}]` objects. Empty when the column is
    /// NULL (pre-V36 rows, or post-V36 events that wrote no skips) or
    /// carries no skip objects.
    pub event_skipped_ids: Vec<SkippedItemRef>,
    /// #424: the paired event's `skipped_item_ids` was non-NULL. NULL means
    /// NO identity was recorded — either a legacy pre-V36 row or a post-V36
    /// event that wrote no skips (`write_resolution_event` stores NULL when
    /// the skip list is empty) — and such a row is inspection-only only via
    /// non-zero summary counts ([`Reconciliation::has_recorded_skip`]). NULL
    /// must never read as "skips recorded".
    pub event_skips_recorded: bool,
    /// Items with `system_duplicate`.
    pub flagged_duplicates: u32,
    /// Items with `system_unanchored` or `system_unanchored_unverifiable`.
    pub flagged_unanchored: u32,
    pub reconciled: bool,
}

impl Reconciliation {
    /// #424 (spec §3.2): the pack's paired event records a skip — with
    /// identity (post-V36 rows) or via non-zero legacy summary counts on a
    /// pre-migration NULL row. Such packs are inspection-only.
    pub fn has_recorded_skip(&self) -> bool {
        self.event_skips_recorded
            || self.event_duplicates.is_some_and(|c| c > 0)
            || self.event_unanchored.is_some_and(|c| c > 0)
    }

    /// #424 (spec §3.2 item 4, RED test b): pair each recorded skip to the
    /// flagged item it names. Identity is the pairing key: a recorded skip
    /// pairs to the `HarvestedItem` carrying the same id; `matched_flag` is
    /// `Some` only when that item's system flag is consistent with the
    /// recorded reason class. A recorded id with no consistently flagged
    /// item stays `matched_flag: None` — an inspection signal for the human
    /// reviewing the pack, never a silent drop.
    ///
    /// TEST-ONLY (Opus code-r2 m6): no production caller yet — the pairing
    /// is NOT serialized into the pack JSON (a pack consumer sees the raw
    /// `event_skipped_ids`); serializing the `PairedSkip`s into packs is
    /// deferred and recorded in the spec Errata (2026-12-11 Opus code-r2
    /// entry). Do not assume pack consumers can see the pairing.
    pub fn pair_flagged_items(&self, items: &[HarvestedItem]) -> Vec<PairedSkip> {
        self.event_skipped_ids
            .iter()
            .map(|skip| {
                let matched_flag = items
                    .iter()
                    .find(|item| item.id == skip.id)
                    .and_then(|item| item.system_flag.as_deref())
                    .filter(|flag| match skip.reason.as_str() {
                        "duplicate" => *flag == FLAG_DUPLICATE,
                        // The unanchored class spans both unanchored and
                        // unverifiable flags, mirroring `reconcile`'s
                        // `flagged_unanchored` count.
                        "unanchored" => *flag == FLAG_UNANCHORED || *flag == FLAG_UNVERIFIABLE,
                        _ => false,
                    })
                    .map(|flag| flag.to_string());
                PairedSkip {
                    item_id: skip.id.clone(),
                    reason: skip.reason.clone(),
                    matched_flag,
                }
            })
            .collect()
    }
}

/// Count phrases of the resolution summary. Pinned to the text written by
/// `write_resolution_event` (`src-tauri/src/db/commit.rs:2807-2818`); keep
/// in step on any change there.
const PHRASE_DUPLICATES: &str = "duplicate fact(s) skipped";
const PHRASE_UNANCHORED: &str = "unanchored fact(s) skipped";

/// Read "N <phrase>" from a summary. An absent phrase is `Some(0)`. A phrase
/// that occurs more than once, or without a count before it, is `None`.
fn parse_count(summary: &str, phrase: &str) -> Option<u32> {
    let hits: Vec<usize> = summary.match_indices(phrase).map(|(i, _)| i).collect();
    match hits.as_slice() {
        [] => Some(0),
        [at] => {
            let head = summary[..*at].strip_suffix(' ')?;
            // Fix R7: step past the last non-digit by its UTF-8 width, so
            // a multibyte char before the count never splits a sequence.
            let start = head
                .char_indices()
                .rev()
                .find(|(_, c)| !c.is_ascii_digit())
                .map_or(0, |(i, c)| i + c.len_utf8());
            head[start..].parse().ok()
        }
        _ => None,
    }
}

/// Hop cap for the redirect walk. Merge-time path compression keeps healthy
/// chains one hop deep; the cap only bounds a hand-crafted chain.
const REDIRECT_MAX_HOPS: usize = 64;

/// Every id on the `entity_redirects` chain of `entity_id`, starting with
/// the id itself (fix R6). Mirrors
/// `tauri_app_lib::db::merge_duplicates::resolve_redirect_chain`
/// (`pub(crate)` use only through `entities::resolve_entity_id`, so it is
/// re-implemented here, read-only): follow `merged_into` from the id; no
/// row means the id is its own final id (`ChainResolution::None`). Where the
/// lib errors on a cycle, the walk stops at the first repeated id and keeps
/// the ids seen (a resolved proposal's event was written under a non-cycle
/// id; a cycle added later can only make pairing miss, the safe direction).
/// The commit writes the event under the survivor at resolution time, and a
/// later merge can extend the chain, so pairing must try every id on it.
/// A brain without the table has no redirects.
fn redirect_chain_ids(conn: &Connection, entity_id: &str) -> Result<Vec<String>> {
    let mut ids = vec![entity_id.to_string()];
    let has_table: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'entity_redirects')",
        [],
        |r| r.get(0),
    )?;
    if !has_table {
        return Ok(ids);
    }
    let mut stmt = conn.prepare("SELECT merged_into FROM entity_redirects WHERE entity_id = ?1")?;
    while ids.len() <= REDIRECT_MAX_HOPS {
        let cur = ids.last().expect("never empty").clone();
        let next: Option<String> = stmt.query_row([&cur], |r| r.get(0)).optional()?;
        match next {
            Some(n) if !ids.contains(&n) => ids.push(n),
            _ => break,
        }
    }
    Ok(ids)
}

/// #424: parse the paired event's `skipped_item_ids` JSON array
/// (`[{"id","reason"}]` objects). Malformed rows parse as empty — the pack
/// still goes inspection-only through `event_skips_recorded`.
fn parse_skipped_item_ids(raw: &Option<String>) -> Vec<SkippedItemRef> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<SkippedItemRef>>(raw)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| !s.id.is_empty())
        .collect()
}

/// Pair a proposal with its resolution event and compare counts (spec
/// §4.3). `items` must already carry their system flags.
pub fn reconcile(
    conn: &Connection,
    row: &ProposalRow,
    items: &[HarvestedItem],
) -> Result<Reconciliation> {
    let count = |flags: &[&str]| {
        items
            .iter()
            .filter(|i| i.system_flag.as_deref().is_some_and(|f| flags.contains(&f)))
            .count() as u32
    };
    let mut rec = Reconciliation {
        event: "none_by_design".to_string(),
        event_duplicates: None,
        event_unanchored: None,
        event_skipped_ids: Vec::new(),
        event_skips_recorded: false,
        flagged_duplicates: count(&[FLAG_DUPLICATE]),
        flagged_unanchored: count(&[FLAG_UNANCHORED, FLAG_UNVERIFIABLE]),
        reconciled: true,
    };
    let Some(entity_id) = row.entity_id.as_deref() else {
        // No entity at the end of the resolution: the commit wrote no
        // event. Counts as reconciled (residual risk, spec §11).
        return Ok(rec);
    };
    let summaries: Vec<(String, Option<String>)> = match row.resolved_at {
        None => Vec::new(),
        Some(secs) => {
            // `resolved_at` (s) and the event's `created_at` (ms) come from
            // one `now_timestamps()` call. The type filter excludes
            // `approved_at_agent_tier`, which shares the timestamp.
            // Fix R6: the commit writes the event under the redirect
            // survivor, while the stored `entity_id` keeps the old id; pair
            // on every id of the chain.
            let ids = redirect_chain_ids(conn, entity_id)?;
            let placeholders = (1..=ids.len())
                .map(|i| format!("?{i}"))
                .collect::<Vec<_>>()
                .join(",");
            let at = ids.len() + 1;
            let mut stmt = conn.prepare(&format!(
                "SELECT summary, skipped_item_ids FROM llm_wiki_events
                  WHERE entity_id IN ({placeholders})
                    AND event_type IN ('approved','rejected')
                    AND created_at BETWEEN ?{at} * 1000 AND ?{at} * 1000 + 999"
            ))?;
            let mut params: Vec<rusqlite::types::Value> =
                ids.into_iter().map(rusqlite::types::Value::from).collect();
            params.push(rusqlite::types::Value::from(secs));
            let found = stmt
                .query_map(rusqlite::params_from_iter(params), |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            found
        }
    };
    match summaries.as_slice() {
        [] => {
            rec.event = "missing".to_string();
            rec.reconciled = false;
        }
        [(summary, skipped_raw)] => {
            rec.event = "paired".to_string();
            rec.event_duplicates = parse_count(summary, PHRASE_DUPLICATES);
            rec.event_unanchored = parse_count(summary, PHRASE_UNANCHORED);
            // #424: the paired event's skip identity. `skipped_item_ids`
            // non-NULL means recorded. NULL means NO identity was recorded —
            // a legacy pre-V36 row OR a post-V36 event with no skips — and
            // is inspection-only only via non-zero summary counts.
            rec.event_skips_recorded = skipped_raw.is_some();
            rec.event_skipped_ids = parse_skipped_item_ids(skipped_raw);
            rec.reconciled = match (rec.event_duplicates, rec.event_unanchored) {
                (Some(dup), Some(un)) => {
                    rec.flagged_duplicates >= dup && rec.flagged_unanchored >= un
                }
                _ => false,
            };
        }
        _ => {
            rec.event = "ambiguous".to_string();
            rec.reconciled = false;
        }
    }
    Ok(rec)
}

/// In an unreconciled pack, every rejected `fact_add` and `fact_update`
/// item loses its label class (spec §4.3 "Effect").
pub fn apply_reconciliation(items: &mut [HarvestedItem], rec: &Reconciliation) {
    if rec.reconciled {
        return;
    }
    for item in items.iter_mut() {
        if item.status == "rejected" && is_fact_item(item) {
            item.label_class = None;
        }
    }
}

/// The raw export of one proposal (spec §4.3). Holds private text: a pack
/// must never enter git (spec §6).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pack {
    /// Always `PACK_VERSION`.
    pub pack_version: u32,
    pub proposal_id: String,
    /// `rejected` | `partial`.
    pub status: String,
    pub created_at: i64,
    pub resolved_at: Option<i64>,
    /// Local pack only; never promoted.
    pub reviewed_by: Option<String>,
    /// `None` when absent or empty.
    pub reject_reason: Option<String>,
    /// Directive 3: 1:N, never flat.
    pub sources: Vec<HarvestedSource>,
    /// One per source, same order.
    pub doc_hashes: Vec<String>,
    pub items: Vec<HarvestedItem>,
    pub reconciliation: Reconciliation,
    pub promotable: bool,
    /// `agent_tier_review` (fix R16) | `unreconciled_commit_rejects` |
    /// `no_live_trigger` | `no_fact_items` | `no_trigger_evidence`.
    pub not_promotable_reason: Option<String>,
}

/// `not_promotable_reason` for a pack from an agent-tier review (run 4
/// R16; spec §4.1 "must not be promoted"). Checked before the four §4.3
/// conditions.
pub const AGENT_TIER_REVIEW: &str = "agent_tier_review";

pub const PACK_VERSION: u32 = 1;

/// `not_promotable_reason` value for the #424 recorded-skip rule (spec
/// §3.2): a pack whose paired event records a skip is inspection-only.
pub const RECORDED_SKIP_INSPECTION_ONLY: &str = "recorded_skip_inspection_only";

/// The first failed promotion condition, in spec order (§4.3). The #424
/// recorded-skip rule leads (deliberate, spec §3.2): a pack whose paired
/// event records a skip is inspection-only regardless of reconciliation.
/// Trade-off recorded deliberately (Opus code-r2 m5): such a pack reports
/// `recorded_skip_inspection_only` even when it ALSO fails reconciliation,
/// so `unreconciled_commit_rejects` never fires for it and reason tallies
/// under-count that class — the recorded skip is the more specific signal,
/// and the raw reconciliation state stays visible on the pack's
/// `reconciled` field.
fn not_promotable_reason(
    rec: &Reconciliation,
    sources: &[HarvestedSource],
    items: &[HarvestedItem],
) -> Option<&'static str> {
    if rec.has_recorded_skip() {
        return Some(RECORDED_SKIP_INSPECTION_ONLY);
    }
    if !rec.reconciled {
        return Some("unreconciled_commit_rejects");
    }
    if !sources.iter().any(|s| s.role == "trigger" && !s.deleted) {
        return Some("no_live_trigger");
    }
    let mut labelled = items.iter().filter(|i| i.label_class.is_some()).peekable();
    if labelled.peek().is_none() {
        return Some("no_fact_items");
    }
    // Resolution only ever points into a live source, so a `trigger` role
    // here is a live trigger.
    let trigger_evidence = labelled.any(|i| {
        i.evidence_resolution
            .iter()
            .any(|r| r.role.as_deref() == Some("trigger"))
    });
    if !trigger_evidence {
        return Some("no_trigger_evidence");
    }
    None
}

/// Assemble one pack: sources, items, flags, reconciliation, promotable.
/// Loads the wiki bodies itself; `run` loads them once per run and calls
/// `build_pack_with` (fix R5).
pub fn build_pack(conn: &Connection, row: &ProposalRow) -> Result<Pack> {
    build_pack_with(conn, row, &wiki_bodies(conn)?)
}

/// `build_pack` with the `llm_wiki_entries` bodies (`wiki_bodies`) loaded
/// once by the caller, so a run over N proposals reads them once.
pub fn build_pack_with(
    conn: &Connection,
    row: &ProposalRow,
    wiki: &std::collections::HashSet<String>,
) -> Result<Pack> {
    let sources = build_sources(conn, &row.id)?;
    let mut items = build_items(conn, &row.id, &sources)?;
    classify_items(conn, &mut items, wiki)?;
    let reconciliation = reconcile(conn, row, &items)?;
    apply_reconciliation(&mut items, &reconciliation);
    // Fix R16 (spec §4.1): a fixture built from an agent-tier review must
    // never be promoted. The scope never exports a NULL reviewer, so any
    // reviewer other than the desktop desk is agent tier. Checked first.
    let reason = if row.reviewed_by.as_deref() != Some(DESKTOP_REVIEWER) {
        Some(AGENT_TIER_REVIEW)
    } else {
        not_promotable_reason(&reconciliation, &sources, &items)
    };
    Ok(Pack {
        pack_version: PACK_VERSION,
        proposal_id: row.id.clone(),
        status: row.status.clone(),
        created_at: row.created_at,
        resolved_at: row.resolved_at,
        reviewed_by: row.reviewed_by.clone(),
        reject_reason: row.reject_reason.clone(),
        doc_hashes: doc_hashes(&sources),
        sources,
        items,
        reconciliation,
        promotable: reason.is_none(),
        not_promotable_reason: reason.map(str::to_string),
    })
}

/// The vault root for guard step 5, read from the config only (the
/// database stays closed). No config file, or no vault path in it: step 5
/// has nothing to refuse (spec §6.2 step 5). A config file that EXISTS but fails to
/// load fails closed (fix R1): the guard cannot verify the pack is
/// outside the vault.
fn guard_vault_root(config_path: &Path) -> Result<Option<PathBuf>, GuardRefusal> {
    match tauri_app_lib::vault::VaultConfig::new(config_path.to_path_buf()).get_vault_path() {
        Ok(vault) => Ok(vault.map(PathBuf::from)),
        // `load_lenient` returns `Ok` for a missing file, so any `Err` means
        // the config is unreadable, whether or not `exists()` says so (fix
        // R25(b)): fail closed.
        Err(_) => Err(GuardRefusal {
            rule: GuardRule::VaultUnreadable,
            ancestor: config_path.to_path_buf(),
        }),
    }
}

/// A refused `CURATED_VAULT_ROOT` value (spec §6.2 step 5, Rev 7). The
/// inner refusal keeps rule `Uncanonical` (`canonical-ancestor`) and the raw
/// value as the ancestor; the message names the variable.
#[derive(Debug, Clone, PartialEq, Eq)]
struct EnvVaultRefusal(GuardRefusal);

impl fmt::Display for EnvVaultRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rule = self.0.rule.name();
        let value = self.0.ancestor.display();
        write!(
            f,
            "--out refused (rule {rule}): CURATED_VAULT_ROOT={value} is not an absolute path \
             that resolves to a canonical directory, so the guard cannot verify the pack is \
             outside the watched vault. Set CURATED_VAULT_ROOT to an absolute, resolvable \
             path; unset it only when no `ct watch` process is using this value."
        )
    }
}

/// The `CURATED_VAULT_ROOT` vault root for guard step 5 (spec §6.2 step 5,
/// Rev 7). `ct watch` takes its vault root from this variable, so a pack
/// inside it would be ingested. Empty or unset: no env root. It is read up
/// front with the config, before steps 1-5. A relative value refuses (T3
/// MINOR-1): it would resolve against this process's cwd, not the cwd
/// `ct watch` resolved it against. A value that does not canonicalize
/// refuses. Returns the canonical root.
fn guard_env_vault_root() -> Result<Option<PathBuf>, EnvVaultRefusal> {
    let Some(raw) = std::env::var_os("CURATED_VAULT_ROOT").filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let root = PathBuf::from(raw);
    let refuse = |root: PathBuf| {
        EnvVaultRefusal(GuardRefusal {
            rule: GuardRule::Uncanonical,
            ancestor: root,
        })
    };
    if !root.is_absolute() {
        return Err(refuse(root));
    }
    match root.canonicalize() {
        Ok(canon) => Ok(Some(canon)),
        Err(_) => Err(refuse(root)),
    }
}

/// `--list` or `--out DIR` (spec §4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    List,
    Out(PathBuf),
}

/// Everything `ct proposals harvest` parsed.
#[derive(Debug, Clone)]
pub struct HarvestOpts {
    pub mode: Mode,
    pub filter: Filter,
}

fn yn(b: bool) -> &'static str {
    if b {
        "y"
    } else {
        "n"
    }
}

/// One `--list` line: the 13 tab-separated columns of spec §4.4. No path,
/// no text, no reason text and no `reviewed_by` value.
pub fn list_line(pack: &Pack) -> String {
    let resolved = pack
        .resolved_at
        .and_then(|s| chrono::DateTime::<chrono::Utc>::from_timestamp(s, 0))
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_else(|| "-".to_string());
    let kind = if pack.reviewed_by.as_deref() == Some(DESKTOP_REVIEWER) {
        "desktop"
    } else {
        "other"
    };
    let live = pack.sources.iter().filter(|s| !s.deleted).count();
    let deleted = pack.sources.len() - live;
    let class = |c: &str| {
        pack.items
            .iter()
            .filter(|i| i.label_class.as_deref() == Some(c))
            .count()
    };
    let flagged = pack
        .items
        .iter()
        .filter(|i| i.system_flag.is_some())
        .count();
    let unverifiable = pack
        .items
        .iter()
        .filter(|i| i.system_flag.as_deref() == Some(FLAG_UNVERIFIABLE))
        .count();
    [
        pack.proposal_id.clone(),
        pack.status.clone(),
        resolved,
        kind.to_string(),
        yn(pack.reject_reason.is_some()).to_string(),
        live.to_string(),
        deleted.to_string(),
        class("leave_out").to_string(),
        class("keep").to_string(),
        flagged.to_string(),
        unverifiable.to_string(),
        pack.reconciliation.event.clone(),
        yn(pack.promotable).to_string(),
    ]
    .join("\t")
}

/// `<proposal_id>.json`; refuses an id that is not a plain file name.
fn pack_file_name(id: &str) -> Result<String> {
    let name = format!("{id}.json");
    if Path::new(&name).file_name() != Some(std::ffi::OsStr::new(&name)) {
        anyhow::bail!("harvest: proposal id {id} is not a plain file name");
    }
    Ok(name)
}

#[cfg(unix)]
fn create_out_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

#[cfg(not(unix))]
fn create_out_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)
}

/// Write one pack through a sibling temp file, then hard-link it into place
/// (fix R14, fix R17): a crash mid-write never leaves a truncated pack
/// under the final name, and an existing final file is never replaced.
/// Only a stale temp under THIS run's own per-pid name is removed first
/// (possible via pid reuse after a crash), so creation always starts fresh
/// with mode 0600. A crashed run's temp carries a DIFFERENT pid: it is
/// never touched here and must be removed by hand (it is a hidden raw-pack
/// copy). The caller has already pre-checked that no final pack exists
/// (spec §4.4).
fn write_pack_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("pack path has no file name"))?;
    let tmp = path.with_file_name(temp_name(&name.to_string_lossy()));
    match std::fs::remove_file(&tmp) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let written = (|| {
        let mut f = opts.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        // Fix R17: publish with a hard link, which fails with
        // `AlreadyExists` instead of replacing, so a pack that appeared after
        // the pre-check (e.g. manual scrubbing) is never clobbered.
        std::fs::hard_link(&tmp, path).map_err(describe_publish_error)
    })();
    let _ = std::fs::remove_file(&tmp);
    written
}

/// The per-run temp name for a pack (run 7 CR6): the process id keeps two
/// concurrent `--out` runs into one directory from sharing (and removing)
/// each other's in-flight temp file. Publish stays hard link + refusal.
fn temp_name(pack_file: &str) -> String {
    format!(".{pack_file}.{}.partial", std::process::id())
}

/// Name the cause of a failed hard-link publish (fix R23). `AlreadyExists`
/// passes through for the existing-pack refusal; any other failure (a
/// filesystem without hard links, a cross-device link) keeps its kind, so it
/// still fails closed, but says plainly why.
fn describe_publish_error(e: std::io::Error) -> std::io::Error {
    if e.kind() == std::io::ErrorKind::AlreadyExists {
        return e;
    }
    std::io::Error::new(
        e.kind(),
        format!(
            "cannot publish the pack with a hard link ({e}); the --out filesystem must support \
             hard links (FAT/exFAT and some network mounts do not). Choose a directory on a \
             local POSIX filesystem, for example under /tmp"
        ),
    )
}

/// Publish every pack in order (fix R18). When pack k fails, the packs
/// THIS run published (1..k-1) are removed best-effort and named in the
/// error, so a rerun starts clean. Nothing that existed before the run is
/// touched: a pre-existing final pack makes `write_pack_file` refuse.
fn write_all_packs(jobs: &[(String, PathBuf, Vec<u8>)]) -> std::result::Result<(), String> {
    let mut written: Vec<(&str, &Path)> = Vec::new();
    for (name, path, bytes) in jobs {
        let Err(e) = write_pack_file(path, bytes) else {
            written.push((name, path));
            continue;
        };
        let cause = if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!("pack file {name} appeared in --out during the run; it was not overwritten")
        } else {
            format!("writing pack {name} failed: {e}")
        };
        let (mut removed, mut kept) = (Vec::new(), Vec::new());
        for (n, p) in written {
            match std::fs::remove_file(p) {
                Ok(()) => removed.push(n),
                Err(_) => kept.push(n),
            }
        }
        let mut msg = format!(
            "harvest: {cause}; removed the {} pack(s) this run wrote: [{}]",
            removed.len(),
            removed.join(", ")
        );
        if !kept.is_empty() {
            msg.push_str(&format!("; could not remove: [{}]", kept.join(", ")));
        }
        return Err(msg);
    }
    Ok(())
}

/// Run `ct proposals harvest` (spec §4, §7). Returns the exit code; refusals
/// and scope exits print to stderr. Order: path guard (`--out` only), open
/// the snapshot, schema gate, scope, build every pack, pre-check every
/// target file, then write the files or print the list.
pub fn run(
    opts: &HarvestOpts,
    db_path: &Path,
    config_path: &Path,
    cwd: &Path,
    out: &mut dyn std::io::Write,
) -> Result<i32> {
    // 1. The guard runs before the database opens. Vault read is config
    //    and `CURATED_VAULT_ROOT` only (Rev 7); no root means step 5 has
    //    nothing to refuse (spec §6.2 step 5), an existing but unreadable
    //    config fails closed (fix R1).
    let out_dir = match &opts.mode {
        Mode::List => None,
        Mode::Out(dir) => {
            let vault = match guard_vault_root(config_path) {
                Ok(vault) => vault,
                Err(refusal) => {
                    eprintln!("{refusal}");
                    return Ok(1);
                }
            };
            let env_vault = match guard_env_vault_root() {
                Ok(env_vault) => env_vault,
                Err(refusal) => {
                    eprintln!("{refusal}");
                    return Ok(1);
                }
            };
            let roots: Vec<&Path> = vault
                .iter()
                .chain(&env_vault)
                .map(PathBuf::as_path)
                .collect();
            match check_out_dir_roots(dir, cwd, &roots) {
                Ok(target) => Some(target),
                Err(refusal) => {
                    eprintln!("{refusal}");
                    return Ok(1);
                }
            }
        }
    };

    // 2-3. Read-only open and schema gate.
    let conn = open_snapshot(db_path)?;
    if let Err(missing) = schema_gate(&conn) {
        eprintln!("{missing}");
        return Ok(1);
    }

    // 4-5. Scope and packs inside one snapshot.
    let scoped = with_snapshot(&conn, |c| match select_scope(c, &opts.filter) {
        Err(exit) => Ok(Err(exit)),
        Ok(rows) => {
            // Fix R5: the wiki bodies load once per run, inside the snapshot.
            let wiki = wiki_bodies(c)?;
            rows.iter()
                .map(|row| build_pack_with(c, row, &wiki))
                .collect::<Result<Vec<_>>>()
                .map(Ok)
        }
    })?;
    let packs = match scoped {
        Ok(packs) => packs,
        Err(exit) => {
            eprintln!("{}", exit.message);
            return Ok(exit.code);
        }
    };

    let Some(dir) = out_dir else {
        for pack in &packs {
            writeln!(out, "{}", list_line(pack))?;
        }
        return Ok(0);
    };

    // 6. Pre-check every target before writing anything.
    let mut targets = Vec::with_capacity(packs.len());
    for pack in &packs {
        let name = pack_file_name(&pack.proposal_id)?;
        let path = dir.join(&name);
        if std::fs::symlink_metadata(&path).is_ok() {
            eprintln!("harvest: pack file {name} already exists in --out; nothing written");
            return Ok(1);
        }
        targets.push((name, path));
    }

    // 7. Write.
    if !dir.exists() {
        create_out_dir(&dir).with_context(|| format!("create --out {}", dir.display()))?;
    }
    // Fix R18: publish everything first, print only after success, so a
    // failed run leaves no stdout lines for packs it then removed.
    let mut jobs = Vec::with_capacity(packs.len());
    let mut lines = Vec::with_capacity(packs.len());
    for (pack, (name, path)) in packs.iter().zip(&targets) {
        jobs.push((name.clone(), path.clone(), serde_json::to_vec_pretty(pack)?));
        lines.push(format!(
            "{}\t{}\t{}",
            pack.proposal_id,
            name,
            yn(pack.promotable)
        ));
    }
    if let Err(msg) = write_all_packs(&jobs) {
        eprintln!("{msg}");
        return Ok(1);
    }
    for line in lines {
        writeln!(out, "{line}")?;
    }
    Ok(0)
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
    /// reach (test-seed rule: raw SQL only for a state the real API cannot reach).
    fn mutate(db: &Path, sql: &str) {
        let conn = Connection::open(db).unwrap();
        conn.execute_batch(sql).unwrap();
    }

    fn gate_result(db: &Path) -> Result<(), SchemaGateError> {
        let conn = open_snapshot(db).unwrap();
        schema_gate(&conn)
    }

    fn assert_gate_names(db: &Path, object: &str) {
        let before = std::fs::read(db).unwrap();
        let err = gate_result(db).expect_err("schema gate must refuse");
        let SchemaGateError::Missing(missing) = &err else {
            panic!("expected a missing object, got {err}");
        };
        assert_eq!(missing.object, object);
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
    fn harvest_schema_gate_names_missing_events_skipped_item_ids() {
        let (_dir, db) = scratch_brain();
        let conn = Connection::open(&db).unwrap();
        // Indexes and triggers that name the column must go first, or SQLite
        // refuses the DROP COLUMN.
        let dependents: Vec<(String, String)> = conn
            .prepare(
                "SELECT type, name FROM sqlite_master
                 WHERE type IN ('index','trigger') AND tbl_name = 'llm_wiki_events'
                   AND sql LIKE '%skipped_item_ids%'",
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
        conn.execute_batch("ALTER TABLE llm_wiki_events DROP COLUMN skipped_item_ids;")
            .unwrap();
        drop(conn);
        assert_gate_names(&db, "llm_wiki_events.skipped_item_ids");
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

    // ---- `--out` path guard (spec §6.2, §8.1 #9) ----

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

    // ---- seed helpers (reused by every later task) ----

    use tauri_app_lib::db::commit::{resolve_proposal, ResolveOptions};
    use tauri_app_lib::db::proposals::{
        insert_proposal, ItemDecision, ItemDecisionKind, NewProposal, NewProposalItem,
        NewProposalSource, ProposalKind, ProposalSourceRole, StoredEvidenceChunk,
    };

    /// Scratch brain plus a read-write seed connection with foreign keys on,
    /// so `ON DELETE CASCADE` fires as in the app.
    fn brain() -> (TempDir, PathBuf, Connection) {
        let (dir, db) = scratch_brain();
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        (dir, db, conn)
    }

    /// One `documents` row plus its chunks, with real chunk hashes. Returns
    /// the doc id and the hashes in position order.
    fn seed_doc(conn: &Connection, path: &str, chunks: &[&str]) -> (i64, Vec<String>) {
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status) VALUES (?1, ?2, 'user_doc', 'indexed')",
            rusqlite::params![path, format!("dochash:{path}")],
        )
        .unwrap();
        let doc_id = conn.last_insert_rowid();
        let mut hashes = Vec::new();
        for (pos, text) in chunks.iter().enumerate() {
            let hash = tauri_app_lib::db::chunk_hash::compute_chunk_hash(text, path, pos);
            conn.execute(
                "INSERT INTO chunks (doc_id, chunk_text, position, content_hash) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![doc_id, text, pos as i64, hash],
            )
            .unwrap();
            hashes.push(hash);
        }
        (doc_id, hashes)
    }

    /// A real `curated_entities` row: a proposal's `entity_id` must name one.
    fn seed_entity(conn: &Connection, id: &str) {
        conn.execute(
            "INSERT INTO curated_entities (id, name, entity_type, summary, created_at, updated_at)
             VALUES (?1, ?1, 'concept', '', 0, 0)",
            [id],
        )
        .unwrap();
    }

    fn evidence(hashes: &[&str]) -> Vec<StoredEvidenceChunk> {
        hashes
            .iter()
            .map(|h| StoredEvidenceChunk {
                chunk_id: None,
                content_hash: (*h).to_string(),
                quote: String::new(),
                start_line: None,
                end_line: None,
                source_kind: None,
            })
            .collect()
    }

    fn fact(id: &str, body: &str, hashes: &[&str]) -> NewProposalItem {
        NewProposalItem {
            id: id.into(),
            item_type: "fact_add".into(),
            target_id: None,
            payload: serde_json::json!({ "body": body }),
            evidence: evidence(hashes),
        }
    }

    struct PSeed<'a> {
        id: &'a str,
        entity_id: Option<&'a str>,
        sources: Vec<(i64, ProposalSourceRole)>,
        items: Vec<NewProposalItem>,
    }

    /// Insert a pending proposal through the real `insert_proposal`. The kind
    /// is explicit: `update_entity` with an entity, as synthesis writes for a
    /// fact proposal on a known entity (`synthesis.rs` `NewProposal`).
    fn seed_proposal(conn: &Connection, spec: PSeed<'_>) {
        let proposal = NewProposal {
            id: spec.id.into(),
            kind: if spec.entity_id.is_some() {
                ProposalKind::UpdateEntity
            } else {
                ProposalKind::NewEntity
            },
            entity_id: spec.entity_id.map(str::to_string),
            proposed_name: Some(format!("name-{}", spec.id)),
            proposed_type: None,
            reasoning: None,
            model: "test-model".into(),
        };
        let sources: Vec<NewProposalSource> = spec
            .sources
            .iter()
            .map(|(doc_id, role)| NewProposalSource {
                doc_id: *doc_id,
                role: *role,
            })
            .collect();
        insert_proposal(conn, &proposal, &spec.items, &sources).unwrap();
    }

    /// Resolve through the real `resolve_proposal`. `decisions` maps an item
    /// id to accept (`true`) or reject (`false`); since #423 (C1) the commit
    /// REFUSES a decision set that omits a live item, so callers must pass
    /// exactly one decision per item.
    fn resolve(
        conn: &mut Connection,
        id: &str,
        decisions: &[(&str, bool)],
        reviewed_by: Option<&str>,
        human_surface: bool,
        auto_approve: bool,
    ) {
        resolve_with_reason(
            conn,
            id,
            decisions,
            reviewed_by,
            human_surface,
            auto_approve,
            None,
        );
    }

    fn resolve_with_reason(
        conn: &mut Connection,
        id: &str,
        decisions: &[(&str, bool)],
        reviewed_by: Option<&str>,
        human_surface: bool,
        auto_approve: bool,
        reject_reason: Option<&str>,
    ) {
        let decisions: Vec<ItemDecision> = decisions
            .iter()
            .map(|(item, accept)| ItemDecision {
                item_id: (*item).into(),
                decision: if *accept {
                    ItemDecisionKind::Accept
                } else {
                    ItemDecisionKind::Reject
                },
                edited_payload: None,
            })
            .collect();
        resolve_proposal(
            conn,
            id,
            &decisions,
            reject_reason,
            ResolveOptions {
                auto_approve,
                human_surface,
                reviewed_by: reviewed_by.map(str::to_string),
                ..Default::default()
            },
        )
        .unwrap();
    }

    /// Raw SQL for time (test-seed exception): `resolve_proposal` takes its clock
    /// from `now_timestamps()`, so a test pins `resolved_at` after the real
    /// resolve.
    fn pin_resolved(conn: &Connection, id: &str, secs: i64) {
        conn.execute(
            "UPDATE curated_proposals SET resolved_at = ?1 WHERE id = ?2",
            rusqlite::params![secs, id],
        )
        .unwrap();
    }

    /// A one-source, one-entity proposal `id` with two anchored fact items
    /// `{id}_f1`, `{id}_f2`. Returns the item ids.
    fn seed_simple(conn: &Connection, id: &str) -> (String, String) {
        let (doc, h) = seed_doc(
            conn,
            &format!("notes/{id}.md"),
            &[
                &format!("{id} first paragraph"),
                &format!("{id} second paragraph"),
            ],
        );
        let ent = format!("ent_{id}");
        seed_entity(conn, &ent);
        let (f1, f2) = (format!("{id}_f1"), format!("{id}_f2"));
        seed_proposal(
            conn,
            PSeed {
                id,
                entity_id: Some(&ent),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![
                    fact(&f1, &format!("{id} fact one"), &[&h[0]]),
                    fact(&f2, &format!("{id} fact two"), &[&h[1]]),
                ],
            },
        );
        (f1, f2)
    }

    /// `seed_simple` resolved with every item rejected by `reviewer`.
    fn seed_rejected(conn: &mut Connection, id: &str, reviewer: Option<&str>) {
        let (f1, f2) = seed_simple(conn, id);
        resolve(
            conn,
            id,
            &[(&f1, false), (&f2, false)],
            reviewer,
            reviewer == Some(DESKTOP_REVIEWER),
            false,
        );
    }

    fn scope_ids(conn: &Connection, filter: &Filter) -> Vec<String> {
        select_scope(conn, filter)
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .collect()
    }

    fn agent_filter() -> Filter {
        Filter {
            include_agent_reviews: true,
            ..Default::default()
        }
    }

    // ---- scope query and filters (spec §4.1) ----

    #[test]
    fn scope_excludes_approved_pending_superseded() {
        let (_d, _db, mut conn) = brain();
        seed_rejected(&mut conn, "p_rej", Some(DESKTOP_REVIEWER));
        let (a1, a2) = seed_simple(&conn, "p_app");
        resolve(
            &mut conn,
            "p_app",
            &[(&a1, true), (&a2, true)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        seed_simple(&conn, "p_pend");
        // Superseded through the real API: a second pending update_entity
        // proposal on the same entity and trigger supersedes the first.
        let (doc, h) = seed_doc(&conn, "notes/sup.md", &["sup paragraph"]);
        seed_entity(&conn, "ent_sup");
        for id in ["p_sup_old", "p_sup_new"] {
            seed_proposal(
                &conn,
                PSeed {
                    id,
                    entity_id: Some("ent_sup"),
                    sources: vec![(doc, ProposalSourceRole::Trigger)],
                    items: vec![fact(&format!("{id}_f"), "sup fact", &[&h[0]])],
                },
            );
        }
        let statuses: Vec<String> = ["p_app", "p_pend", "p_sup_old"]
            .iter()
            .map(|id| {
                conn.query_row(
                    "SELECT status FROM curated_proposals WHERE id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .unwrap()
            })
            .collect();
        assert_eq!(statuses, ["approved", "pending", "superseded"]);
        assert_eq!(scope_ids(&conn, &Filter::default()), ["p_rej"]);
        assert_eq!(scope_ids(&conn, &agent_filter()), ["p_rej"]);
    }

    fn seed_three_reviewers(conn: &mut Connection) {
        seed_rejected(conn, "p_desk", Some(DESKTOP_REVIEWER));
        seed_rejected(conn, "p_alice", Some("alice"));
        seed_rejected(conn, "p_tessera", Some("tessera"));
        pin_resolved(conn, "p_desk", 1_000);
        pin_resolved(conn, "p_alice", 1_001);
        pin_resolved(conn, "p_tessera", 1_002);
    }

    #[test]
    fn scope_default_is_desktop_ui_only() {
        let (_d, _db, mut conn) = brain();
        seed_three_reviewers(&mut conn);
        assert_eq!(scope_ids(&conn, &Filter::default()), ["p_desk"]);
    }

    #[test]
    fn scope_include_agent_reviews_widens_to_non_null() {
        let (_d, _db, mut conn) = brain();
        seed_three_reviewers(&mut conn);
        assert_eq!(
            scope_ids(&conn, &agent_filter()),
            ["p_desk", "p_alice", "p_tessera"]
        );
    }

    /// The two NULL-reviewer rows #16 names: a `partial` from the real
    /// auto-approve path (accept-all, one fact unanchored at commit) and a
    /// `rejected` from a reject-all resolve with `reviewed_by = None`.
    fn seed_null_reviewer_pair(conn: &mut Connection) {
        let (doc, h) = seed_doc(conn, "notes/auto.md", &["auto paragraph"]);
        seed_entity(conn, "ent_auto");
        seed_proposal(
            conn,
            PSeed {
                id: "p_auto_partial",
                entity_id: Some("ent_auto"),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![
                    fact("auto_f1", "auto anchored fact", &[&h[0]]),
                    fact(
                        "auto_f2",
                        "auto unanchored fact",
                        &["0000000000000000deadbeefdeadbeef"],
                    ),
                ],
            },
        );
        resolve(
            conn,
            "p_auto_partial",
            &[("auto_f1", true), ("auto_f2", true)],
            None,
            false,
            true,
        );
        seed_rejected(conn, "p_null_rejected", None);
        for (id, status) in [
            ("p_auto_partial", "partial"),
            ("p_null_rejected", "rejected"),
        ] {
            let (got, rb): (String, Option<String>) = conn
                .query_row(
                    "SELECT status, reviewed_by FROM curated_proposals WHERE id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!((got.as_str(), rb), (status, None), "{id}");
        }
    }

    #[test]
    fn scope_never_includes_null_reviewer() {
        let (_d, _db, mut conn) = brain();
        seed_null_reviewer_pair(&mut conn);
        seed_rejected(&mut conn, "p_desk", Some(DESKTOP_REVIEWER));
        assert_eq!(scope_ids(&conn, &Filter::default()), ["p_desk"]);
        assert_eq!(scope_ids(&conn, &agent_filter()), ["p_desk"]);
    }

    fn utc_midnight(date: NaiveDate) -> i64 {
        date.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp()
    }

    #[test]
    fn scope_since_keeps_utc_midnight_and_later() {
        let (_d, _db, mut conn) = brain();
        let day = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let midnight = utc_midnight(day);
        seed_rejected(&mut conn, "p_before", Some(DESKTOP_REVIEWER));
        seed_rejected(&mut conn, "p_at", Some(DESKTOP_REVIEWER));
        pin_resolved(&conn, "p_before", midnight - 1);
        pin_resolved(&conn, "p_at", midnight);
        let filter = Filter {
            since: Some(day),
            ..Default::default()
        };
        assert_eq!(scope_ids(&conn, &filter), ["p_at"]);
    }

    #[test]
    fn scope_orders_by_resolved_at_then_id() {
        let (_d, _db, mut conn) = brain();
        for id in ["p_b", "p_a", "p_c"] {
            seed_rejected(&mut conn, id, Some(DESKTOP_REVIEWER));
        }
        pin_resolved(&conn, "p_b", 5_000);
        pin_resolved(&conn, "p_a", 5_000);
        pin_resolved(&conn, "p_c", 4_995);
        assert_eq!(scope_ids(&conn, &Filter::default()), ["p_c", "p_a", "p_b"]);
    }

    #[test]
    fn scope_empty_reject_reason_is_none() {
        let (_d, _db, mut conn) = brain();
        for (id, reason) in [("p_empty", ""), ("p_reason", "restates the source")] {
            let (f1, f2) = seed_simple(&conn, id);
            resolve_with_reason(
                &mut conn,
                id,
                &[(&f1, false), (&f2, false)],
                Some(DESKTOP_REVIEWER),
                true,
                false,
                Some(reason),
            );
        }
        pin_resolved(&conn, "p_empty", 1);
        pin_resolved(&conn, "p_reason", 2);
        let rows = select_scope(&conn, &Filter::default()).unwrap();
        assert_eq!(rows[0].reject_reason, None);
        assert_eq!(
            rows[1].reject_reason.as_deref(),
            Some("restates the source")
        );
    }

    fn id_filter(ids: &[&str], include_agent_reviews: bool) -> Filter {
        Filter {
            ids: ids.iter().map(|s| s.to_string()).collect(),
            since: None,
            include_agent_reviews,
        }
    }

    #[test]
    fn scope_id_errors_map_to_exit_contract() {
        let (_d, _db, mut conn) = brain();
        seed_rejected(&mut conn, "p_desk", Some(DESKTOP_REVIEWER));
        seed_rejected(&mut conn, "p_alice", Some("alice"));
        let (a1, a2) = seed_simple(&conn, "p_app");
        resolve(
            &mut conn,
            "p_app",
            &[(&a1, true), (&a2, true)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        seed_null_reviewer_pair(&mut conn);

        let err = select_scope(&conn, &id_filter(&["p_nope"], false)).unwrap_err();
        assert_eq!(err.code, 2);
        assert!(err.message.contains("p_nope"), "{}", err.message);

        let err = select_scope(&conn, &id_filter(&["p_app"], false)).unwrap_err();
        assert_eq!(err.code, 1);
        assert!(err.message.contains("approved"), "{}", err.message);

        // Spec §4.1 pins "auto-approved, no reviewer"; fix R9 adds the
        // status-specific wording around it.
        for (id, status_words) in [
            ("p_auto_partial", "status partial"),
            ("p_null_rejected", "rejected with no reviewer recorded"),
        ] {
            let err = select_scope(&conn, &id_filter(&[id], true)).unwrap_err();
            assert_eq!(err.code, 1);
            assert!(
                err.message.contains("auto-approved, no reviewer"),
                "{}",
                err.message
            );
            assert!(err.message.contains(status_words), "{}", err.message);
        }

        let err = select_scope(&conn, &id_filter(&["p_alice"], false)).unwrap_err();
        assert_eq!(err.code, 1);
        assert!(
            err.message.contains("--include-agent-reviews"),
            "{}",
            err.message
        );
        assert!(
            !err.message.replace("p_alice", "").contains("alice"),
            "names no account: {}",
            err.message
        );
        let ok = select_scope(&conn, &id_filter(&["p_alice"], true)).unwrap();
        assert_eq!(ok[0].id, "p_alice");

        // E2: every id is checked before output; the first failing id in
        // argument order sets the code and the message.
        let err =
            select_scope(&conn, &id_filter(&["p_desk", "p_nope", "p_app"], false)).unwrap_err();
        assert_eq!(err.code, 2);
        assert!(err.message.contains("p_nope"), "{}", err.message);
        let err = select_scope(&conn, &id_filter(&["p_app", "p_nope"], false)).unwrap_err();
        assert_eq!(err.code, 1);

        let ok = select_scope(&conn, &id_filter(&["p_desk"], false)).unwrap();
        assert_eq!(ok.len(), 1);
    }

    #[test]
    fn scope_empty_result_is_exit_2() {
        let (_d, _db, mut conn) = brain();
        let err = select_scope(&conn, &Filter::default()).unwrap_err();
        assert_eq!(err.code, 2);
        seed_rejected(&mut conn, "p_old", Some(DESKTOP_REVIEWER));
        pin_resolved(&conn, "p_old", 10);
        let filter = Filter {
            since: NaiveDate::from_ymd_opt(2026, 1, 1),
            ..Default::default()
        };
        assert_eq!(select_scope(&conn, &filter).unwrap_err().code, 2);
    }

    // ---- sources, chunks, doc_hashes (spec §4.3, §8.1 #1, #2) ----

    #[test]
    fn pack_sources_one_trigger_two_evidence_in_order() {
        let (_d, _db, mut conn) = brain();
        // Insert order puts the trigger last, so role ordering is proven.
        let (ev_a, ha) = seed_doc(&conn, "notes/ev_a.md", &["ev a text"]);
        let (ev_b, _) = seed_doc(&conn, "notes/ev_b.md", &["ev b text"]);
        let (trig, ht) = seed_doc(&conn, "notes/trig.md", &["trig one", "trig two"]);
        seed_entity(&conn, "ent_1");
        seed_proposal(
            &conn,
            PSeed {
                id: "p1",
                entity_id: Some("ent_1"),
                sources: vec![
                    (ev_b, ProposalSourceRole::Evidence),
                    (trig, ProposalSourceRole::Trigger),
                    (ev_a, ProposalSourceRole::Evidence),
                ],
                items: vec![fact("p1_f1", "a fact", &[&ht[0], &ha[0]])],
            },
        );
        resolve(
            &mut conn,
            "p1",
            &[("p1_f1", false)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        let sources = build_sources(&conn, "p1").unwrap();
        assert_eq!(sources.len(), 3);
        let order: Vec<(&str, Option<i64>)> = sources
            .iter()
            .map(|s| (s.role.as_str(), s.doc_id))
            .collect();
        assert_eq!(
            order,
            [
                ("trigger", Some(trig)),
                ("evidence", Some(ev_a)),
                ("evidence", Some(ev_b))
            ]
        );
        assert!(sources.iter().all(|s| !s.deleted && s.deleted_at.is_none()));
        assert_eq!(sources[0].doc_path, "notes/trig.md");
        assert_eq!(sources[0].chunks.len(), 2);
        assert_eq!(sources[0].chunks[0].content_hash, ht[0]);
        assert_eq!(sources[0].chunks[0].text, "trig one");
        let hashes = doc_hashes(&sources);
        assert_eq!(hashes.len(), 3);
        assert_eq!(
            hashes,
            [
                "dochash:notes/trig.md",
                "dochash:notes/ev_a.md",
                "dochash:notes/ev_b.md"
            ]
        );
    }

    /// Deleted-source seeding order: insert, delete through the
    /// real `delete_document` while the proposal is pending (it records the
    /// deleted-sources row only then), resolve with `auto_approve = false`.
    #[test]
    fn pack_deleted_source_has_no_chunks() {
        let (_d, _db, mut conn) = brain();
        let (trig, ht) = seed_doc(&conn, "notes/gone.md", &["gone text"]);
        let (ev, he) = seed_doc(&conn, "notes/kept.md", &["kept text"]);
        seed_entity(&conn, "ent_del");
        seed_proposal(
            &conn,
            PSeed {
                id: "p_del",
                entity_id: Some("ent_del"),
                sources: vec![
                    (trig, ProposalSourceRole::Trigger),
                    (ev, ProposalSourceRole::Evidence),
                ],
                items: vec![fact("del_f1", "deleted fact", &[&ht[0], &he[0]])],
            },
        );
        {
            let tx = conn.transaction().unwrap();
            let n = tauri_app_lib::db::queries::delete_document(&tx, "notes/gone.md").unwrap();
            assert_eq!(n, 1);
            tx.commit().unwrap();
        }
        resolve(
            &mut conn,
            "p_del",
            &[("del_f1", false)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        let sources = build_sources(&conn, "p_del").unwrap();
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].role, "evidence");
        assert!(!sources[0].deleted);
        let gone = &sources[1];
        assert!(gone.deleted);
        assert_eq!(gone.role, "trigger");
        assert_eq!(gone.doc_id, None);
        assert!(gone.chunks.is_empty());
        assert!(gone.deleted_at.is_some());
        assert_eq!(gone.doc_path, "notes/gone.md");
        assert_eq!(gone.doc_hash, "dochash:notes/gone.md");
        assert_eq!(doc_hashes(&sources)[1], "dochash:notes/gone.md");
    }

    #[test]
    fn pack_chunks_in_position_order() {
        let (_d, _db, mut conn) = brain();
        let (doc, _) = seed_doc(&conn, "notes/order.md", &[]);
        let mut hashes = std::collections::HashMap::new();
        for (pos, text) in [(2_usize, "third"), (0, "first"), (1, "second")] {
            let h = tauri_app_lib::db::chunk_hash::compute_chunk_hash(text, "notes/order.md", pos);
            conn.execute(
                "INSERT INTO chunks (doc_id, chunk_text, position, content_hash) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![doc, text, pos as i64, h],
            )
            .unwrap();
            hashes.insert(pos, h);
        }
        seed_entity(&conn, "ent_ord");
        seed_proposal(
            &conn,
            PSeed {
                id: "p_ord",
                entity_id: Some("ent_ord"),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![fact("ord_f1", "order fact", &[&hashes[&0]])],
            },
        );
        resolve(
            &mut conn,
            "p_ord",
            &[("ord_f1", false)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        let sources = build_sources(&conn, "p_ord").unwrap();
        let got: Vec<(i64, &str)> = sources[0]
            .chunks
            .iter()
            .map(|c| (c.position, c.text.as_str()))
            .collect();
        assert_eq!(got, [(0, "first"), (1, "second"), (2, "third")]);
    }

    // ---- items, evidence resolution, evidence_current (§4.3) ----

    /// A hash no chunk carries (16-byte hex, like `compute_chunk_hash`).
    const NO_MATCH: &str = "00000000000000000000000000000bad";

    fn items_of(conn: &Connection, id: &str) -> Vec<HarvestedItem> {
        let sources = build_sources(conn, id).unwrap();
        build_items(conn, id, &sources).unwrap()
    }

    /// One trigger doc + one item with `items`, rejected by the desk.
    fn seed_one(conn: &mut Connection, id: &str, items: Vec<NewProposalItem>, doc: i64) {
        let ent = format!("ent_{id}");
        seed_entity(conn, &ent);
        let decisions: Vec<(String, bool)> = items.iter().map(|i| (i.id.clone(), false)).collect();
        seed_proposal(
            conn,
            PSeed {
                id,
                entity_id: Some(&ent),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items,
            },
        );
        let d: Vec<(&str, bool)> = decisions.iter().map(|(i, a)| (i.as_str(), *a)).collect();
        resolve(conn, id, &d, Some(DESKTOP_REVIEWER), true, false);
    }

    #[test]
    fn evidence_resolution_trigger_evidence_empty_unmatched() {
        let (_d, _db, mut conn) = brain();
        let (trig, ht) = seed_doc(&conn, "notes/t5_trig.md", &["t one", "t two"]);
        let (ev, he) = seed_doc(&conn, "notes/t5_ev.md", &["e one"]);
        seed_entity(&conn, "ent_t5");
        seed_proposal(
            &conn,
            PSeed {
                id: "p_t5",
                entity_id: Some("ent_t5"),
                sources: vec![
                    (trig, ProposalSourceRole::Trigger),
                    (ev, ProposalSourceRole::Evidence),
                ],
                items: vec![fact(
                    "t5_f1",
                    "four entries",
                    &[&ht[1], &he[0], "", NO_MATCH],
                )],
            },
        );
        resolve(
            &mut conn,
            "p_t5",
            &[("t5_f1", false)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        let items = items_of(&conn, "p_t5");
        assert_eq!(items.len(), 1);
        let got: Vec<(Option<usize>, Option<&str>, Option<i64>)> = items[0]
            .evidence_resolution
            .iter()
            .map(|r| (r.source_index, r.role.as_deref(), r.chunk_position))
            .collect();
        assert_eq!(
            got,
            [
                (Some(0), Some("trigger"), Some(1)),
                (Some(1), Some("evidence"), Some(0)),
                (None, None, None),
                (None, None, None),
            ]
        );
        let hashes: Vec<&str> = items[0]
            .evidence_resolution
            .iter()
            .map(|r| r.content_hash.as_str())
            .collect();
        assert_eq!(hashes, [ht[1].as_str(), he[0].as_str(), "", NO_MATCH]);
        assert_eq!(items[0].evidence_current, Some(false));
        assert_eq!(items[0].status, "rejected");
        assert_eq!(items[0].item_type, "fact_add");
        assert_eq!(items[0].payload["body"], "four entries");
        assert_eq!(items[0].evidence.as_array().unwrap().len(), 4);
        assert_eq!(items[0].system_flag, None);
        assert_eq!(items[0].label_class, None);
    }

    #[test]
    fn evidence_resolution_empty_hash_never_matches_empty_chunk_hash() {
        let (_d, _db, mut conn) = brain();
        let (doc, h) = seed_doc(&conn, "notes/t5_empty.md", &["hashed chunk"]);
        // Seeding: a legacy chunk with the column default `''`.
        conn.execute(
            "INSERT INTO chunks (doc_id, chunk_text, position, content_hash) VALUES (?1, 'legacy', 1, '')",
            [doc],
        )
        .unwrap();
        seed_one(
            &mut conn,
            "p_t5e",
            vec![
                fact("t5e_f1", "empty hash", &[""]),
                fact("t5e_f2", "real hash", &[&h[0]]),
            ],
            doc,
        );
        let items = items_of(&conn, "p_t5e");
        let r = &items[0].evidence_resolution[0];
        assert_eq!((r.source_index, r.chunk_position), (None, None));
        assert_eq!(items[0].evidence_current, None);
        assert_eq!(items[1].evidence_resolution[0].source_index, Some(0));
        assert_eq!(items[1].evidence_current, Some(true));
    }

    #[test]
    fn evidence_resolution_never_uses_chunk_id() {
        let (_d, _db, mut conn) = brain();
        let (doc, _) = seed_doc(&conn, "notes/t5_rowid.md", &["live chunk"]);
        let chunk_id: i64 = conn
            .query_row("SELECT id FROM chunks WHERE doc_id = ?1", [doc], |r| {
                r.get(0)
            })
            .unwrap();
        let mut item = fact("t5r_f1", "rowid only", &[NO_MATCH]);
        item.evidence[0].chunk_id = Some(chunk_id);
        seed_one(&mut conn, "p_t5r", vec![item], doc);
        let items = items_of(&conn, "p_t5r");
        assert_eq!(items[0].evidence[0]["chunk_id"], chunk_id);
        assert_eq!(items[0].evidence_resolution[0].source_index, None);
        assert_eq!(items[0].evidence_current, Some(false));
    }

    #[test]
    fn evidence_current_false_after_chunk_hash_change() {
        let (_d, _db, mut conn) = brain();
        let (doc, h) = seed_doc(&conn, "notes/t5_change.md", &["original text"]);
        seed_one(
            &mut conn,
            "p_t5c",
            vec![fact("t5c_f1", "anchored", &[&h[0]])],
            doc,
        );
        assert_eq!(items_of(&conn, "p_t5c")[0].evidence_current, Some(true));
        // Seeding: a re-chunk after review replaces the chunk text, so the
        // chunk hash changes (same raw chunk seeding as `seed_doc`).
        let new_hash = tauri_app_lib::db::chunk_hash::compute_chunk_hash(
            "edited text",
            "notes/t5_change.md",
            0,
        );
        conn.execute(
            "UPDATE chunks SET chunk_text = 'edited text', content_hash = ?1 WHERE doc_id = ?2",
            rusqlite::params![new_hash, doc],
        )
        .unwrap();
        let items = items_of(&conn, "p_t5c");
        assert_eq!(items[0].evidence_current, Some(false));
        assert_eq!(items[0].evidence_resolution[0].source_index, None);
    }

    #[test]
    fn evidence_current_none_when_all_hashes_empty() {
        let (_d, _db, mut conn) = brain();
        let (doc, _) = seed_doc(&conn, "notes/t5_none.md", &["text"]);
        seed_one(
            &mut conn,
            "p_t5n",
            vec![
                fact("t5n_f1", "two empty", &["", ""]),
                fact("t5n_f2", "no evidence", &[]),
            ],
            doc,
        );
        let items = items_of(&conn, "p_t5n");
        assert_eq!(items[0].evidence_resolution.len(), 2);
        assert_eq!(items[0].evidence_current, None);
        assert!(items[1].evidence_resolution.is_empty());
        assert_eq!(items[1].evidence_current, None);
    }

    #[test]
    fn item_payload_invalid_json_errors_with_item_id() {
        let (_d, _db, mut conn) = brain();
        let (doc, h) = seed_doc(&conn, "notes/t5_bad.md", &["text"]);
        seed_one(
            &mut conn,
            "p_t5b",
            vec![fact("t5b_f1", "fine", &[&h[0]])],
            doc,
        );
        // Raw SQL: the real API always stores serialized JSON, so a corrupt
        // payload is a state it cannot reach (test-seed rule: raw SQL only for unreachable states).
        conn.execute(
            "UPDATE curated_proposal_items SET payload = '{not json' WHERE id = 't5b_f1'",
            [],
        )
        .unwrap();
        let sources = build_sources(&conn, "p_t5b").unwrap();
        let err = build_items(&conn, "p_t5b", &sources).unwrap_err();
        let typed = err.downcast_ref::<InvalidItemJson>().expect("typed error");
        assert_eq!(typed.item_id, "t5b_f1");
        assert!(err.to_string().contains("t5b_f1"), "{err}");
    }

    // ---- system_flag and label_class (spec §4.3) ----

    /// Items of `id` with flags and label classes set.
    fn classified(conn: &Connection, id: &str) -> Vec<HarvestedItem> {
        let mut items = items_of(conn, id);
        classify_items(conn, &mut items, &wiki_bodies(conn).unwrap()).unwrap();
        items
    }

    /// A live fact `body` on entity `ent` (seeded by the caller), landed
    /// through a real approve of proposal `pid` on its own document.
    fn seed_live_fact(conn: &mut Connection, ent: &str, pid: &str, body: &str) {
        let (doc, h) = seed_doc(conn, &format!("notes/{pid}.md"), &[&format!("{pid} text")]);
        seed_proposal(
            conn,
            PSeed {
                id: pid,
                entity_id: Some(ent),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![fact(&format!("{pid}_f"), body, &[&h[0]])],
            },
        );
        resolve(
            conn,
            pid,
            &[(&format!("{pid}_f"), true)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
    }

    fn status_of(conn: &Connection, id: &str) -> String {
        conn.query_row(
            "SELECT status FROM curated_proposals WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn flags(items: &[HarvestedItem]) -> Vec<(Option<&str>, Option<&str>)> {
        items
            .iter()
            .map(|i| (i.system_flag.as_deref(), i.label_class.as_deref()))
            .collect()
    }

    #[test]
    fn label_class_partial_keep_leave_out_and_none() {
        let (_d, _db, mut conn) = brain();
        let (doc, h) = seed_doc(&conn, "notes/t6_lc.md", &["lc one", "lc two"]);
        seed_entity(&conn, "ent_lc");
        let edge = NewProposalItem {
            id: "lc_e1".into(),
            item_type: "edge_add".into(),
            target_id: None,
            payload: serde_json::json!({ "target": "ent_other", "relation": "related_to" }),
            evidence: vec![],
        };
        seed_proposal(
            &conn,
            PSeed {
                id: "p_lc",
                entity_id: Some("ent_lc"),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![
                    fact("lc_keep", "a kept fact", &[&h[0]]),
                    fact("lc_leave", "a rejected fact", &[&h[1]]),
                    edge,
                ],
            },
        );
        resolve(
            &mut conn,
            "p_lc",
            &[("lc_keep", true), ("lc_leave", false), ("lc_e1", false)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        assert_eq!(status_of(&conn, "p_lc"), "partial");
        let items = classified(&conn, "p_lc");
        assert_eq!(
            flags(&items),
            [
                (None, Some("keep")),
                (None, Some("leave_out")),
                (None, None)
            ]
        );
    }

    #[test]
    fn system_duplicate_matches_whitespace_variant() {
        let (_d, _db, mut conn) = brain();
        seed_entity(&conn, "ent_dup");
        seed_live_fact(&mut conn, "ent_dup", "p_f0", "The sky is blue");
        let (doc, h) = seed_doc(&conn, "notes/t6_dup.md", &["d one", "d two", "d three"]);
        seed_proposal(
            &conn,
            PSeed {
                id: "p_dup",
                entity_id: Some("ent_dup"),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![
                    fact("dup_keep", "a fresh kept fact", &[&h[0]]),
                    fact("dup_dup", "  The sky\n is   blue ", &[&h[1]]),
                    fact("dup_new", "a fresh rejected fact", &[&h[2]]),
                ],
            },
        );
        resolve(
            &mut conn,
            "p_dup",
            &[("dup_keep", true), ("dup_dup", false), ("dup_new", false)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        assert_eq!(status_of(&conn, "p_dup"), "partial");
        let items = classified(&conn, "p_dup");
        assert_eq!(
            flags(&items),
            [
                (None, Some("keep")),
                (Some(FLAG_DUPLICATE), None),
                (None, Some("leave_out"))
            ]
        );
    }

    #[test]
    fn system_duplicate_uses_effective_body() {
        let (_d, _db, mut conn) = brain();
        seed_entity(&conn, "ent_eff");
        seed_live_fact(&mut conn, "ent_eff", "p_f0", "known body");
        let (doc, h) = seed_doc(&conn, "notes/t6_eff.md", &["e one", "e two"]);
        seed_one(
            &mut conn,
            "p_eff",
            vec![
                fact("eff_edited_dup", "novel body one", &[&h[0]]),
                fact("eff_payload_dup", "known body", &[&h[1]]),
            ],
            doc,
        );
        // Raw SQL: the commit saves `edited_payload` only for an applied
        // item (`commit.rs`), so a rejected item carrying one is a legacy
        // state the real API cannot reach (test-seed rule: raw SQL only for unreachable states).
        for (id, body) in [
            ("eff_edited_dup", "known   body"),
            ("eff_payload_dup", "novel body two"),
        ] {
            conn.execute(
                "UPDATE curated_proposal_items SET edited_payload = ?1 WHERE id = ?2",
                rusqlite::params![serde_json::json!({ "body": body }).to_string(), id],
            )
            .unwrap();
        }
        let items = classified(&conn, "p_eff");
        assert_eq!(
            flags(&items),
            [(Some(FLAG_DUPLICATE), None), (None, Some("leave_out"))]
        );
    }

    #[test]
    fn system_unanchored_when_no_hash_matches() {
        let (_d, _db, mut conn) = brain();
        let (doc, h) = seed_doc(&conn, "notes/t6_un.md", &["u one"]);
        // The live hash lives in another document: the check is brain-wide.
        let (_other, ho) = seed_doc(&conn, "notes/t6_other.md", &["other doc"]);
        seed_one(
            &mut conn,
            "p_un",
            vec![
                fact("un_none", "unanchored fact", &[NO_MATCH, ""]),
                fact("un_one", "one live hash", &[NO_MATCH, &ho[0]]),
                fact("un_trig", "trigger hash", &[&h[0]]),
            ],
            doc,
        );
        let items = classified(&conn, "p_un");
        assert_eq!(
            flags(&items),
            [
                (Some(FLAG_UNANCHORED), None),
                (None, Some("leave_out")),
                (None, Some("leave_out"))
            ]
        );
    }

    #[test]
    fn system_unanchored_unverifiable_when_all_hashes_empty() {
        let (_d, _db, mut conn) = brain();
        let (doc, _) = seed_doc(&conn, "notes/t6_unv.md", &["v one"]);
        seed_one(
            &mut conn,
            "p_unv",
            vec![
                fact("unv_empty", "empty hashes", &["", ""]),
                fact("unv_none", "no evidence", &[]),
            ],
            doc,
        );
        let items = classified(&conn, "p_unv");
        assert_eq!(
            flags(&items),
            [
                (Some(FLAG_UNVERIFIABLE), None),
                (Some(FLAG_UNVERIFIABLE), None)
            ]
        );
    }

    /// #18 through `build_pack` (moved from the item builder to `build_pack`).
    #[test]
    fn accept_all_partial_has_zero_leave_out() {
        let (_d, _db, mut conn) = brain();
        seed_entity(&conn, "ent_aa");
        seed_live_fact(&mut conn, "ent_aa", "p_f0", "an existing fact");
        let (doc, h) = seed_doc(&conn, "notes/t6_aa.md", &["aa one", "aa two"]);
        seed_proposal(
            &conn,
            PSeed {
                id: "p_aa",
                entity_id: Some("ent_aa"),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![
                    fact("aa_new", "a brand new fact", &[&h[0]]),
                    fact("aa_dup", "an existing fact", &[&h[1]]),
                ],
            },
        );
        tauri_app_lib::db::proposals_review::review_approve(&mut conn, "p_aa", "alice").unwrap();
        assert_eq!(status_of(&conn, "p_aa"), "partial");
        let items = pack_of(&conn, "p_aa").items;
        let leave_out = items
            .iter()
            .filter(|i| i.label_class.as_deref() == Some("leave_out"))
            .count();
        assert_eq!(leave_out, 0);
        assert_eq!(
            flags(&items),
            [(None, Some("keep")), (Some(FLAG_DUPLICATE), None)]
        );
    }

    // ---- reconciliation against the resolution event (§4.3) ----

    /// A fixed base second; every pairing test pins time relative to it.
    const T: i64 = 1_700_000_000;

    /// Raw SQL for time (test-seed exception): pin the most recent
    /// `approved`/`rejected` event, the one the last real resolve wrote.
    fn pin_last_event(conn: &Connection, ms: i64) {
        conn.execute(
            "UPDATE llm_wiki_events SET created_at = ?1 WHERE rowid =
               (SELECT MAX(rowid) FROM llm_wiki_events WHERE event_type IN ('approved','rejected'))",
            [ms],
        )
        .unwrap();
    }

    /// Pin a proposal's `resolved_at` to `secs` and its event inside that
    /// second, right after its real resolve.
    fn pin_resolution(conn: &Connection, id: &str, secs: i64) {
        pin_resolved(conn, id, secs);
        pin_last_event(conn, secs * 1000 + 500);
    }

    /// Raw SQL for time (test-seed exception): an extra event row for a pairing
    /// state.
    fn insert_event(conn: &Connection, ent: &str, event_type: &str, ms: i64) {
        conn.execute(
            "INSERT INTO llm_wiki_events (id, entity_id, event_type, summary, created_at)
             VALUES (?1, ?2, ?3, 'extra event', ?4)",
            rusqlite::params![format!("evt_x_{ms}_{event_type}"), ent, event_type, ms],
        )
        .unwrap();
    }

    fn row_of(conn: &Connection, id: &str) -> ProposalRow {
        select_scope(conn, &id_filter(&[id], true))
            .unwrap()
            .remove(0)
    }

    /// Items with flags, the reconciliation, and its effect applied.
    fn reconciled(conn: &Connection, id: &str) -> (Vec<HarvestedItem>, Reconciliation) {
        let mut items = classified(conn, id);
        let rec = reconcile(conn, &row_of(conn, id), &items).unwrap();
        apply_reconciliation(&mut items, &rec);
        (items, rec)
    }

    fn label(items: &[HarvestedItem], id: &str) -> Option<String> {
        items
            .iter()
            .find(|i| i.id == id)
            .unwrap()
            .label_class
            .clone()
    }

    #[test]
    fn reconcile_replaced_fact_stays_reconciled() {
        let (_d, _db, mut conn) = brain();
        seed_entity(&conn, "ent_rw");
        seed_live_fact(&mut conn, "ent_rw", "p_f0", "fact F original");
        pin_resolution(&conn, "p_f0", T - 10);
        let (doc, h) = seed_doc(&conn, "notes/t7_rw.md", &["rw one", "rw two", "rw three"]);
        seed_proposal(
            &conn,
            PSeed {
                id: "p_rw",
                entity_id: Some("ent_rw"),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![
                    fact("rw_new", "a new fact", &[&h[0]]),
                    fact("rw_dup", "fact F original", &[&h[1]]),
                ],
            },
        );
        resolve(
            &mut conn,
            "p_rw",
            &[("rw_new", true), ("rw_dup", true)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        pin_resolution(&conn, "p_rw", T);
        assert_eq!(status_of(&conn, "p_rw"), "partial");
        let (_, rec) = reconciled(&conn, "p_rw");
        assert_eq!(
            (
                rec.event.as_str(),
                rec.event_duplicates,
                rec.flagged_duplicates
            ),
            ("paired", Some(1), 1)
        );
        assert!(rec.reconciled);

        let (items, _) = reconciled(&conn, "p_rw");
        let dup_label_before = label(&items, "rw_dup");

        // A later fact_update, through the real commit, replaces F. #346
        // keep-and-link: the old body stays on its own (retired) row.
        let f_id: String = conn
            .query_row(
                "SELECT id FROM llm_wiki_entries WHERE body = 'fact F original'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        seed_proposal(
            &conn,
            PSeed {
                id: "p_upd",
                entity_id: Some("ent_rw"),
                sources: vec![(doc, ProposalSourceRole::Evidence)],
                items: vec![NewProposalItem {
                    id: "upd_1".into(),
                    item_type: "fact_update".into(),
                    target_id: Some(f_id),
                    payload: serde_json::json!({ "body": "fact F rewritten later" }),
                    evidence: evidence(&[&h[2]]),
                }],
            },
        );
        resolve(
            &mut conn,
            "p_upd",
            &[("upd_1", true)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        pin_resolution(&conn, "p_upd", T + 10);
        assert_eq!(status_of(&conn, "p_upd"), "approved");

        let (items, rec) = reconciled(&conn, "p_rw");
        // `wiki_bodies` reads every body, so the replaced one still explains
        // the duplicate: the replacement changes nothing about p_rw.
        assert_eq!(
            (
                rec.event.as_str(),
                rec.event_duplicates,
                rec.flagged_duplicates
            ),
            ("paired", Some(1), 1)
        );
        assert!(rec.reconciled);
        assert_eq!(label(&items, "rw_dup"), dup_label_before);
        assert_eq!(label(&items, "rw_new").as_deref(), Some("keep"));
        let bodies = wiki_bodies(&conn).unwrap();
        assert!(bodies.contains("fact F original"));
        assert!(bodies.contains("fact F rewritten later"));
    }

    #[test]
    fn reconcile_edited_into_duplicate_is_unreconciled() {
        let (_d, _db, mut conn) = brain();
        seed_entity(&conn, "ent_ed");
        seed_live_fact(&mut conn, "ent_ed", "p_f0", "fact F known");
        pin_resolution(&conn, "p_f0", T - 10);
        let (doc, h) = seed_doc(&conn, "notes/t7_ed.md", &["ed one", "ed two"]);
        seed_proposal(
            &conn,
            PSeed {
                id: "p_ed",
                entity_id: Some("ent_ed"),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![
                    fact("ed_keep", "a kept fact", &[&h[0]]),
                    fact("ed_edit", "a novel draft", &[&h[1]]),
                ],
            },
        );
        let decisions = [
            ItemDecision {
                item_id: "ed_keep".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: None,
            },
            ItemDecision {
                item_id: "ed_edit".into(),
                decision: ItemDecisionKind::Accept,
                edited_payload: Some(serde_json::json!({ "body": "fact F known" })),
            },
        ];
        resolve_proposal(
            &mut conn,
            "p_ed",
            &decisions,
            None,
            ResolveOptions {
                auto_approve: false,
                human_surface: true,
                reviewed_by: Some(DESKTOP_REVIEWER.to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        pin_resolution(&conn, "p_ed", T);
        assert_eq!(status_of(&conn, "p_ed"), "partial");
        let (items, rec) = reconciled(&conn, "p_ed");
        let edited = items.iter().find(|i| i.id == "ed_edit").unwrap();
        assert_eq!(edited.status, "rejected");
        assert_eq!(edited.edited_payload, None);
        assert_eq!(edited.system_flag, None);
        assert_eq!(
            (
                rec.event.as_str(),
                rec.event_duplicates,
                rec.flagged_duplicates
            ),
            ("paired", Some(1), 0)
        );
        assert!(!rec.reconciled);
        assert_eq!(label(&items, "ed_edit"), None);
    }

    #[test]
    fn reconcile_reanchored_is_unreconciled() {
        let (_d, _db, mut conn) = brain();
        let (doc, h) = seed_doc(&conn, "notes/t7_ra.md", &["ra one"]);
        let later =
            tauri_app_lib::db::chunk_hash::compute_chunk_hash("later text", "notes/t7_later.md", 0);
        seed_entity(&conn, "ent_ra");
        seed_proposal(
            &conn,
            PSeed {
                id: "p_ra",
                entity_id: Some("ent_ra"),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![
                    fact("ra_keep", "an anchored fact", &[&h[0]]),
                    fact("ra_un", "an unanchored fact", &[&later]),
                ],
            },
        );
        resolve(
            &mut conn,
            "p_ra",
            &[("ra_keep", true), ("ra_un", true)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        pin_resolution(&conn, "p_ra", T);
        assert_eq!(status_of(&conn, "p_ra"), "partial");
        let (_, rec) = reconciled(&conn, "p_ra");
        assert_eq!(
            (
                rec.event.as_str(),
                rec.event_unanchored,
                rec.flagged_unanchored
            ),
            ("paired", Some(1), 1)
        );
        assert!(rec.reconciled);

        // A later ingest lands a chunk with the same content hash.
        let (_, lh) = seed_doc(&conn, "notes/t7_later.md", &["later text"]);
        assert_eq!(lh[0], later);
        let (items, rec) = reconciled(&conn, "p_ra");
        assert_eq!(
            (
                rec.event.as_str(),
                rec.event_unanchored,
                rec.flagged_unanchored
            ),
            ("paired", Some(1), 0)
        );
        assert!(!rec.reconciled);
        assert_eq!(label(&items, "ra_un"), None);
    }

    /// One accepted anchored fact + one accepted unanchored fact on its own
    /// entity, resolved at `secs`: the event reads "1 unanchored".
    fn seed_unanchored_partial(conn: &mut Connection, id: &str, secs: i64) {
        let (doc, h) = seed_doc(conn, &format!("notes/{id}.md"), &[&format!("{id} text")]);
        let ent = format!("ent_{id}");
        seed_entity(conn, &ent);
        seed_proposal(
            conn,
            PSeed {
                id,
                entity_id: Some(&ent),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![
                    fact(&format!("{id}_a"), &format!("{id} anchored"), &[&h[0]]),
                    fact(&format!("{id}_u"), &format!("{id} unanchored"), &[NO_MATCH]),
                ],
            },
        );
        resolve(
            conn,
            id,
            &[(&format!("{id}_a"), true), (&format!("{id}_u"), true)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        pin_resolution(conn, id, secs);
    }

    #[test]
    fn reconcile_pairing_outcomes() {
        let (_d, _db, mut conn) = brain();
        // paired; an approved_at_agent_tier row in the same ms never pairs.
        seed_unanchored_partial(&mut conn, "p_pa", T);
        insert_event(&conn, "ent_p_pa", "approved_at_agent_tier", T * 1000 + 500);
        let (_, rec) = reconciled(&conn, "p_pa");
        assert_eq!(
            rec,
            Reconciliation {
                event: "paired".into(),
                event_duplicates: Some(0),
                event_unanchored: Some(1),
                // #424: the real commit recorded the unanchored skip's
                // identity on the event (C2).
                event_skips_recorded: true,
                event_skipped_ids: vec![SkippedItemRef {
                    id: "p_pa_u".into(),
                    reason: "unanchored".into(),
                }],
                flagged_duplicates: 0,
                flagged_unanchored: 1,
                reconciled: true,
            }
        );

        // ambiguous: a second approved event for the entity in that second.
        seed_unanchored_partial(&mut conn, "p_am", T + 100);
        insert_event(&conn, "ent_p_am", "approved", (T + 100) * 1000 + 900);
        let (_, rec) = reconciled(&conn, "p_am");
        assert_eq!(rec.event, "ambiguous");
        assert_eq!((rec.event_duplicates, rec.event_unanchored), (None, None));
        assert!(!rec.reconciled);

        // missing: the event sits outside the proposal's second.
        seed_unanchored_partial(&mut conn, "p_mi", T + 200);
        pin_last_event(&conn, (T + 210) * 1000);
        let (_, rec) = reconciled(&conn, "p_mi");
        assert_eq!(rec.event, "missing");
        assert!(!rec.reconciled);

        // none_by_design: a NULL entity_id, so the commit wrote no event.
        let (doc, h) = seed_doc(&conn, "notes/t7_nb.md", &["nb text"]);
        seed_proposal(
            &conn,
            PSeed {
                id: "p_nb",
                entity_id: None,
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![fact("nb_f", "a rejected new-entity fact", &[&h[0]])],
            },
        );
        resolve(
            &mut conn,
            "p_nb",
            &[("nb_f", false)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        pin_resolved(&conn, "p_nb", T + 300);
        assert_eq!(row_of(&conn, "p_nb").entity_id, None);
        let (_, rec) = reconciled(&conn, "p_nb");
        assert_eq!(rec.event, "none_by_design");
        assert!(rec.reconciled);
    }

    #[test]
    fn reconcile_repeated_phrase_is_unreconciled() {
        let (_d, _db, mut conn) = brain();
        // The entity name lands in the real summary, so the duplicate phrase
        // occurs twice in the real event.
        let ent = "ent 2 duplicate fact(s) skipped 3 duplicate fact(s) skipped";
        seed_entity(&conn, ent);
        let (doc, h) = seed_doc(&conn, "notes/t7_rep.md", &["rep text"]);
        seed_proposal(
            &conn,
            PSeed {
                id: "p_rep",
                entity_id: Some(ent),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![fact("rep_f", "a rejected fact", &[&h[0]])],
            },
        );
        resolve(
            &mut conn,
            "p_rep",
            &[("rep_f", false)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        pin_resolution(&conn, "p_rep", T);
        let summary: String = conn
            .query_row(
                "SELECT summary FROM llm_wiki_events WHERE entity_id = ?1 AND event_type = 'rejected'",
                [ent],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(summary.matches(PHRASE_DUPLICATES).count(), 2, "{summary}");
        let (items, rec) = reconciled(&conn, "p_rep");
        assert_eq!(rec.event, "paired");
        assert_eq!(rec.event_duplicates, None);
        assert!(!rec.reconciled);
        assert_eq!(label(&items, "rep_f"), None);
        assert_eq!(
            parse_count("Approved: 4 duplicate fact(s) skipped", PHRASE_DUPLICATES),
            Some(4)
        );
        assert_eq!(parse_count("no counts here", PHRASE_UNANCHORED), Some(0));
    }

    #[test]
    fn unverifiable_counts_toward_flagged_unanchored() {
        let (_d, _db, mut conn) = brain();
        let (doc, h) = seed_doc(&conn, "notes/t7_unv.md", &["unv text"]);
        seed_entity(&conn, "ent_unv");
        seed_proposal(
            &conn,
            PSeed {
                id: "p_unv7",
                entity_id: Some("ent_unv"),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![
                    fact("unv7_a", "an anchored fact", &[&h[0]]),
                    fact("unv7_e", "an empty-hash fact", &[""]),
                ],
            },
        );
        resolve(
            &mut conn,
            "p_unv7",
            &[("unv7_a", true), ("unv7_e", true)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        pin_resolution(&conn, "p_unv7", T);
        assert_eq!(status_of(&conn, "p_unv7"), "partial");
        let (items, rec) = reconciled(&conn, "p_unv7");
        assert_eq!(
            items
                .iter()
                .find(|i| i.id == "unv7_e")
                .unwrap()
                .system_flag
                .as_deref(),
            Some(FLAG_UNVERIFIABLE)
        );
        assert_eq!(
            (
                rec.event.as_str(),
                rec.event_unanchored,
                rec.flagged_unanchored
            ),
            ("paired", Some(1), 1)
        );
        assert!(rec.reconciled);
    }

    // ---- Pack, promotable, not_promotable_reason (§4.3) ----

    fn pack_of(conn: &Connection, id: &str) -> Pack {
        build_pack(conn, &row_of(conn, id)).unwrap()
    }

    fn edge_item(id: &str) -> NewProposalItem {
        NewProposalItem {
            id: id.into(),
            item_type: "edge_add".into(),
            target_id: None,
            payload: serde_json::json!({ "target": "ent_other", "relation": "related_to" }),
            evidence: vec![],
        }
    }

    /// A trigger + evidence proposal whose trigger is deleted through the
    /// real `delete_document` while pending (the deleted-source seeding order), then
    /// resolved reject-all by the desk.
    fn seed_deleted_trigger(conn: &mut Connection, id: &str, items: Vec<NewProposalItem>) {
        let tp = format!("notes/{id}_trig.md");
        let (trig, _) = seed_doc(conn, &tp, &[&format!("{id} trig")]);
        let (ev, _) = seed_doc(conn, &format!("notes/{id}_ev.md"), &[&format!("{id} ev")]);
        let ent = format!("ent_{id}");
        seed_entity(conn, &ent);
        let decisions: Vec<(String, bool)> = items.iter().map(|i| (i.id.clone(), false)).collect();
        seed_proposal(
            conn,
            PSeed {
                id,
                entity_id: Some(&ent),
                sources: vec![
                    (trig, ProposalSourceRole::Trigger),
                    (ev, ProposalSourceRole::Evidence),
                ],
                items,
            },
        );
        let tx = conn.transaction().unwrap();
        tauri_app_lib::db::queries::delete_document(&tx, &tp).unwrap();
        tx.commit().unwrap();
        let d: Vec<(&str, bool)> = decisions.iter().map(|(i, a)| (i.as_str(), *a)).collect();
        resolve(conn, id, &d, Some(DESKTOP_REVIEWER), true, false);
    }

    fn reason(pack: &Pack) -> (bool, Option<&str>) {
        (pack.promotable, pack.not_promotable_reason.as_deref())
    }

    /// Fixture for the #424 inspection-only rule: one anchored accepted fact
    /// plus one unanchored fact (evidence matches nothing), both submitted
    /// accepted, resolved by the desktop desk. The real commit skips the
    /// unanchored item and — since C2 — records its identity on the event.
    fn seed_pack_with_recorded_skip(conn: &mut Connection, id: &str) {
        let (doc, h) = seed_doc(conn, &format!("notes/{id}.md"), &["rs one", "rs two"]);
        let ent = format!("ent_{id}");
        seed_entity(conn, &ent);
        seed_proposal(
            conn,
            PSeed {
                id,
                entity_id: Some(&ent),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![
                    fact(&format!("{id}_new"), "a brand new fact", &[&h[0]]),
                    fact(&format!("{id}_na"), "an unanchored fact", &[NO_MATCH]),
                ],
            },
        );
        resolve(
            conn,
            id,
            &[(&format!("{id}_new"), true), (&format!("{id}_na"), true)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        pin_resolution(conn, id, T);
    }

    /// #424 (spec §3.2): a pack whose paired resolution event records a skip
    /// is INSPECTION-ONLY — never promotable — even when counts reconcile.
    /// Counts alone are not provenance; the event now carries identity, and
    /// the pack pairs the flagged item to the recorded skip.
    #[test]
    fn pack_with_recorded_skip_is_inspection_only_and_pairs_the_item() {
        let (_d, _db, mut conn) = brain();
        seed_pack_with_recorded_skip(&mut conn, "p_rskip");

        // C2 receipt: the paired event records the skip WITH identity.
        let skipped_raw: Option<String> = conn
            .query_row(
                "SELECT skipped_item_ids FROM llm_wiki_events
                  WHERE event_type IN ('approved','rejected')
                  ORDER BY created_at DESC, rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let skipped_raw = skipped_raw.expect("the resolution event must record the skipped item");
        assert!(
            skipped_raw.contains("p_rskip_na") && skipped_raw.contains("unanchored"),
            "the recorded skip names the flagged item with its reason class, got: {skipped_raw}"
        );

        let pack = pack_of(&conn, "p_rskip");
        assert_eq!(
            reason(&pack),
            (false, Some("recorded_skip_inspection_only")),
            "a pack whose event records a skip must be inspection-only"
        );

        // Spec §3.2 item 4 (RED test b): the harvest PAIRS the flagged item
        // to the recorded skip by identity, not just by count or by a
        // substring check on the raw event JSON.
        let pairs = pack.reconciliation.pair_flagged_items(&pack.items);
        assert_eq!(
            pairs,
            vec![PairedSkip {
                item_id: "p_rskip_na".to_string(),
                reason: "unanchored".to_string(),
                matched_flag: Some(FLAG_UNANCHORED.to_string()),
            }],
            "the recorded skip must pair to the flagged item by id with its reason class"
        );
    }

    /// Owner pin (spec §3.2 legacy fallback): a PRE-MIGRATION event row with
    /// `skipped_item_ids IS NULL` that still carries non-zero legacy skip
    /// counts in the summary must ALSO mark its pack inspection-only — NULL
    /// must never read as "zero skips" on historical rows.
    #[test]
    fn legacy_null_skip_ids_with_counts_stay_inspection_only() {
        let (_d, _db, mut conn) = brain();
        seed_pack_with_recorded_skip(&mut conn, "p_leg");

        // Simulate the pre-migration row shape: identity not yet recorded,
        // legacy summary counts still present.
        conn.execute(
            "UPDATE llm_wiki_events SET skipped_item_ids = NULL
              WHERE event_type IN ('approved','rejected')",
            [],
        )
        .unwrap();

        let pack = pack_of(&conn, "p_leg");
        assert_eq!(
            reason(&pack),
            (false, Some("recorded_skip_inspection_only")),
            "NULL skip ids with non-zero legacy counts must stay inspection-only"
        );
    }

    #[test]
    fn promotable_false_when_trigger_deleted() {
        let (_d, _db, mut conn) = brain();
        seed_deleted_trigger(&mut conn, "p_dt", vec![fact("dt_f", "a fact", &[NO_MATCH])]);
        let pack = pack_of(&conn, "p_dt");
        assert!(pack.reconciliation.reconciled);
        assert!(pack
            .sources
            .iter()
            .any(|s| s.role == "trigger" && s.deleted));
        assert_eq!(reason(&pack), (false, Some("no_live_trigger")));
    }

    #[test]
    fn promotable_false_when_zero_sources() {
        let (_d, _db, mut conn) = brain();
        let (doc, h) = seed_doc(&conn, "notes/t8_zero.md", &["zero text"]);
        seed_one(
            &mut conn,
            "p_zero",
            vec![fact("zero_f", "a fact", &[&h[0]])],
            doc,
        );
        // `insert_proposal` refuses zero sources; deleting the only source
        // document after the resolve leaves none at all (no deleted row).
        let tx = conn.transaction().unwrap();
        tauri_app_lib::db::queries::delete_document(&tx, "notes/t8_zero.md").unwrap();
        tx.commit().unwrap();
        let pack = pack_of(&conn, "p_zero");
        assert!(pack.sources.is_empty());
        assert!(pack.doc_hashes.is_empty());
        assert_eq!(reason(&pack), (false, Some("no_live_trigger")));
    }

    /// A trigger + evidence proposal with the given fact items, rejected.
    fn seed_trig_ev(conn: &mut Connection, id: &str, with_trigger_label: bool) {
        let (trig, ht) = seed_doc(conn, &format!("notes/{id}_t.md"), &[&format!("{id} t")]);
        let (ev, he) = seed_doc(conn, &format!("notes/{id}_e.md"), &[&format!("{id} e")]);
        let ent = format!("ent_{id}");
        seed_entity(conn, &ent);
        let mut items = vec![fact(
            &format!("{id}_ev"),
            &format!("{id} ev fact"),
            &[&he[0]],
        )];
        if with_trigger_label {
            items.push(fact(
                &format!("{id}_tr"),
                &format!("{id} tr fact"),
                &[&ht[0]],
            ));
        }
        let decisions: Vec<(String, bool)> = items.iter().map(|i| (i.id.clone(), false)).collect();
        seed_proposal(
            conn,
            PSeed {
                id,
                entity_id: Some(&ent),
                sources: vec![
                    (trig, ProposalSourceRole::Trigger),
                    (ev, ProposalSourceRole::Evidence),
                ],
                items,
            },
        );
        let d: Vec<(&str, bool)> = decisions.iter().map(|(i, a)| (i.as_str(), *a)).collect();
        resolve(conn, id, &d, Some(DESKTOP_REVIEWER), true, false);
    }

    #[test]
    fn promotable_requires_trigger_evidence() {
        let (_d, _db, mut conn) = brain();
        seed_trig_ev(&mut conn, "p_ev_only", false);
        seed_trig_ev(&mut conn, "p_ev_tr", true);
        let only = pack_of(&conn, "p_ev_only");
        assert_eq!(only.items[0].label_class.as_deref(), Some("leave_out"));
        assert_eq!(
            only.items[0].evidence_resolution[0].role.as_deref(),
            Some("evidence")
        );
        assert_eq!(reason(&only), (false, Some("no_trigger_evidence")));
        let both = pack_of(&conn, "p_ev_tr");
        assert_eq!(reason(&both), (true, None));
        assert_eq!(both.pack_version, 1);
        assert_eq!(both.doc_hashes.len(), 2);
    }

    #[test]
    fn promotable_false_when_no_fact_items() {
        let (_d, _db, mut conn) = brain();
        let (doc, _) = seed_doc(&conn, "notes/t8_edge.md", &["edge text"]);
        seed_one(&mut conn, "p_edge", vec![edge_item("edge_1")], doc);
        let pack = pack_of(&conn, "p_edge");
        assert!(pack.reconciliation.reconciled);
        assert_eq!(reason(&pack), (false, Some("no_fact_items")));
    }

    #[test]
    fn promotable_reason_order_is_fixed() {
        let (_d, _db, mut conn) = brain();
        // Fails all four: unreconciled (event moved away), deleted trigger,
        // no labelled item.
        seed_deleted_trigger(&mut conn, "p_all", vec![edge_item("all_e")]);
        pin_resolved(&conn, "p_all", T);
        pin_last_event(&conn, (T + 10) * 1000);
        let pack = pack_of(&conn, "p_all");
        assert_eq!(pack.reconciliation.event, "missing");
        assert_eq!(reason(&pack), (false, Some("unreconciled_commit_rejects")));
        // Reconciled; fails the last three.
        seed_deleted_trigger(&mut conn, "p_three", vec![edge_item("three_e")]);
        assert_eq!(
            reason(&pack_of(&conn, "p_three")),
            (false, Some("no_live_trigger"))
        );
        // Live trigger; fails the last two.
        let (doc, _) = seed_doc(&conn, "notes/t8_two.md", &["two text"]);
        seed_one(&mut conn, "p_two", vec![edge_item("two_e")], doc);
        assert_eq!(
            reason(&pack_of(&conn, "p_two")),
            (false, Some("no_fact_items"))
        );
    }

    // ---- --list / --out output and the orchestrator (§4.4) ----

    /// `run` against `db` with no vault configured. Returns the exit code
    /// and stdout. `CURATED_VAULT_ROOT` is cleared under the `temp_env`
    /// lock: `run` reads it on every `--out` (spec §6.2 step 5), so an
    /// ambient value or a parallel env test must not leak in.
    fn run_mode(db: &Path, mode: Mode, filter: Filter) -> (i32, String) {
        let cfg = TempDir::new().unwrap();
        let opts = HarvestOpts { mode, filter };
        let mut buf = Vec::new();
        let code = temp_env::with_var("CURATED_VAULT_ROOT", None::<&str>, || {
            run(
                &opts,
                db,
                &cfg.path().join("config.json"),
                cfg.path(),
                &mut buf,
            )
        })
        .unwrap();
        (code, String::from_utf8(buf).unwrap())
    }

    fn list(db: &Path, filter: Filter) -> (i32, String) {
        run_mode(db, Mode::List, filter)
    }

    fn fields(line: &str) -> Vec<&str> {
        line.split('\t').collect()
    }

    #[test]
    fn list_line_has_thirteen_tab_fields() {
        let (_d, db, mut conn) = brain();
        seed_trig_ev(&mut conn, "p_ln", true);
        pin_resolution(&conn, "p_ln", T);
        drop(conn);
        let (code, stdout) = list(&db, Filter::default());
        assert_eq!(code, 0);
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(lines.len(), 1);
        assert_eq!(
            fields(lines[0]),
            [
                "p_ln",
                "rejected",
                "2023-11-14T22:13:20Z",
                "desktop",
                "n",
                "2",
                "0",
                "2",
                "0",
                "0",
                "0",
                "paired",
                "y"
            ]
        );
    }

    #[test]
    fn list_output_leaks_no_path_text_reason_or_reviewer() {
        let (_d, db, mut conn) = brain();
        let (doc, h) = seed_doc(&conn, "notes/private_path.md", &["private chunk text"]);
        seed_entity(&conn, "ent_leak");
        seed_proposal(
            &conn,
            PSeed {
                id: "p_leak",
                entity_id: Some("ent_leak"),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![fact("leak_f", "a private fact body", &[&h[0]])],
            },
        );
        resolve_with_reason(
            &mut conn,
            "p_leak",
            &[("leak_f", false)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
            Some("secret reason text"),
        );
        seed_rejected(&mut conn, "p_acct", Some("alice"));
        pin_resolved(&conn, "p_leak", 1);
        pin_resolved(&conn, "p_acct", 2);
        drop(conn);
        for filter in [Filter::default(), agent_filter()] {
            let (code, stdout) = list(&db, filter);
            assert_eq!(code, 0);
            assert!(fields(stdout.lines().next().unwrap())[4] == "y");
            for needle in [
                "notes/",
                ".md",
                "private chunk",
                "private fact",
                "secret reason",
                DESKTOP_REVIEWER,
            ] {
                assert!(!stdout.contains(needle), "{needle} leaked: {stdout}");
            }
            assert!(!stdout.replace("p_acct", "").contains("alice"), "{stdout}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn out_writes_one_pack_per_proposal_with_modes() {
        use std::os::unix::fs::PermissionsExt;
        let (_d, db, mut conn) = brain();
        seed_rejected(&mut conn, "p_oa", Some(DESKTOP_REVIEWER));
        seed_rejected(&mut conn, "p_ob", Some(DESKTOP_REVIEWER));
        pin_resolved(&conn, "p_oa", 1);
        pin_resolved(&conn, "p_ob", 2);
        drop(conn);
        let (_root_guard, root) = clean_root();
        let dir = root.join("packs");
        let (code, stdout) = run_mode(&db, Mode::Out(dir.clone()), Filter::default());
        assert_eq!(code, 0);
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["p_oa.json", "p_ob.json"]);
        for name in &names {
            let path = dir.join(name);
            assert_eq!(mode(&path), 0o600, "{name}");
            let pack: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(pack["pack_version"], 1);
            assert_eq!(
                format!("{}.json", pack["proposal_id"].as_str().unwrap()),
                *name
            );
        }
        let lines: Vec<Vec<&str>> = stdout.lines().map(fields).collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(&lines[0][..2], ["p_oa", "p_oa.json"]);
        assert_eq!(&lines[1][..2], ["p_ob", "p_ob.json"]);
        assert!(lines
            .iter()
            .all(|l| l.len() == 3 && (l[2] == "y" || l[2] == "n")));
    }

    #[test]
    fn out_existing_pack_writes_nothing() {
        let (_d, db, mut conn) = brain();
        seed_rejected(&mut conn, "p_xa", Some(DESKTOP_REVIEWER));
        seed_rejected(&mut conn, "p_xb", Some(DESKTOP_REVIEWER));
        drop(conn);
        let (_root_guard, root) = clean_root();
        let dir = root.join("packs");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("p_xb.json"), "keep me").unwrap();
        let (code, stdout) = run_mode(&db, Mode::Out(dir.clone()), Filter::default());
        assert_eq!(code, 1);
        assert!(stdout.is_empty());
        assert!(!dir.join("p_xa.json").exists());
        assert_eq!(
            std::fs::read_to_string(dir.join("p_xb.json")).unwrap(),
            "keep me"
        );
    }

    #[test]
    fn harvest_list_and_out_keep_db_bytes_identical() {
        let (_d, db, mut conn) = brain();
        seed_trig_ev(&mut conn, "p_ro", true);
        drop(conn);
        let before = std::fs::read(&db).unwrap();
        let version = user_version(&db);
        assert_eq!(list(&db, Filter::default()).0, 0);
        assert_eq!(std::fs::read(&db).unwrap(), before);
        assert_eq!(user_version(&db), version);
        let (_root_guard, root) = clean_root();
        let (code, _) = run_mode(&db, Mode::Out(root.join("packs")), Filter::default());
        assert_eq!(code, 0);
        assert_eq!(std::fs::read(&db).unwrap(), before);
        assert_eq!(user_version(&db), version);
    }

    #[test]
    fn list_and_out_omit_null_reviewer_proposals() {
        let (_d, db, mut conn) = brain();
        seed_null_reviewer_pair(&mut conn);
        seed_rejected(&mut conn, "p_desk", Some(DESKTOP_REVIEWER));
        drop(conn);
        for filter in [Filter::default(), agent_filter()] {
            let (code, stdout) = list(&db, filter.clone());
            assert_eq!(code, 0);
            let ids: Vec<&str> = stdout.lines().map(|l| fields(l)[0]).collect();
            assert_eq!(ids, ["p_desk"]);
            let (_root_guard, root) = clean_root();
            let dir = root.join("packs");
            assert_eq!(run_mode(&db, Mode::Out(dir.clone()), filter).0, 0);
            let names: Vec<String> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            assert_eq!(names, ["p_desk.json"]);
        }
    }

    #[test]
    fn list_unverifiable_column_counts_items() {
        let (_d, db, mut conn) = brain();
        let (doc, h) = seed_doc(&conn, "notes/t9_unv.md", &["unv text"]);
        seed_one(
            &mut conn,
            "p_lu",
            vec![
                fact("lu_1", "empty hash one", &[""]),
                fact("lu_2", "no evidence", &[]),
                fact("lu_3", "anchored", &[&h[0]]),
            ],
            doc,
        );
        drop(conn);
        let (code, stdout) = list(&db, Filter::default());
        assert_eq!(code, 0);
        let f = fields(stdout.lines().next().unwrap());
        assert_eq!((f[7], f[9], f[10]), ("1", "2", "2"));
    }

    #[test]
    fn list_include_agent_reviews_shows_other_kind() {
        let (_d, db, mut conn) = brain();
        seed_three_reviewers(&mut conn);
        drop(conn);
        let (_, stdout) = list(&db, Filter::default());
        let rows: Vec<(String, String)> = stdout
            .lines()
            .map(|l| (fields(l)[0].to_string(), fields(l)[3].to_string()))
            .collect();
        assert_eq!(rows, [("p_desk".to_string(), "desktop".to_string())]);
        let (_, stdout) = list(&db, agent_filter());
        let rows: Vec<(&str, &str)> = stdout
            .lines()
            .map(|l| (fields(l)[0], fields(l)[3]))
            .collect();
        assert_eq!(
            rows,
            [
                ("p_desk", "desktop"),
                ("p_alice", "other"),
                ("p_tessera", "other")
            ]
        );
        let scrubbed = stdout.replace("p_alice", "").replace("p_tessera", "");
        assert!(!scrubbed.contains("alice") && !scrubbed.contains("tessera"));
    }

    // ---- end-to-end loop on temp-dir corpora (nothing committed) ----

    /// The leave-out gate's normalization (case + whitespace), for the
    /// spec §5.3 substring rule the drafted fixture must meet.
    #[cfg(unix)]
    fn e2e_normalize(s: &str) -> String {
        s.split_whitespace()
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[cfg(unix)]
    fn e2e_sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// The `HARVESTED.json` allow-list (spec §5.2).
    #[cfg(unix)]
    const E2E_ALLOW_LIST: [&str; 8] = [
        "decision",
        "doc_hashes",
        "doc_sha256",
        "harvested_at",
        "labels_sha256",
        "name",
        "redacted",
        "source",
    ];

    /// Test-only draft of `hv_NNN/` from a pack, following spec §5.4 steps
    /// 3, 5 and 7: `doc.md` from the first live trigger source's chunks in
    /// `position` order; labels from items with a `label_class`, no
    /// `system_flag`, and evidence resolving into that trigger, whose
    /// effective body `doc.md` holds (never an invented phrase);
    /// `HARVESTED.json` with the eight allow-listed keys only.
    #[cfg(unix)]
    fn e2e_draft_fixture(pack: &serde_json::Value, out: &Path, name: &str) {
        // Step 3: the first live trigger source, chunks in position order.
        let sources = pack["sources"].as_array().unwrap();
        let trigger = sources
            .iter()
            .position(|s| s["role"] == "trigger" && s["deleted"] == false)
            .expect("a promotable pack has a live trigger");
        let mut chunks: Vec<&serde_json::Value> = sources[trigger]["chunks"]
            .as_array()
            .unwrap()
            .iter()
            .collect();
        chunks.sort_by_key(|c| c["position"].as_i64().unwrap());
        let texts: Vec<&str> = chunks.iter().map(|c| c["text"].as_str().unwrap()).collect();
        let doc = format!("{}\n", texts.join("\n\n"));
        let norm_doc = e2e_normalize(&doc);
        // Step 5: labels from items with a label_class, no system_flag, and
        // evidence resolving into the trigger. Step 6: drop a candidate
        // whose phrase `doc.md` does not hold.
        let mut labels = Vec::new();
        for item in pack["items"].as_array().unwrap() {
            let Some(class) = item["label_class"].as_str() else {
                continue;
            };
            if !item["system_flag"].is_null() {
                continue;
            }
            let into_trigger = item["evidence_resolution"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["source_index"].as_u64() == Some(trigger as u64));
            if !into_trigger {
                continue;
            }
            let body = item["edited_payload"]["body"]
                .as_str()
                .or_else(|| item["payload"]["body"].as_str())
                .unwrap_or_default();
            let phrase = body.trim().trim_end_matches('.');
            if phrase.is_empty() || !norm_doc.contains(&e2e_normalize(phrase)) {
                continue;
            }
            labels.push(serde_json::json!({
                "id": format!("L{}", labels.len() + 1),
                "class": class,
                "key_phrases": [phrase],
            }));
        }
        let labels_text =
            serde_json::to_string_pretty(&serde_json::json!({ "labels": labels })).unwrap();
        // Step 7: the eight allow-listed keys, `source` exactly "harvested".
        let meta = serde_json::json!({
            "name": name,
            "source": "harvested",
            "decision": pack["status"],
            "doc_hashes": pack["doc_hashes"],
            "redacted": true,
            "harvested_at": "2026-12-01",
            "doc_sha256": e2e_sha256(doc.as_bytes()),
            "labels_sha256": e2e_sha256(labels_text.as_bytes()),
        });
        let dir = out.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("doc.md"), &doc).unwrap();
        std::fs::write(dir.join("labels.json"), &labels_text).unwrap();
        std::fs::write(
            dir.join("HARVESTED.json"),
            serde_json::to_string_pretty(&meta).unwrap(),
        )
        .unwrap();
    }

    /// End-to-end loop (tools side): seed a scratch brain, harvest it with
    /// `--list` and `--out`, draft `hv_001/` from the pack in a temp dir,
    /// and check it against spec §5.2-§5.3. All text is invented in-test.
    /// Unix-only, like the other mode-checking test (fix R15): it imports
    /// `PermissionsExt` to assert the pack's 0600 mode.
    #[test]
    #[cfg(unix)]
    fn harvest_e2e_pack_drafts_valid_fixture() {
        use std::os::unix::fs::PermissionsExt;
        let (_d, db, mut conn) = brain();
        // 1-2. One trigger document, five invented paragraphs. The doc hash
        // is a content sha256, as real ingest writes, so no path leaks into
        // `doc_hashes`. Chunk hashes are real.
        let path = "notes/e2e_trigger_note.md";
        let paras = [
            "Project Larkspur keeps every build artifact in one shared cache.",
            "The nightly job compacts the shard index before dawn.",
            "Reviewers sign off on schema changes during the Thursday sync.",
            "Old snapshots are pruned after thirty days.",
            "The staging mirror refreshes every four hours.",
        ];
        conn.execute(
            "INSERT INTO documents (path, hash, tier, status) VALUES (?1, ?2, 'user_doc', 'indexed')",
            rusqlite::params![path, e2e_sha256(paras.join("\n\n").as_bytes())],
        )
        .unwrap();
        let doc = conn.last_insert_rowid();
        let mut h = Vec::new();
        for (pos, text) in paras.iter().enumerate() {
            let hash = tauri_app_lib::db::chunk_hash::compute_chunk_hash(text, path, pos);
            conn.execute(
                "INSERT INTO chunks (doc_id, chunk_text, position, content_hash) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![doc, text, pos as i64, hash],
            )
            .unwrap();
            h.push(hash);
        }
        // 3. One proposal on a real entity, three anchored fact items.
        let id = "p_e2e_loop";
        seed_entity(&conn, "ent_e2e_loop");
        seed_proposal(
            &conn,
            PSeed {
                id,
                entity_id: Some("ent_e2e_loop"),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![
                    fact(
                        "e2e_keep",
                        "The staging mirror refreshes every four hours.",
                        &[&h[4]],
                    ),
                    fact(
                        "e2e_leave_a",
                        "The nightly job compacts the shard index.",
                        &[&h[1]],
                    ),
                    fact(
                        "e2e_leave_b",
                        "Old snapshots are pruned after thirty days.",
                        &[&h[3]],
                    ),
                ],
            },
        );
        // 4. Desk resolve: accept one, reject two. Pin time (raw SQL for time).
        resolve(
            &mut conn,
            id,
            &[
                ("e2e_keep", true),
                ("e2e_leave_a", false),
                ("e2e_leave_b", false),
            ],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
        pin_resolution(&conn, id, T);
        drop(conn);

        // 5. `--list`: one line, reconciliation paired, promotable y.
        let (code, stdout) = list(&db, Filter::default());
        assert_eq!(code, 0);
        let lines: Vec<Vec<&str>> = stdout.lines().map(fields).collect();
        assert_eq!(lines.len(), 1, "{stdout}");
        assert_eq!(lines[0][0], id);
        assert_eq!(lines[0][11], "paired", "{stdout}");
        assert_eq!(lines[0][12], "y", "{stdout}");

        // 6. `--out` to a fresh dir outside every git tree: one 0600 pack.
        let (_root_guard, root) = clean_root();
        let packs = root.join("packs");
        let (code, _) = run_mode(&db, Mode::Out(packs.clone()), Filter::default());
        assert_eq!(code, 0);
        let pack_path = packs.join(format!("{id}.json"));
        assert_eq!(
            std::fs::metadata(&pack_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let pack: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&pack_path).unwrap()).unwrap();
        assert_eq!(pack["promotable"], true);

        // 7. Draft `hv_001/` in a second temp dir.
        let corpus = TempDir::new().unwrap();
        e2e_draft_fixture(&pack, corpus.path(), "hv_001");
        let fx = corpus.path().join("hv_001");
        let doc_md = std::fs::read(fx.join("doc.md")).unwrap();
        let labels_json = std::fs::read(fx.join("labels.json")).unwrap();
        let meta_json = std::fs::read(fx.join("HARVESTED.json")).unwrap();

        // 8. The spec §5.2-§5.3 checks.
        let body = e2e_normalize(std::str::from_utf8(&doc_md).unwrap());
        let labels: serde_json::Value = serde_json::from_slice(&labels_json).unwrap();
        let labels = labels["labels"].as_array().unwrap();
        for l in labels {
            for p in l["key_phrases"].as_array().unwrap() {
                let p = e2e_normalize(p.as_str().unwrap());
                assert!(body.contains(&p), "phrase {p:?} must be in doc.md");
            }
        }
        let classes: Vec<&str> = labels
            .iter()
            .map(|l| l["class"].as_str().unwrap())
            .collect();
        assert!(classes.contains(&"leave_out"), "{classes:?}");
        assert!(classes.contains(&"keep"), "{classes:?}");
        assert_eq!(classes.len(), 3, "{classes:?}");
        let meta: serde_json::Value = serde_json::from_slice(&meta_json).unwrap();
        let mut keys: Vec<&str> = meta
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, E2E_ALLOW_LIST);
        assert_eq!(meta["source"], "harvested");
        assert_eq!(meta["redacted"], true);
        assert_eq!(meta["doc_hashes"], pack["doc_hashes"]);
        assert_eq!(meta["doc_sha256"], e2e_sha256(&doc_md).as_str());
        assert_eq!(meta["labels_sha256"], e2e_sha256(&labels_json).as_str());
        for (file, bytes) in [
            ("doc.md", &doc_md),
            ("labels.json", &labels_json),
            ("HARVESTED.json", &meta_json),
        ] {
            let text = std::str::from_utf8(bytes).unwrap();
            assert!(!text.contains(id), "{file} holds the proposal_id");
            assert!(!text.contains(path), "{file} holds a source path");
            assert!(
                !text.contains("e2e_trigger_note"),
                "{file} holds a source path"
            );
            assert!(
                !text.contains(DESKTOP_REVIEWER),
                "{file} holds the reviewer"
            );
        }
        // 9. Every file lives under temp dirs dropped at test end.
    }

    // ---- Fix R1: guard step 5 fails closed on an unreadable config ----

    /// R1 (review S1): a config file that EXISTS but whose vault root
    /// cannot be read refuses `--out` with exit 1, before the database
    /// opens; a missing config keeps the E3 reading (step 5 skips).
    #[test]
    fn out_refuses_when_config_exists_but_vault_unreadable() {
        let (_d, db, mut conn) = brain();
        seed_rejected(&mut conn, "p_cfg", Some(DESKTOP_REVIEWER));
        drop(conn);
        let cfg = TempDir::new().unwrap();
        let corrupt = cfg.path().join("config.json");
        std::fs::write(&corrupt, "{ this is not json").unwrap();
        let refusal = guard_vault_root(&corrupt).expect_err("corrupt config must refuse");
        assert_eq!(refusal.rule, GuardRule::VaultUnreadable);
        assert_eq!(refusal.ancestor, corrupt);
        let msg = refusal.to_string();
        assert!(msg.contains("outside-vault"), "{msg}");
        assert!(msg.contains("vault root unreadable"), "{msg}");
        assert!(
            msg.contains("cannot verify the pack is outside it"),
            "{msg}"
        );

        let (_root_guard, root) = clean_root();
        let dir = root.join("packs");
        let bytes_before = std::fs::read(&db).unwrap();
        let opts = HarvestOpts {
            mode: Mode::Out(dir.clone()),
            filter: Filter::default(),
        };
        let mut buf = Vec::new();
        let code = temp_env::with_var("CURATED_VAULT_ROOT", None::<&str>, || {
            run(&opts, &db, &corrupt, cfg.path(), &mut buf)
        });
        assert_eq!(code.unwrap(), 1);
        assert!(buf.is_empty());
        assert!(!dir.exists(), "nothing written");
        assert_eq!(std::fs::read(&db).unwrap(), bytes_before);

        // No config file: the recorded E3 reading, step 5 skips.
        let absent = cfg.path().join("absent.json");
        assert_eq!(guard_vault_root(&absent), Ok(None));
        let mut buf = Vec::new();
        let code = temp_env::with_var("CURATED_VAULT_ROOT", None::<&str>, || {
            run(&opts, &db, &absent, cfg.path(), &mut buf)
        });
        assert_eq!(code.unwrap(), 0);
        assert!(dir.join("p_cfg.json").exists());
    }

    // ---- Issue #420 item 1: guard step 5 also checks CURATED_VAULT_ROOT ----

    /// Issue #420 item 1 (spec §6.2 step 5, Rev 7): `ct watch` takes its
    /// vault root from `CURATED_VAULT_ROOT`, so step 5 refuses `--out`
    /// inside that root too, with or without a config vault. An env root
    /// that does not canonicalize refuses (fail closed). An empty or unset
    /// value means no env root.
    #[test]
    fn out_refuses_inside_env_vault_root() {
        let (_d, db, mut conn) = brain();
        seed_rejected(&mut conn, "p_env", Some(DESKTOP_REVIEWER));
        drop(conn);
        let cfg = TempDir::new().unwrap();
        let absent = cfg.path().join("absent.json");
        let (_root_guard, root) = clean_root();
        let env_vault = root.join("env-vault");
        let cfg_vault = root.join("cfg-vault");
        std::fs::create_dir_all(&env_vault).unwrap();
        std::fs::create_dir_all(&cfg_vault).unwrap();
        let env_str = env_vault.display().to_string();
        let out = |dir: &Path| HarvestOpts {
            mode: Mode::Out(dir.to_path_buf()),
            filter: Filter::default(),
        };
        let bytes_before = std::fs::read(&db).unwrap();

        // Env-only root, no config vault: `--out` inside it refuses.
        let dir = env_vault.join("packs");
        temp_env::with_var("CURATED_VAULT_ROOT", Some(&env_str), || {
            // The env root run resolves is the fixture root (Rev 7 fold).
            assert_eq!(
                guard_env_vault_root().unwrap(),
                Some(env_vault.canonicalize().unwrap())
            );
            let mut buf = Vec::new();
            assert_eq!(
                run(&out(&dir), &db, &absent, cfg.path(), &mut buf).unwrap(),
                1
            );
            assert!(buf.is_empty());
        });
        assert!(!dir.exists(), "nothing written");
        assert_eq!(std::fs::read(&db).unwrap(), bytes_before);
        // The refusal names the step-5 rule and the env root.
        let msg = check_out_dir(&dir, cfg.path(), Some(&env_vault))
            .unwrap_err()
            .to_string();
        assert!(msg.contains("outside-vault"), "{msg}");
        assert!(msg.contains(&env_str), "{msg}");

        // Both roots set: containment in either one refuses.
        let with_cfg = cfg.path().join("config.json");
        tauri_app_lib::vault::VaultConfig::new(with_cfg.clone())
            .set_vault_path(&cfg_vault.display().to_string())
            .unwrap();
        let in_cfg = cfg_vault.join("packs");
        temp_env::with_var("CURATED_VAULT_ROOT", Some(&env_str), || {
            for target in [&dir, &in_cfg] {
                let mut buf = Vec::new();
                assert_eq!(
                    run(&out(target), &db, &with_cfg, cfg.path(), &mut buf).unwrap(),
                    1,
                    "{}",
                    target.display()
                );
            }
        });
        assert!(!dir.exists() && !in_cfg.exists(), "nothing written");
        // The multi-root assembly names the containing root, whichever it is.
        let roots: [&Path; 2] = [&cfg_vault, &env_vault];
        for (target, vault) in [(&dir, &env_vault), (&in_cfg, &cfg_vault)] {
            let r = check_out_dir_roots(target, cfg.path(), &roots).unwrap_err();
            assert_eq!(r.rule, GuardRule::InsideVault, "{}", target.display());
            assert_eq!(&r.ancestor, vault);
            let msg = r.to_string();
            assert!(msg.contains("outside-vault"), "{msg}");
            assert!(msg.contains(&vault.display().to_string()), "{msg}");
        }
        assert!(check_out_dir_roots(&root.join("packs"), cfg.path(), &roots).is_ok());

        // A relative env root fails closed (T3 MINOR-1), even one that
        // resolves here: "." names this process's cwd, not `ct watch`'s.
        let packs = root.join("packs");
        temp_env::with_var("CURATED_VAULT_ROOT", Some("."), || {
            let r = guard_env_vault_root().expect_err("a relative env root must refuse");
            assert_eq!(r.0.rule, GuardRule::Uncanonical);
            assert_eq!(r.0.ancestor, PathBuf::from("."));
            let msg = r.to_string();
            for needle in ["canonical-ancestor", "CURATED_VAULT_ROOT=.", "absolute"] {
                assert!(msg.contains(needle), "{msg:?} must name {needle:?}");
            }
            let mut buf = Vec::new();
            assert_eq!(
                run(&out(&packs), &db, &absent, cfg.path(), &mut buf).unwrap(),
                1
            );
            assert!(buf.is_empty());
        });
        assert!(!packs.exists(), "nothing written");

        // An env root that does not canonicalize fails closed.
        let missing = root.join("no-such-vault").display().to_string();
        let elsewhere = root.join("packs");
        temp_env::with_var("CURATED_VAULT_ROOT", Some(&missing), || {
            let r = guard_env_vault_root().expect_err("an unresolvable env root must refuse");
            assert_eq!(r.0.rule, GuardRule::Uncanonical);
            assert_eq!(r.0.ancestor, PathBuf::from(&missing));
            let msg = r.to_string();
            assert!(
                msg.contains(&format!("CURATED_VAULT_ROOT={missing}")),
                "{msg}"
            );
            let mut buf = Vec::new();
            assert_eq!(
                run(&out(&elsewhere), &db, &absent, cfg.path(), &mut buf).unwrap(),
                1
            );
            assert!(buf.is_empty());
        });
        assert!(!elsewhere.exists(), "nothing written");

        // Empty or unset: no env root, behavior unchanged.
        for value in [Some(""), None] {
            temp_env::with_var("CURATED_VAULT_ROOT", value, || {
                let mut buf = Vec::new();
                assert_eq!(
                    run(&out(&dir), &db, &absent, cfg.path(), &mut buf).unwrap(),
                    0
                );
            });
            assert!(dir.join("p_env.json").exists(), "{value:?}");
            std::fs::remove_dir_all(&dir).unwrap();
        }

        // Positive control (T4 MINOR-3): the both-roots refusals above must
        // be containment, not a config-load failure (`run` also returns 1
        // when the config read fails). The same setup -- with_cfg loaded,
        // env root set -- must harvest cleanly just outside both roots.
        temp_env::with_var("CURATED_VAULT_ROOT", Some(&env_str), || {
            let ok_target = root.join("packs");
            let mut buf = Vec::new();
            assert_eq!(
                run(&out(&ok_target), &db, &with_cfg, cfg.path(), &mut buf).unwrap(),
                0,
                "the same setup outside both roots must harvest cleanly"
            );
            assert!(
                ok_target.join("p_env.json").exists(),
                "the positive control must actually write the pack"
            );
        });
    }

    // ---- Fix R7: UTF-8-safe count parsing ----

    /// R7: a multibyte character right before the count must not slice
    /// inside a UTF-8 sequence.
    #[test]
    fn parse_count_is_utf8_safe() {
        assert_eq!(
            parse_count("Zoë3 duplicate fact(s) skipped", PHRASE_DUPLICATES),
            Some(3)
        );
        assert_eq!(
            parse_count(
                "entity Zoë: 12 unanchored fact(s) skipped",
                PHRASE_UNANCHORED
            ),
            Some(12)
        );
        assert_eq!(
            parse_count("Zoë duplicate fact(s) skipped", PHRASE_DUPLICATES),
            None
        );
    }

    // ---- Fix R10: schema-gate lookup failure is not "missing" ----

    /// R10: a corrupt database fails closed with a lookup error that names
    /// the query target and carries the SQLite error, without the migrate
    /// remedy; a truly missing object keeps the `Missing` arm.
    #[test]
    fn harvest_schema_gate_lookup_failure_is_not_missing() {
        let dir = TempDir::new().unwrap();
        let db = dir.path().join("brain.db");
        std::fs::write(&db, vec![0x5au8; 8192]).unwrap();
        let before = std::fs::read(&db).unwrap();
        let err = gate_result(&db).expect_err("a corrupt database must refuse");
        let SchemaGateError::Lookup { target, error } = &err else {
            panic!("expected a lookup failure, got {err}");
        };
        assert_eq!(target, REQUIRED_TABLES[0]);
        assert!(!error.is_empty());
        let msg = err.to_string();
        assert!(msg.contains(REQUIRED_TABLES[0]), "{msg}");
        assert!(msg.contains(error.as_str()), "{msg}");
        assert!(!msg.contains("migrate"), "{msg}");
        assert_eq!(std::fs::read(&db).unwrap(), before, "bytes changed");

        // The exit contract is unchanged: `run` exits 1.
        let opts = HarvestOpts {
            mode: Mode::List,
            filter: Filter::default(),
        };
        let mut buf = Vec::new();
        let code = run(
            &opts,
            &db,
            &dir.path().join("config.json"),
            dir.path(),
            &mut buf,
        );
        assert_eq!(code.unwrap(), 1);
        assert!(buf.is_empty());

        // A missing object still reports `Missing`.
        let (_d, db) = scratch_brain();
        mutate(&db, "DROP TABLE llm_wiki_events");
        assert!(matches!(gate_result(&db), Err(SchemaGateError::Missing(_))));
    }

    // ---- Fix R11: DESKTOP_REVIEWER drift guard ----

    /// R11: `DESKTOP_REVIEWER` re-states the private constant in
    /// `src-tauri/src/proposals_api.rs` (its module is private, so it cannot
    /// be imported). A rename or value change there fails this test loudly.
    #[test]
    fn desktop_reviewer_matches_proposals_api() {
        let src = include_str!("../../src-tauri/src/proposals_api.rs");
        let line = format!("pub const DESKTOP_REVIEWER: &str = \"{DESKTOP_REVIEWER}\";");
        assert!(
            src.lines().any(|l| l.trim() == line),
            "src-tauri/src/proposals_api.rs no longer holds `{line}`; update \
             harvest::DESKTOP_REVIEWER and the default scope with it"
        );
    }

    // ---- Fix R16: agent-tier reviews are never promotable ----

    /// R16 (spec §4.1): a fixture built from an agent-tier review must not
    /// be promoted. With `--include-agent-reviews` the pack is exported for
    /// inspection, but `promotable` is false with `agent_tier_review`, and
    /// `--list` prints `n`. The desktop sibling stays promotable.
    #[test]
    fn agent_tier_review_pack_is_not_promotable() {
        let (_d, db, mut conn) = brain();
        // Pin each resolution right after its own resolve (the pin targets
        // the latest event).
        seed_rejected(&mut conn, "p_desk_r16", Some(DESKTOP_REVIEWER));
        pin_resolution(&conn, "p_desk_r16", T);
        seed_rejected(&mut conn, "p_agent_r16", Some("alice"));
        pin_resolution(&conn, "p_agent_r16", T + 10);
        let desk = build_pack(&conn, &row_of(&conn, "p_desk_r16")).unwrap();
        assert!(desk.promotable, "{:?}", desk.not_promotable_reason);
        let agent = build_pack(&conn, &row_of(&conn, "p_agent_r16")).unwrap();
        assert!(!agent.promotable);
        assert_eq!(
            agent.not_promotable_reason.as_deref(),
            Some("agent_tier_review")
        );
        drop(conn);
        let (code, stdout) = list(&db, agent_filter());
        assert_eq!(code, 0);
        let lines: Vec<Vec<&str>> = stdout.lines().map(fields).collect();
        assert_eq!(lines.len(), 2, "{stdout}");
        let by_id = |id: &str| lines.iter().find(|l| l[0] == id).unwrap().clone();
        assert_eq!(by_id("p_desk_r16")[12], "y", "{stdout}");
        assert_eq!(by_id("p_agent_r16")[3], "other", "{stdout}");
        assert_eq!(by_id("p_agent_r16")[12], "n", "{stdout}");
    }

    // ---- Fix R14: packs are written through a sibling temp file ----

    /// R14: each pack is written to `.<id>.json.<pid>.partial` (0600) and
    /// hard-linked into place, so a crash mid-write never leaves a truncated
    /// pack under the final name. A stale temp under THIS run's own temp
    /// name (possible via pid reuse after a crash) is replaced and gone
    /// afterwards; a DIFFERENT pid's temp is left untouched (run 7 CR6).
    /// The spec §4.4 refusal of an existing final pack is unchanged
    /// (`out_existing_pack_writes_nothing`).
    #[test]
    #[cfg(unix)]
    fn out_writes_through_temp_and_replaces_same_pid_temp() {
        use std::os::unix::fs::PermissionsExt;
        let (_d, db, mut conn) = brain();
        seed_rejected(&mut conn, "p_tmp", Some(DESKTOP_REVIEWER));
        drop(conn);
        let (_root_guard, root) = clean_root();
        let dir = root.join("packs");
        std::fs::create_dir(&dir).unwrap();
        let stale = dir.join(temp_name("p_tmp.json"));
        std::fs::write(&stale, "truncated half-pack from a crashed run").unwrap();
        std::fs::set_permissions(&stale, std::fs::Permissions::from_mode(0o644)).unwrap();
        let other_pid = dir.join(".p_tmp.json.999999.partial");
        std::fs::write(&other_pid, "another run's in-flight temp").unwrap();
        let (code, _) = run_mode(&db, Mode::Out(dir.clone()), Filter::default());
        assert_eq!(code, 0);
        assert!(!stale.exists(), "the same-pid temp must be renamed away");
        assert!(
            other_pid.exists(),
            "another pid's temp must be left untouched"
        );
        let pack_path = dir.join("p_tmp.json");
        let pack: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&pack_path).unwrap()).unwrap();
        assert_eq!(pack["proposal_id"], "p_tmp");
        assert_eq!(
            std::fs::metadata(&pack_path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        // The run's own temp is gone; another live run's per-pid temp
        // legitimately coexists (run 7 CR6: temps are never cross-pid).
        assert_eq!(names, [".p_tmp.json.999999.partial", "p_tmp.json"]);
    }

    // ---- Fix R6: reconcile follows the entity redirect chain ----

    /// Raw SQL: a redirect row is written by the merge pass, which this
    /// test does not drive; inserting the row is the only way to reach a
    /// merged-away entity in a unit seed (test-seed rule: raw SQL only for a
    /// state the real API cannot reach).
    fn redirect(conn: &Connection, from: &str, to: &str) {
        conn.execute(
            "INSERT INTO entity_redirects (entity_id, merged_into, created_at) VALUES (?1, ?2, 0)",
            [from, to],
        )
        .unwrap();
    }

    /// One trigger doc + one reject-all desk resolution on `ent`.
    fn seed_reject_all_on(conn: &mut Connection, id: &str, ent: &str) {
        let (doc, h) = seed_doc(conn, &format!("notes/{id}.md"), &[&format!("{id} text")]);
        seed_proposal(
            conn,
            PSeed {
                id,
                entity_id: Some(ent),
                sources: vec![(doc, ProposalSourceRole::Trigger)],
                items: vec![fact(&format!("{id}_f1"), &format!("{id} fact"), &[&h[0]])],
            },
        );
        resolve(
            conn,
            id,
            &[(&format!("{id}_f1"), false)],
            Some(DESKTOP_REVIEWER),
            true,
            false,
        );
    }

    /// R6 (MAJOR): a proposal naming a merged-away entity has its event
    /// written under the survivor (`commit.rs` resolves the id before the
    /// event), while `curated_proposals.entity_id` keeps the old id. The
    /// harvest pairs on every id of the redirect chain, so the pack is
    /// `paired` and reconciled, not `missing`. A merge AFTER the resolution
    /// (event under the old id, chain old → new) pairs too.
    #[test]
    fn reconcile_follows_entity_redirect_chain() {
        let (_d, _db, mut conn) = brain();
        // Merged before the resolution: event under the survivor.
        seed_entity(&conn, "ent_r6_old");
        seed_entity(&conn, "ent_r6_new");
        redirect(&conn, "ent_r6_old", "ent_r6_new");
        seed_reject_all_on(&mut conn, "p_r6_before", "ent_r6_old");
        pin_resolution(&conn, "p_r6_before", T);
        let stored: String = conn
            .query_row(
                "SELECT entity_id FROM curated_proposals WHERE id = 'p_r6_before'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            stored, "ent_r6_old",
            "the stored id keeps the merged-away id"
        );
        let (_, rec) = reconciled(&conn, "p_r6_before");
        assert_eq!(rec.event, "paired");
        assert!(rec.reconciled);
        assert_eq!(rec.event_duplicates, Some(0));
        assert_eq!(rec.event_unanchored, Some(0));

        // Merged after the resolution: event under the old id.
        seed_entity(&conn, "ent_r6_b_old");
        seed_entity(&conn, "ent_r6_b_new");
        seed_reject_all_on(&mut conn, "p_r6_after", "ent_r6_b_old");
        pin_resolution(&conn, "p_r6_after", T + 10);
        redirect(&conn, "ent_r6_b_old", "ent_r6_b_new");
        let (_, rec) = reconciled(&conn, "p_r6_after");
        assert_eq!(rec.event, "paired");
        assert!(rec.reconciled);
    }

    /// R6 guard: a redirect cycle never loops; the walk stops.
    #[test]
    fn redirect_chain_walk_stops_on_cycle() {
        let (_d, _db, conn) = brain();
        redirect(&conn, "ent_c1", "ent_c2");
        redirect(&conn, "ent_c2", "ent_c1");
        let ids = redirect_chain_ids(&conn, "ent_c1").unwrap();
        assert_eq!(ids, ["ent_c1", "ent_c2"]);
        assert_eq!(redirect_chain_ids(&conn, "ent_none").unwrap(), ["ent_none"]);
    }

    // ---- Fix R19: step 3 fails closed when canonicalize fails ----

    /// R19: spec §6.2 step 3 needs the canonical ancestor. When it cannot
    /// be resolved (vanished mid-guard, symlink loop), the guard refuses
    /// instead of walking the raw path.
    #[test]
    fn path_guard_refuses_when_ancestor_does_not_canonicalize() {
        let (_root_guard, root) = clean_root();
        let target = root.join("packs");
        let refusal = check_out_dir_with(&target, &root, None, |_| {
            Err(std::io::Error::from(std::io::ErrorKind::NotFound))
        })
        .expect_err("an uncanonical ancestor must refuse");
        assert_eq!(refusal.rule, GuardRule::Uncanonical);
        assert_eq!(refusal.ancestor, root);
        let msg = refusal.to_string();
        assert!(msg.contains("canonical-ancestor"), "{msg}");
        assert!(!target.exists());
        // The real canonicalize still accepts the clean temp dir.
        assert!(check_out_dir(&target, &root, None).is_ok());
    }

    // ---- Fix R17: publishing never replaces an existing pack ----

    /// R17 (owner R14 ruling: manual scrubbing is never clobbered): a file
    /// that appears at the target path after the pre-check makes publishing
    /// fail with `AlreadyExists`; the file stays byte-identical, no temp is
    /// left, and `run` maps it to exit 1.
    #[test]
    fn publish_refuses_a_pack_that_appeared_after_precheck() {
        let (_root_guard, root) = clean_root();
        let target = root.join("p_race.json");
        std::fs::write(&target, "manual scrub in progress").unwrap();
        let err = write_pack_file(&target, b"{\"new\":true}").expect_err("must not replace");
        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "manual scrub in progress"
        );
        assert!(
            !root.join(temp_name("p_race.json")).exists(),
            "temp removed"
        );
        let names: Vec<String> = std::fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, ["p_race.json"]);
    }

    // ---- Fix R18: a failed run removes the packs it wrote ----

    /// R18: when publishing pack k fails, the packs this run wrote (1..k-1)
    /// are removed best-effort and named in the error, so a rerun starts
    /// clean; pre-existing entries are never touched. The failure is forced
    /// by a pre-existing directory at pack 3's temp path.
    #[test]
    fn failed_publish_removes_this_runs_packs() {
        let (_root_guard, root) = clean_root();
        let blocker = root.join(temp_name("p_c.json"));
        std::fs::create_dir(&blocker).unwrap();
        let jobs: Vec<(String, PathBuf, Vec<u8>)> = ["p_a", "p_b", "p_c"]
            .iter()
            .map(|id| {
                (
                    format!("{id}.json"),
                    root.join(format!("{id}.json")),
                    b"{}".to_vec(),
                )
            })
            .collect();
        let msg = write_all_packs(&jobs).expect_err("pack 3 must fail");
        assert!(msg.contains("p_c.json"), "{msg}");
        assert!(
            msg.contains("p_a.json") && msg.contains("p_b.json"),
            "the error names the removed packs: {msg}"
        );
        assert!(!root.join("p_a.json").exists());
        assert!(!root.join("p_b.json").exists());
        assert!(blocker.is_dir(), "a pre-existing entry is never touched");

        // Through `run`: exit 1, no stdout line, nothing left but the blocker.
        let (_d, db, mut conn) = brain();
        for (i, id) in ["p_a", "p_b", "p_c"].iter().enumerate() {
            seed_rejected(&mut conn, id, Some(DESKTOP_REVIEWER));
            pin_resolved(&conn, id, i as i64 + 1);
        }
        drop(conn);
        let (code, stdout) = run_mode(&db, Mode::Out(root.clone()), Filter::default());
        assert_eq!(code, 1);
        assert!(stdout.is_empty(), "{stdout}");
        let names: Vec<String> = std::fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, [temp_name("p_c.json")]);
    }

    // ---- Fix R24: the vault side of step 5 fails closed too ----

    /// R24 (T4-6): a configured vault root that does not canonicalize (a
    /// missing vault, possibly under a symlinked parent, defeats the prefix
    /// match) refuses like the target side (R19), naming the vault path.
    #[test]
    fn path_guard_refuses_when_vault_does_not_canonicalize() {
        let (_root_guard, root) = clean_root();
        let target = root.join("packs");
        let vault = root.join("no-such-vault");
        let refusal = check_out_dir(&target, &root, Some(&vault))
            .expect_err("an uncanonical vault root must refuse");
        assert_eq!(refusal.rule, GuardRule::Uncanonical);
        assert_eq!(refusal.ancestor, vault);
        assert!(refusal.to_string().contains("canonical-ancestor"));
        assert!(!target.exists());
    }

    // ---- Fix R23: a hard-link publish failure names its cause ----

    /// R23 (T4-5): a hard-link failure other than `AlreadyExists` (a
    /// filesystem without hard links — FAT/exFAT, some network mounts, which
    /// return EPERM — or a cross-device link) names the cause plainly; it
    /// stays an error (fail closed). `AlreadyExists` passes through
    /// unchanged for the R17 refusal.
    #[test]
    fn publish_error_names_missing_hard_link_support() {
        for raw in [1, 18] {
            // EPERM (FAT/exFAT link), EXDEV (cross-device)
            let e = describe_publish_error(std::io::Error::from_raw_os_error(raw));
            let msg = e.to_string();
            assert!(msg.contains("hard link"), "{msg}");
            assert!(msg.contains("filesystem"), "{msg}");
        }
        let e = describe_publish_error(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
    }

    // ---- Fix R25(b): every vault-config read error fails closed ----

    /// R25(b) (T4 nit): `load_lenient` returns `Ok` for a missing file, so
    /// any `Err` means unreadable, even when `exists()` is false (here the
    /// parent is a regular file: ENOTDIR). The guard refuses.
    #[test]
    fn vault_config_read_error_fails_closed_even_without_exists() {
        let dir = TempDir::new().unwrap();
        let plain = dir.path().join("plainfile");
        std::fs::write(&plain, "not a directory").unwrap();
        let cfg = plain.join("config.json");
        assert!(!cfg.exists());
        let refusal = guard_vault_root(&cfg).expect_err("an unreadable config must refuse");
        assert_eq!(refusal.rule, GuardRule::VaultUnreadable);
        assert_eq!(refusal.ancestor, cfg);
        // A missing config file still has nothing to refuse (spec §6.2).
        assert_eq!(guard_vault_root(&dir.path().join("absent.json")), Ok(None));
    }

    // ---- Run 7 CR6: per-run temp names ----

    /// CR6: the temp name embeds this process id (so a concurrent run's
    /// temp, which carries another pid, is never removed), and a publish
    /// leaves no temp behind.
    #[test]
    fn pack_temp_name_is_per_process_and_cleaned_up() {
        let pid = std::process::id().to_string();
        let tmp = temp_name("p_x.json");
        assert!(
            tmp.starts_with(".p_x.json.") && tmp.ends_with(".partial"),
            "{tmp}"
        );
        assert!(tmp.contains(&pid), "{tmp}");
        let (_root_guard, root) = clean_root();
        let other = root.join(".p_x.json.999999999.partial");
        std::fs::write(&other, "another run's in-flight temp").unwrap();
        write_pack_file(&root.join("p_x.json"), b"{}").unwrap();
        assert!(!root.join(&tmp).exists(), "own temp cleaned up");
        assert!(other.exists(), "another run's temp is never touched");
    }
}
