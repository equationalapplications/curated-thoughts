Still on the delta review. I've checked the plan's key claims against the repo code and am writing up the results now.

**Prior-finding dispositions:** B1, B2, M1–M3, M5, M7, M8 and m1–m8 are genuinely folded. The V37 block, key-form matching, the best-effort apply, the `open_in_memory`/`migrate_open_db` helpers (`connection.rs:3596`/`:3600`), the hoisted mode check and the named-file adds all hold up against the code. Three of the folds added **new test-harness defects**, and one of those undoes M4's proof:

1. **M1 fold: test (h) `wi_a_dispatch_skips_second_kick_when_staged_outcome_is_final` cannot pass.**
   - It calls `write_deposit(&root, rel, …)` and then `dispatch_wisdom_deposit_awaiting_kick` for the same `rel`.
   - Dispatch refuses any target that already exists: `wisdom_deposit.rs:1579-1580` does `if target.symlink_metadata().is_ok() { bail!("deposit_exists…") }`. So `.unwrap()` panics before any seed or skip happens.
   - Dropping the `write_deposit` doesn't fix it. Dispatch would then write the file *after* the outcome was staged, so its mtime is newer than `outcome_ms`. The token rule then drops the staged row as stale, and the row ends up fresh instead of `failed`.
   - What the test needs is the real ordering: file written, then outcome staged, then seed. That requires a seam between dispatch's file write and `audit_and_seed_kick`, or a test that calls `audit_and_seed_kick` plus the spawn-skip branch directly.
   - As written, M1's end-to-end proof doesn't exist.

2. **M4 fold: test (e) `wi_d_supersession_deposit_with_no_host_is_not_gated` stays RED after the fix.**
   - `is_supersession_deposit` (`librarian/mod.rs:219`) goes through `source_path_candidates` (`:177-189`). That function turns an absolute path into a vault-relative one using the vault root from `config.json` **beside the connection's brain.db**. If that root is missing, it only checks the absolute path.
   - The test opens `tmp/brain.db` with no `config.json` next to it. The worker's absolute `path` therefore never matches `SUPERSESSIONS_PREFIX`, the gate still sends the row to `no_ingest_host`, and `assert_ne!` fails even with correct production code.
   - Fix: write `config.json` with `vault_path` beside `db_path`. WI-D (b) has the same mismatch: its comment says the config is "BESIDE brain.db", but it writes to `brain_tmp`, while `db_path` is `tmp/brain.db`. Check which config `llm_generation_configured` actually reads before trusting (b)'s stimulus.

3. **M6 fold: WI-E (c) asserts `pending == 0`, but the job is started with `AtomicUsize::new(1)`.**
   - `PipelineJob::ingest_counted` sets `count_pending: true`, and the worker does `self.pending.fetch_add(1, …)` per job (`pipeline/mod.rs:319-321`) before decrementing it.
   - A seed of 1 ends at 1, so the "queue drained" check fails whatever the panic arm does. Seed it with 0, as the existing harness does.

4. **Regression risk, unverified: the WI-E (a) missing-file stimulus (m2 fold).** `ingest_file_virtual` returns `Ok(())` early for several cases, including an excluded extension, a wiki path, a superseded heartbeat and a `none` tier (`pipeline/mod.rs:968-999`). I didn't confirm that a missing `.md` file reaches the ingest `Err` arm rather than an earlier no-op or deletion path. Task 0 should grep for this, so the RED/GREEN expectation isn't assumed.

**Nit:** the m8 cost note says ordinary notes "pay one cheap kick-state SELECT". In the code as written, the lane check returns first, so ordinary notes pay nothing. Deposit-lane notes, though, pay a full scan of `deposit_kick_state` with key-form expansion for every row, not a single cheap SELECT.

Verdict: REQUEST CHANGES