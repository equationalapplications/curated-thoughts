# P3 implementation gate — CT #393 (PR #437, 2026-12-03)

Scope reviewed: uncommitted W8 diff (outbox gate + download gates +
no-egress battery + tripwire), `opus-review --uncommitted`, model opus,
effort low, cap $5. 10 turns, **$0.53**. Verdict: **REQUEST CHANGES**
(0 blockers, 2 majors, 5 minors) → both majors FIXED and fix-verified
below; W8.1/W8.3 hand-verification done by the controller.

## Implementer run history (owner ruling: W8-only slim run, cap $10)

- Run (13:38): OOM-KILLED 14:20 (42 min in) by a test-binary LINK memory
  spike — the lane held the heavy-build hold the whole time, so this was
  our own link, not a collision. Usage unrecoverable. The implementer had
  essentially FINISHED the code (battery, gates, wizard, doctor, seams)
  and was in verification when killed. It also ran a tree-wide `cargo fmt`
  before dying — the controller reverted the ~33 out-of-scope reformat
  files (same scope discipline as P2) and removed its leftover
  `zz_tmp_hang_probe.rs` diagnostic (per its own header).
- Remaining verification + gate-review fixes: controller-run, $0 agent
  spend. No further implementer dispatches this lane.

## Gates (controller-run)

- cargo check (test-utils) clean; clippy both crates `-D warnings` EXIT=0
  (re-verified after every fix).
- NEW battery `strict_no_egress`: **22/0** serial. Tools MCP-binary
  egress battery `strict_no_egress_mcp`: **2/0**. Seam tests: **18/0**
  (17 + new flip-back respawn pin). cli_doctor: **19/0**. embedder lib
  tests: **30/0**. Full serial test-utils suite: EXIT=0, lib **2170/0/2**
  + all integration targets ok (pre-fix state; CI re-runs on push).
  Fullfeat `--lib` (test-utils,mcp-server): EXIT=0. vitest **646/1**
  (100 files); `tsc --noEmit` clean. fmt: W8 phase files canonical
  (pre-existing tree drift disclosed as in P1/P2).
- AC8.2 hand-verification (controller): added a scratch module with a
  networked call → `networked_sites_are_audited` FAILED as designed →
  reverted → battery 22/22 GREEN. Trip + clean both observed.

## Gate-review findings and disposition (verbatim review below)

- MAJOR 1 (legacy FastEmbed cache ignores `FASTEMBED_CACHE_DIR`, cwd-
  dependent): FIXED — new `legacy_fastembed_cache_dir(cwd)` mirrors
  fastembed 4.9.1 `get_cache_dir` (env var verbatim first, cwd fallback),
  used by BOTH `fastembed_is_cold` and `Embedder::new` migration; new
  unit test pins env-wins + cwd-fallback (1/0).
- MAJOR 2 (outbox worker never respawns after leaving Strict): FIXED —
  `set_privacy_mode_inner`'s non-Strict branch respawns the worker when
  `DATABASE_URL` is configured and no live handle exists (spec W8.4
  item 2: rows "are processed when the worker next runs in a non-Strict
  mode" — restart-only did not satisfy it). No AppHandle passed (runtime-
  generic inner) → no `outbox-worker-started` emit; the frontend refreshes
  via `privacy-mode-changed` + `outbox_is_configured`. New seam test pins
  Strict→Connected respawn + `outbox_is_configured_inner` true (18/18).
- Minor 3 (unused refusal predicate): FOLDED — `init_fastembed` now
  surfaces the bare `DOWNLOAD_PRIVACY_REFUSAL_MSG` constant via
  `is_download_privacy_refusal_err` wherever the refusal sits in the
  chain (W3 boundary rule).
- Minor 4 (migration copy fallback remove_file edge): DEFERRED with
  disclosure (error is logged; unlikely path).
- Minor 5 ("1 facts" plural): DEFERRED — wording shared with the W6 spec
  text; same disposition as the P2 receipt.
- Minor 6 (migration/cache unit tests beyond doctor path): PARTIALLY
  FOLDED via the MAJOR-1 path test; full `prepare_fastembed_cache`
  matrix deferred with disclosure.
- Minor 7 (fmt noise in feature diff): the implementer's tree-wide fmt
  sweep was REVERTED to lane scope before review landed; the in-scope
  rustfmt canonicalization is noted here and in the commit message.

