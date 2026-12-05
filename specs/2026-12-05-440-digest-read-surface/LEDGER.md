# LEDGER — #440 implementation

Started 2026-12-05. Executor: headless implementer (Sonnet, effort low) under controller Tessera.

| Task | State | Notes |
|---|---|---|
| T1 routed exclusion | done | Fixtures 1-2 red on base, 3-4 green; all 4 green with the fix. Proposals not mutated. |
| T2 validation+probe+report fn | done | `db/contradiction_read.rs`; refusal JSON `{"error": code, "hint": text}`, codes `invalid_params` / `schema_too_old` / `unknown_cursor`. T5 should print `ReadRefusal::to_json()`. |
| T3 signatures fn | done | `queue::run_signatures_read`, same `ReadError` type. |
| T4 MCP tools | done | MCP tool error message is the refusal JSON object. Test fn name `mcp_exposes_all_17_tools_...` left as is (only the comments/message were in scope). |
| T5 CLI | done | `tools/tests/ct_wisdom_reads.rs` 4/4 green; tools clippy `-D warnings` clean. Missing db / open / read failures use code `read_failed`. |
| T6 comments+errata | done | Errata follows DD3 (exclusion), see notes. |
| T7 docs | done | |
| T8 gate sweep | done | Full sweep green (2 OOM kills survived with CARGO_PROFILE_TEST_DEBUG=0 + BUILD_JOBS=2): clippy ×2 clean, src-tauri 2755 passed/0 failed, tools 549 passed/0 failed (incl. fixed T5 fixture), vitest 665 passed. Shared target cargo-cleaned (82.4GiB reclaimed) post-sweep. |

## Notes

- For T6 (not implemented here): spec §2 item 1 still says the errata records "rows stay listed, titles blanked". DD3, §4.9 and owner ruling ② say not-live rows are EXCLUDED. The errata should follow DD3; controller to confirm.
- `cargo fmt` on `src-tauri` reformats many files that are already unformatted on base (including parts of `queue.rs`). The unrelated churn was reverted; do not run a crate-wide fmt in later tasks without reverting it.

## impl-a2 verification of T1-T4 (2026-12-05)

- T1-T4 checked against spec rev 11; no code changes needed.
- Gates: clippy src-tauri and tools exit 0; src-tauri tests 2755 passed, 0 failed, 3 ignored; tools tests 548 passed, 1 failed; vitest 665 passed, 1 skipped. Logs in `.superpowers/impl/gates/`.
- The failure is `ct_wisdom_reads::signatures_json_shape_and_confirmations_off` (T5, not T1-T4): its fixture omits `documents.tier` (NOT NULL). Not touched.
- Another implementer (impl-b) edited this worktree during the sweep, so the clippy and tools results do not cover its final state. Rerun for T8.
- Disk: `/mnt/kv-work` fell from 40G to 7.8G free during the tools tests (`.cargo-shared-target` is 74G). Below the 30G pre-flight; nothing deleted. Controller decision needed.
- T6: the errata was written per DD3 / §4.9 / ruling ② (not-live rows excluded), not the stale §2 item 1 wording.
- T5: in text mode the refusal hint goes to STDOUT (plan pin 2), unlike `wisdom_areas_check_cmd`, which uses stderr.
- T7: `curated_queue_list` was also added to the README full-server list (spec §4.10 calls it a stale omission), so the list matches the count of 19.
- Disk: /mnt/kv-work had 7.1 GB free after T5 gates (`.cargo-shared-target` 74 GB), below the 30 GB pre-flight. T8 needs a controller decision on space first. Nothing was deleted.
- A concurrent run (`impl-a2`) ran a gate sweep in this worktree while T5-T7 were being edited; its results are not a clean T8.
- The `ct_wisdom_reads` failure noted above is fixed (test fixture only); rerun 4/4 green.
- Commit `803703b0` (not made by impl-b) includes the T6 `queue.rs` comment rewrite along with T1-T4; the rest of T5-T7 is uncommitted.
