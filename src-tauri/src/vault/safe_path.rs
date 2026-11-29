//! Canonicalize-and-contain helper for path arguments coming from the webview.
//!
//! All `#[tauri::command]` functions that accept a `String` later used as a
//! filesystem path MUST validate it through `safe_vault_path`. The webview is
//! semi-trusted (it loads LLM-generated wiki content that may be prompt-injected),
//! so path arguments are treated as if they came from a remote attacker.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum SafePathError {
    #[error("absolute paths not allowed")]
    Absolute,
    #[error("path contains traversal segment")]
    Traversal,
    #[error("path resolves outside allowed subdirectory")]
    Outside,
    #[error("path component contains invalid characters")]
    InvalidName,
    #[error("path exists but is not a regular file")]
    NotARegularFile,
    #[error("path or parent directory not found: {0}")]
    NotFound(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Directory name for immutable source files (read-only, no user writes allowed)
pub const IMMUTABLE_DIR: &str = "immutable-source-files";
/// Directory name for wiki content (readable and writable)
pub const WIKI_DIR: &str = "wiki";
/// Directory name for the working-records tree (writable, never ingested).
pub const RECORDS_DIR: &str = "records";
/// Nested agent-deposit prefix inside the immutable tier.
pub const AGENTS_DEPOSIT_DIR: &str = "immutable-source-files/agents";
/// Subdirectories allowed for read operations. `records/` is readable so a
/// caller can fetch a record's `updated_at` If-Match token before editing it
/// through `vault_write_note`; readability does not affect ingestion (the
/// walker excludes the tree).
pub const READABLE_SUBDIRS: &[&str] = &[IMMUTABLE_DIR, WIKI_DIR, RECORDS_DIR];
/// Subdirectories allowed for write operations (excludes immutable-source-files)
pub const WRITABLE_SUBDIRS: &[&str] = &[WIKI_DIR];
/// Subdirectories allowed for proposed content operations
pub const PROPOSED_SUBDIRS: &[&str] = &[WIKI_DIR, ".brain/proposed"];
/// Subdirectories allowed for note write operations (wiki + agents)
pub const NOTE_WRITABLE_SUBDIRS: &[&str] = &[WIKI_DIR, AGENTS_DEPOSIT_DIR, RECORDS_DIR];

/// The `AGENTS_DEPOSIT_DIR` prefix with its trailing separator, so a prefix
/// test cannot match a sibling directory (`.../agents-but-not-really/`).
pub const AGENTS_DEPOSIT_PREFIX: &str = "immutable-source-files/agents/";

/// Whether `path` names a file under the agent deposit directory.
///
/// Accepts both shapes the database actually holds. `documents.path` is
/// written from the ingest walker, which canonicalizes to an **absolute** path
/// (`lib.rs` reconcile), while the legacy `llm_wiki_entries.source_ref`
/// producer and most fixtures store a **vault-relative** path. A prefix test
/// that assumed either shape alone would silently classify nothing on the
/// other. Separators are normalized so a Windows-shaped path still matches.
///
/// Kept in sync with the SQL predicate in `tools/src/tier_backfill.rs`, which
/// makes the same two-shape test in `LIKE` form, and with the chunk-search
/// deposit gate in `src-tauri/src/search/mod.rs` (`DEPOSIT_LANE_GATE`), which
/// makes it in `GLOB` form. CASE NOTE: SQL `LIKE` is case-insensitive for
/// ASCII while `GLOB` is case-sensitive — the gate is deliberately
/// case-sensitive to match THIS function byte-for-byte (parity-tested); the
/// `tier_backfill` `LIKE` form is not, and aligning it is a recorded
/// follow-up, not part of lane 1.
pub fn is_deposit_path(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    normalized.starts_with(AGENTS_DEPOSIT_PREFIX)
        || normalized.contains(&format!("/{AGENTS_DEPOSIT_PREFIX}"))
}

#[cfg(test)]
mod deposit_path_tests {
    use super::*;

    #[test]
    fn matches_vault_relative_and_absolute_shapes() {
        assert!(is_deposit_path("immutable-source-files/agents/note.md"));
        assert!(is_deposit_path(
            "/Users/x/Vault/immutable-source-files/agents/note.md"
        ));
    }

    #[test]
    fn rejects_a_sibling_directory_sharing_the_prefix() {
        // The trailing separator is what makes this a segment test rather than
        // a string-prefix test.
        assert!(!is_deposit_path(
            "immutable-source-files/agents-but-not-really/note.md"
        ));
        assert!(!is_deposit_path(
            "/Users/x/Vault/immutable-source-files/agents-but-not-really/note.md"
        ));
    }

    #[test]
    fn rejects_non_deposit_paths() {
        assert!(!is_deposit_path("immutable-source-files/spec.md"));
        assert!(!is_deposit_path("/Users/x/Vault/wiki/page.md"));
        assert!(!is_deposit_path(""));
    }
}

#[derive(Debug, Clone, Copy)]
pub enum PathMode {
    /// The target must already exist and resolve (via `canonicalize`) to a regular file
    /// inside an allowed subdirectory. If the path's final component is a symlink to such
    /// a file, the returned path is the non-canonical `vault_root/relative` form so callers
    /// like `remove_file` delete the symlink rather than the resolved target.
    MustExist,
    /// The target file may not yet exist; canonicalize the parent directory
    /// and require the final component to be a single plain filename.
    MayCreate,
}

/// Creates a new empty temp file next to `target` using `O_EXCL` / `create_new`,
/// retrying on contention instead of using `exists()` (TOCTOU-safe).
fn create_temp_sibling_file(target: &Path) -> Result<(PathBuf, File), SafePathError> {
    let parent = target
        .parent()
        .ok_or_else(|| SafePathError::NotFound("parent directory not found".to_string()))?;
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(SafePathError::InvalidName)?;

    let pid = std::process::id();
    for attempt in 0..64u32 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let candidate = parent.join(format!(".{file_name}.tmp-{pid}-{nanos}-{attempt}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(SafePathError::Io(e)),
        }
    }

    Err(SafePathError::Io(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "failed to allocate unique temp path",
    )))
}

