# Plan: #440 implementation — agent-readable read-only surface

**Status:** In progress (started 2026-12-05)
**Spec:** `specs/2026-12-05-440-digest-read-surface/spec.md` (rev 11, Status: Reviewed — owner rulings ①–⑥ folded)
**Branch:** `lane/440-digest-read-surface` (this worktree)
**Executor:** headless implementer subagents under the controller (Tessera); controller reviews between tasks.

## Owner rulings binding this plan (2026-12-05, PR #443 review)

① listing amendment approved; ② not-live routed rows EXCLUDED from `signature_list` (no blank ghosts, no proposal mutation); ③ forgotten routed targets keep titles; ④ benchmark-gates classification confirmed; ⑤ rule-8 scoping classification confirmed; ⑥ both surfaces approved.

## Controller-verified pins (Kurt's two plan requests)

1. **`curated_queue_list` lives ONLY in the full server** — `src-tauri/src/mcp_server.rs` (3 occurrences); the read-only dev server (`tools/src/bin/curated_thoughts_mcp.rs`) has NO curated queue reads. Therefore: both new tools register in `mcp_server.rs` only; README `:152` (count → 19) and `:155` (full-server list) get updated; README `:157` (dev server, 7 tools) is correct and untouched.
2. **Output contract, both commands** (match `wisdom_areas_check_cmd`, `tools/src/cmds.rs:3035-3078`):
   - `--json`: success → `ReportRow` / `SignatureRow` JSON array on stdout; refusal/error → the JSON error object on stdout, exit `Ok(1)`.
   - non-`--json`: success → human-readable lines on stdout; refusal/error → the hint text as a human-readable line, exit `Ok(1)`.
   - MCP: refusal → tool error carrying the hint (same text).

## Tasks (in order; each ends with the listed gate)

1. **T1 — Routed-branch not-live exclusion** (`src-tauri/src/db/queue.rs`, routed branch ~:597-607): add the live-target filter to the join/ WHERE (`e.id IS NOT NULL AND e.deleted_at IS NULL` semantics; implement as the join condition + a WHERE guard so both the soft-deleted and the absent-row cases drop). Tests FIRST per §4.4: four fixtures — (1) `deleted_at` SET → excluded (RED), (2) row absent → excluded, no error (RED), (3) forgotten (`deleted_at` NULL, forgotten event, no live event; non-`user_stated` target) → listed WITH title (green pin), (4) live → listed with title (green pin). Gate: `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1` (queue tests only is fine mid-task).
2. **T2 — Shared validation + probe + report-side library function** (new `src-tauri/src/db/contradiction_read.rs`, `pub mod` wired in `db/mod.rs`): (a) `validate_report_params(&ReportFilter)` — pure: cursor pair + `limit >= 1`; (b) `contradiction_log_exists(&Connection)` — PRAGMA probe; (c) `cursor_exists(&Connection, &before_id, before_ms)` — `id = ? AND created_at = ?`; (d) `run_contradictions_read(&Connection, &ReportFilter)` — pure validation → probe (typed refusal w/ own hint text + error shape) → cursor-existence (typed refusal) → `contradiction::report`. Unit tests: probe refuse/auto/flag; nonexistent + mismatched cursor.
3. **T3 — Signatures-side library function** (`src-tauri/src/db/queue_read.rs` or in `queue.rs`): `run_signatures_read(&Connection)` — DD9 gate FIRST (`[]`) → mode `flag_unsigned` → probe (typed refusal) → `signature_list` (propagate errors). Unit tests: DD9-empty; DD9×old-brain → `[]`; flag-mode refusal (incl. the old-brain fixture shape from spec §5.4).
4. **T4 — MCP tools** (`src-tauri/src/mcp_server.rs` registry + `src-tauri/src/tool_dispatch.rs`): params structs (DD5; own `JsonSchema`; cursor pair + `limit >= 1` via the shared validation), dispatchers `curated_contradictions` / `curated_signature_list` per §4.2 (readonly conn; audit row per successful call only). Update `src-tauri/tests/mcp_integration.rs:551-571` to the sorted 19-name list; fix `:547` ("16"), `:572` ("17"), `:457` ("all 16 tools").
5. **T5 — CLI commands** (`tools/src/cmds.rs` + `tools/src/bin/ct.rs`): `ct wisdom contradictions` / `ct wisdom signatures` per §4.1 — read-only open, `--json` contract per the pins above, output contract per task-0 pins; CLI tests in `tools/tests/` (shape, DD9-empty, lone-cursor exit 1 + JSON, `limit=0`, cursor-existence, old-schema refusals incl. exit code).
6. **T6 — Comment + errata amendments**: `queue.rs:509-510` and `queue_api.rs:38` comment rewrites; dated errata line in `specs/2026-12-03-contradiction-precedence/spec.md` W6.2 covering (a) the listing amendment by #440 and (b) the app-visible not-live exclusion ("Your corrections" no longer lists routed corrections whose target was archived/healed).
7. **T7 — Docs**: `docs/config-reference.md` (no new keys; document commands), README command list (2 new commands), README MCP tables (`:152` count 19; `:155` add `curated_contradictions`, `curated_signature_list`; `:157` untouched).
8. **T8 — Full gate sweep** per spec §7.1 (all recipes; `CARGO_TARGET_DIR` + 30 GB check; heavy-build.owner respected), then LEDGER.md closeout.

## Rules for the executor

- The spec (rev 11) is the authority; this plan only sequences. Any conflict → STOP, record in `LEDGER.md`, continue elsewhere.
- RED-first only where the spec marks it (§4.4 fixtures 1-2); other tests are acceptance criteria.
- Read-only means no brain-content mutation; the only write on the MCP path is the fail-closed audit row. Never weaken.
- No `--yes`, no clap-level refusals (shared validation, JSON exit 1), no `git commit` — the controller commits per task.
- Stay inside the files the spec names; anything else needs a controller note in LEDGER.md first.

## Progress ledger

Tracked in this folder as `LEDGER.md` (created at T1 start).
