# Review — PR #439 `lane/396-kick-ledger-advance` (watcher-lane kick ledger advance)

Static review against the repo and the lane worktree (branch is 0 commits behind `main`). I did not run cargo, and `gh` was denied, so CI status and the existence of issue #442 are unverified.

The code holds up: I found no correctness bug.

- **Hash path:** ingest stamps `documents.hash = hash_bytes(raw bytes)` (`pipeline/mod.rs:943`) and the watermark copies it (`synth_hash = hash`, `synthesis.rs:1566`). The disk-hash probe therefore compares like with like.
- **Skip paths:** the only two `write_synth_watermark` call sites (`synthesis.rs:1995`, `:2089`) follow real synthesis, so skip paths cannot read as clean.
- **Model string:** `active_generation_model` is idempotent, so the worker's single binding matches what the librarian stamps.
- **D5 race:** I walked the `BEGIN IMMEDIATE` interleavings against the worker's stamp-then-flip order and found no ordering that leaves a stuck `queued_watcher` on the success side.

## BLOCKER

**B1 — Roadmap marks #396 Done while its owner-ruled gate is unmet, with no recorded waiver.** `docs/ROADMAP.md:135-139`, `specs/2026-12-04-396-kick-ledger-advance/spec.md:390-396`
- The Step 2 gate says #396 "runs INTENT's two-machine benchmark too" (D11), and `INTENT.md:303-307` says ingest changes "must pass" it on real embeddings.
- The spec records the benchmark as BLOCKED "per the plan's fail-open rule". That rule exists only in the deleted plan and the spec itself; it is not in INTENT, ROADMAP, or AGENTS.
- INTENT's existing benchmark waivers are all explicit owner rulings "recorded in the spec and PR body" (`INTENT.md:309-311`). A spec cannot waive a gate above it in the authority chain.
- The technical argument that the ledger is brain-local and post-ingest is plausible, but it is the owner's call to make.
- Fix: either run the benchmark (the spec names macbook-01), or get an explicit owner waiver recorded in the spec and PR body. Until then the done mark asserts something not yet true (ROADMAP "Past tense only", `docs/ROADMAP.md:51`).

## MAJOR

None.

## MINOR

**m1 — Done mark is in the wrong place and shape.** `docs/ROADMAP.md:136-139`
- "How status works" (`docs/ROADMAP.md:40-50`) puts dated lines under the step heading, as `Done — merged YYYY-MM-DD, PR #N, spec <link>`; `:118` (#393) is the model.
- This one is bolded inside the Gate paragraph and carries a parenthetical shipping story, which `:52-54` says belongs in the spec.
- Fix: move it to a plain line beside #393's and drop the parenthetical.

**m2 — "All green" contradicts its own line.** `spec.md:399-401`
- The line reads "Integration gates (T4, all green)" and then "4 pre-existing env-flake failures (base-identical)".
- Fix: say "green except 4 base-identical lib failures" and name the tests so the claim can be checked.

**m3 — The two-tier degrade path has no test.** `src-tauri/src/wisdom_deposit.rs:785-791`
- Nothing exercises `BEGIN IMMEDIATE` busy → retry → plain `queued_watcher` write, which is the branch the spec leans on for "no failure mode is less honest than main".
- A second connection holding a write transaction, with a zero busy timeout on the scratch connection, would pin it cheaply.

**m4 — Worst-case kick latency grows, undocumented.** `src-tauri/src/wisdom_deposit.rs:785-789`
- Under sustained writer contention the kick now waits up to two 5 s `BEGIN IMMEDIATE` attempts plus the 5 s plain write, about 15 s instead of 5 s.
- That is on top of the 2.5 s lock retry, and `KICK_SERIAL` is held throughout, so queued deposits stall behind it.
- Fix: add it to spec §9, or shorten the busy timeout for the atomic attempts.

**m5 — Wrong spec cite in a code comment.** `src-tauri/src/wisdom_deposit.rs:756`
- "Spec §7.1 promises one stderr note" points at the helper RED→GREEN test item. The stderr promise is in D5 and §9.

**m6 — New wiring tests can poison the guard for their siblings.** `src-tauri/tests/pipeline.rs:510-512` vs `:31`, `:75`
- The new fixture recovers from a poisoned `PIPELINE_STUB_GUARD`, but it asserts while holding the guard. A failure there poisons the mutex for the older tests, which still `.lock().unwrap()`.
- It also restores inherited `CURATED_BRAIN_CONFIG` and `CURATED_BRAIN_DB` but unconditionally removes `CURATED_BRAIN_DIR` (`:540-545`).
- Fix: use the same recovery at the older sites and restore all three variables the same way.

## NIT

- `wisdom_deposit.rs:4356` — the comment says "the last case is the overwritten deposit", but that is the middle tuple; the last is the model mismatch.
- `wisdom_deposit.rs:4266-4271` — the zero-proposal test overwrites `documents.hash` after a real ingest, which hides the ingest-hash invariant in that test. The pipeline wiring test still covers it; drop the `UPDATE` or assert equality instead.
- `wisdom_deposit.rs:708` — `deposit_root_forms` canonicalizes on every synthesized file before knowing whether any `queued_watcher` row exists. Returning early on empty rows would save the syscall.
- `wisdom_deposit.rs:759`, `:788` — two different conditions share the "watermark probe skipped" prefix.
- `spec.md:91` — Round 3 sits after Round 8 in the revision history, and rounds 4 and 9 have no entry.
- `spec.md:149-150` — duplicated phrase about the hasher.
- `spec.md:318` — unbalanced parenthesis.
- `spec.md:348` — "the 'no provider' proof method above" refers to text that is no longer above it.
- `spec.md` §3 D5 — line cites (`:713`, `:715`, `:716`, `:783`, `:794-797`) are pre-diff numbers and go stale on merge.
- `spec.md:406-407` — INTENT's two-review rule (`INTENT.md:295-297`) wants the second rung named. "Tier-1.5 concluded; SOR unavailable" does not say which review stood in for the suspended GLM rail.

**Verdict: REQUEST CHANGES — code is sound, but B1 (benchmark gate BLOCKED with no owner waiver while ROADMAP says Done) must be resolved by a benchmark run or a recorded owner ruling before merge.**