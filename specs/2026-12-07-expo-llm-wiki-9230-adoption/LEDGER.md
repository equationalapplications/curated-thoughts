# LEDGER — PR #456 implementation (spec Rev 6 approved 2026-12-07)

Plan: `specs/2026-12-07-expo-llm-wiki-9230-adoption/plan.md` (this folder).
Review state: spec APPROVED (Kurt, Discord 2026-12-07, msg 1579589679966331112).
Plan review: pending (Tier-3 Opus cycle per Kurt 2026-11-19 directive — converge before implementation).

## Two ledger disciplines
1. Every dispatch/deviation/gate result lands here the moment it happens.
2. Before dispatching each new task, re-read this ledger; findings propagate to every later brief.

## Task log

| Task | Status | Receipts |
|---|---|---|
| 0 pre-flight | DONE 15:20 | sibling cargo ACTIVE (ct-444 heavy build, pid 68064 — cargo steps deferred); worktree clean @ 583cc44 lane branch, ancestor-OK; node_modules: fresh REAL install 3.7s (warm store), dist 9.20.1 pre-bump; disk 30G free (post-reclaim floor OK) |
| 1 commit 1 | DONE (1.1-1.6) | 1.1 RED confirmed: vitest 3 failed/3 passed (stamp asserts "20" vs dist "19") at 15:20; 1.2 six lines bumped, lockfile regen: no 9.20.1 on EA lines, dist 9.23.0; 1.3 pin const moved; 1.4 vitest 6/6 PASS + tsc --noEmit PASS; 1.5 (controller, 19:02) ddl_compat RED as disclosed — `rust_llm_wiki_ddl_matches_core_llm_wiki_package` panics "DDL drift" (Package-only: stale_after_raw + okf_extra on both tables; Rust-only: current okf_ddl), 13 passed/1 failed; schema_guard 7 passed/0 failed; 1.6 commit `ee3aee25` (gitleaks clean) |
| 2 RED tests | DONE (controller-adjudicated) | implementer child (session 66293c4b, 54 turns, $0.57 — ABORTED by Anthropic 5h limit 19:03; work rescued + verified by controller). RED evidence: full-lib run after guard edits only = 1055 passed / 1285 failed (extended guard sets break every guard-running open; receipt in .superpowers/sdd/engine9230-adoption/t23-run.jsonl). Sites: guard column sets + stamp literals 31-34 + four MAX-tail re-points (:3855/:5892/:5939/:6213) + slot-test sibling assert; do-not-touch (:3274/:3298/:6189/:8000/:8177) verified untouched by controller diff audit |
| 3 V34 mirror | DONE (commit `c0f03efd`) | okf_ddl entries/tasks column additions; OKF_V03_MIRROR_COLUMNS; apply_okf_v03_mirror (V33 transactional shape, stamp gated MAX>=22) + call after apply_engine9_mirror (:878); fixture regen diff exactly 4 lines (2 cols × 2 tables), drift gate green. Controller acceptance gates (19:52): parallel full-lib 2337 passed / 3 failed = EXACTLY known base flake set (outbox sync_batch pair + strict_embed refusal); SERIAL rerun receipt `--test-threads=1` 2340 passed / 0 failed / 2 ignored (443s). COVERAGE HONESTY (plan-review r2 nit 2): BEGIN IMMEDIATE re-check path covered BY SHAPE (copied V33 suite), not directly tested. Disclosed choice: v20 note as doc-comment, not SQL comment (ddl_compat compares statement text) — adopted |
| 4 §6 gates | DONE (controller, 20:03) | 4.1 `pnpm install --frozen-lockfile` resolves (1.3s); 4.2 vitest 105 files / 683 passed + 1 skipped, typecheck clean, build OK; sidecar: REAL `curated-thoughts-mcp` built + copied into `src-tauri/binaries/` (66.9MB, gitignored); 4.3 clippy src-tauri + tools both `-D warnings` EXIT=0; 4.4 FULL src-tauri suite `--features test-utils,mcp-server -- --test-threads=1`: lib 2341 passed / 0 failed / 2 ignored (456s) + main 2 + all integration targets 0-failed (zero FAILED/panicked in log); 4.5 engine_source_ref_gate --ignored 1/1; 4.6 tools suite serial all ok (148 lib + integration); 4.7 gitleaks `583cc447..HEAD` EXIT=0, tree clean except LEDGER.md. Logs: /mnt/kv-work/ct-engine-9230-review/gates/t4.* |
| 5 review+push | DONE (HOLD merge for owner) | Independent reviewer (Opus, fresh session, 8 turns, $0.48; delta $0.13): VERDICT APPROVE — 0 MAJOR, 2 MINOR, gates re-run itself (serial lib 2340/0/2 442.93s; clippy clean; vitest 6/6); all 7 deviations adjudicated acceptable (report: .superpowers/sdd/engine9230-adoption/t5-review-report.md). Both MINOR findings fixed in commit `61faea48` (INSERT OR IGNORE alignment + V34 tail message); delta re-review: CLEAN (targeted 3/0 + clippy clean). Tree clean except LEDGER.md at push. **Merge HELD for Kurt per owner directive 2026-12-07; gh pr ready + bot gauntlet also held.** |

## Working notes (cross-task findings accumulate here)

- PLAN LADDER CONVERGED (Rev 3, 583cc44): Opus r1 REQUEST CHANGES ($0.7978, 4M/7m all folded) → r2 delta APPROVE WITH NITS ($0.6124, 4 nits folded). Spend $1.41/$3. Re-check path coverage is BY SHAPE (copied V33 suite), not directly tested — record in Task 5 summary.
- Commit 1 commit must precede Task 2 edits (schema_guard.rs touched by both; pin hunk vs column-set hunks).
- All cargo steps serialize behind ct-444's `cargo test -- --test-threads=1` (started ~15:12, still running 15:22).
- This lane will reuse the warm shared cache `CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts` (stale 12-02; partial rebuild expected) unless the lane's own target is more appropriate — decide at first cargo invocation; never ct-444's repo-local `.cargo-shared-target`.