## Reviewer findings (verbatim)

I'm writing up the review now; I checked the key claims against the repo and the vendored fastembed 4.9.1 source.

## Review — #393 W8.4 / W8.5 (strict-embed uncommitted diff)

Things I checked that hold up:
- **Outbox poll loop:** the new `continue` (`src-tauri/src/outbox/mod.rs:356`) still runs after `wait_for_cancel`, so it does not busy-spin.
- **`HF_HOME`:** fastembed 4.9.1 really does let `HF_HOME` replace the cache dir you give it (`fastembed-4.9.1/src/common.rs:166`). Following it in `effective_fastembed_cache` is correct.
- **`spawn_postgres_worker`:** it now returns `Option`. All four callers handle `None`, and the 250 ms idle check sits before any connection is opened.
- **Strict flip:** stopping the worker without emitting `outbox-worker-stopped` matches the comment and AC8.5, and the new test pins that behaviour.

### BLOCKER
None.

### MAJOR
1. **The old-cache location depends on the working directory, so detection and migration are unreliable** — `src-tauri/src/embedder/mod.rs:400` (`LEGACY_FASTEMBED_CACHE_DIR`), used at `:438-441` and `:553`.
   - Before this change, fastembed resolved its cache through `get_cache_dir()`. That reads `FASTEMBED_CACHE_DIR` first and only then falls back to a cwd-relative `.fastembed_cache` (`fastembed-4.9.1/src/common.rs:10-11`). The new code hardcodes the cwd-relative path and ignores the env var. A user who had set `FASTEMBED_CACHE_DIR` gets no migration, and under Strict that means a refusal even though the model is on disk.
   - `fastembed_is_cold` uses the same cwd-relative path. So the `doctor` warning and `get_embedding_privacy_status` give different answers depending on where `doctor` is run from. Running from a directory that has a `.fastembed_cache` hides the warning, even though the app (with a different cwd) would refuse.
   - Fix: build the old-cache path from `FASTEMBED_CACHE_DIR` with the cwd fallback, and add a test that runs the status check from a different cwd.

2. **After going Strict and back, the outbox stays off with no signal** — `src-tauri/src/lib.rs:5531-5540` together with `outbox_is_configured_inner` (`:5442`).
   - Flipping to Strict removes the worker handle. While Strict, `outbox_is_configured` returns true (`gated_by_strict()`), so rows keep queuing.
   - After a flip back to Ephemeral or Connected, nothing respawns the worker. `outbox_is_configured` then returns false, because there is no handle and Strict is off. The frontend stops queuing, and the rows queued during Strict are never pushed until an app restart or a manual `start_outbox_worker`.
   - Either respawn the worker in the non-Strict branch of `set_privacy_mode_inner`, or confirm that the spec accepts "restart required". If the spec doesn't say, ask the owner rather than decide here (AGENTS.md authority chain).

### MINOR
3. `is_download_privacy_refusal_err` (`src-tauri/src/embedder/mod.rs:388`) has no callers in `src-tauri/src`. `init_fastembed` (`lib.rs:3657-3667`) just calls `e.to_string()`, which works today only because the refusal is the outermost error. Either use the helper or remove it.
4. The `migrate_legacy_fastembed_cache` copy fallback (`embedder/mod.rs:~455`) calls `remove_file` on the target. If something already at that path is a directory, this fails with an error instead of replacing it. That is unlikely, but the error is only logged with `eprintln!`, so a migration that keeps failing could go unnoticed. Low impact.
5. The `EmbeddingPanel` warning (`src/components/settings/EmbeddingPanel.tsx:48`) always says "N facts", so a count of 1 reads "1 facts". Same for the existing wording if it is shared.
6. The new migration and cache-check logic has no tests: `prepare_fastembed_cache` itself (migration, the "same directory" guard, refusing under Strict when cold, the `None` config error) and `warm_snapshot` with a partial snapshot. Only the `doctor` path is covered.
7. The `lib.rs:89-91` re-export reorder and the `tools/tests/common` changes are pure `rustfmt` noise mixed into a feature diff. That's fine, but say so in the commit message.

**Verdict:** request changes. Fix MAJOR #1 (old-cache path ignores `FASTEMBED_CACHE_DIR` and depends on cwd) and get a spec ruling on MAJOR #2 (outbox not restarted after leaving Strict) before merging.
