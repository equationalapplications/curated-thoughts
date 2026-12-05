# LEDGER — #440 implementation

Started 2026-12-05. Executor: headless implementer (Sonnet, effort low) under controller Tessera.

| Task | State | Notes |
|---|---|---|
| T1 routed exclusion | done | Fixtures 1-2 red on base, 3-4 green; all 4 green with the fix. Proposals not mutated. |
| T2 validation+probe+report fn | done | `db/contradiction_read.rs`; refusal JSON `{"error": code, "hint": text}`, codes `invalid_params` / `schema_too_old` / `unknown_cursor`. T5 should print `ReadRefusal::to_json()`. |
| T3 signatures fn | done | `queue::run_signatures_read`, same `ReadError` type. |
| T4 MCP tools | done | MCP tool error message is the refusal JSON object. Test fn name `mcp_exposes_all_17_tools_...` left as is (only the comments/message were in scope). |
| T5 CLI | pending | |
| T6 comments+errata | pending | |
| T7 docs | pending | |
| T8 gate sweep | pending | |

## Notes

- For T6 (not implemented here): spec §2 item 1 still says the errata records "rows stay listed, titles blanked". DD3, §4.9 and owner ruling ② say not-live rows are EXCLUDED. The errata should follow DD3; controller to confirm.
- `cargo fmt` on `src-tauri` reformats many files that are already unformatted on base (including parts of `queue.rs`). The unrelated churn was reverted; do not run a crate-wide fmt in later tasks without reverting it.

## impl-a2 verification of T1-T4 (2026-12-05)

- T1-T4 checked against spec rev 11; no code changes needed.
- Gates: clippy src-tauri and tools exit 0; src-tauri tests 2755 passed, 0 failed, 3 ignored; tools tests 548 passed, 1 failed; vitest 665 passed, 1 skipped. Logs in `.superpowers/impl/gates/`.
- The failure is `ct_wisdom_reads::signatures_json_shape_and_confirmations_off` (T5, not T1-T4): its fixture omits `documents.tier` (NOT NULL). Not touched.
- Another implementer (impl-b) edited this worktree during the sweep, so the clippy and tools results do not cover its final state. Rerun for T8.
- Disk: `/mnt/kv-work` fell from 40G to 7.8G free during the tools tests (`.cargo-shared-target` is 74G). Below the 30G pre-flight; nothing deleted. Controller decision needed.
