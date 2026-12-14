# Curated Thoughts — agent notes

## Spec workflow (SDD)

- **Read INTENT.md first.** INTENT wins on *intent*, specs on
  *detail*; a spec that contradicts a rule — or the `CONTRIBUTING.md`
  sections INTENT incorporates (§Change process, §Review ladder,
  §Benchmark gates, §Standing exceptions, §Mechanics by rule) — is
  wrong until amended by an owner-approved PR.
- **Authority chain:** INTENT (with its incorporated `CONTRIBUTING.md`
  sections) beats spec beats plan beats prompt. When the spec does not
  answer a question, STOP and ask — never invent. Cite INTENT by rule
  number or part name, never by line; rule numbers are permanent.
- **Specs live in `specs/<name>/`** — one folder per cycle: `spec.md`,
  `plan.md`, `LEDGER.md`. The folder is the unit of review.
- **Lifecycle:** the spec's status line carries `Draft` → `Reviewed` →
  `Implemented`; one PR carries spec + plan + implementation and stays
  draft until implemented; `plan.md` + `LEDGER.md` are transient
  in-flight scaffolding — the ready-time cleanup commit removes them
  before merge, and their durable receipts (review verdicts,
  dispositions, waivers) are folded into the spec's Errata and archived
  in `specs/<name>/reviews/` post-merge (owner ruling 2026-12-12,
  PR #492: "Clean up merge is required per SOP. The spec is wrong in
  that regard."); after merge, a follow-through
  commit — a direct commit on main touching spec-folder status lines only —
  flips the spec status line to `Implemented` (citing the
  merge commit). A cleanup PR that only deletes scaffolding is never
  needed.
- **INTENT.md is static** — not a status ledger (Kurt ruling 2026-11-04):
  no Built/Planned status lines, no delivery progress. Implementation
  status lives in the spec's status line and LEDGER while in flight, and
  in the delivery records after merge.
- **Where decisions live:** the spec folder while in flight; the recorded
  decision history after merge. Standing owner rulings on gates and
  rule divergences live in `CONTRIBUTING.md` (§Benchmark gates,
  §Standing exceptions); single-PR waivers live in that spec's Errata
  and the PR body (other mentions are pointers, not authority).
- **The roadmap is the plan's status carrier** (`docs/ROADMAP.md`): when
  a roadmap step completes, its dated done mark is written in a
  pre-merge commit of the completing PR (never in the post-merge
  follow-through commit), per that file's "How status works"
  rules; when a PR absorbs part of a step, the corrected status
  line lands in the same PR.

## Disk storage & build locations (read before running cargo)

This repo's Rust builds have filled the disk to 100% twice (Oct 2026), crashing
the machine. Root cause both times: multiple build-cache trees from an
inconsistently-set `CARGO_TARGET_DIR`. Follow these rules exactly.

- **ONE canonical build location**: `<repo-root>/.cargo-shared-target/`. Before
  any cargo command, export
  `CARGO_TARGET_DIR=<absolute repo root>/.cargo-shared-target`.
  A RELATIVE value resolves against the current directory — running from
  `tools/` or `src-tauri/` with a bare `.cargo-shared-target` silently creates a
  second multi-GB tree. Always use the absolute path.
- **Worktree lanes build into the SHARED machine cache, not a per-worktree
  tree**: when working in a git worktree of this repo, export
  `CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts` (the shared
  warm cache; owner ruling 2026-12-12, CONTRIBUTING §Standing exceptions E4).
  A per-worktree `target/` is forbidden — the #410 lane grew one to 66G.
  The `<repo-root>/.cargo-shared-target` default above applies to the primary
  clone only.
- **Pre-flight**: `df -h "$(dirname "$CARGO_TARGET_DIR")"` must show ≥30G free before
  launching full test suites (check the filesystem that actually holds the build
  cache, not `/`); fresh builds reach tens of GB.
- **On linker `Bus error` (signal 7) or `ENOSPC` / `os error 122`**: the disk
  hit 100% under the build — this is an environment failure. STOP and report.
  NEVER delete caches to unblock yourself (hard ban below); only the
  owner-phrase exception authorizes any cache reset.
- **No stray target dirs**: only `.cargo-shared-target/` should exist in the
  repo, and ONLY in the primary clone. In a git worktree NEITHER `target/`
  NOR `.cargo-shared-target/` may exist (worktrees point `CARGO_TARGET_DIR`
  at the shared cache). If you find `target/` elsewhere (e.g.
  `src-tauri/target/`), verify no open handles (`lsof +D`) and remove it.
- **Worktrees**: Rust/cargo work runs SERIAL — never inside a parallel wave
  (2 concurrent cargo worktrees max machine-wide). Wave done includes
  `git worktree remove` + build-dir cleanup; verify the filesystem that holds
  `$CARGO_TARGET_DIR` before the next stage:
  `df -h "$(dirname "$CARGO_TARGET_DIR")"` (never just `/`).
- **Profile-carry rule (T4-c1 M1, owner-ruled 2026-12-13)**: a lane MUST
  carry the build-hygiene profile commit (rebase or merge current `main`)
  BEFORE its first cargo run against the shared cache. Lanes on pre-profile
  code compile at `debug=2` and fork a second multi-GB artifact graph
  (~60G/battery) beside the warm cache.
- **Shared-cache staleness guard (T4-c1 M2, option (a), owner-ruled
  2026-12-13; widened to EVERY cargo run 2026-12-14)**: cargo freshness is
  mtime-based and member artifact names are identical across worktrees, so
  a lane that runs ANY cargo command after ANOTHER lane has built can run
  that other lane's code. Before ANY cargo run (gate battery, bench rerun,
  focused `cargo test`, `cargo check`, clippy), if another lane has built
  since your last build, touch tracked member sources (`src-tauri/`,
  `tools/`) or verify artifact freshness; never trust "Fresh" across a
  lane boundary.
