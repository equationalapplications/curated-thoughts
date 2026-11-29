# Plan: expo-llm-wiki 9.20.1 adoption + ledger-valve port (PR #411)

Status: Approved scope (owner ruling 2026-11-28, Discord msg
1576402727355944971): bump + valve on PR #411; tree-wide `cargo fmt` +
CI `fmt --check` + `.git-blame-ignore-revs` split to a fast-follow PR
after lane PRs #406–#409 merge. Spec:
`specs/2026-11-28-expo-llm-wiki-9.20-bump-fmt-ci/spec.md` (rev 3, with
owner spec-cleanups 2026-11-29 folded — FIFO pin, in-transaction marker
re-check pin, warn-threshold assertions, lockstep-release check).

Rev 2 — 2026-11-29. Folds the Tier-3 Opus plan-review r1 (REQUEST
CHANGES: 3 MAJOR, 6 MINOR, 4 NIT — all ACCEPTED; spend $0.73) and the
owner's spec cleanups. Cycle 2 (spend $0.55): APPROVE WITH NITS — 0
MAJOR, 0 blockers; C2-m1/m2 and C2-n1..n4 all ADOPTED in the
implementation (inner `trim_pending_overflow` fn + direct NOT EXISTS
pin test; warn fields carried on the outcome; 500/501 boundary; hookless
gate note; transaction placement stated; 9.19.0 tag verified for
`d8185687`). Cycle CONVERGED. Findings:
`.hermes/cache/scratch/ct-epic/ct-deps-pr411-plan-review-findings.md`.

Worktree: `~/code/github/equationalapplications/ct-deps-fmt`, branch
`deps-expo-llm-wiki-9.20-fmt-ci`. Two tasks, one commit each, bump first.

## Task 1 — chore(deps): adopt expo-llm-wiki 9.20.1

1. Lockstep check (owner cleanup 3; already verified 2026-11-29):
   `npm view @equationalapplications/<pkg> version` for `core-llm-wiki`,
   `core-okf`, `react-llm-wiki`, `schema-org-llm-wiki`,
   `schema-software-org` — all at 9.20.1, so the `core-okf` override
   moves in lockstep with `core-llm-wiki`.
2. Enumerate every `9.18.0` pin site: `grep -rn '"9.18.0"'` plus
   `grep -rn '9\.18\.0'` over `package.json`, `src-tauri/src/`, `scripts/`,
   `.github/`. Expected exactly six dependency lines (`package.json` deps
   lines 50-53 + `package.json` `pnpm.overrides` lines 8-9) and one Rust
   constant (`src-tauri/src/db/schema_guard.rs:8`). Any additional site
   found must be listed and justified in the commit body, not silently
   edited. (r1 review verified these cites and found no other code or CI
   sites — only CHANGELOG and `.hermes/` history, which stay untouched.)
3. Bump all six lines and the constant to `9.20.1`. Keep the override
   pair (core-llm-wiki, core-okf) moving together (spec evidence §2.8).
4. Regenerate the lockfile: `pnpm install` in the worktree (network
   fetches first-party tarballs from the registry; first-party packages
   are age-gate exempt — spec evidence §2.7).
5. Verify resolution (r1 n4): `grep -n '@equationalapplications/.*9\.18\.0'
   pnpm-lock.yaml` must return nothing; the lock's `overrides:` block and
   the importer `specifier:` lines all read 9.20.1 for the six packages.
6. Gates: `pnpm test` (vitest suite, includes `engine9-setup-compat`
   against the real 9.20.1 engine), `pnpm typecheck`. Read exit codes.
7. Commit `chore(deps): adopt expo-llm-wiki 9.20.1 (pins, overrides, lockfile)`.
   Disclosed in the body: merging cuts CT 3.21.1 per `.releaserc.json`
   `chore(deps)` → patch.

## Task 2 — fix(prune): port the engine's prune-time ledger valve

### Design

Named constants matching the engine names (`MaintenanceService.ts`):
`MAX_PENDING_LEDGER_ROWS = 10_000`, `WARN_PENDING_LEDGER_ROWS = 500`,
`TRIM_CHUNK_ROWS = 5_000`, plus `debug_assert!(TRIM_CHUNK_ROWS <=
MAX_PENDING_LEDGER_ROWS)` mirroring the engine's chunk-vs-cap guard.

