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
- **Pre-flight**: `df -h "$(dirname "$CARGO_TARGET_DIR")"` must show ≥30G free before
  launching full test suites (check the filesystem that actually holds the build
  cache, not `/`); fresh builds reach tens of GB.
- **On linker `Bus error` (signal 7) or `ENOSPC` / `os error 122`**: the disk
  hit 100% under the build — this is an environment failure. STOP and report.
  NEVER delete caches to unblock yourself; cache deletion is a controller
  decision made only after `lsof +D <dir>` confirms no open handles.
- **No stray target dirs**: only `.cargo-shared-target/` should exist in the
  repo. If you find `target/` elsewhere (e.g. `src-tauri/target/`), verify no
  open handles (`lsof +D`) and remove it.
- **Worktrees**: Rust/cargo work runs SERIAL — never inside a parallel wave
  (2 concurrent cargo worktrees max machine-wide). Wave done includes
  `git worktree remove` + build-dir cleanup; verify `df -h /` before the next
  stage.
- **Post-session sweep**: `du -sh .cargo-shared-target` and check for stray
  `target/` dirs before ending a session that ran Rust gates.
