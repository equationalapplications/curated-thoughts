# LEDGER — label-harvest implementation (transient; deleted in the PR cleanup commit)

Env: `CARGO_TARGET_DIR=/mnt/kv-work/ct-label-harvest/.cargo-shared-target`,
`CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`. Base `f6447752`.

## Escalations (plan E1-E3)

No controller ruling was on record at run start. Run 1 implements the plan's
proposed readings, unchanged, and flags them for the controller:

- E1: unparsable `--since` → exit 1, message names the value and `YYYY-MM-DD`, before the DB opens.
- E2: several `--id` values → every id checked before output; the first failing id in argument order sets exit code + message.
- E3: no vault path configured → guard step 5 passes; steps 1-4 still run.

## Tasks

| Task | Gate command(s) | Result | Wall time | Commit |
|---|---|---|---|---|
| 0 | tools; lib; clippy-tools; clippy-lib; `cargo fmt --check` | tools 394 pass / 0 fail. lib 2045 pass / **1 fail (env)** / 1 ignored — `db::ddl_compat::tests::rust_llm_wiki_ddl_matches_core_llm_wiki_package` reads `node_modules/@equationalapplications/core-llm-wiki/dist/index.js`; this worktree has no `node_modules` (no `pnpm install`), so the failure is environmental, not a code failure. `pnpm install` was not run, to keep disk margin. clippy-tools clean. clippy-lib clean. Whole-tree `cargo fmt --check` already RED at base in both crates (rc=1). | ~20 min (fresh build) | (this commit) |

Task 0 env notes: the tauri build script needs `src-tauri/binaries/curated-thoughts-mcp-x86_64-unknown-linux-gnu`. Created an empty placeholder (gitignored), as CI does (`.github/workflows/build.yml:196`). Disk after the baseline: `/` 167G free, `/mnt/kv-work` 31G free (the target dir takes ~8G).