New function in `src-tauri/src/lib.rs` beside `prune_old_librarian_inferred`
(`:2860`):

```text
fn trim_vector_removal_backlog(conn: &rusqlite::Connection) -> Result<BacklogOutcome, String>
```

`BacklogOutcome` is an enum so tests assert outcomes, never parse logs:
`Trimmed(usize)`, `WarnBacklog { count: i64 }`, `Noop`.

Semantics mirror the engine valve commit-by-commit (`MaintenanceService.ts`
valve + `VectorRemovalRepository::trimPendingOverflow` at tag v9.20.1),
with two disclosed adaptations — global scope (no `entity_id` filter) and
the backlog warning not gated on `owner === 'host'` (CT is always the
host). Both go in the commit body and the spec's adaptation note (§5):

1. Ledger-present probe (engine `ledgerPresent()`, r1 m2): check
   `sqlite_master` for `llm_wiki_vector_removals`; absent → `Noop`.
   A store before the ledger migration never logs a trim failure.
2. Open one transaction (`conn.unchecked_transaction()`); the probes and
   the DELETE run inside it, like the engine (r1 m1; owner cleanup 2b).
3. External-index branch, mirroring the engine's structure: read
   `external_index_in_use` from `llm_wiki_meta`. If the value is exactly
   `'1'`: count pending rows (`confirmed_at IS NULL`); if count > 500 →
   `WarnBacklog { count }` (caller logs `vector_removals_backlog` with
   count, oldest `enqueued_at`, `max_attempts`). Delete nothing. At 500
   or fewer pending the warning stays quiet (r1 m3; owner cleanup 2b).
   Only the exact value `'1'` blocks; absent or `'0'` trims.
4. Trim branch — oldest-first FIFO, matching `trimPendingOverflow`
   (owner cleanup 2a, r1 M1): `cap_row` = seq of the pending row at
   `ORDER BY seq DESC LIMIT 1 OFFSET 10000` — the newest row just past
   the cap. Missing cap row → `Noop`, nothing deleted, whatever the
   chunk probe says (engine `if (!capRow) return 0`, r1 M2).
   `chunk_row` = seq at `ORDER BY seq ASC LIMIT 1 OFFSET 4999`;
   `cutoff = MIN(cap_row.seq, chunk_row.seq)` when the chunk row is
   present, else `cutoff = cap_row.seq`.
5. The DELETE carries the engine's in-transaction guard verbatim
   (r1 m1; owner cleanup 2b): `DELETE ... WHERE confirmed_at IS NULL AND
   seq <= ? AND NOT EXISTS (SELECT 1 FROM llm_wiki_meta WHERE key =
   'external_index_in_use' AND value = '1')`. One chunk per prune call,
   converging to the 10 000 cap across repeated prunes, exactly like the
   engine. Return `Trimmed(changes)`. The ordering guarantees the OLDEST
   pending rows are removed while the newest 10 000 survive. Bound per
   call (owner review 2026-11-29, verified against `d8185687`: the engine
   calls `trimPendingOverflow` once per prune, one cutoff-bounded DELETE,
   no loop): N ≤ 15 000 converges in ONE call; N > 15 000 trims 5 000
   per call, converging after ⌈(N − 10 000) / 5 000⌉ calls.
6. Note in a code comment (r1 n1): the global `ORDER BY seq` cannot use
   `llm_wiki_vector_removals_pending (entity_id, attempts, seq)` for
   ordering — a full partial-index scan plus sort, fine at 10⁴ rows; do
   not add an index for it.
7. On any error → `Err(reason)`; the caller logs
   `vector_removals_trim_failed` with the reason and continues. The
   prune NEVER fails because the valve failed.

Call site (r1 m4): `run_wiki_prune` (`:3030`) runs the valve as its own
best-effort step outside the librarian prune's result path — the engine
runs the valve "outside every prunable/retention guard". Concretely: bind
`prune_old_librarian_inferred`'s `Result` without `?`, run the valve in
its own `match` (log each outcome; log `Err` as
`vector_removals_trim_failed`), then propagate the librarian result. A
failed librarian prune still runs the valve and the librarian error still
fails the command.

