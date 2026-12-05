# Review: `319a23c9...79a60ed7` (lane/396-kick-ledger-advance, 5 commits)

The diff has one real test defect and one process gap; the production code changes are clean. I reviewed by reading the lane worktree at `79a60ed7`. Nothing was executed: no cargo run, and a small SQLite timing simulation I tried was blocked by the sandbox, so MAJOR-1 rests on arithmetic and SQLite busy-handler semantics.

## BLOCKER

None.

## MAJOR

**MAJOR-1 — `src-tauri/src/wisdom_deposit.rs:4472-4488`: the degrade test's start window is 0.1 s, not the claimed 5.1 s.**
- **The math:** the comment says "the start window is H − 2B = 5.1 s". With H = 10.1 s (`:4488`) and B = 5 s (`:4480`), H − 2B is 0.1 s.
- **Regression:** the previous version (H = 2.5 s, B = 1 s) had a 0.5 s window by the same formula. Commit `79a60ed7`, whose stated purpose was to widen it, narrowed it five-fold.
- **Failure scenario:** if `record()` starts `d` after the holder's sleep begins, attempt 2 gives up at about `d + 10 s` and the lock is released at 10.1 s. For any `d` above roughly 100 ms, attempt 2 acquires the lock, probes the clean watermark and writes `ingested`, so `assert_eq!(state, "queued_watcher")` at `:4493` fails.
- **Why it matters:** this is the same failure mode the comment says broke CI twice. The real margin is under 100 ms, because each attempt's sleep-and-retry loop overshoots its nominal 5 s, and the test runs inside a parallel lib binary of 2272+ tests.
- **Fix, option A:** H must sit strictly between 2B and 3B. The start window is H − 2B and the release-side slack is 3B − H, so H = 12.5 s gives 2.5 s on each side. Correct the comment and the commit-message claim.
- **Fix, option B (better):** remove the wall clock. Install a `busy_handler` on `scratch` that returns `false` on its first two invocations and, on the third, signals the holder to commit and returns `true`. That is deterministic and could drop the `#[cfg(target_os = "linux")]` gate.

**MAJOR-2 — `specs/2026-12-04-396-kick-ledger-advance/spec.md:393-410`: the two-machine waiver is not grounded in INTENT.**
- **What INTENT says:** `INTENT.md:303-305` requires ingest and reconcile changes to pass the two-machine test. The only waiver ruling under rule 4 (`INTENT.md:309`) covers LongMemEval, abstention and paraphrase runs for compliance or eligibility fixes; nothing there waives the two-machine test.
- **The conflict:** the Errata says "per INTENT's waiver convention", which borrows the recording form of a ruling that does not cover this class. AGENTS.md says a spec that contradicts a rule is wrong until INTENT is amended by PR, and this diff does not touch INTENT.
- **Unverifiable from the repo:** the ruling is attributed to Kurt VanDusen, but every commit in the range is authored by "Implementer Subagent". I cannot confirm the ruling exists.
- **Fix:** the owner confirms the ruling, and this PR either adds a dated owner-ruling line under INTENT rule 4 (as the 2026-11-27 rulings did) or the owner explicitly rules that a one-off waiver needs no amendment and the "per INTENT's waiver convention" wording is dropped. If the ruling cannot be confirmed, this becomes a BLOCKER, since it is what resolved the previous cycle's process BLOCKER.

## MINOR

- **`docs/ROADMAP.md:137-139`** — "next routine benchmark run covers `main` inclusive of #396" is a forecast. The file's own rule (`ROADMAP.md:51-52`) is "Past tense only… never forecasts". Keep the commitment in the spec Errata and #415, and cut the clause here.
- **`spec.md:384-387` vs `:395-396`** — the §8 body still says BLOCKED is recorded "per the fail-open rule", while the Errata now says that rule "lives only in the deleted plan". Either state the rule inline in §8 or drop the reference.
- **`spec.md:427-434`** — the review ladder records the Fable cycle 1 as REQUEST CHANGES with no closing verdict. `INTENT.md:297` requires "Fable design+code review plus /code-review" recorded in the spec and PR body; the final verdict and the `/code-review` leg need recording before merge.
- **`wisdom_deposit.rs:4446` with `:1765`** — the degrade test runs inside `with_brain`, which holds `temp_env`'s global lock. Every env-serialized lib test queues behind it for 10 s or more (12.5 s after fix A). Fix B removes this; otherwise note the cost in the spec the way round-6 m3 did.
- **`spec.md:91`** — "[voided rounds omitted from this history]" does not say which rounds or why, and sits between Round 8 and Round 3. Name the rounds and give a one-clause reason.

## Verified clean

- **`wisdom_deposit.rs:714-719`** — the empty-rows early return is behavior-preserving. `virtual_path_key` still runs and errors first; the change only skips the `canonicalize` syscall when no row is queued.
- **`wisdom_deposit.rs:759`** — the "Spec D5/§9" cite matches `spec.md:238` and `:464`.
- **`wisdom_deposit.rs:791-793`** — the renamed log line has no consumers in the repo.
- **`wisdom_deposit.rs:4385-4433`** — the portable pin is sound. With a zero busy timeout, both attempts and the plain write fail immediately in either journal mode, the read at `:4423` is not blocked, and the `Err` matches the spec's "never-`Err` covers probe and guard only" scope.
- **`wisdom_deposit.rs:4269-4278`** — asserting the stored hash is stronger than the old forced `UPDATE`.
- **`wisdom_deposit.rs:4362-4364`** — the case-order comment matches the array.
- **`src-tauri/tests/pipeline.rs:31, 77, 514`** — all three guard sites recover from poison. `BrainDirRestore` captures before the override and drops before the stub guard is released (`:520-531`).
- **`spec.md` latency bullet** — matches the code: 5 × 500 ms lock retry, three 5 s busy waits, `KICK_SERIAL` held from `:822`.

**Verdict: REQUEST CHANGES** — fix the degrade test's 0.1 s timing window (MAJOR-1) and ground or confirm the two-machine waiver against INTENT (MAJOR-2).