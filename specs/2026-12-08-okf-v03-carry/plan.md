# Plan — okf-v03-carry (PR #458)

Authority: `spec.md` rev 5 @ ad0bad42 — **Reviewed** (owner approval verbatim:
PR #458 comment 7505416979, 2026-12-08). RED-first per task; receipts in
`LEDGER.md`; audit per spec §3.2; gates per spec §7.1.

Task order: spec §4 Tasks 1-7 (commit.rs -> drafts.rs -> bundle_apply.rs ->
tasks.rs -> restore_sync.rs -> areas_rename/kind_retag/wisdom -> entities.rs
no-change verification), then closeout: §3.2 audit, §7.1 CI-exact suite,
implementation review ladder, green head -> owner `--merge` word.

Constraints (binding): heavy-build lock claimed + `pgrep -af cargo` before every
cargo invocation; CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts;
live `~/.brain/brain.db` never touched; merge held for owner word.
