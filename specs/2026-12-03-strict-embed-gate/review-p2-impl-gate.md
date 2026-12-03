# P2 implementation gate — CT #393 (PR #437, 2026-12-03)

Scope reviewed: uncommitted Phase-2 diff (W5 query-time privacy-blocked
outcomes + W6 settings/doctor warnings), `opus-review --uncommitted`,
model opus, effort low, cap $5. 2 turns, **$0.49**. Verdict: **Approve with
minor fixes** — 0 blockers, 0 majors, 6 minors.

## Gates run (controller-run; run 2 implementer respected the heavy-build
hold, so all Rust gates fell to the controller)

- Filtered: lib `strict_embed` 5/0; `cli_doctor` 18/0; tools
  `cli_strict_embed` 6/0; `cli_wisdom_two_stage` 12/0 — all EXIT=0.
- Full serial lib+integration suite, `--features test-utils`,
  `--test-threads=1`: EXIT=0, lib 2167/0/2 + all integration targets ok.
- Full-features parity `--lib` (`test-utils,mcp-server`): **2168/0/2**
  serial EXIT=0 (P1's CI-backed pattern: remaining fullfeat integration
  links validated by the rust-ubuntu CI job on push).
- Both clippy passes (`-D warnings`): EXIT=0 (re-verified after fmt and
  after the gate-review folds).
- fmt: phase files canonical under `cargo fmt --check`; tree shows ~440
  pre-existing rustfmt diffs in files OUTSIDE the lane's phase scope
  (no fmt CI gate; drift predates this lane — disclosed, not expanded into).
- vitest full suite: **99 files, 642 passed, 1 skipped** (642 includes the
  gate-fold test added below); `tsc --noEmit` EXIT=0.

## Implementer run history

- Run 1 (cap $10): OOM-killed 11:10 by a cross-lane cargo collision — the
  ct-414 lane held the heavy-build hold while this run ran cargo without
  it. Usage unrecoverable. Partial W5 diff survived and was audited + kept
  by run 2.
- Run 2 (cap $8): EXIT=0, **$2.45**, 7 turns. Respected the hold (ct-414
  held it the entire run, >1h past its <45min note — stale claim later
  reclaimed by the controller with notes on both cards); wrote all W5/W6
  code + tests, verified frontend (RED→GREEN), deferred Rust gates to the
  controller. Rust TDD note: RED was never observed for Rust ACs (tests
  written before code, but not executed until the controller ran them).

## Gate-review findings and disposition (verbatim review below)

- Minor 1 (EmbeddingPanel stale status on profile/reindex events): DEFERRED
  with disclosure — spec requires only the privacy-mode-changed listener.
- Minor 2 (in-process hint contradicts the warning): FOLDED — hint now
  renders only when `profile_kind === "local"` (or status still loading);
  new vitest case, RED observed, then GREEN.
- Minor 3 (gate source vs counts source in `get_embedding_privacy_status`):
  DEFERRED with disclosure (single-source refactor is robustness-only).
- Minor 4 ("1 facts" plural): left verbatim — tested verbatim per spec.
- Minor 5 (formatting churn): phase files were rustfmt-canonicalized
  (run 2 hand-formatted); reviewer's one real regression (comment column
  drift at `curated_thoughts_mcp.rs:710`) FIXED. Pre-existing drift in
  non-lane files was reverted out of the diff (scope discipline).
- Minor 6 (`curated_recall_context` non-refusal error text): FOLDED —
  routed through `mcp_error_hint` to match `curated_search_code`.

Also adjudicated from the implementer's own open points: verify-scratch
"fails closed" needs NO code change — a refused sample names the refusal
constant, is counted FAILED, and its doc is never backfilled; the chunker
stamp certifies rechunk losslessness only and is orthogonal to embed
coverage. Warning gap for a Local profile with non-loopback `OLLAMA_HOST`
(the gate blocks it, no warning surfaces): SPEC-AS-WRITTEN residual,
flagged for the owner in the PR description.

## Reviewer findings (verbatim)

**Review — #393 phases W5/W6 (uncommitted diff)**

I checked the main points against the repo. `embeddings.chunk_id` is `NOT NULL` (`src-tauri/src/db/schema.rs:79`), so the `NOT IN` count can't be thrown off by a NULL value. `is_embed_privacy_refusal` looks through the whole error chain (`src-tauri/src/embedder/mod.rs:44`), so the `.context(...)` wrappers in `queries.rs` are still caught. The backend does emit `privacy-mode-changed` (`src-tauri/src/lib.rs:5488`). And the MCP binary has only two places that embed a query (`tools/src/bin/curated_thoughts_mcp.rs:206`, `:343`), and the diff covers both.

**BLOCKER**
- None.

**MAJOR**
- None.

**MINOR**
1. `src/components/settings/EmbeddingPanel.tsx:29` — The status is re-read only on `privacy-mode-changed`. If the user changes `embed_profile`, or a re-embed or backfill finishes, the `gated` flag and the counts stay stale until the panel is opened again. Either re-read when the panel gets focus, or listen for the matching profile and reindex events.
2. `src/components/settings/EmbeddingPanel.tsx:47` — The fixed hint "Runs entirely in-process. No external service is required." stays on screen above a warning saying the configured *external* service is blocked. The two lines contradict each other. Show the hint only when `profile_kind === "local"`.
3. `src-tauri/src/lib.rs:3743` — `get_embedding_privacy_status` reads the gate from `resolve_brain_paths()`, but it takes its counts from the `DbState` connection. If those ever point at different brains (for example around `switch_vault`), the panel mixes two sources. The risk is low, but deriving both from one source would be more robust.
4. `src-tauri/src/doctor/mod.rs:219` — The counts line prints "1 facts". It's tested verbatim and the spec may require that wording; if not, consider fixing the plural.
5. Formatting churn (rustfmt/import reordering) in files and parts unrelated to the change: `lib.rs` module order, `switch_vault`, `tool_dispatch.rs` recall tests, `wisdom_match.rs`, and the MCP imports. One case is a real formatting regression: the comment indentation at `curated_thoughts_mcp.rs:710` now sits around column 84. Move this churn to its own commit or revert it to keep the W5/W6 diff reviewable.
6. `tools/src/bin/curated_thoughts_mcp.rs:213` — A non-refusal error in `curated_recall_context` still uses the old `failed to embed query: {e}` text, while `curated_search_code` at `:344` now uses `mcp_error_hint`. Use `mcp_error_hint` in both for consistency.

**Notes, no change needed:** The added `privacy_blocked` key is guarded so unblocked output stays byte-identical. The `recall_cmd` exit-code logic (exit 0 with wiki hits, otherwise the bare refusal with exit 1, never 2) matches its doc comment. `finish_privacy_blocked` sends the abstention through the shared delivery tail. The tests cover AC5.1–5.3, 5.6–5.9 and 6.1–6.5, including the checks that no credentials leak.

I didn't run any tests or the build.

**Verdict:** Approve with minor fixes: no correctness or privacy defects, only small UX and diff-hygiene items.
