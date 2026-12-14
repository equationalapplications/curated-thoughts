# T4 Fable r1 fence — PR #496 Wave A whole-branch (lane/bundle2-waveA-spec @ 56c0abf7)

## Review scope
Whole-branch: `git diff origin/main...origin/lane/bundle2-waveA-spec` (merge-base 1ce34b76,
post-#495 main). 12 files, ~5000 insertions. The branch carries the reviewed spec
(`specs/2026-12-12-ledger-honesty-waveA/spec.md`, status Reviewed), plan.md, LEDGER.md
(rows 1-10, in-tree per this repo's AGENTS.md lifecycle), and the Wave A implementation
(WI-A..WI-E for issues #479/#481/#482/#483/#484).

## Settled adjudications — do NOT re-raise without NEW evidence

The plan-gate cycle (4 Opus rounds, APPROVE WITH NITS r4) and the whole-branch T3 Opus r1
verdict (APPROVE WITH NITS, 0 BLOCKER / 0 MAJOR / 2 MINOR / 5 NIT, at head 6aaef64e) closed
with every finding folded in commit `ae4c3c31`:

1. MINOR stage-vs-seed stranding window → closed with post-INSERT re-probe through the
   guarded flip (`ae4c3c31`).
2. MINOR dispatcher source-text pin → `wi_a_dispatcher_sites_route_through_kick_decision`
   test added + dead if/else removed (`ae4c3c31`).
3-7. NITs (AGENTS_DEPOSIT_PREFIX reuse, redundant staging_eligible check dropped, v37 test
   placement, V35 comment alignment, test_only take semantics) → all folded (`ae4c3c31`).

The plan-review cycle's r1-r3 findings (18→4→1, incl. the WI-A V37 migration redesign, the
seed-level test reshape, and the spawn_decision/kick_decision extraction) are likewise
folded and receipted in the in-tree LEDGER. Owner ruling recorded in spec §3.1:
KICK_LABEL_APPLIED_TERMINAL = "skipped" (msg 1581867429640806502).

## Changed since the T3 verdict — FRESH adjudicable text (scrutinize these)

- `e3ddaff2` — battery-caught V37 tail-pin/sweep-disposition completions (test-only).
- `3e038885` — the 3 §7.3.8 integration pins in tests/pipeline.rs updated per spec WI-D
  Tests (d) (test-only).
- `e703ebec` / `56c0abf7` — LEDGER rows 8-10 (docs-only).
- `aabfd5c8` — the ONLY new product-code change since T3: rust-macos CI regression fix.
  Background (controller-verified live 2026-12-14): rust-macos CI failed on every branch
  push; the 3 watcher-lane ledger tests landed `ingested` instead of `failed`. Root cause:
  `source_path_candidates` (src-tauri/src/librarian/mod.rs) relativized the source path only
  via raw `strip_prefix` against the CANONICALIZED vault root; macOS TempDir spellings
  (/var/... under the /private/var symlink) defeat the match, the V25
  `immutable-source-files/agents → synthesize` folder rule is never found, `get_folder_mode`
  degrades to default `summarize`, and WI-B's mode gate then classifies the unknown-target
  drop as designed-empty. Fix: the relativization now ALSO tries the input's canonical
  spelling (same derivation family as documents.path keys). RED-first regression test
  `get_folder_mode_matches_v25_rules_for_non_canonical_absolute_paths` in
  src-tauri/src/db/connection.rs (symlink repro, deterministic on Linux). Verify this fix
  adds no new path-matching hazard (e.g. symlink-sensitivity of the added candidate,
  dedupe behavior, nonexistent-path fallback).

## Process notes (recorded, not findings)
- Tier-1.5 rungs did not run on this PR as a separate ladder table: the owner directed the
  3-3 cycle directly (T3 r1 satisfied by the whole-branch Opus review; this dispatch is T4
  r1). Sonnet implementer children ran RED-first per task with controller gate re-runs.
- CI on this head must be green (rust-macos was the failing check; the fix targets it).
  Reviewers cannot run tests — controller-run gate receipts are in LEDGER rows 2-10.