fn rename_replace(temp: &Path, target: &Path) -> Result<(), SafePathError> {
    match std::fs::rename(temp, target) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            // Windows rename does not replace existing targets. Remove and retry.
            std::fs::remove_file(target)?;
            std::fs::rename(temp, target).map_err(SafePathError::Io)
        }
        Err(e) => Err(SafePathError::Io(e)),
    }
}

pub fn safe_write_bytes(target: &Path, bytes: &[u8]) -> Result<(), SafePathError> {
    // If we're replacing an existing regular file, preserve its permission bits so
    // temp-file + rename doesn't reset mode/readonly unexpectedly.
    let old_permissions = std::fs::symlink_metadata(target)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.permissions());

    let (temp, mut file) = create_temp_sibling_file(target)?;

    if let Err(e) = file.write_all(bytes) {
        let _ = std::fs::remove_file(&temp);
        return Err(SafePathError::Io(e));
    }

    if let Err(e) = file.sync_all() {
        let _ = std::fs::remove_file(&temp);
        return Err(SafePathError::Io(e));
    }

    drop(file);

    if let Some(perms) = old_permissions {
        if let Err(e) = std::fs::set_permissions(&temp, perms) {
            let _ = std::fs::remove_file(&temp);
            return Err(SafePathError::Io(e));
        }
    }

    if let Err(e) = rename_replace(&temp, target) {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }

    Ok(())
}

pub fn safe_copy_file(src: &Path, target: &Path) -> Result<u64, SafePathError> {
    let src_permissions = std::fs::metadata(src)?.permissions();

    let (temp, mut output) = create_temp_sibling_file(target)?;

    let mut input = std::fs::File::open(src)?;

    let copied = match std::io::copy(&mut input, &mut output) {
        Ok(n) => n,
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            return Err(SafePathError::Io(e));
        }
    };

    if let Err(e) = output.sync_all() {
        let _ = std::fs::remove_file(&temp);
        return Err(SafePathError::Io(e));
    }

    drop(output);

    if let Err(e) = std::fs::set_permissions(&temp, src_permissions) {
        let _ = std::fs::remove_file(&temp);
        return Err(SafePathError::Io(e));
    }

    if let Err(e) = rename_replace(&temp, target) {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }

    Ok(copied)
}

