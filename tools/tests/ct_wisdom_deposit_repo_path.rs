//! #367 item 7: `ct wisdom deposit --repo-path` must refuse a padded or
//! empty value before it touches the brain or the vault.
mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{run_ct, with_seeded_brain};

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Point the seeded brain at a fresh temp vault. The caller keeps the
/// returned guard alive for the whole test.
fn vault_config() -> tempfile::TempDir {
    let vault = tempfile::tempdir().unwrap();
    let brain_dir = std::env::var("CURATED_BRAIN_DIR").expect("with_seeded_brain sets it");
    std::fs::write(
        PathBuf::from(&brain_dir).join("config.json"),
        serde_json::json!({ "vault_path": vault.path().to_str().unwrap() }).to_string(),
    )
    .unwrap();
    vault
}

/// Every file under the vault's agents deposit folder.
fn deposit_files(vault: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out)
            } else {
                out.push(p)
            }
        }
    }
    let mut out = Vec::new();
    walk(&vault.join("immutable-source-files/agents"), &mut out);
    out
}

fn deposit(repo_path: &str) -> Output {
    run_ct(&[
        "wisdom",
        "deposit",
        "--path",
        "tidyups/probe.md",
        "--title",
        "Probe",
        "--body",
        "probe body",
        "--repo-path",
        repo_path,
        "--yes",
    ])
}

#[test]
fn padded_repo_path_refuses() {
    with_seeded_brain(|| {
        let vault = vault_config();
        let out = deposit("  /tmp/x");
        let se = stderr(&out);
        assert_ne!(out.status.code(), Some(0), "stderr={se}");
        assert!(
            se.contains("--repo-path has leading or trailing whitespace"),
            "stderr={se}"
        );
        assert!(deposit_files(vault.path()).is_empty());
    });
}

/// T8 review NIT 1: the trailing-space shape is the one spec §3.8 names
/// as the reason to refuse rather than trim. It shares the padded branch.
#[test]
fn trailing_whitespace_repo_path_refuses() {
    with_seeded_brain(|| {
        let vault = vault_config();
        let out = deposit("/tmp/x ");
        let se = stderr(&out);
        assert_ne!(out.status.code(), Some(0), "stderr={se}");
        assert!(
            se.contains("--repo-path has leading or trailing whitespace"),
            "stderr={se}"
        );
        assert!(deposit_files(vault.path()).is_empty());
    });
}

#[test]
fn whitespace_only_repo_path_refuses() {
    with_seeded_brain(|| {
        let vault = vault_config();
        let out = deposit("   ");
        let se = stderr(&out);
        assert_ne!(out.status.code(), Some(0), "stderr={se}");
        assert!(
            se.contains("--repo-path is empty or whitespace-only"),
            "stderr={se}"
        );
        assert!(deposit_files(vault.path()).is_empty());
    });
}

#[test]
fn empty_repo_path_refuses() {
    with_seeded_brain(|| {
        let vault = vault_config();
        let out = deposit("");
        let se = stderr(&out);
        assert_ne!(out.status.code(), Some(0), "stderr={se}");
        assert!(
            se.contains("--repo-path is empty or whitespace-only"),
            "stderr={se}"
        );
        assert!(deposit_files(vault.path()).is_empty());
    });
}