### Tests (RED-first, in the lib.rs tests module, beside the
`prune_old_librarian_inferred` tests at `:5787`/`:6403`; reuse their
fixture helpers — locate by symbol)

1. `valve_noop_when_ledger_table_absent` (r1 m2): DB without the ledger
   table → `Noop`, no error.
2. `valve_noop_on_empty_ledger`: zero rows → `Noop`, no error.
3. `valve_noop_under_cap` (r1 M2 pin): 6 000 pending rows, marker
   absent → `Noop`, table unchanged.
4. `valve_trims_overflow_at_cap` (r1 M3 pin; owner cleanup 2a): 10 500
   pending rows with distinct seqs → one call deletes exactly 500, and
   the deleted rows are the 500 OLDEST (lowest seq); a second call is
   `Noop`; the 10 000 survivors are the highest seq.
5. `valve_trims_chunk_when_far_above_cap` (r1 M3 pin; owner cleanup 2a):
   16 000 pending → call 1 deletes exactly the 5 000 lowest seq (oldest
   first), call 2 deletes the next 1 000 oldest, call 3 is `Noop`;
   exactly 10 000 rows remain, all highest seq.
6. `valve_deletes_nothing_while_external_index_in_use` (r1 m1 pin;
   owner cleanup 2b): marker `'1'` + more than 10 000 pending rows →
   `WarnBacklog` fires above the 500 threshold, table unchanged —
   exercises the trim path directly, pinning the DELETE's `NOT EXISTS`
   in-transaction guard, not just the branch.
7. `valve_quiet_below_warn_threshold` (owner cleanup 2b): marker `'1'` +
   400 pending rows (≤ 500) → no warning, no trim (`Noop`).
8. `valve_marker_zero_or_absent_trims`: two cases — marker key absent
   and marker `'0'`, each with more than 10 000 pending rows →
   `Trimmed` (pins that only exactly `'1'` blocks).
9. `valve_trims_only_pending`: mix of confirmed + pending rows above
   the cap → confirmed rows survive; only pending rows at or below the
   cutoff go.

   `trim_overflow_inner_marker_one_deletes_nothing` (C2-m1 6b) pins it
   directly against the extracted inner fn.

Call-site resilience — now a REAL unit test (owner review 2026-11-29,
restoring the draft-1 fifth test): extract the command body into
`run_wiki_prune_steps(conn, trim)` — the librarian prune, the valve
`match` with its logging, then `librarian?` — with the trim step injected
as a closure. `run_wiki_prune` passes the real
`trim_vector_removal_backlog`; a new test
`prune_succeeds_when_trim_errors` injects `Err("injected trim failure")`
and asserts (a) the call returns Ok — a trim error NEVER fails the prune,
and (b) the librarian prune still executed (the old entry is gone).

### Gates (all, in order, foreground; cargo SERIAL machine-wide)

1. `cargo test --manifest-path src-tauri/Cargo.toml --features test-utils
   --lib` — main baseline 1896/0; expected 1896 + 11 new = 1907/0 (10
   valve tests, 6 split into 6a/6b per C2-m1, plus the injected-trim
   resilience test per the owner's 2026-11-29 review).
2. `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
   --features test-utils -- -D warnings` — clean.
3. `cargo test --manifest-path tools/Cargo.toml` — tools suites green.
4. `pnpm test`, `pnpm typecheck` — green (already run in Task 1; re-run
   only if Task 2 touched anything outside `src-tauri/`).

Whole-tree `cargo fmt --check` stays RED by design and is NOT a gate on
this PR (spec §8 — the whole-tree check fails on main's 496 unformatted
files; it becomes a gate in the fmt fast-follow). Hunks fmt-clean only,
never whole-file fmt.

Commit: `fix(prune): trim pending vector_removals backlog at prune time
(port of engine 9.19.0 valve)`. Body cites the engine commit
`d8185687` and the spec's two disclosed adaptations (global scope;
warn not owner-gated — CT is always the host).

## Ship

Push `git push origin HEAD:deps-expo-llm-wiki-9.20-fmt-ci` + origin
readback after each commit. Run the verification list (spec §6) before
flipping the PR ready; ready flip only on owner say.