pub fn safe_vault_path(
    vault_root: &Path,
    user_path: &str,
    allowed_subdirs: &[&str],
    mode: PathMode,
) -> Result<PathBuf, SafePathError> {
    if user_path.as_bytes().contains(&0) {
        return Err(SafePathError::InvalidName);
    }
    // In MayCreate mode, reject backslashes entirely (invalid filename character on Unix, path separator on Windows)
    // This must be checked before normalization to ensure we catch backslash attempts
    if matches!(mode, PathMode::MayCreate) && user_path.contains('\\') {
        return Err(SafePathError::InvalidName);
    }
    // Normalize backslashes to forward slashes for traversal detection (MustExist mode only)
    let normalized_path = user_path.replace('\\', "/");
    let candidate = Path::new(&normalized_path);
    if candidate.is_absolute() {
        return Err(SafePathError::Absolute);
    }
    use std::path::Component;
    // Reject paths with .. or drive-prefix components (Windows C:foo attack).
    if candidate
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
    {
        return Err(SafePathError::Traversal);
    }

    let root_canonical = vault_root
        .canonicalize()
        .map_err(|_| SafePathError::NotFound("vault root not found".to_string()))?;

    let allowed_canonical: Vec<PathBuf> = allowed_subdirs
        .iter()
        .filter_map(|sub| root_canonical.join(sub).canonicalize().ok())
        .filter(|canonical_sub| canonical_sub.starts_with(&root_canonical))
        .collect();
    // An empty allowlist is only decisive in MustExist mode. In MayCreate the
    // allowed subdir may legitimately not exist YET: the caller's bootstrap
    // (`okf::write::write_note`) creates it and retries. Returning Outside here
    // pre-empts that retry — the recovery would be gated behind a precondition
    // that the very failure it recovers from destroys (issue #119).
    //
    // Falling through admits nothing: both arms below gate on
    // `allowed_canonical.iter().any(..)`, and `any` over an empty list is
    // false, so every path is still denied — just one step later, after the
    // `NotFound("parent directory not found")` that write_note matches on.
    if allowed_canonical.is_empty() && matches!(mode, PathMode::MustExist) {
        return Err(SafePathError::Outside);
    }

    match mode {
        PathMode::MustExist => {
            let joined = root_canonical.join(candidate);
            let joined_parent = joined
                .parent()
                .ok_or_else(|| SafePathError::NotFound(format!("file not found: {}", user_path)))?;
            let joined_parent_canonical = joined_parent
                .canonicalize()
                .map_err(|_| SafePathError::NotFound(format!("file not found: {}", user_path)))?;
            if !allowed_canonical
                .iter()
                .any(|sub| joined_parent_canonical.starts_with(sub))
            {
                return Err(SafePathError::Outside);
            }
            let canonical = joined
                .canonicalize()
                .map_err(|_| SafePathError::NotFound(format!("file not found: {}", user_path)))?;
            if allowed_canonical
                .iter()
                .any(|sub| canonical.starts_with(sub))
            {
                let meta = std::fs::metadata(&canonical).map_err(SafePathError::Io)?;
                if !meta.is_file() {
                    return Err(SafePathError::NotARegularFile);
                }
                let leaf_is_symlink = std::fs::symlink_metadata(&joined)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false);
                if leaf_is_symlink {
                    Ok(joined)
                } else {
                    Ok(canonical)
                }
            } else {
                Err(SafePathError::Outside)
            }
        }
        PathMode::MayCreate => {
            // Reject paths that end with . or .. (directory references, not filenames)
            if user_path.ends_with("/.")
                || user_path.ends_with("/..")
                || user_path == "."
                || user_path == ".."
            {
                return Err(SafePathError::InvalidName);
            }

            let filename = candidate
                .file_name()
                .ok_or(SafePathError::InvalidName)?
                .to_str()
                .ok_or(SafePathError::InvalidName)?;
            if filename.is_empty()
                || filename == "."
                || filename == ".."
                || filename.contains('/')
                || filename.contains('\\')
            {
                return Err(SafePathError::InvalidName);
            }
            let parent = candidate.parent().unwrap_or_else(|| Path::new(""));
            let joined_parent = root_canonical.join(parent);
            let canonical_parent = joined_parent.canonicalize().map_err(|_| {
                SafePathError::NotFound(format!("parent directory not found: {}", user_path))
            })?;
            if !allowed_canonical
                .iter()
                .any(|sub| canonical_parent.starts_with(sub))
            {
                return Err(SafePathError::Outside);
            }
            let parent_meta = std::fs::metadata(&canonical_parent).map_err(|_| {
                SafePathError::NotFound(format!("parent directory not found: {}", user_path))
            })?;
            if !parent_meta.is_dir() {
                return Err(SafePathError::NotFound(format!(
                    "parent is not a directory: {}",
                    user_path
                )));
            }
            let target_path = canonical_parent.join(filename);

            // Reject if target already exists as a symlink (or if following it escapes).
            if let Ok(metadata) = target_path.symlink_metadata() {
                if metadata.file_type().is_symlink() {
                    return Err(SafePathError::InvalidName);
                }
                if metadata.is_dir() || !metadata.is_file() {
                    return Err(SafePathError::NotARegularFile);
                }
                // Target exists and is a regular file — verify final canonical containment.
                let target_canonical = target_path.canonicalize().map_err(SafePathError::Io)?;
                if !allowed_canonical
                    .iter()
                    .any(|sub| target_canonical.starts_with(sub))
                {
                    return Err(SafePathError::Outside);
                }
                Ok(target_canonical)
            } else {
                // Target doesn't exist yet — safe to create.
                Ok(target_path)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    /// Builds a vault layout with `documents/`, `wiki/`, `.brain/proposed/`.
    fn vault() -> (TempDir, PathBuf) {
        let dir = TempDir::new().unwrap();
        let root = dir.path().to_path_buf();
        fs::create_dir_all(root.join("documents")).unwrap();
        fs::create_dir_all(root.join("wiki")).unwrap();
        fs::create_dir_all(root.join(".brain").join("proposed")).unwrap();
        (dir, root)
    }

    fn allowed() -> &'static [&'static str] {
        &["documents", "wiki", ".brain/proposed"]
    }

    /// A vault root with NO allowed subdirs on disk — the issue #119 shape.
    fn bare_vault() -> (TempDir, PathBuf) {
        let dir = TempDir::new().unwrap();
        let root = dir.path().to_path_buf();
        (dir, root)
    }

    /// Issue #119: with no allowed subdir present the allowlist is empty, but
    /// MayCreate must still report the missing PARENT rather than Outside —
    /// `write_note` matches on that exact message to bootstrap and retry.
    #[test]
    fn may_create_reports_not_found_when_no_allowed_subdir_exists() {
        let (_g, root) = bare_vault();
        let err =
            safe_vault_path(&root, "wiki/new.md", allowed(), PathMode::MayCreate).unwrap_err();
        match err {
            SafePathError::NotFound(ref msg) => assert!(
                msg.contains("parent directory not found"),
                "write_note keys on this substring; got {msg:?}"
            ),
            other => panic!("expected NotFound(parent directory not found), got {other:?}"),
        }
    }

    /// The gate: MustExist keeps the fast Outside path on an empty allowlist.
    #[test]
    fn must_exist_still_outside_when_no_allowed_subdir_exists() {
        let (_g, root) = bare_vault();
        let err =
            safe_vault_path(&root, "wiki/new.md", allowed(), PathMode::MustExist).unwrap_err();
        assert!(matches!(err, SafePathError::Outside), "got {err:?}");
    }

    /// An allowed subdir that EXISTS but symlinks out of the vault is dropped by
    /// the `starts_with(root)` filter, emptying the allowlist just like #119 —
    /// but here the parent resolves, so falling through must still deny.
    /// Guards against the #119 fix opening an escape hole in MayCreate.
    #[test]
    #[cfg(unix)]
    fn may_create_still_outside_when_sole_allowed_subdir_is_symlink_escape() {
        use std::os::unix::fs::symlink;
        let (_g, root) = bare_vault();
        let outside = TempDir::new().unwrap();
        symlink(outside.path(), root.join("wiki")).unwrap();

        let err =
            safe_vault_path(&root, "wiki/pwned.md", &["wiki"], PathMode::MayCreate).unwrap_err();
        assert!(matches!(err, SafePathError::Outside), "got {err:?}");
        assert!(
            !outside.path().join("pwned.md").exists(),
            "nothing may be written outside the vault"
        );
    }

    #[test]
    fn rejects_absolute_path() {
        let (_g, root) = vault();
        let err =
            safe_vault_path(&root, "/etc/passwd", allowed(), PathMode::MustExist).unwrap_err();
        assert!(matches!(err, SafePathError::Absolute), "got {err:?}");
    }

    #[test]
    fn rejects_parent_dir_component() {
        let (_g, root) = vault();
        let err = safe_vault_path(
            &root,
            "documents/../../etc/passwd",
            allowed(),
            PathMode::MustExist,
        )
        .unwrap_err();
        assert!(matches!(err, SafePathError::Traversal), "got {err:?}");
    }

    #[test]
    fn rejects_nul_byte_in_filename() {
        let (_g, root) = vault();
        let err = safe_vault_path(&root, "documents/foo\0.md", allowed(), PathMode::MustExist)
            .unwrap_err();
        assert!(matches!(err, SafePathError::InvalidName), "got {err:?}");
    }

    #[test]
    #[cfg(windows)]
    fn rejects_windows_drive_prefix() {
        let (_g, root) = vault();
        let err = safe_vault_path(&root, "C:foo.md", allowed(), PathMode::MustExist).unwrap_err();
        assert!(matches!(err, SafePathError::Traversal), "got {err:?}");
    }

    #[test]
    fn must_exist_returns_canonical_path() {
        let (_g, root) = vault();
        let target = root.join("documents").join("foo.md");
        fs::write(&target, b"hi").unwrap();
        let out =
            safe_vault_path(&root, "documents/foo.md", allowed(), PathMode::MustExist).unwrap();
        assert_eq!(out, target.canonicalize().unwrap());
    }

    #[test]
    fn must_exist_rejects_non_regular_file() {
        let (_g, root) = vault();
        let dir = root.join("documents").join("only-a-dir");
        fs::create_dir_all(&dir).unwrap();
        let err = safe_vault_path(
            &root,
            "documents/only-a-dir",
            allowed(),
            PathMode::MustExist,
        )
        .unwrap_err();
        assert!(matches!(err, SafePathError::NotARegularFile), "got {err:?}");
    }

    #[test]
    #[cfg(unix)]
    fn must_exist_rejects_symlink_escape() {
        use std::os::unix::fs::symlink;
        let (_g, root) = vault();
        let outside = TempDir::new().unwrap();
        fs::write(outside.path().join("secret"), b"x").unwrap();
        symlink(outside.path(), root.join("documents").join("evil")).unwrap();
        let err = safe_vault_path(
            &root,
            "documents/evil/secret",
            allowed(),
            PathMode::MustExist,
        )
        .unwrap_err();
        assert!(matches!(err, SafePathError::Outside), "got {err:?}");
    }

    /// When the user path names a symlink whose target is an allowed regular file,
    /// return the symlink path so `remove_file` removes the link, not the target.
    #[test]
    #[cfg(unix)]
    fn must_exist_returns_joined_path_when_leaf_is_symlink() {
        use std::os::unix::fs::symlink;
        let (_g, root) = vault();
        let real = root.join("documents").join("real.md");
        fs::write(&real, b"payload").unwrap();
        let link = root.join("documents").join("link.md");
        symlink("real.md", &link).unwrap();

        let out =
            safe_vault_path(&root, "documents/link.md", allowed(), PathMode::MustExist).unwrap();

        assert!(out.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(fs::read_to_string(&out).unwrap(), "payload");
        assert!(real.exists());
    }

    #[test]
    #[cfg(unix)]
    fn must_exist_rejects_leaf_symlink_outside_allowed_subdir() {
        use std::os::unix::fs::symlink;
        let (_g, root) = vault();
        let real = root.join("documents").join("real.md");
        fs::write(&real, b"payload").unwrap();
        let root_link = root.join("root-link.md");
        symlink(root.join("documents").join("real.md"), &root_link).unwrap();

        let err = safe_vault_path(&root, "root-link.md", &["documents"], PathMode::MustExist)
            .unwrap_err();
        assert!(matches!(err, SafePathError::Outside), "got {err:?}");
    }

    #[test]
    fn may_create_returns_parent_canonical_join_filename() {
        let (_g, root) = vault();
        let out =
            safe_vault_path(&root, "wiki/new-page.md", allowed(), PathMode::MayCreate).unwrap();
        let expected = root
            .join("wiki")
            .canonicalize()
            .unwrap()
            .join("new-page.md");
        assert_eq!(out, expected);
    }

    #[test]
    fn may_create_succeeds_when_target_file_missing() {
        let (_g, root) = vault();
        let out = safe_vault_path(
            &root,
            "documents/no-such-file.md",
            allowed(),
            PathMode::MayCreate,
        )
        .unwrap();
        assert!(!out.exists());
        let expected = root
            .join("documents")
            .canonicalize()
            .unwrap()
            .join("no-such-file.md");
        assert_eq!(out, expected);
    }

    #[test]
    fn may_create_rejects_dot_filename() {
        let (_g, root) = vault();
        let err = safe_vault_path(&root, "wiki/.", allowed(), PathMode::MayCreate).unwrap_err();
        assert!(matches!(err, SafePathError::InvalidName), "got {err:?}");
    }

    #[test]
    fn may_create_rejects_missing_parent() {
        let (_g, root) = vault();
        let err =
            safe_vault_path(&root, "wiki/never/x.md", allowed(), PathMode::MayCreate).unwrap_err();
        assert!(matches!(err, SafePathError::NotFound(_)), "got {err:?}");
    }

    #[test]
    fn may_create_rejects_parent_that_is_file() {
        let (_g, root) = vault();
        fs::write(root.join("wiki").join("existing.md"), b"x").unwrap();
        let err = safe_vault_path(
            &root,
            "wiki/existing.md/new.md",
            allowed(),
            PathMode::MayCreate,
        )
        .unwrap_err();
        assert!(
            matches!(
                &err,
                SafePathError::NotFound(msg) if msg.contains("not a directory")
            ),
            "got {err:?}"
        );
    }

    #[test]
    fn may_create_rejects_existing_directory() {
        let (_g, root) = vault();
        fs::create_dir_all(root.join("wiki").join("nested-dir")).unwrap();
        let err =
            safe_vault_path(&root, "wiki/nested-dir", allowed(), PathMode::MayCreate).unwrap_err();
        assert!(matches!(err, SafePathError::NotARegularFile), "got {err:?}");
    }

    #[test]
    fn rejects_absolute_md_path_vuln1_regression() {
        let (_g, root) = vault();
        let err =
            safe_vault_path(&root, "/tmp/pwn.md", &["wiki"], PathMode::MayCreate).unwrap_err();
        assert!(matches!(err, SafePathError::Absolute), "got {err:?}");
    }

    #[test]
    fn rejects_path_outside_allowed_subdirs() {
        let (_g, root) = vault();
        fs::create_dir_all(root.join("other")).unwrap();
        fs::write(root.join("other").join("foo.md"), b"x").unwrap();
        let err =
            safe_vault_path(&root, "other/foo.md", allowed(), PathMode::MustExist).unwrap_err();
        assert!(matches!(err, SafePathError::Outside), "got {err:?}");
    }

    #[test]
    #[cfg(unix)]
    fn rejects_allowed_subdir_that_is_symlink_escape() {
        use std::os::unix::fs::symlink;
        let (_g, root) = vault();
        let outside = TempDir::new().unwrap();
        fs::write(outside.path().join("target.md"), b"pwned").unwrap();
        // Replace the "documents" subdir with a symlink pointing outside the vault.
        fs::remove_dir(root.join("documents")).unwrap();
        symlink(outside.path(), root.join("documents")).unwrap();
        // Now "documents" canonicalizes to outside the vault, so it should be filtered out.
        let err = safe_vault_path(
            &root,
            "documents/target.md",
            &["documents"],
            PathMode::MustExist,
        )
        .unwrap_err();
        assert!(matches!(err, SafePathError::Outside), "got {err:?}");
    }

    #[test]
    #[cfg(unix)]
    fn may_create_rejects_symlink_escape() {
        use std::os::unix::fs::symlink;
        let (_g, root) = vault();
        let outside = TempDir::new().unwrap();
        fs::write(outside.path().join("target.md"), b"pwned").unwrap();
        // Create symlink in wiki/ pointing outside vault
        symlink(
            outside.path().join("target.md"),
            root.join("wiki").join("evil.md"),
        )
        .unwrap();
        // Attempt to write to evil.md should be rejected (symlink escape)
        let err =
            safe_vault_path(&root, "wiki/evil.md", &["wiki"], PathMode::MayCreate).unwrap_err();
        assert!(matches!(err, SafePathError::InvalidName), "got {err:?}");
    }

    #[test]
    #[cfg(unix)]
    fn safe_write_bytes_replaces_raced_symlink_without_following() {
        use std::os::unix::fs::symlink;

        let (_g, root) = vault();
        let outside = TempDir::new().unwrap();
        let outside_target = outside.path().join("outside.md");
        fs::write(&outside_target, b"outside").unwrap();

        let target =
            safe_vault_path(&root, "wiki/race.md", &["wiki"], PathMode::MayCreate).unwrap();

        // Simulate attacker creating a symlink after path validation but before write.
        symlink(&outside_target, &target).unwrap();

        safe_write_bytes(&target, b"inside").unwrap();

        let written = fs::read_to_string(&target).unwrap();
        let outside_read = fs::read_to_string(&outside_target).unwrap();
        assert_eq!(written, "inside");
        assert_eq!(outside_read, "outside");
        assert!(!fs::symlink_metadata(&target)
            .unwrap()
            .file_type()
            .is_symlink());
    }

    #[test]
    #[cfg(unix)]
    fn safe_copy_file_replaces_raced_symlink_without_following() {
        use std::os::unix::fs::symlink;

        let (_g, root) = vault();
        let outside = TempDir::new().unwrap();
        let outside_target = outside.path().join("outside.md");
        let src = root.join("documents").join("src.md");

        fs::write(&outside_target, b"outside").unwrap();
        fs::write(&src, b"inside").unwrap();

        let target = safe_vault_path(
            &root,
            "documents/race.md",
            &["documents"],
            PathMode::MayCreate,
        )
        .unwrap();

        // Simulate attacker creating a symlink after path validation but before copy.
        symlink(&outside_target, &target).unwrap();

        safe_copy_file(&src, &target).unwrap();

        let copied = fs::read_to_string(&target).unwrap();
        let outside_read = fs::read_to_string(&outside_target).unwrap();
        assert_eq!(copied, "inside");
        assert_eq!(outside_read, "outside");
        assert!(!fs::symlink_metadata(&target)
            .unwrap()
            .file_type()
            .is_symlink());
    }

    #[test]
    #[cfg(unix)]
    fn safe_write_bytes_preserves_existing_mode_bits() {
        use std::os::unix::fs::PermissionsExt;

        let (_g, root) = vault();
        let target = root.join("wiki").join("perm.md");
        fs::write(&target, b"a").unwrap();
        let mut perms = fs::metadata(&target).unwrap().permissions();
        perms.set_mode(0o640);
        fs::set_permissions(&target, perms).unwrap();

        safe_write_bytes(&target, b"b").unwrap();

        let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
        assert_eq!(fs::read_to_string(&target).unwrap(), "b");
    }

    #[test]
    #[cfg(unix)]
    fn safe_copy_file_sets_mode_from_source() {
        use std::os::unix::fs::PermissionsExt;

        let (_g, root) = vault();
        let src = root.join("documents").join("src.md");
        let dst = root.join("documents").join("dst.md");
        fs::write(&src, b"x").unwrap();
        let mut perms = fs::metadata(&src).unwrap().permissions();
        perms.set_mode(0o711);
        fs::set_permissions(&src, perms).unwrap();

        safe_copy_file(&src, &dst).unwrap();

        let mode = fs::metadata(&dst).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o711);
        assert_eq!(fs::read_to_string(&dst).unwrap(), "x");
    }

    // === Containment Regression Tests ===
    // These tests verify that the invariants are NOT simplified to string matching.

    #[test]
    fn write_to_immutable_dir_returns_outside() {
        let (_g, root) = vault();
        fs::create_dir_all(root.join(IMMUTABLE_DIR)).unwrap();
        let err = safe_vault_path(
            &root,
            "immutable-source-files/test.md",
            WRITABLE_SUBDIRS,
            PathMode::MayCreate,
        )
        .unwrap_err();
        assert!(matches!(err, SafePathError::Outside), "got {err:?}");
    }

    #[test]
    fn write_to_wiki_succeeds() {
        let (_g, root) = vault();
        let result = safe_vault_path(&root, "wiki/test.md", WRITABLE_SUBDIRS, PathMode::MayCreate);
        assert!(result.is_ok(), "write to wiki/ should succeed");
    }

    #[test]
    fn read_from_both_folders_succeeds() {
        let (_g, root) = vault();
        fs::create_dir_all(root.join(IMMUTABLE_DIR)).unwrap();

        // Read from wiki
        let wiki_result =
            safe_vault_path(&root, "wiki/test.md", READABLE_SUBDIRS, PathMode::MayCreate);
        assert!(wiki_result.is_ok(), "read from wiki/ should succeed");

        // Read from immutable-source-files
        let immutable_result = safe_vault_path(
            &root,
            "immutable-source-files/test.md",
            READABLE_SUBDIRS,
            PathMode::MayCreate,
        );
        assert!(
            immutable_result.is_ok(),
            "read from immutable-source-files/ should succeed"
        );
    }

    /// Records are readable (If-Match token fetch before an edit).
    #[test]
    fn read_from_records_succeeds() {
        let (_g, root) = vault();
        fs::create_dir_all(root.join(RECORDS_DIR)).unwrap();
        fs::write(root.join(RECORDS_DIR).join("r.md"), b"x").unwrap();
        let out = safe_vault_path(&root, "records/r.md", READABLE_SUBDIRS, PathMode::MustExist);
        assert!(out.is_ok(), "read from records/ should succeed: {out:?}");
    }

    #[test]
    #[cfg(unix)]
    fn traversal_rejects_backslash_dotdot_path() {
        let (_g, root) = vault();
        fs::create_dir_all(root.join(IMMUTABLE_DIR)).unwrap();
        // On Unix, backslashes are valid filename characters, so this tests path traversal via ".."
        let err = safe_vault_path(
            &root,
            "wiki\\..\\immutable-source-files\\x.md",
            READABLE_SUBDIRS,
            PathMode::MustExist,
        )
        .unwrap_err();
        assert!(matches!(err, SafePathError::Traversal), "got {err:?}");
    }

    #[test]
    fn traversal_rejects_dotdot_in_path() {
        let (_g, root) = vault();
        fs::create_dir_all(root.join(IMMUTABLE_DIR)).unwrap();
        let err = safe_vault_path(
            &root,
            "immutable-source-files/sub/../x.md",
            READABLE_SUBDIRS,
            PathMode::MustExist,
        )
        .unwrap_err();
        assert!(matches!(err, SafePathError::Traversal), "got {err:?}");
    }

    #[test]
    fn may_create_rejects_backslash_in_final_component() {
        let (_g, root) = vault();
        // MayCreate mode should reject paths with backslash in final component
        let err = safe_vault_path(
            &root,
            "wiki/test\\file.md",
            WRITABLE_SUBDIRS,
            PathMode::MayCreate,
        )
        .unwrap_err();
        assert!(matches!(err, SafePathError::InvalidName), "got {err:?}");
    }
}
