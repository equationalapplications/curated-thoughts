## Review: `origin/main...origin/lane/296-297-367-486-tidyups` (PR #492)

I read the diff against the tree at `7d7b45d8`. I did not run cargo or vitest; the test results in the spec Errata are taken as recorded. The only check I ran was the a11y CSS parity (`docs/a11y/index.css` payload is byte-identical to `src/index.css`).

### BLOCKER

None.

### MAJOR

**M1 — `plan.md` and `LEDGER.md` were deleted pre-merge, against AGENTS.md.**
- `specs/2026-12-11-tidyups-296-297-367-486/spec.md:1155-1157` records that commit `7d7b45d8` removed both files, citing a "house rule".
- AGENTS.md §Spec workflow says the opposite: `plan.md` + `LEDGER.md` "are archived in-tree with the PR and are NOT deleted pre-merge".
- The sibling folders merged on 2026-12-10 keep both files, so the checked-in rule is the current practice.
- `spec.md:715` (§4) still lists `plan.md` and `LEDGER.md` as part of the folder, so the spec now contradicts its own tree.
- Fix: restore both files from `7d7b45d8^` and reword the Errata entry. This has to happen before merge, because the post-merge follow-through commit may touch status lines only.

### MINOR

**m1 — The "gave up" message gives advice that does not work for the same vault.**
- `src-tauri/src/lib.rs:397-403` tells the person to "restart the app or re-select the vault to retry".
- Re-selecting the configured vault returns early at `lib.rs:2466-2469` and never reaches `start_file_watcher_inner`.
- The front-end start effect is keyed on `vaultPath` (`src/components/shell/AppShell.tsx:139-146`), so it does not re-fire either.
- Only a restart, or switching away and back, retries. The text is spec-mandated (`spec.md:464-467`), so the fix needs a spec amendment too.

**m2 — The re-arm wiring has never been executed.**
- Tests cover only `rearm_decision` and `RearmBackoff::reset` (`lib.rs:285-364`).
- `maybe_rearm_watcher`, `run_rearm_attempt` and the loop hook at `lib.rs:574-576` have no automated coverage.
- The one manual lock-contention check was owner-waived (`spec.md:1116-1124`). The waiver is recorded correctly; this is the residual risk in the PR.
- My read of the paths found no defect: no self-join, no lock held across the spawn or the latch, `in_flight` cleared on panic and on spawn failure, reset on success.

**m3 — Each re-arm attempt repeats the full pre-lock start, and gaps are measured from attempt start.**
- The vault lock is taken at `lib.rs:2151`, after the supervisor respawn (`:1906-1954`) and the reconcile walk (`:1957-2111`).
- A lock-contention failure therefore redoes all of that work up to five more times.
- `last_attempt` is stamped before the attempt runs (`lib.rs:407-408`), so on a vault whose reconcile exceeds 60–120 s the early gaps collapse to back-to-back attempts.
- It stays bounded at five. Stamping at attempt end would restore the intended spacing.

**m4 — A comment in `run_rearm_attempt` overstates the logging guarantee.**
- The doc comment above `lib.rs:456` says the result is discarded because the wrapper's `Err` arm "already latches and logs".
- The early `?` at `lib.rs:1799` (`canonical_vault_from_config`) bypasses that wrapper.
- If the vault directory is missing or unmounted, attempts are consumed silently until the exhausted line. The same claim is at `spec.md:484-485`.

**m5 — The "derived" gate-drops count cannot be anything but 1.**
- `src-tauri/tests/areas_write_path.rs:654` computes `usize::from(gate_dropped_committed == 0)` directly after `assert_eq!(gate_dropped_committed, 0)` at `:647-650`.
- It is the old constant with an extra step, and it does not show the bait proposal was dropped by the gate rather than never submitted.
- This is what `spec.md:671-679` prescribes by owner ruling, so it is an observation, not a deviation.

**m6 — Rename chunk size is not clamped to the connection's variable limit.**
- `src-tauri/src/db/areas_rename.rs:99` passes `BATCH_PURGE_CHUNK` (8000) unclamped.
- `src-tauri/src/db/commit.rs:592-600` clamps the same constant to `sqlite3_limit(SQLITE_LIMIT_VARIABLE_NUMBER)`.
- It is correct on the bundled build (8002 binds against 32,766) and matches the `edge_purge` precedent the spec names.

**m7 — Errata path count is wrong.**
- `spec.md:1160-1162` says "Final PR diff: 22 paths"; the range diff has 20 files.
- This resolves itself if M1 restores the two files.

### Verified clean

- **Chunked rename:** all six `IN` lists are chunked inside the one IMMEDIATE transaction, the dedupe runs once, the single count check is kept, and `FactTemporal::load_many` chunks internally.
- **Lenient load in rename:** the command never writes the config back, and the `raw_wisdom` split gives the right refusal text for malformed versus absent blocks.
- **`--repo-path` refusal:** fires before `wisdom_ctx()`, so nothing touches the brain or vault.
- **Glob comments:** all four areas `Glob::new` sites carry the comment, and there is no fifth site.
- **Areas spec errata anchors:** `wisdom_match.rs:787` and `:1236` match the tree.
- **Lane region constraints:** the `lib.rs`, `cmds.rs` and `ct.rs` edits all stay inside their allowed regions.
- **ROADMAP done lines:** they follow the done-mark format and are written pre-merge as required.

**Verdict: REQUEST CHANGES — code is sound with no blockers, but restore `plan.md` + `LEDGER.md` (M1) before merge; m1–m7 are non-blocking.**
--- STATS: turns=48 cost=$4.1129 session=20a7734d-56fa-4efb-a8ab-c2eae64a0445
EXIT=0