- **Post-session sweep**: `du -sh "$CARGO_TARGET_DIR"` (resolves to the
  shared cache from a worktree, `.cargo-shared-target` from the primary
  clone) and check for stray `target/` dirs before ending a session that ran
  Rust gates.
- **HARD BAN — never wipe the warm cargo cache** (owner ruling 2026-12-13,
  card t_2c1d9357): agents and closeout scripts are strictly forbidden from
  running `cargo clean` or deleting/resetting the shared `CARGO_TARGET_DIR` —
  at lane start, mid-lane, or PR closeout. Wiping the warm `.rlib`/`.rmeta`/
  `build/`/`incremental/` dependency cache wastes 20–45 minutes of cold
  recompilation on the very next PR. The 2026-12-13
  `debug=2 → line-tables-only` re-seed (t_2c1d9357) was the LAST
  UNCONDITIONAL wipe; any further cache reset requires the owner phrase
  below.
- **No ad-hoc flag overrides**: changing `RUSTFLAGS` or setting
  `CARGO_PROFILE_*` env overrides per lane is forbidden — flag drift forks
  artifact hashes and bypasses the warm cache. All lanes use the workspace
  `Cargo.toml` profile defaults as-is (env overrides also silently defeat a
  profile change like the `line-tables-only` default).
- **Reclaiming disk — surgical executable prune ONLY** (keep `.rlib`/`.rmeta`
  100% intact): if `/mnt/kv-work` approaches the 30,720 MiB floor (after a
  full `--tests` gate battery, or after an `ENOSPC`/`Bus error` event), this
  prune is the SANCTIONED reclaim — the hard ban above still forbids any
  full reset. Reclaim exclusively by pruning linked test executables:
  CLAIM `heavy-build.owner` FIRST and hold it until the `find -delete`
  finishes — other lanes queue behind this file before any cargo run, so
  holding it through the deletion closes the window where a sibling lane
  claims the file and starts cargo between the checks and the delete.
  THEN verify BOTH: no open handles on the prune dir (`lsof +D <dir>`) AND
  zero `cargo`/`rustc` processes machine-wide, and announce the prune on
  the lane's coordination card first; release the owner file when the
  delete completes:
  - ALLOWED to delete: top-level hashed ELF executables in
    `$CARGO_TARGET_DIR/debug/deps/` — dry-run first, inspect the list, then
    delete:
    `find "$CARGO_TARGET_DIR/debug/deps" -maxdepth 1 -type f -executable
    ! -name '*.so' ! -name '*.a' ! -name '*.rlib' ! -name '*.rmeta'
    ! -name '*.d' -print` — the `-executable` test is the exec BIT, not ELF
    format, so verify every listed file is a linked test binary before
    re-running the same `find` with `-delete` in place of `-print` — plus
    dead per-worktree directories after a PR merges (worktrees should not
    contain a `target/` anyway — all worktrees point `CARGO_TARGET_DIR` at
    the shared cache). A prune pays a relink of the affected test binaries
    on the next run — cheap ONLY because `incremental/` and the `.rlib`/
    `.rmeta` dependency graph stay warm; it is not free.
  - NEVER delete: `*.rlib`, `*.rmeta`, `*.d`, `*.so` proc-macro dylibs,
    `.a` static archives, `$CARGO_TARGET_DIR/debug/build/`, or
    `$CARGO_TARGET_DIR/debug/incremental/`. (`.a` deletion is OUT per the
    owner SOP 2026-12-13 — the #491 controller prune deleted `.a`
    alongside executables; do not repeat that.)
  - ESCALATION: if a prune does not restore the 30G floor (e.g. growth in
    `release/`, superseded `.rlib`s after dependency bumps, or check/clippy
    metadata), STOP and ask the owner — do not improvise further deletions.
- **Full shared-cache reset is OWNER-ONLY**: permitted only when the human
  owner explicitly writes the exact phrase **"reset shared cargo cache"** in
  chat (e.g. after a Rust toolchain upgrade or workspace profile change). A
  general "clean up after merge" instruction means remove the merged git
  worktree only — leave the shared `CARGO_TARGET_DIR` untouched and warm.
- **Build-hygiene profiles**: the workspace `[profile.dev]` and
  `[profile.test]` sections in the root `Cargo.toml` carry
  `debug = "line-tables-only"` (owner-directed 2026-12-12; the shared cache
  was re-seeded under them on 2026-12-13, post-#491). They MUST stay
  identical to each other so `cargo build` and `cargo test` share one
  dependency `.rlib` graph; changing one profile alone mints new
  artifact hashes and strands dead artifacts beside the warm cache. NOTE:
  `cargo check` metadata is a separate unit set that build mode does NOT
  reuse (probe-verified 2026-12-13: build after a fresh check recompiles;
  only build scripts and proc-macros are shared across modes) — the saving
  comes from the build/test pairing, not from check. The explicit
  `[profile.test]` stanza is DELIBERATE (owner-directed) even though `test`
  inherits `dev`: keeping both blocks side by side makes any drift visible
  in a single diff. Do not remove these to "speed up a build"; the profile
  IS the disk-space fix.
