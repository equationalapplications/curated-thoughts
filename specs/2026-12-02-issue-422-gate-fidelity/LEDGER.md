# Gate ledger — CT #422 Task 8 (2026-12-03)

**Gate run:** run 3 (`proc_5744e2588eb2`) + §3.4-fallback re-run (`proc_dd7062b9b885`)
+ timing probes. Logs: `/mnt/kv-work/scratch/tmp/ct422-gates/` (golden.log,
red.log, suite2.log, clippy2.log, probe-*.log, gates-run*.log).

## Receipts

- **Golden at own commit `290f1463`:** exit 0 — `1 passed; 0 failed`. The
  hand-derived byte-exact prompt literal is execution-verified.
- **RED at own commit `b3c9ad0b`:** `FAILED. 0 passed; 1 failed`,
  `red_exit=101`, panic = "out-of-window phrase must be refused", no
  `error[E]`. Attribution exact: the test fails only because the loader
  (pre-enforcement) accepts an out-of-window phrase.
- **Full src-tauri suite at HEAD:** exit 0 — 60 result lines, 0 failures
  (lib: `2138 passed; 0 failed; 2 ignored` over 2140 tests). All 12
  named leave-out tests ok, including
  `leave_out_shared_connection_window_matches_fresh`.
- **Clippy:** src-tauri `--features test-utils`, src-tauri
  `--features test-utils,mcp-server`, tools — all `-D warnings`, 0
  warnings.
- **Pinned count:** lib base count 2131 (RED-commit filter line: 2131
  filtered) → HEAD 2140 total: net +9 as the plan expects (golden + RED +
  seven GREEN/parity tests; Task 5 #7 edits, adds none).

## Cost note (spec §3.4)

- Baseline (RED commit, pure runtime): **2.62 s**
- HEAD (pure runtime — warm build, zero recompiles, feature set matched
  `test-utils,mcp-server`): **0.76 s**; the sidecars test itself reports
  `finished in 0.00s`.
- **Delta: −1.86 s. Cost bar met** (bar: <2 s per `load_fixtures` call).

### Measurement-artifact lesson (recorded for every future gate)

The first "after" measurements (51.81 s / 54.40 s) were ARTIFACTS:
`/usr/bin/time` wrapped a `cargo test` whose feature set differed from
the preceding build (`--features test-utils` vs `test-utils,mcp-server`),
forcing a ~50 s rebuild INSIDE the timed window. Run 1's +49 s "cost of
80 fresh DB opens" never existed. Clean cost measurement requires: (1)
the timed command's feature set matches the warm build's, (2) zero
`Compiling` lines in the timed run, (3) when in doubt, run the identical
command twice and read the second.

### §3.4 fallback disposition

The shared-connection fallback (`c6842f7b`) is LANDED and green — its
parity pin (shared `truncated` == fresh for first and last corpus
fixture, seeded in `load_fixtures` order) passes. It is kept: strictly
fewer opens (1 vs 80), no measurable runtime cost either way, and it
removes a per-fixture migration dependency. The harvested loader stays
per-fixture exact (not the hot path).

## Environment prep (controller-side, recorded — plan Task 0 gap)

- `dist/` frontend bundle: gitignored; fresh worktrees must run
  `pnpm install --frozen-lockfile && pnpm run build` before any cargo
  gate (tauri build script reads `../dist`).
- MCP sidecar `src-tauri/binaries/curated-thoughts-mcp-x86_64-unknown-linux-gnu`:
  gitignored; copied from the primary checkout (valid: `tools/` is
  byte-identical to base in this lane). `scripts/build-local-bundle.sh`
  builds it from source.

## Post-run sweep

- `df -h /mnt/kv-work`: 117G total, 53G used, **59G avail (48%)**
- `du -sh` build tree: **7.1G** (`.cargo-shared-target`, worktree-local
  per AGENTS.md; unification owner-parked, resource card `t_49005a62`)
- No stray `target/` directory; tree clean except this file.
