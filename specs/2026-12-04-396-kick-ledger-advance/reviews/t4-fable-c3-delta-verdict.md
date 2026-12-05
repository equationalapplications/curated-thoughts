## Review — `319a23c9...7a3a2365` (lane/396-kick-ledger-advance, closeout delta)

No blockers or majors: the code and test changes are correct as read against the lane head. I did not run any tests (the lane isn't checked out, and I didn't start a cargo build under the repo's disk rules). `gh` was denied, so PR #439's body, its CI status and the #415 note are unverified.

### BLOCKER
None.

### MAJOR
None.

### MINOR

1. **`INTENT.md:313` — the ruling overstates "zero hot-path impact" and puts transient state in a static file.**
   - The line claims "zero chunking/embedding/LLM-extraction hot-path impact". The lane edits the ingest worker (`src-tauri/src/pipeline/mod.rs:339-359`), and the spec's own §9 says "The success arm runs on every synthesized file". The accurate claim is that outputs are unchanged, with one filtered SELECT per synthesized file after extraction.
   - The line also carries "while macbook-01 awaits #415's LaunchAgent restoration" and a forward commitment about the next benchmark run. AGENTS.md says INTENT is static with no delivery progress, and the two neighbouring rulings (311, 309) are class rules, not per-issue exemptions.
   - The spec records this as already declined ("owner's verbatim ruling"), so it is an owner call; the "zero" wording is the part worth a second look.
   - The other waiver grounds check out: the lane touches no outbox file, and `deposit_kick_state` appears in no outbox module.

2. **`src-tauri/src/mcp_server.rs:275` — the new description doesn't name `ct watch`.**
   - The rest of the wording matches the code: the flips are called only from `pipeline/mod.rs:351` and `:381`, the failure flip is typed-only, and `ct librarian` (`tools/src/cmds.rs:1305`) calls `generate_summary` with no flip.
   - `ct watch` (`tools/src/cmds.rs:1844`, lock at `:1970`) holds the vault lock, so kicks under it record `queued_watcher`. A search of `tools/src` finds no `PipelineWorker`, so nothing there advances the row.
   - Under a headless watcher, "normally transient" is therefore false, and the only example given is "headless ct librarian runs". Consider "(headless `ct watch` / `ct librarian`)", or confirm #442 covers it.

3. **`specs/2026-12-04-396-kick-ledger-advance/spec.md:420-430` — three of the four "base-identical env-flake" failures are in `outbox::sync_batch_tests`.**
   - That is the subsystem the waiver's first ground says is untouched. The claim is consistent with the diff, but I could not confirm the failures are identical on the base.
   - Attach the base-run receipt for those four test names to the PR if it isn't there already.

4. **`src-tauri/src/wisdom_deposit.rs:4440-4530` — the deterministic degrade test is sound but leaks on failure.**
   - The event sequence is right: the two `BEGIN IMMEDIATE` attempts give up, and the third lock event (the plain write) signals the holder and retries until the lock frees. A change in attempt count fails loudly instead of hanging.
   - If `record()` panics, the holder thread stays parked on `release_rx.recv()` holding the write lock until the process exits, because the `Sender` lives in a static. The static is also never cleared on success.
   - The handler spins with no sleep and sends on every retry into an unbounded channel. This is bounded by the holder's commit latency and is harmless.
   - Optional hardening: `take()` the sender on first signal.

### NIT

- **`spec.md:216`** — the bare cite `` `:608` `` survives while this diff strips the other bare cites. It is correct today (`KICK_SERIAL` is at `wisdom_deposit.rs:608`), but will rot like the ones removed.
- **`docs/ROADMAP.md:136-139`** — "Done — merged 2026-12-05, PR #439" is written before the merge, as the file's convention allows. The date is wrong if the merge slips a day. Dropping the bold matches lines 114 and 118.
- **`wisdom_deposit.rs:4466-4476`** — the test doc comment narrates CI incident history (the H−2B window, 500 ms, 100 ms). That belongs in the commit or PR, not the source.
- **`mcp_server.rs:275`** — the description is now about 900 characters and ships in every tool listing; the skip-class list could move to docs.

### Verified correct

- **`wisdom_deposit.rs:714`** — the early `return Ok(0)` on an empty ledger is behaviour-preserving and skips the root `canonicalize` call on the per-file path.
- **`wisdom_deposit.rs:759, 791-793`** — the "Spec D5/§9" comment matches `spec.md:242` and `:481`, and the new stderr text describes the degrade accurately.
- **`wisdom_deposit.rs:4379-4433`** — the same-thread writer-lock test returns `Err` as the spec's never-`Err` scope requires, since the plain write keeps its error. The row read under the held lock is valid.
- **`wisdom_deposit.rs:4266-4278`** — replacing the forced `UPDATE documents SET hash` with an assertion on the ingest-stored hash is a stronger fixture.
- **`wisdom_deposit.rs:4362-4364`** — the comment fix matches the case order.
- **`src-tauri/tests/pipeline.rs:31, 77, 514`** — all three guard sites now recover from poisoning.
- **`src-tauri/tests/pipeline.rs:520-531`** — `BrainDirRestore` captures before the override and restores on unwind.
- **Spec "pipeline 11/11"** — the file has 11 `#[test]` functions.
- **Spec §9 latency bullet** — 2 × 5 s plus 5 s plus 5 × 500 ms, with `KICK_SERIAL` held throughout, matches `run_kick_with`.
- **Spec lifecycle** — status reads `Implemented`, and the lane adds only `spec.md` to the folder (no `plan.md` or `LEDGER.md` at head).
- **INTENT rule 3 reference** — the 2026-11-27 ruling cited in the Errata exists at `INTENT.md:296`.

**Verdict: APPROVE WITH NITS — no code defects found; four MINORs, none blocking, with the INTENT "zero hot-path impact" wording an owner call.**