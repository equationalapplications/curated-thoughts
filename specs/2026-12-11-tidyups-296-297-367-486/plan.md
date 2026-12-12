# Plan — tidy-ups bundle, #296 / #297 / #367 / #486 (PR #492)

Authority: `specs/2026-12-11-tidyups-296-297-367-486/spec.md` (status
`Reviewed` per owner ruling 2026-12-12; first committed at `dc6a6591`;
the controller amended §5.1 and added §9 Errata E7 after plan review
round 1; the owner added §3.10 WI-D item 8 at approval). This plan
implements that spec exactly. It adds no work item and changes no
design beyond the owner-directed §3.10 fold. When this plan and the
spec disagree, the spec wins. The section "Spec defects found during
planning" lists each disagreement that this plan found.

Version: 1 (2026-12-12 — owner approval; +T8b item-8 fold; task order
T8b inserted between T8 and T9).

Branch: `lane/296-297-367-486-tidyups`.
Worktree root: `/mnt/kv-work/ct-worktrees/296-297-367-486-tidyups`.

Receipts: the implementer records each task result in
`specs/2026-12-11-tidyups-296-297-367-486/LEDGER.md`. A receipt holds the
command, the real result line, and the commit SHA. A summary line alone
is not evidence (spec §5.1). T0 commits the `LEDGER.md` skeleton.

Receipt cadence:

1. Each task ends with one task commit. This plan calls its SHA
   `<task-sha>`.
2. Run the task's verify commands directly after the task commit, on
   that commit.
3. Every receipt diff names the task commit explicitly:
   `git diff <task-sha>^ <task-sha>` or `git show --stat <task-sha>`.
   Do not use `HEAD~1`, because a later LEDGER commit moves `HEAD`.
4. Write the receipt into `LEDGER.md`. Commit that update on its own
   (`docs(spec): ledger receipt for T<n>`), or fold it into the next
   task's commit. Do not amend a task commit to add its own receipt.

## Environment preface (applies to every task)

Run every command from the worktree root. Run this preface once in each
new shell, before any cargo or pnpm command:

```bash
cd /mnt/kv-work/ct-worktrees/296-297-367-486-tidyups
export CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts
avail_mib=$(df --output=avail -m /mnt/kv-work | tail -n 1 | tr -d ' ')
if [ "$avail_mib" -gt 30720 ]; then echo "FLOOR OK: ${avail_mib} MiB free"; else echo "FLOOR FAIL: ${avail_mib} MiB free — STOP"; fi
pgrep -af cargo || echo "no cargo running"
```

Rules for the preface:

1. `CARGO_TARGET_DIR` must be the shared warm cache
   `/mnt/kv-work/build/cargo/curated-thoughts` (spec §5.1 pre-flight;
   owner directive recorded as spec §9 Errata E7). A per-worktree
   `target/` folder is forbidden. Do not use a relative value.
2. The floor check must print `FLOOR OK` before any cargo command. The
   floor is 30720 MiB free on `/mnt/kv-work`. On `FLOOR FAIL`, stop and
   report to the controller.
3. Run cargo commands one at a time. Do not start a cargo command while
   `pgrep -af cargo` shows another cargo build.
4. On a linker `Bus error` (signal 7), `ENOSPC` or `os error 122`, stop
   and report. Do not delete a cache to continue (AGENTS.md).
5. The repo root `Cargo.toml` is a cargo workspace
   (`members = ["src-tauri", "tools"]`, one shared root `Cargo.lock`).
   The established convention still applies: every cargo command must
   pass `--manifest-path` (spec §5.1).
6. Before each commit that touches Rust, run `cargo fmt` (without
   `--check`) with the `--manifest-path` of each touched crate. The code
   blocks in this plan show content, not final formatting.
7. The drafting run of this plan ran no command. Each verify command in
   this plan is written for the implementation run. The controller runs
   the gates.

## Task order and dependencies

| Task | Spec section | Work item | Depends on |
|------|--------------|-----------|------------|
| T0 | §5.1, lane constraints | preflight | — |
| T1 | §3.1 | WI-A #296 modal width (CSS) | T0 |
| T2 | §3.2 | WI-B #486 focus waits (tests) | T0 |
| T3 | §3.3 | WI-C #297 watcher re-arm | T0 |
| T4 | §3.4 | WI-D item 2, lenient load in rename | T0 |
| T5 | §3.5 | WI-D item 3, chunked `IN` lists | T0 |
| T6 | §3.6 | WI-D item 4, areas spec errata | T0 |
| T7 | §3.7 | WI-D item 5, glob pins | T0 |
| T8 | §3.8 | WI-D item 7, `--repo-path` refusal | T0 |
| T8b | §3.10 | WI-D item 8, gate-drops derivation (test-only) | T0 |
| T9 | §3.9 | WI-E docs folds (ROADMAP + status line) | T1-T8b |
| T10 | §5.1 | full gate battery | T1-T9 |

No work item depends on another work item (spec preamble). T1 to T8b
can run in any order. Run them in the listed order to keep the cargo
builds serial. T9 runs after T1-T8b because the ROADMAP done lines must
describe finished work. T10 runs last, on the final tree.

Each spec §3 subsection maps to exactly one task. T9 is the ROADMAP
fold task and the WI-E task; they are one unit.

## T0 — Preflight: branch, floor, target folder

**Files touched:**

- `specs/2026-12-11-tidyups-296-297-367-486/plan.md` (this file, first
  commit)
- `specs/2026-12-11-tidyups-296-297-367-486/LEDGER.md` (new skeleton)

**Steps:**

1. Run the environment preface. It must print `FLOOR OK`.
2. Commit this plan and a `LEDGER.md` skeleton before the clean-tree
   check. The skeleton holds a title line and one empty heading per
   task, `## T0` to `## T10`:

   ```bash
   git add specs/2026-12-11-tidyups-296-297-367-486/plan.md specs/2026-12-11-tidyups-296-297-367-486/LEDGER.md
   git commit -m "docs(spec): plan + ledger for tidy-ups bundle #296/#297/#367/#486"
   ```

3. Confirm the branch and a clean tree:

   ```bash
   git rev-parse --abbrev-ref HEAD
   git status --short
   git log --oneline -1 -- specs/2026-12-11-tidyups-296-297-367-486/spec.md
   ```

   The first line must print `lane/296-297-367-486-tidyups`. The status
   must print nothing. The spec revision must already contain the E7
   owner-directive entry (Tier-3 round-2 finding 1: the controller
   committed the §5.1/E7 amendment as `bc6657ac`):

   ```bash
   git grep -n 'E7 — owner build-location directive' HEAD -- \
     specs/2026-12-11-tidyups-296-297-367-486/spec.md
   ```

   That grep must print exactly one line. If it prints nothing, stop and
   report — the spec amendment is missing from HEAD.
4. Confirm that the lane carries no merge from `main`:

   ```bash
   git fetch origin main
   git log --merges --oneline origin/main..HEAD
   ```

   The second command must print nothing. Do not merge `main` into the
   lane. When the lane is behind `main`, report it to the controller.
   The controller decides on a rebase.
5. Confirm the required target folder, then confirm that the worktree
   holds no build folder of its own:

   ```bash
   echo "$CARGO_TARGET_DIR"
   test -d /mnt/kv-work/build/cargo/curated-thoughts && echo "shared cache present"
   find . -maxdepth 3 -type d \( -name target -o -name .cargo-shared-target \) -not -path './node_modules/*'
   ```

   The first line must print `/mnt/kv-work/build/cargo/curated-thoughts`.
   That folder is the REQUIRED target folder (spec §5.1, §9 E7). It is
   the warm shared cache, not a stray. The second command must print
   `shared cache present`. When it prints nothing, stop and report.
   The `find` command searches inside the worktree only. It must print
   nothing. When it prints a folder, that folder is a per-worktree
   cache: stop and report to the controller. Do not delete it yourself.
6. Apply the two fresh-worktree fixes before the first cargo test. Both
   come from the vault reference note
   `immutable-source-files/agents/procedures/software-development/pr-spec-driven/references/curated-thoughts-test-runs.md`.
   Skipping one wastes a full compile cycle.
   1. Install the Node packages at the worktree root. The Rust build
      needs `node_modules/`, even for a Rust-only change:

      ```bash
      pnpm install
      ```

      A snap-packaged node can print `bin/env` warnings. Those warnings
      are harmless. The install succeeded when the output ends with
      `Done`.
   2. Create the sidecar stub. It is gitignored and stays untracked:

      ```bash
      mkdir -p src-tauri/binaries && printf '#!/bin/sh\n' > src-tauri/binaries/curated-thoughts-mcp-x86_64-unknown-linux-gnu
      ```

**Verify:** steps 1-5 print the expected lines. After step 6,
`git status --short` must still print nothing.

**Done when:** the plan and the ledger skeleton are committed, the
branch is correct, the tree is clean, the lane has no merge from
`main`, the floor check passes, the shared cache exists, no
per-worktree build folder exists, and both fresh-worktree fixes are in
place.

## T1 — WI-A #296: widen the queue modal (spec §3.1)

**Files touched:**

- `src/__tests__/queue-modal-width.test.ts` (new)
- `src/index.css` — the `.queue-modal` rule at `:3794` only

**Steps (test first):**

1. Create `src/__tests__/queue-modal-width.test.ts`. It reads
   `src/index.css` as text, as `src/__tests__/a11y-contrast.test.ts:9`
   does:

   ```ts
   // #296 — the queue modal must be wide enough for long facts. jsdom
   // computes no layout, so this test pins the rule text in src/index.css
   // (spec 2026-12-11-tidyups-296-297-367-486 §5.2, WI-A).
   import { readFileSync } from "node:fs";
   import { join } from "node:path";
   import { describe, expect, it } from "vitest";

   const ROOT = join(__dirname, "..", "..");
   const indexCss = readFileSync(join(ROOT, "src", "index.css"), "utf8");

   function queueModalRule(): string {
     const match = indexCss.match(/^\.queue-modal \{([^}]*)\}/m);
     if (!match) throw new Error(".queue-modal rule not found in src/index.css");
     return match[1];
   }

   describe(".queue-modal width (#296)", () => {
     it("is 48rem wide and bounded by 92vw", () => {
       const body = queueModalRule();
       expect(body).toContain("max-width: 48rem");
       expect(body).toContain("width: min(48rem, 92vw)");
     });

     it("keeps the 80vh height cap and the vertical scroll", () => {
       const body = queueModalRule();
       expect(body).toContain("max-height: 80vh");
       expect(body).toContain("overflow-y: auto");
     });

     it("wraps long paths and URLs inside the box", () => {
       expect(queueModalRule()).toContain("overflow-wrap: anywhere");
     });
   });
   ```

   The regular expression needs the space before `{`. That space
   excludes `.queue-modal-backdrop` and the other `.queue-modal-*` rules.
2. Run the new test. It must fail (RED) on the `48rem` and
   `overflow-wrap` assertions. The `80vh` assertion must pass.

   ```bash
   pnpm vitest run src/__tests__/queue-modal-width.test.ts
   ```

3. Edit `src/index.css:3794`. Change only the three declarations from
   spec §3.1. Keep all other declarations byte-identical. The line
   before:

   ```css
   .queue-modal { background: var(--elev-3); color: var(--on-surface); border-radius: 10px; padding: var(--sp-4); max-width: 34rem; width: min(34rem, 92vw); max-height: 80vh; overflow-y: auto; display: flex; flex-direction: column; gap: var(--sp-3); box-shadow: 0 12px 40px rgb(0 0 0 / 0.35); }
   ```

   The line after:

   ```css
   .queue-modal { background: var(--elev-3); color: var(--on-surface); border-radius: 10px; padding: var(--sp-4); max-width: 48rem; width: min(48rem, 92vw); max-height: 80vh; overflow-y: auto; overflow-wrap: anywhere; display: flex; flex-direction: column; gap: var(--sp-3); box-shadow: 0 12px 40px rgb(0 0 0 / 0.35); }
   ```

4. Do not move the rule. The `@media (prefers-reduced-motion: reduce)`
   block (`src/index.css:3809`) must stay the final rule in the file.
5. Do not edit a component file. Do not add a `.queue-prompt-modal`
   rule.
6. Commit: `fix(ui): widen the queue modal to 48rem and wrap long tokens (#296)`.

**Verify:**

```bash
pnpm vitest run src/__tests__/queue-modal-width.test.ts src/__tests__/a11y-contrast.test.ts
pnpm run test:a11y
git diff --stat <task-sha>^ <task-sha> -- src/index.css
```

The two test runs must pass. The `git diff --stat` line must show
`1 insertion(+), 1 deletion(-)` for `src/index.css`.

**Visual check (spec §5.2):** open one long fact in Queue mode in the
running app. Take one screenshot. The PR body must carry that
screenshot. The controller or the owner runs the app; record who did
the check in `LEDGER.md`.

**Done when:** the new test passes, the a11y suites pass, the diff
touches one CSS line, and the screenshot is in the PR body.

## T2 — WI-B #486: wait for focus settlement (spec §3.2)

**Files touched:**

- `src/__tests__/EphemeralDisclosureModal.test.tsx` — import at `:7`,
  assertion at `:153`
- `src/__tests__/MigrationDisclosureModal.test.tsx` — import at `:6`,
  assertion at `:124`

**Test-first note:** this task changes tests only. The race cannot be
forced to fail on demand. The mechanism argument in spec §2.2 is the
primary evidence. The stability loop in step 4 backs it up.

**Steps:**

1. In `src/__tests__/EphemeralDisclosureModal.test.tsx`:
   - Change line 7 to
     `import { render, screen, fireEvent, waitFor } from "@testing-library/react";`.
   - Change line 153 from `expect(button).toHaveFocus();` to
     `await waitFor(() => expect(button).toHaveFocus());`.
   - Do not change the `toBeEnabled()` line at `:152`.
   - Do not change the dialog focus assertion at `:131`.
2. In `src/__tests__/MigrationDisclosureModal.test.tsx`:
   - Change line 6 to
     `import { render, screen, fireEvent, waitFor } from "@testing-library/react";`.
   - Change line 124 from `expect(button).toHaveFocus();` to
     `await waitFor(() => expect(button).toHaveFocus());`.
   - Do not change the `toBeEnabled()` line at `:123`.
   - Do not change the dialog focus assertion at `:102`.
3. Run the two files once:

   ```bash
   pnpm vitest run src/__tests__/EphemeralDisclosureModal.test.tsx src/__tests__/MigrationDisclosureModal.test.tsx
   ```

4. Run the stability loop: 100 runs under 6 spinner processes. The loop
   lives in a script outside the repo. A `trap` stops the spinners on
   every exit path: a normal end, an interrupt, or a timeout. Write the
   script:

   ```bash
   cat > /tmp/wib-loop.sh <<'EOF'
   #!/usr/bin/env bash
   # WI-B (#486) stability loop: 100 runs under 6 CPU spinners.
   cd /mnt/kv-work/ct-worktrees/296-297-367-486-tidyups || exit 2
   spin_pids=""
   trap 'kill $spin_pids 2>/dev/null' EXIT INT TERM
   for i in 1 2 3 4 5 6; do
     sh -c 'while :; do :; done' &
     spin_pids="$spin_pids $!"
   done
   echo "$spin_pids" > /tmp/wib-spin-pids
   echo "nproc=$(nproc)"
   start=$(date +%s)
   pass=0; fail=0
   for i in $(seq 1 100); do
     if pnpm vitest run src/__tests__/EphemeralDisclosureModal.test.tsx src/__tests__/MigrationDisclosureModal.test.tsx > /tmp/wib-run.log 2>&1; then
       pass=$((pass+1))
     else
       fail=$((fail+1)); cp /tmp/wib-run.log "/tmp/wib-fail-$i.log"
     fi
   done
   echo "WI-B loop: pass=$pass fail=$fail elapsed=$(( $(date +%s) - start ))s"
   EOF
   ```

   Run it in the background with an explicit timeout of 5400 s
   (90 minutes):

   ```bash
   timeout --kill-after=30 5400 bash /tmp/wib-loop.sh > /tmp/wib-loop.out 2>&1 &
   ```

   When the background job ends, read the result and check the cleanup:

   ```bash
   cat /tmp/wib-loop.out
   ps -p "$(tr -s ' ' ',' < /tmp/wib-spin-pids | sed 's/^,//')" || echo "spinners stopped"
   ```

   `ps -p` checks the six recorded process IDs only. Do not use
   `pgrep -f` here: its pattern also matches the wrapper shell, so it
   reports a false survivor. When `ps -p` lists a process, stop it with
   `kill <pid>` and record that in `LEDGER.md`. When the output has no
   `WI-B loop:` line, the timeout fired: record that and report to the
   controller. Record `nproc`, the pass and fail counts, and the
   elapsed time in `LEDGER.md`.
5. Write the loop result into spec §9 Errata, in the existing last
   bullet ("Stability-bar and manual-check results"). T10 adds the
   full-suite result to the same bullet.
6. Commit: `test(privacy): wait for focus return after a failed ack (#486)`.

**Verify:**

```bash
pnpm vitest run src/__tests__/EphemeralDisclosureModal.test.tsx src/__tests__/MigrationDisclosureModal.test.tsx
git diff --stat <task-sha>^ <task-sha> -- src/__tests__/EphemeralDisclosureModal.test.tsx src/__tests__/MigrationDisclosureModal.test.tsx
```

Each file must show 2 insertions and 2 deletions. The loop must print
`pass=100 fail=0` and an `elapsed=` value.

**Done when:** the two wraps and the two import changes are the only
test edits, the loop prints `pass=100 fail=0`, and spec §9 Errata
records the result.

## T3 — WI-C #297: re-arm the watcher with bounded backoff (spec §3.3)

**Files touched:** `src-tauri/src/lib.rs` — the watcher monitor block
only, from `struct WatcherStarted` (`:126`) to the end of
`spawn_watcher_monitor` (`:341`).

**Region rule:** every new item must sit inside `:126-341`. Do not edit
`start_file_watcher_inner` (`:1539`), its wrapper `Err` arm
(`:2046-2054`), or `replace_monitor` (`:2065`). The new code calls
`start_file_watcher_inner`. It does not edit that function.

**Term:** a "re-arm attempt" is one call of `start_file_watcher_inner`
that the monitor triggers after a failed start (spec §3.3). The PR must
propose this term for the glossary (spec §9 E5).

**Steps (test first):**

1. Add the test module directly after `monitor_tick_verdict` (which ends
   at `:222`). Step 2 puts `rearm_decision` between the two, so the
   module sits directly after `rearm_decision`, as spec §5.2 requires:

   ```rust
   #[cfg(test)]
   mod watcher_rearm_tests {
       use super::{rearm_decision, RearmBackoff, RearmDecision, REARM_MIN_GAPS};
       use std::time::{Duration, Instant};

       #[test]
       fn rearm_first_attempt_fires_at_once() {
           assert_eq!(rearm_decision(0, None), RearmDecision::Attempt);
       }

       #[test]
       fn rearm_waits_for_the_gap() {
           assert_eq!(
               rearm_decision(1, Some(Duration::from_secs(59))),
               RearmDecision::Wait
           );
           assert_eq!(
               rearm_decision(1, Some(Duration::from_secs(60))),
               RearmDecision::Attempt
           );
       }

       #[test]
       fn rearm_schedule_is_non_decreasing() {
           for pair in REARM_MIN_GAPS.windows(2) {
               assert!(pair[1] >= pair[0], "gaps must not decrease: {pair:?}");
           }
       }

       #[test]
       fn rearm_exhausts_after_five() {
           assert_eq!(
               rearm_decision(5, Some(Duration::from_secs(3600))),
               RearmDecision::Exhausted
           );
       }

       #[test]
       fn clear_resets_the_backoff_record() {
           let mut rec = RearmBackoff {
               attempts: 3,
               last_attempt: Some(Instant::now()),
               in_flight: true,
               exhausted_logged: true,
           };
           rec.reset();
           assert_eq!(rec.attempts, 0);
           assert!(rec.last_attempt.is_none());
           assert!(!rec.exhausted_logged);
           assert!(rec.in_flight, "the detached thread owns in_flight");
       }
   }
   ```

2. Run the focused command (Verify below). It must fail to compile (RED):
   the five symbols do not exist yet.
3. Between `monitor_tick_verdict` and the test module, add the schedule
   from spec §3.3:

   ```rust
   /// Minimum gap before re-arm attempt N+1, measured from attempt N.
   /// Attempt 1 fires at the first tick that finds no handle.
   const REARM_MIN_GAPS: [Duration; 5] = [
       Duration::from_secs(0),
       Duration::from_secs(60),
       Duration::from_secs(120),
       Duration::from_secs(300),
       Duration::from_secs(600),
   ];

   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   enum RearmDecision {
       Attempt,
       Wait,
       Exhausted,
   }

   /// Pure backoff verdict (#297): `Exhausted` once every gap is spent,
   /// `Attempt` when no attempt ran yet or the gap has passed, else `Wait`.
   fn rearm_decision(attempts: u32, since_last: Option<Duration>) -> RearmDecision {
       let Some(gap) = REARM_MIN_GAPS.get(attempts as usize) else {
           return RearmDecision::Exhausted;
       };
       match since_last {
           None => RearmDecision::Attempt,
           Some(elapsed) if elapsed >= *gap => RearmDecision::Attempt,
           Some(_) => RearmDecision::Wait,
       }
   }
   ```

   `REARM_MIN_GAPS.get(attempts)` returns `None` exactly when
   `attempts >= REARM_MIN_GAPS.len()`. That is the spec's `Exhausted`
   rule.
4. Directly before `clear_watcher_degraded` (`:178`), add the
   process-wide record and its reset helper:

   ```rust
   /// Process-wide re-arm backoff (#297). A `static`, not per monitor:
   /// every start replaces the monitor, so a per-monitor count would
   /// reset on each failure and never exhaust.
   struct RearmBackoff {
       attempts: u32,
       last_attempt: Option<Instant>,
       in_flight: bool,
       exhausted_logged: bool,
   }

   impl RearmBackoff {
       /// Start a fresh episode. `in_flight` stays: the detached re-arm
       /// thread owns that flag.
       fn reset(&mut self) {
           self.attempts = 0;
           self.last_attempt = None;
           self.exhausted_logged = false;
       }
   }

   static WATCHER_REARM: Mutex<RearmBackoff> = Mutex::new(RearmBackoff {
       attempts: 0,
       last_attempt: None,
       in_flight: false,
       exhausted_logged: false,
   });
   ```

   `Mutex`, `Duration` and `Instant` are already in scope
   (`src-tauri/src/lib.rs:108-109`).
5. Make `clear_watcher_degraded` (`:180`) call the helper. Add this line
   as the first statement of the body:

   ```rust
   WATCHER_REARM
       .lock()
       .unwrap_or_else(std::sync::PoisonError::into_inner)
       .reset();
   ```

6. After the test module and before the `spawn_watcher_monitor` doc
   comment (`:224`), add the re-arm step and the attempt body:

   ```rust
   /// Clears `WATCHER_REARM.in_flight` when the detached re-arm thread
   /// ends: on a normal return, on a missing state, and on a panic unwind.
   /// Without the guard, a panic in the attempt would leave `in_flight`
   /// set, and the monitor would never re-arm again in this process.
   struct RearmInFlightGuard;

   impl Drop for RearmInFlightGuard {
       fn drop(&mut self) {
           WATCHER_REARM
               .lock()
               .unwrap_or_else(std::sync::PoisonError::into_inner)
               .in_flight = false;
       }
   }

   /// One re-arm step for a "no registered handle" tick (#297). Runs on the
   /// monitor thread; the attempt itself runs on a detached thread, because
   /// `start_file_watcher_inner` calls `replace_monitor`, which joins the
   /// calling monitor (a self-join waits the full 2 s timeout).
   fn maybe_rearm_watcher(app: &AppHandle) {
       let mut rec = WATCHER_REARM
           .lock()
           .unwrap_or_else(std::sync::PoisonError::into_inner);
       if rec.in_flight {
           return;
       }
       match rearm_decision(rec.attempts, rec.last_attempt.map(|t| t.elapsed())) {
           RearmDecision::Wait => {}
           RearmDecision::Exhausted => {
               if !rec.exhausted_logged {
                   rec.exhausted_logged = true;
                   drop(rec);
                   let reason = format!(
                       "watcher re-arm gave up after {} attempts; restart the app or \
                        re-select the vault to retry",
                       REARM_MIN_GAPS.len()
                   );
                   latch_watcher_degraded(app, &reason);
               }
           }
           RearmDecision::Attempt => {
               rec.attempts += 1;
               rec.last_attempt = Some(Instant::now());
               rec.in_flight = true;
               drop(rec);
               let app_thread = app.clone();
               let spawned = std::thread::Builder::new()
                   .name("watcher-rearm".into())
                   .spawn(move || {
                       let _in_flight = RearmInFlightGuard;
                       run_rearm_attempt(&app_thread);
                   });
               if spawned.is_err() {
                   // Spawn refused (e.g. thread limit): clear in_flight so
                   // a later tick retries after the gap; the failure counts
                   // as one attempt, so the schedule stays bounded. No
                   // errors.log write here (T3 step 9 rule).
                   let mut rec = WATCHER_REARM
                       .lock()
                       .unwrap_or_else(std::sync::PoisonError::into_inner);
                   rec.in_flight = false;
               }
           }
       }
   }

   /// One re-arm attempt: resolve the seven managed states, then start.
   /// A missing state ends the attempt; the result is discarded because
   /// the start wrapper's `Err` arm already latches and logs.
   fn run_rearm_attempt(app: &AppHandle) {
       let (
           Some(pipeline),
           Some(db_state),
           Some(vault_state),
           Some(watcher_started),
           Some(heal_scheduler),
           Some(monitor),
           Some(status_state),
       ) = (
           app.try_state::<PipelineHolder>(),
           app.try_state::<DbState>(),
           app.try_state::<VaultConfigState>(),
           app.try_state::<WatcherStarted>(),
           app.try_state::<HealScheduler>(),
           app.try_state::<WatcherMonitor>(),
           app.try_state::<WikiStatusState>(),
       )
       else {
           return;
       };
       let _ = start_file_watcher_inner(
           app,
           pipeline,
           db_state,
           vault_state,
           watcher_started,
           heal_scheduler,
           monitor,
           status_state,
       );
   }
   ```

   The `rec` guard drops before `latch_watcher_degraded` and before the
   thread spawn. A successful attempt calls `clear_watcher_degraded`,
   which locks `WATCHER_REARM`; the lock must be free at that point.
   The thread binds `RearmInFlightGuard` first, so its `Drop` clears
   `in_flight` on every exit path, a panic included. The spec rule
   "when a state is missing, the thread clears `in_flight` and returns"
   (§3.3 step 5) holds through that `Drop`. The exhausted reason takes
   its count from `REARM_MIN_GAPS.len()`, so the text cannot drift from
   the schedule; with five gaps it reads exactly as spec §3.3 step 4.
   The seven state types match the parameters of
   `start_file_watcher_inner` (`:1539-1548`).
7. In the monitor loop, inside `if verdict.degraded_now { … }`
   (`:309-327`), add the re-arm step after the existing latch block and
   before `continue;`:

   ```rust
   if tick.is_none() {
       maybe_rearm_watcher(&app);
   }
   continue;
   ```

   Only `tick == None` triggers the step. A registered handle that is
   dead, never armed, or reported a notify error keeps today's
   behavior (spec §3.3 "Scope of the trigger").
8. In the `spawn_watcher_monitor` doc comment (`:236-245`), append one
   sentence to the "Caveat" paragraph:
   `A missing handle (no registered watcher) now triggers bounded re-arm attempts instead (#297; see maybe_rearm_watcher).`
   Format the identifiers with backticks as the comment already does.
9. Do not add new `errors.log` writes beyond the one exhausted line.
   A failed attempt already writes through the wrapper's `Err` arm
   (spec §3.3).
10. Commit: `fix(watcher): re-arm a missing watcher on a bounded backoff (#297)`.

**Plan choice (not a spec change):** the spec does not say how to treat
a poisoned `WATCHER_REARM` lock. The record holds plain data with no
cross-field rule that a panic can break. This plan therefore recovers
the guard with `PoisonError::into_inner` at all four lock sites. A
refused `Builder::spawn` is a second plan choice the spec does not
cover: spec §3.3 says only "Spawn one detached thread", and plain
`std::thread::spawn` would panic the monitor with `in_flight` stuck.
A refused spawn counts as one attempt and clears the flag inside the
monitor thread, because no thread exists to own it.

**Verify:**

```bash
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --lib watcher_ -- --test-threads=1
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
git diff -U0 <task-sha>^ <task-sha> -- src-tauri/src/lib.rs | grep '^@@'
```

The test command must report the five new `watcher_rearm_tests` tests
and every `watcher_monitor_verdict_tests` test as passed. The
`watcher_monitor_verdict_tests` module (`:1324`) must not change. Each
`@@` hunk header must show an old-side start line between 126 and 341.

**Manual check (spec §5.2):** no automated harness drives an
`AppHandle` through a lock contention. The controller runs this check:

1. Hold the vault lock with a headless `ct watch` on the test vault.
2. Start the app. Note the clock time. The watcher badge must show
   degraded.
3. Stop `ct watch` within about 60 s of the degraded badge. Attempt 1
   fires at the first monitor tick (about 5 s after the start) and
   fails while the lock is held. Attempt 2 waits for the 60 s gap, so
   it fires about 70 s after the start. Expect the badge to clear at
   attempt 2, without an app restart.
4. Record four clock times: app start, degraded badge, `ct watch`
   stop, badge clear. Compare them with the times of the new
   `errors.log` lines. Record the times and the lines in spec §9
   Errata (the "Stability-bar and manual-check results" bullet).
5. When the badge clears at a later attempt, record which attempt and
   the gap. This is not a failure while the badge clears without a
   restart.

The controller chooses the brain and the vault for this check. The
check must not use the owner's live brain without owner approval.

**Done when:** the focused tests pass, the region check passes, the doc
comment carries the new sentence, and spec §9 Errata records the
manual check.

## T4 — WI-D item 2: lenient load in rename (spec §3.4)

**Files touched:**

- `tools/tests/ct_areas_rename.rs` — two new tests
- `tools/src/cmds.rs` — the `wisdom_areas_rename_cmd` body only
  (`:2713-2790`)

**Steps (test first):**

1. Add two tests to `tools/tests/ct_areas_rename.rs`. Use the file's
   existing helpers: `with_seeded_brain`, `run_ct`, `stderr`, and the
   `CURATED_BRAIN_DIR` pattern at `tools/tests/ct_areas_rename.rs:46-50`.

   ```rust
   /// #367 item 2: a wisdom block that fails to load must refuse with its
   /// real reason, not the false "not configured" text.
   #[test]
   fn malformed_wisdom_block_refuses_with_its_reason() {
       with_seeded_brain(|| {
           let brain_dir = std::env::var("CURATED_BRAIN_DIR").expect("with_seeded_brain sets it");
           std::fs::write(
               PathBuf::from(&brain_dir).join("config.json"),
               serde_json::json!({ "vault_path": null, "wisdom": { "areas_paths": 7 } })
                   .to_string(),
           )
           .unwrap();
           let out = run_ct(&["wisdom", "areas", "rename", "--hub", "ent-hub", "old", "new"]);
           let se = stderr(&out);
           assert_ne!(out.status.code(), Some(0), "stderr={se}");
           assert!(se.contains("config: wisdom block unparseable:"), "stderr={se}");
           assert!(se.contains("did not load"), "stderr={se}");
           assert!(!se.contains("not configured"), "stderr={se}");
       });
   }

   /// #367 item 2: a config with no wisdom key keeps today's refusal text.
   #[test]
   fn absent_wisdom_block_keeps_not_configured_text() {
       with_seeded_brain(|| {
           let brain_dir = std::env::var("CURATED_BRAIN_DIR").expect("with_seeded_brain sets it");
           std::fs::write(
               PathBuf::from(&brain_dir).join("config.json"),
               serde_json::json!({ "vault_path": null }).to_string(),
           )
           .unwrap();
           let out = run_ct(&["wisdom", "areas", "rename", "--hub", "ent-hub", "old", "new"]);
           let se = stderr(&out);
           assert_ne!(out.status.code(), Some(0), "stderr={se}");
           assert!(se.contains("wisdom.areas_paths is not configured"), "stderr={se}");
       });
   }
   ```

2. Run the focused test command (Verify below). The first test must
   fail (RED): the strict loader refuses with "not configured". The
   second test passes before and after the change. It pins today's
   text.
3. In `wisdom_areas_rename_cmd`, replace the strict load and the
   refusal (`tools/src/cmds.rs:2741-2749`) with this block:

   ```rust
   // #367 item 2: the LENIENT loader is safe here. This command never
   // writes the config back: it reads `wisdom` only, and `areas_rename`
   // writes database rows only. So a block the lenient loader resets to
   // its default cannot persist. The lenient report keeps the reason the
   // strict loader's fallback discards.
   let cfg_report = BrainConfig::load_lenient(&paths)
       .map_err(|e| anyhow::anyhow!("load brain config {}: {e}", paths.config_path.display()))?;
   for d in &cfg_report.diagnostics {
       eprintln!(
           "config: {}",
           tauri_app_lib::config::redact_wisdom_dup_drop_dir(d)
       );
   }
   let Some(wisdom) = cfg_report.config.wisdom.as_ref() else {
       if cfg_report.config.raw_wisdom.is_some() {
           anyhow::bail!(
               "rename refused: the wisdom block in {} did not load (see the config: \
                lines above); fix the block, then retry",
               paths.config_path.display()
           );
       }
       anyhow::bail!(
           "rename refused: wisdom.areas_paths is not configured in {} — there is no hub \
            to rename against",
           paths.config_path.display()
       );
   };
   ```

   The name `cfg_report` avoids a second binding named `report`. The
   function already binds `report` to the rename result at `:2751`.
   Keep the `map_err` wording for the `Err` case unchanged (spec §3.4
   step 1). Keep the "not configured" text byte-identical.
4. Do not edit any line of `tools/src/cmds.rs` outside `:2713-2790`. Do
   not edit `tools/src/queries.rs`.
5. Commit: `fix(ct): rename names the real reason when the wisdom block fails to load (#367 item 2)`.

**Verify:**

```bash
cargo test --manifest-path tools/Cargo.toml --test ct_areas_rename -- --test-threads=1
git diff -U0 <task-sha>^ <task-sha> -- tools/src/cmds.rs | grep '^@@'
```

Every test in `ct_areas_rename` must pass, the five existing tests
included. Each `@@` hunk header must show an old-side start line
between 2713 and 2790.

**Done when:** the malformed-block test passes, the existing tests pass
unchanged, and the diff stays inside the function body.

## T5 — WI-D item 3: chunk the rename `IN` lists (spec §3.5)

**Files touched:** `src-tauri/src/db/areas_rename.rs` — chunk loops,
two private inner functions, one private helper, three tests.

**Seam design (plan choice):** spec §5.2 test 3 feeds a `repo_group`
with a repeated id. `cluster_ids` already returns distinct ids
(`src-tauri/src/db/entities.rs:371-391`). A test therefore cannot reach
a repeated id through `areas_rename`. This plan splits the body into
two private functions, so the test can pass the group directly:

| Function | Body | Callers |
|----------|------|---------|
| `areas_rename` (public, unchanged signature) | calls `areas_rename_with_chunk(…, BATCH_PURGE_CHUNK)` | today's callers |
| `areas_rename_with_chunk(conn, cfg, hub_id, old, new, execute, chunk)` | today's body up to and including `cluster_ids` and the areas-file checks (`:93-161`), then calls `rename_group` | `areas_rename`, test 1 |
| `rename_group(conn, tx, hub_id, old, new, repo_group, chunk)` | deduplicates `repo_group`, then today's body from the capture (`:163`) to the commit (`:367`) | `areas_rename_with_chunk`, test 3 |

`rename_group` takes the `Option<Transaction>` from `open_write_tx` by
value and reads `execute` as `tx.is_some()`. `open_write_tx` returns
`Some` exactly when `execute` is true (`:70-79`). This keeps
`rename_group` at seven parameters, under the clippy
`too_many_arguments` limit. The transaction still opens before the
group resolution, as today (`:121`).

**Steps (test first):**

1. Add test 2, `rename_over_the_variable_limit`, to `mod tests`
   (`:594-595`). It uses only the public `areas_rename`, so it compiles
   before the change:

   ```rust
   /// #367 item 3: a rename above SQLITE_MAX_VARIABLE_NUMBER (32766 on the
   /// bundled build) must succeed. Pre-fix: "too many SQL variables".
   #[test]
   fn rename_over_the_variable_limit() {
       let conn = open_in_memory().unwrap();
       let dir = tempfile::tempdir().unwrap();
       let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
       seed_entity(&conn, "ent-hub");
       conn.execute_batch("BEGIN").unwrap();
       for i in 0..33_000 {
           seed_fact(&conn, &format!("fact-{i:05}"), "ent-hub", Some("old"), 100);
       }
       conn.execute_batch("COMMIT").unwrap();

       let report = areas_rename(&conn, &cfg, "ent-hub", "old", "new", true).unwrap();
       assert_eq!(report.rows, 33_000);
       let renamed: i64 = conn
           .query_row("SELECT COUNT(*) FROM llm_wiki_entries WHERE area = 'new'", [], |r| r.get(0))
           .unwrap();
       assert_eq!(renamed, 33_000);
   }
   ```

2. Run the new test alone. It must fail (RED) with "too many SQL
   variables". Record the RED line in `LEDGER.md`.

   ```bash
   cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --lib areas_rename::tests::rename_over_the_variable_limit -- --test-threads=1
   ```
3. Add the helper and split the body as the seam table says:

   ```rust
   /// #367 item 3: order-preserving dedupe, run ONCE before any chunk loop.
   /// A repeated id across two chunks would capture a fact twice, and the
   /// UPDATE count check would then refuse a valid rename.
   fn dedupe_in_order(ids: Vec<String>) -> Vec<String> {
       let mut seen = std::collections::HashSet::new();
       ids.into_iter().filter(|id| seen.insert(id.clone())).collect()
   }
   ```

   `areas_rename` becomes one call:
   `areas_rename_with_chunk(conn, cfg, hub_id, old, new, execute, crate::db::edge_purge::BATCH_PURGE_CHUNK)`.
   Do not add a second chunk constant. `BATCH_PURGE_CHUNK` is
   `pub(crate)` (`src-tauri/src/db/edge_purge.rs:80`) and
   `edge_purge` is a `pub mod` of `db` (`src-tauri/src/db/mod.rs:15`).
4. In `rename_group`, make the first statements:

   ```rust
   assert!(chunk > 0, "rename chunk size must be positive");
   let repo_group = dedupe_in_order(repo_group);
   ```

   `slice::chunks(0)` panics. The `assert!` names the cause.
5. Chunk each of the six statements from spec §2.5. Mirror the loop in
   `purge_edges_for_entries` (`src-tauri/src/db/edge_purge.rs:113-130`):
   write each loop as `for group in <list>.chunks(chunk) { … }`, where
   `group: &[String]` is the current chunk slice. Build the placeholders
   per chunk with `in_placeholders(group)`, and bind the ids of `group`
   only. `in_placeholders` takes `&[String]`
   (`src-tauri/src/db/entities.rs:396`), so it takes the chunk slice
   directly.
   - Capture `SELECT` (`:166-180`): loop `repo_group.chunks(chunk)`.
     Bind `old` as `?1`, then the chunk ids. Append each chunk's ids to
     one `Vec`.
   - `MAX(updated_at)` (`:223-232`): loop `ids.chunks(chunk)`. Keep the
     largest chunk maximum. Then compute `bump_ms` as today.
   - `UPDATE … SET area` (`:241-254`): loop `ids.chunks(chunk)`. Bind
     `new` and `bump_ms`, then the chunk ids. Sum the changed counts.
     Keep the one `changed != ids.len()` check after the loop
     (`:256-262`).
   - Payload re-`SELECT` (`:276-290`): load `temporals` once with
     `FactTemporal::load_many(&tx, &ids)` before the loop. Then loop
     `ids.chunks(chunk)`: prepare, query, and run the existing row body
     per chunk.
   - `probe_pending_area_sweep` (`:476-521`) and
     `sweep_pending_proposal_areas` (`:541-592`): add a `chunk: usize`
     parameter. Loop `repo_group.chunks(chunk)`. Concatenate the rows
     into one `Vec`, then run the existing per-row logic unchanged.
     Pass `chunk` at all three call sites (`:190`, `:207`, `:269`).
6. Keep every chunk loop inside the existing transaction. Add no
   `commit` and no savepoint. A chunk failure propagates with `?`, so
   the transaction rolls back whole, as today.
7. Add tests 1 and 3 to `mod tests`:

   ```rust
   /// #367 item 3: chunk size 2 must give the same result as the default.
   #[test]
   fn chunked_rename_matches_unchunked() {
       /// Everything one fixture run produces that must not depend on the
       /// chunk size.
       #[derive(Debug, PartialEq)]
       struct ChunkRun {
           report: AreasRenameReport,
           /// `(id, area)` for every fact, ordered by id.
           rows: Vec<(String, Option<String>)>,
           outbox_updates: usize,
           item_payload: String,
       }

       fn run(chunk: usize) -> ChunkRun {
           let conn = open_in_memory().unwrap();
           let dir = tempfile::tempdir().unwrap();
           let (cfg, _) = cfg_with_hub(dir.path(), AREAS_YAML);
           for id in ["ent-hub", "ent-l1", "ent-l2"] {
               seed_entity(&conn, id);
           }
           merge(&conn, "ent-l1", "ent-hub");
           merge(&conn, "ent-l2", "ent-hub");
           for (fact, ent) in [("f1", "ent-hub"), ("f2", "ent-hub"), ("f3", "ent-l1"),
                               ("f4", "ent-l1"), ("f5", "ent-l2")] {
               seed_fact(&conn, fact, ent, Some("old"), 100);
           }
           seed_proposal_with_area_payload(&conn, "ent-l2", "p1", "i1", "pending", "pending", "old");
           let report =
               areas_rename_with_chunk(&conn, &cfg, "ent-hub", "old", "new", true, chunk).unwrap();
           let mut stmt = conn.prepare("SELECT id, area FROM llm_wiki_entries ORDER BY id").unwrap();
           let rows = stmt
               .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
               .unwrap()
               .collect::<rusqlite::Result<Vec<_>>>()
               .unwrap();
           ChunkRun {
               report,
               rows,
               outbox_updates: outbox_updates(&conn).len(),
               item_payload: item_payload(&conn, "i1"),
           }
       }
       let small = run(2);
       let default = run(crate::db::edge_purge::BATCH_PURGE_CHUNK);
       assert_eq!(small, default);
       assert_eq!(small.report.rows, 5);
       assert_eq!(small.report.swept, 1);
       assert_eq!(small.outbox_updates, 5);
   }

   /// #367 item 3: a repeated group id across a chunk boundary must not
   /// capture a fact twice (chunk size 1).
   #[test]
   fn duplicate_repo_group_ids_do_not_double_capture() {
       let conn = open_in_memory().unwrap();
       seed_entity(&conn, "ent-hub");
       for fact in ["d1", "d2", "d3"] {
           seed_fact(&conn, fact, "ent-hub", Some("old"), 100);
       }
       let tx = open_write_tx(&conn, true).unwrap();
       let group = vec!["ent-hub".to_string(), "ent-hub".to_string()];
       let report = rename_group(&conn, tx, "ent-hub", "old", "new", group, 1).unwrap();
       assert_eq!(report.rows, 3, "rows must equal the distinct fact count");
   }
   ```

   `AreasRenameReport` derives `Debug` and `PartialEq` (`:39`), so the
   `ChunkRun` struct can derive both and compare whole. The tests do not compare `updated_at`, because the
   bump reads the wall clock.
8. Commit: `fix(areas): chunk the rename IN lists below the SQLite variable limit (#367 item 3)`.

**Verify:**

```bash
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --lib areas_rename -- --test-threads=1
```

All tests in `db::areas_rename::tests` must pass: the 20 existing
tests and the 3 new tests. The three new tests must appear in the output by name.

**Done when:** the variable-limit test went RED then GREEN, the two
other new tests pass, `areas_rename` keeps its public signature, and no
second chunk constant exists.

## T6 — WI-D item 4: amend the areas spec text (spec §3.6)

**Files touched:**

- `specs/2026-11-14-areas/spec.md` — §9 item 2 text (`:100`) and a new
  final section `## 20. Errata`
- `src-tauri/src/wisdom_match.rs` — doc lines `:786-787` only

**Test-first note:** spec §5.2 names no test for item 4. The change is
spec text and one doc line. No code logic changes.

**Steps:**

1. In `specs/2026-11-14-areas/spec.md:100`, replace the signature text
   `` `band_predicate_where(bindings: &BandBindings) -> String` `` with
   `` `band_predicate_where(bindings: &BandBindings, has_area: bool) -> (String, Vec<(String, rusqlite::types::Value)>)` ``.
2. Directly after the first sentence of that item (the sentence that
   ends "in `wisdom_match.rs`."), insert this sentence: "`has_area`
   selects the pre-V30 degraded shape, and the return carries the named
   binds." Do not change any other word of the item.
3. Append a new final section after §19 (the file's last section):

   ```markdown
   ## 20. Errata

   - 2026-12-11 (#367 item 4, PR for spec `2026-12-11-tidyups-296-297-367-486`): §9 item 2 signature amended to the shipped form (`wisdom_match.rs:788`, call site `:1237`).
   ```

   The entry text is the spec §3.6 text, verbatim. See spec defect D3
   about the line numbers after step 4.
4. In `src-tauri/src/wisdom_match.rs`, replace the two doc lines at
   `:786-787`:

   ```rust
   /// Post-merge errata candidate: spec §9.2 pins a bare `String` return; the
   /// named-bind return pair is the plan-rev-8 governing form.
   ```

   with this one line:

   ```rust
   /// Spec §9.2 amended to this signature (areas spec §20 Errata, #367 item 4).
   ```

5. Do not change the areas spec status line (`specs/2026-11-14-areas/spec.md:4`).
6. Commit: `docs(spec): amend areas §9.2 to the shipped band_predicate_where signature (#367 item 4)`.

**Verify:**

```bash
grep -n 'band_predicate_where(bindings: &BandBindings, has_area: bool)' specs/2026-11-14-areas/spec.md
grep -n '^## 20. Errata' specs/2026-11-14-areas/spec.md
git diff <task-sha>^ <task-sha> -- specs/2026-11-14-areas/spec.md | grep '^[-+]\*\*Status' || echo "status line unchanged"
grep -n 'Post-merge errata candidate' src-tauri/src/wisdom_match.rs || echo "candidate lines removed"
sed -n '780,791p' src-tauri/src/wisdom_match.rs
```

The first two commands must each print one line. The third and fourth
must print the `unchanged` and `removed` messages. The `sed` output
must show the new doc line directly above `pub fn band_predicate_where(`.
The reviewer checks the amended text against the signature shown there.

**Done when:** §9 item 2 carries the shipped signature and the new
sentence, §20 Errata holds the one entry, the status line is unchanged,
and the code doc line points at the amendment.

## T7 — WI-D item 5: pin the glob semantics (spec §3.7)

**Files touched:**

- `src-tauri/src/config/hub_resolver.rs` — comments at `:112` and
  `:172`; three tests in the test module at `:635-668`
- `src-tauri/src/db/areas_set.rs` — comment at `:452`
- `src-tauri/src/db/areas_check.rs` — comment at `:217`

**Test-first note:** item 5 changes no matching behavior (spec §3.7).
The three tests pin today's behavior, so they pass on the current tree.
That result is expected. Write them first anyway, so the comments land
on a pinned base.

**Steps:**

1. Add three tests to the test module of `hub_resolver.rs`. The module
   is `mod checkout_root_tests` (`:635-668`), not `mod tests`; see spec
   defect D2. Put the tests at the end of that module:

   ```rust
   /// #367 item 5: globset's default `literal_separator(false)` lets `*`
   /// match `/`. A globset upgrade that flips the default fails here.
   #[test]
   fn glob_star_crosses_separator_by_default() {
       let m = Glob::new("src/*").unwrap().compile_matcher();
       assert!(m.is_match("src/a/b.rs"));
   }

   /// #367 item 5: the resolver path (`match_area`) keeps the same default.
   #[test]
   fn match_area_star_crosses_separator() {
       let dir = tempfile::tempdir().unwrap();
       let root = std::fs::canonicalize(dir.path()).unwrap();
       let areas = root.join(".ct-areas.yaml");
       std::fs::write(&areas, "areas:\n  core:\n    - \"src/*\"\n").unwrap();
       let hit = match_area(&areas, &root.join("src/a/b.rs").to_string_lossy()).unwrap();
       assert_eq!(hit.as_deref(), Some("core"));
   }

   /// #367 item 5: a bare `*.md` pattern matches nested markdown.
   #[test]
   fn match_area_star_matches_nested_markdown() {
       let dir = tempfile::tempdir().unwrap();
       let root = std::fs::canonicalize(dir.path()).unwrap();
       let areas = root.join(".ct-areas.yaml");
       std::fs::write(&areas, "areas:\n  docs:\n    - \"*.md\"\n").unwrap();
       let hit = match_area(&areas, &root.join("docs/guide/x.md").to_string_lossy()).unwrap();
       assert_eq!(hit.as_deref(), Some("docs"));
   }
   ```

   `Glob` is imported at `src-tauri/src/config/hub_resolver.rs:18`, and
   the module uses `use super::*;`. `match_area` resolves the checkout
   root as the parent folder of the areas file
   (`src-tauri/src/config/hub_resolver.rs:569-582`). The tests
   canonicalize the temp folder, so the root and the path agree.
2. Run the focused command (Verify below). All three tests must pass.
3. Add this comment, byte-identical, directly above each of the four
   `Glob::new` calls:

   ```rust
   // Areas glob semantics (#367 item 5): plain `Glob::new` keeps
   // globset's default `literal_separator(false)`, so `*` matches `/`
   // (`src/*` matches `src/a/b.rs`). Every areas build site must use
   // the same default; tests in hub_resolver.rs pin it.
   ```

   The four sites:
   - `src-tauri/src/config/hub_resolver.rs:112` (`Glob::new(&pat)`),
     below the existing "FIX 3a" comment.
   - `src-tauri/src/config/hub_resolver.rs:172` (`let g = Glob::new(p)`),
     below the existing "Patterns were validated" comment.
   - `src-tauri/src/db/areas_set.rs:452` (`let set = Glob::new(p)`).
   - `src-tauri/src/db/areas_check.rs:217` (`let g = Glob::new(p)`).

   Indent each comment to the indentation of its `Glob::new` line.
4. Do not change any `Glob::new` call. Do not add `GlobBuilder` or
   `literal_separator`. Do not add a shared helper (spec §6).
5. Commit: `test(areas): pin glob star-crosses-separator semantics at every build site (#367 item 5)`.

**Verify:**

```bash
cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --lib hub_resolver -- --test-threads=1
grep -c 'Areas glob semantics (#367 item 5)' src-tauri/src/config/hub_resolver.rs src-tauri/src/db/areas_set.rs src-tauri/src/db/areas_check.rs
```

The test command must list the three new tests as passed, with the two
existing `checkout_root_tests` tests. The `grep -c` must print `2`,
`1` and `1` for the three files.

**Done when:** the three pin tests pass, and the four comments are
byte-identical and sit at the four build sites.

## T8 — WI-D item 7: refuse a padded `--repo-path` (spec §3.8)

**Files touched:**

- `tools/tests/ct_wisdom_deposit_repo_path.rs` (new)
- `tools/src/bin/ct.rs` — inside `wisdom_deposit_cmd` only (`:891-925`)

**Steps (test first):**

1. Create `tools/tests/ct_wisdom_deposit_repo_path.rs`:

   ```rust
   //! #367 item 7: `ct wisdom deposit --repo-path` must refuse a padded or
   //! empty value before it touches the brain or the vault.
   mod common;

   use std::path::{Path, PathBuf};
   use std::process::Output;

   use common::{run_ct, with_seeded_brain};

   fn stderr(out: &Output) -> String {
       String::from_utf8_lossy(&out.stderr).into_owned()
   }

   /// Point the seeded brain at a fresh temp vault. The caller keeps the
   /// returned guard alive for the whole test.
   fn vault_config() -> tempfile::TempDir {
       let vault = tempfile::tempdir().unwrap();
       let brain_dir = std::env::var("CURATED_BRAIN_DIR").expect("with_seeded_brain sets it");
       std::fs::write(
           PathBuf::from(&brain_dir).join("config.json"),
           serde_json::json!({ "vault_path": vault.path().to_str().unwrap() }).to_string(),
       )
       .unwrap();
       vault
   }

   /// Every file under the vault's agents deposit folder.
   fn deposit_files(vault: &Path) -> Vec<PathBuf> {
       fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
           let Ok(entries) = std::fs::read_dir(dir) else { return };
           for e in entries.flatten() {
               let p = e.path();
               if p.is_dir() { walk(&p, out) } else { out.push(p) }
           }
       }
       let mut out = Vec::new();
       walk(&vault.join("immutable-source-files/agents"), &mut out);
       out
   }

   fn deposit(repo_path: &str) -> Output {
       run_ct(&[
           "wisdom", "deposit", "--path", "tidyups/probe.md", "--title", "Probe",
           "--body", "probe body", "--repo-path", repo_path, "--yes",
       ])
   }

   #[test]
   fn padded_repo_path_refuses() {
       with_seeded_brain(|| {
           let vault = vault_config();
           let out = deposit("  /tmp/x");
           let se = stderr(&out);
           assert_ne!(out.status.code(), Some(0), "stderr={se}");
           assert!(se.contains("--repo-path has leading or trailing whitespace"), "stderr={se}");
           assert!(deposit_files(vault.path()).is_empty());
       });
   }

   #[test]
   fn whitespace_only_repo_path_refuses() {
       with_seeded_brain(|| {
           let vault = vault_config();
           let out = deposit("   ");
           let se = stderr(&out);
           assert_ne!(out.status.code(), Some(0), "stderr={se}");
           assert!(se.contains("--repo-path is empty or whitespace-only"), "stderr={se}");
           assert!(deposit_files(vault.path()).is_empty());
       });
   }

   #[test]
   fn empty_repo_path_refuses() {
       with_seeded_brain(|| {
           let vault = vault_config();
           let out = deposit("");
           let se = stderr(&out);
           assert_ne!(out.status.code(), Some(0), "stderr={se}");
           assert!(se.contains("--repo-path is empty or whitespace-only"), "stderr={se}");
           assert!(deposit_files(vault.path()).is_empty());
       });
   }
   ```

   The agents deposit folder is `immutable-source-files/agents`
   (`AGENTS_DEPOSIT_DIR`, `src-tauri/src/vault/safe_path.rs:39`).
2. Run the focused test command (Verify below). All three tests must
   fail (RED). The padded value reaches the deposit door today. The
   empty value fails with the `std::path::absolute` I/O message, not
   the new reason.
3. In `wisdom_deposit_cmd`, insert this block after `require_yes(…)?;`
   (`tools/src/bin/ct.rs:903`) and before the `§6.8.2` comment and the
   `std::path::absolute` call (`:904-910`):

   ```rust
   // #367 item 7: refuse a padded or empty --repo-path BEFORE any brain or
   // vault access. Refuse, never trim: a trailing space is a legal path
   // character, so a silent trim could change which path the caller meant.
   if let Some(p) = repo_path {
       if p.trim().is_empty() {
           bail!(
               "--repo-path is empty or whitespace-only; pass the checkout path or omit the flag"
           );
       }
       if p.trim() != p {
           bail!("--repo-path has leading or trailing whitespace; pass the path without padding");
       }
   }
   ```

   `bail!` is already in use in `ct.rs` (`tools/src/bin/ct.rs:847`).
   `main` prints the error to stderr and exits 1
   (`tools/src/bin/ct.rs:1047-1054`). The block runs before
   `wisdom_ctx()` (`:911`), so a refusal touches neither the brain nor
   the vault.
4. Do not edit the `Cmd` enum, the `WisdomCmd` enum, or the `Deposit`
   argument definitions (`WisdomCmd` starts at `tools/src/bin/ct.rs:450`;
   `Deposit` spans `:452-478`). Do not edit
   any `ct.rs` line outside `:891-925`.
5. Commit: `fix(ct): refuse a padded or empty --repo-path on wisdom deposit (#367 item 7)`.

**Verify:**

```bash
cargo test --manifest-path tools/Cargo.toml --test ct_wisdom_deposit_repo_path -- --test-threads=1
git diff -U0 <task-sha>^ <task-sha> -- tools/src/bin/ct.rs | grep '^@@'
```

The three tests must pass. Each `@@` hunk header must show an old-side
start line between 891 and 925.

**Done when:** the three tests went RED then GREEN, and the diff stays
inside `wisdom_deposit_cmd`.

## T8b — WI-D item 8: derive the gate-drops count (spec §3.10)

Added by owner ruling 2026-12-12 (E2 closeout): the owner pulled item 8
into this PR as a test-only derive. No production file changes. The
test file imports no `heal.rs` / `reconcile` / `synthesis.rs` surface
(controller-verified against the sibling lane's #480 files).

**Files touched:** `src-tauri/tests/areas_write_path.rs` — `:651` and
the print at `:658` only.

**Steps:**

1. Replace `let gate_drops = 1;` and its comment with the §3.10
   derivation (`let gate_drops = usize::from(gate_dropped_committed == 0);`)
   with the §3.10 comment above it.
2. Relabel the print at `:658` to
   `candidate-gate drops: {gate_drops} (derived: bait committed {gate_dropped_committed} rows)`.
3. Change nothing else in the file.

**Verify:**

```bash
export CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts
df -h /mnt/kv-work   # must show >= 30G free
cargo test --manifest-path src-tauri/Cargo.toml \
  --test areas_write_path -- --nocapture
```

The command must exit 0 and the measurement must print
`candidate-gate drops: 1 (derived: bait committed 0 rows)`.

**Done when:** the test passes at the new head, and
`git show --stat` names exactly one file.

## T9 — WI-E: docs folds, ROADMAP and status line (spec §3.9)

**Files touched:**

- `docs/ROADMAP.md` — section "Outside the steps" (`:313`) and Step 3
  (`:177-194`)
- `specs/2026-11-13-working-memory-age/spec.md` — the status line
  (`:4`) only

**Scope note:** this task is the ROADMAP fold task and the WI-E task.
It implements spec §3.9 items 1-3. It does not edit the status line of
this lane's own spec. The controller flips that line to `Reviewed` at
owner approval. The post-merge follow-through commit flips it to
`Implemented` (AGENTS.md lifecycle).

**Test-first note:** spec §5.2 names no test for WI-E. Review reads the
docs diffs.

**Steps:**

1. **§3.9 item 1.** In `docs/ROADMAP.md`, section "Outside the steps",
   append two bullets after the last bullet (the "Known gap routed
   out of PR #490" entry). Use that entry's format: a bold label, a
   colon, then the text. Spec §3.9 originally said "two entries" and
   listed three; the third was the controller-added item-8 entry,
   now superseded — the owner pulled item 8 into this PR (spec §3.10,
   owner ruling 2026-12-12), so ROADMAP gets only the two surviving
   bullets:

   ```markdown
   - **Deferred from #367 by owner ruling (2026-12-11):** item 1 (the
     config reloads 2-4 times per synthesis, and its diagnostics reach
     the output unfiltered) and item 6 (§7 of
     `specs/2026-12-11-tidyups-296-297-367-486/spec.md`). Reason: the
     item-1 fix edits `src-tauri/src/librarian/synthesis.rs`, the
     re-entry surface of the sibling lane's #480. Item 6 shares the
     diagnostic-filter design. No tracking issue under the owner's
     burn-down freeze.
   - **Optional, not built (#367 items 9 and 10, 2026-12-11):** item 9
     (harden the status-hub re-read) and item 10 (bound the dedupe set
     with a least-recently-used (LRU) policy). Recorded only.
   ```

   The text is the spec §3.9 text. One change only: the bare "(§7)"
   names the spec file, because the ROADMAP has its own section
   numbers. (Approval-fold update, D9: the item-8 bullet and its D4
   cite note are gone — item 8 is built in this PR as §3.10, so the
   ROADMAP carries only the two surviving bullets.)
2. **§3.9 item 2, done lines.** Directly under the heading
   `### Step 3 — Cheap tidy-ups from past reviews` (`docs/ROADMAP.md:177`),
   before the `*Why here:*` paragraph, add three per-issue done lines.
   Put each line in its own paragraph, as the Step 2 and Step 5 done
   lines do (`docs/ROADMAP.md:130-132`, `:233-235`):

   ```markdown
   #296 — Done — merged <merge day>, PR #492, spec specs/2026-12-11-tidyups-296-297-367-486/spec.md (the UX half: queue modal width)

   #297 — Done — merged <merge day>, PR #492, spec specs/2026-12-11-tidyups-296-297-367-486/spec.md

   #367 — Done — merged <merge day>, PR #492, spec specs/2026-12-11-tidyups-296-297-367-486/spec.md (items 2, 3, 4, 5, 7 and 8 built; items 1, 6, 9 and 10 recorded under "Outside the steps")
   ```

   Replace `<merge day>` with the expected merge day in Eastern time,
   as `YYYY-MM-DD`. The done-mark rule (`docs/ROADMAP.md:40-52`)
   allows a pre-merge line to record the day it expects. Before the
   owner merges, the controller confirms the day. When the day turns
   out wrong, the next pull request that works on this file corrects
   it. This commit must be a pre-merge commit of PR #492, never the
   post-merge follow-through commit. PR #492 exists: the controller
   verified it with `gh pr view` at plan review round 1 (draft, head
   branch `lane/296-297-367-486-tidyups`). No further check is needed
   before T9.
3. **§3.9 item 2, #465 correction.** In the Step 3 Gate paragraph
   (`docs/ROADMAP.md:182-188`), replace
   "spun out to #465 (2026-12-08) and starts here." with
   "spun out to #465 (2026-12-08); #465 closed as not planned by owner
   ruling 2026-12-11." In the Absorbs line (`:189-193`), replace
   "#465 (the #354 residual ask)" with "#465 (the #354 residual ask;
   closed as not planned by owner ruling 2026-12-11)". In the file,
   each old phrase crosses a line break (`:186-187` and `:191-192`), so
   match across the break. Re-wrap the
   changed lines at the paragraph's width. Do not change any other
   word of Step 3.
4. **§3.9 item 3.** In `specs/2026-11-13-working-memory-age/spec.md:4`,
   replace "the residual gap, opt-in to search older records, stays
   tracked in issue #354" with "the residual gap, opt-in to search
   older records, was spun out to #465 (closed 2026-12-11)". Then
   append this sentence at the end of the same line, after one space:
   "Owner ruled 2026-12-11: the 'search may ask for older records on
   purpose' opt-in is DROPPED as enhancement-scope (not a regression),
   deferred until real caller demand justifies it; GitHub issue #465
   closed as not planned." Keep line 4 one physical line. Do not change
   any other line of that spec.
5. Commit: `docs(roadmap): fold #367 dispositions, Step 3 done lines and the #465 closure (WI-E)`.

**Verify:**

```bash
grep -n 'Deferred from #367 by owner ruling\|Optional, not built (#367 items 9 and 10' docs/ROADMAP.md
grep -n '^#296 — Done\|^#297 — Done\|^#367 — Done' docs/ROADMAP.md
grep -n 'starts here' docs/ROADMAP.md
tr '\n' ' ' < docs/ROADMAP.md | tr -s ' ' | grep -o 'closed as not planned by owner' | wc -l
git diff --numstat <task-sha>^ <task-sha> -- specs/2026-11-13-working-memory-age/spec.md
tr '\n' ' ' < specs/2026-11-13-working-memory-age/spec.md | tr -s ' ' | grep -o 'stays tracked in issue #354' | wc -l
```

The two counts join all lines first and squeeze repeated spaces, so a
phrase that the re-wrap splits across a line break still counts once.
A plain `grep -c` counts lines and misses a split phrase.

Expected results:

- The first command prints two lines, both below the
  `### Outside the steps` heading.
- The second command prints three lines, all between the Step 3 and
  Step 4 headings, with no `<merge day>` text left.
- The third command prints no line inside Step 3.
- The fourth command prints `2`.
- The `--numstat` line shows `1	1` for the working-memory-age spec.
- The last command prints `0`.

**Done when:** the three "Outside the steps" bullets, the three done
lines and the two #465 corrections are in `docs/ROADMAP.md`, and the
working-memory-age status line carries both changes.

## T10 — Full gate battery (spec §5.1)

**Files touched:** `specs/2026-12-11-tidyups-296-297-367-486/spec.md` —
the last §9 Errata bullet only (the full-suite result for WI-B).

**Steps:**

1. Run the environment preface. It must print `FLOOR OK`.
2. Run the focused Rust tests, one at a time:

   ```bash
   cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --lib watcher_ -- --test-threads=1
   cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --lib areas_rename -- --test-threads=1
   cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server --lib hub_resolver -- --test-threads=1
   cargo test --manifest-path tools/Cargo.toml --test ct_areas_rename -- --test-threads=1
   cargo test --manifest-path tools/Cargo.toml --test ct_wisdom_deposit_repo_path -- --test-threads=1
   ```

3. Run the full Rust gates (the CI commands, verbatim), one at a time.
   Run the floor check again before each `cargo test` line:

   ```bash
   cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
   cargo fmt --manifest-path tools/Cargo.toml -- --check
   cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --features test-utils -- -D warnings
   cargo clippy --manifest-path tools/Cargo.toml --all-targets -- -D warnings
   cargo test --manifest-path src-tauri/Cargo.toml --features test-utils,mcp-server -- --test-threads=1
   cargo test --manifest-path tools/Cargo.toml -- --test-threads=1
   ```

4. Run the Node gates from the worktree root:

   ```bash
   pnpm vitest run src/__tests__/EphemeralDisclosureModal.test.tsx src/__tests__/MigrationDisclosureModal.test.tsx src/__tests__/queue-modal-width.test.ts
   pnpm test
   pnpm run lint
   pnpm run typecheck
   pnpm run test:a11y
   ```

5. Write the `pnpm test` result into the last spec §9 Errata bullet,
   next to the T2 loop result (spec §5.2 WI-B item 2).
6. Run the lane-constraint checks on the whole PR diff:

   ```bash
   git fetch origin main
   git diff --stat origin/main...HEAD
   git diff --stat origin/main...HEAD -- src-tauri/src/librarian/synthesis.rs tools/src/queries.rs
   git diff -U0 origin/main...HEAD -- src-tauri/src/lib.rs | grep '^@@'
   git diff -U0 origin/main...HEAD -- tools/src/cmds.rs | grep '^@@'
   git diff -U0 origin/main...HEAD -- tools/src/bin/ct.rs | grep '^@@'
   ```

   - The first `--stat` must list only the files in spec §4.
   - The second `--stat` must print nothing.
   - The `lib.rs` hunks must start between old lines 126 and 341.
   - The `cmds.rs` hunks must start between old lines 2713 and 2790.
   - The `ct.rs` hunks must start between old lines 891 and 925.
7. Run the post-session sweep:

   ```bash
   du -sh /mnt/kv-work/build/cargo/curated-thoughts
   find . -maxdepth 3 -type d \( -name target -o -name .cargo-shared-target \) -not -path './node_modules/*'
   df -h /mnt/kv-work
   ```

   The `find` command must print nothing.
8. Commit: `docs(spec): record the WI-B full-suite result in tidy-ups Errata`.

**Verify:** every command in steps 2-4 exits 0. Read the real output of
each command, not only the summary line (spec §5.1). Record each result
line in `LEDGER.md`.

**Done when:** all focused tests, all six Rust gates and all five Node
gates pass on the final tree, the lane-constraint checks pass, and
spec §9 Errata holds the WI-B and WI-C results.

**PR body (not a plan task):** the controller writes the PR body. It
must carry the spec §8 closing line once and echo the spec §7
dispositions for #367. It must carry the T1 screenshot and propose the
term "re-arm attempt" for the glossary (spec §9 E5).

## Risk notes

- **WI-C thread timing.** A re-arm attempt runs on a detached thread.
  A successful attempt replaces the monitor that spawned it. The old
  monitor stops from another thread and exits within about 200 ms
  (spec §3.3). The unit tests cover only the pure schedule. The manual
  check in T3 is the only end-to-end evidence.
- **WI-C overlap with `switch_vault`.** A re-arm attempt and a
  concurrent `switch_vault` can contend for the vault lock. Spec §9 E4
  accepts this window. A failed re-arm costs one attempt.
- **WI-C lock order.** `clear_watcher_degraded` now locks
  `WATCHER_REARM`. `maybe_rearm_watcher` must release its guard before
  it calls `latch_watcher_degraded` or spawns the thread. T3 step 6
  shows the `drop(rec)` calls. A held guard would deadlock a
  successful attempt.
- **WI-C clippy.** A `#[cfg(test)]` module in the middle of `lib.rs`
  has a precedent: `watcher_monitor_verdict_tests` (`:1324`) passes
  clippy with `-D warnings` today. The new module follows that
  precedent.
- **WI-D item 3 refactor size.** T5 moves the body of `areas_rename`
  into two private functions. The 20 existing tests in
  `db::areas_rename::tests` guard the behavior. The variable-limit
  test seeds 33,000 rows in memory; it is the slowest new test.
- **WI-D item 3 outbox order.** Rows now reach the outbox per chunk.
  The outbox drain orders by `created_at, rowid`
  (`src-tauri/src/db/areas_rename.rs:336-340`). No consumer depends on
  cross-row order inside one rename (spec §3.5).
- **WI-D item 7 empty value.** The `empty_repo_path_refuses` test
  assumes clap passes `""` through to the command. If clap refuses the
  empty value first, the test fails on the reason text. The implementer
  then stops and reports to the controller; the spec does not answer
  that case.
- **WI-B loop cost.** 100 vitest runs under load take a long time. Run
  the loop once, after the two edits are final.
- **Disk.** Two full `cargo test` runs and two clippy runs share the
  warm cache. The floor check before each run is the guard.

## Rollback notes

- Each task is one commit. To undo one task before merge, run
  `git revert <task commit SHA>` on the lane branch. The work items do
  not depend on each other, so one revert does not break another task.
- Revert T9 together with any task whose done line it records. A done
  line must not describe reverted work.
- To undo the whole lane before merge, close PR #492 unmerged. `main`
  carries no lane commit until the owner merges.
- After merge, revert the merge commit with `git revert -m 1 <merge SHA>`
  in a new pull request. That pull request must also remove the three
  Step 3 done lines and restore the working-memory-age status line.
- No task changes a database schema or a stored config format. A
  revert needs no data migration. T5 changes only how the rename binds
  its ids; rows renamed before a revert stay valid.

## Spec defects found during planning

These defects do not change the design. Each task follows the spec text
and notes the defect where it applies. The owner or the controller
decides whether to amend the spec.

- **D1 — §3.9 item 1 entry count.** The text says "add two entries"
  but lists three bullets. The third is the controller-added item-8
  entry (§7, §9 E2). T9 adds all three.
- **D2 — §3.7 and §5.2 test module name.** The spec names "the existing
  `mod tests` in `src-tauri/src/config/hub_resolver.rs` (`:635`)". The
  module at `:635-636` is `mod checkout_root_tests`. No `mod tests`
  exists in that file. T7 adds the tests to `checkout_root_tests`. The
  focused filter `--lib hub_resolver` still selects them.
- **D3 — §3.6 errata cites line numbers that the same PR shifts.** On
  this tree, `pub fn band_predicate_where(` is at `wisdom_match.rs:788`
  and its one call site is at `:1237`; the spec's errata text cites
  both correctly. §3.6 step 3 then replaces two doc lines above the
  function with one, so after T6 a line-number cite no longer lands on
  the symbol. T6 writes the spec's text verbatim, with `:788` and
  `:1237`. The owner may change the entry to symbol-only cites (the
  `band_predicate_where` definition and its call site) at review.
- **D4 — item-8 cite.** §3.9 item 1 says the "candidate-gate drops"
  line prints a hardcoded 1 "at `src-tauri/tests/areas_write_path.rs:651`".
  On this tree, `:651` assigns `let gate_drops = 1;` and `:658` prints
  the line (§9 E2 cites `:658`). T9 keeps the §3.9 cite verbatim.
- **D5 — §5.2 WI-D item 3 test 3 needs a seam.** The test feeds a
  `repo_group` with a repeated id. `cluster_ids` already returns
  distinct ids (`src-tauri/src/db/entities.rs:371-391`), so the public
  path cannot produce that input. The spec names only "a private inner
  function" with a chunk parameter. T5 adds a second private function,
  `rename_group`, that takes the group directly. The dedupe runs
  first in `rename_group`, as §3.5 step 3 requires.
- **D6 — §5.1 build location (RESOLVED by spec amendment).** The
  amended spec §5.1 pre-flight sets
  `CARGO_TARGET_DIR=/mnt/kv-work/build/cargo/curated-thoughts` and gates
  every cargo run on the 30720 MiB floor on `/mnt/kv-work`. Spec §9
  Errata E7 records the owner directive behind it. E7 supersedes the
  AGENTS.md `.cargo-shared-target` default for this lane, because that
  default resolves inside a worktree. The environment preface and T0
  follow the amended §5.1. No open defect remains.
- **D7 — §5.1 workspace statement (RESOLVED by spec amendment).** The
  first spec draft said `src-tauri/` and `tools/` are standalone crates,
  not a workspace. The repo root `Cargo.toml` is a workspace
  (`members = ["src-tauri", "tools"]`, one shared root `Cargo.lock`).
  The `--manifest-path` convention still holds. The controller already
  corrected spec §5.1. The environment preface rule 5 states the
  corrected fact.

## Review log

### Review round 1 (Tier-3 plan review, REQUEST CHANGES; fixes applied)

| Finding | Disposition |
|---------|-------------|
| M1 — T0 clean tree and receipts | Applied: T0 step 2 commits `plan.md` and a `LEDGER.md` skeleton before the clean-tree check; a receipt-cadence list follows the header; every `HEAD~1` diff now names `<task-sha>^ <task-sha>`. |
| M2 — T2 stability loop | Applied: the loop is a script with `trap 'kill $spin_pids 2>/dev/null' EXIT INT TERM`, runs in the background under `timeout 5400`, checks cleanup with `ps -p` on the recorded IDs, and prints the elapsed time for `LEDGER.md`. |
| M3 — authority chain for the build location | Applied: the preface and T0 cite spec §5.1 and §9 E7; T0 step 5 treats `/mnt/kv-work/build/cargo/curated-thoughts` as the required target folder; D6 is rewritten as resolved. |
| m1 — workspace fact | Applied: D7 added; preface rule 5 corrected. |
| m2 — `in_flight` panic safety | Applied: T3 adds `RearmInFlightGuard`, whose `Drop` clears `in_flight` on every exit path; round 2 adds `Builder::spawn` + explicit `in_flight = false` on a refused spawn. |
| m3 — manual-check timing | Applied: T3 manual check says to stop `ct watch` within about 60 s, expects recovery at attempt 2 (about 70 s), and records four clock times against `errors.log`. |
| m4 — line-break-safe counts | Applied: T9 counts with `tr '\n' ' ' \| tr -s ' ' \| grep -o \| wc -l`. |
| m5 — cite by symbol | Applied: D3 carries `:788` and `:1237` (controller grep on this tree) and proposes symbol-only cites; no other line number is introduced. |
| m6 — fresh-worktree fixes | Applied: T0 step 6 inlines `pnpm install` and the sidecar stub, with the vault reference-note path. |
| m7 — undefined `group` | Applied: T5 step 5 defines `group` as the chunk slice of `for group in <list>.chunks(chunk)`. |
| m8 — test helper return type | Applied: T5 test 1 returns a `ChunkRun` struct with named fields. |
| m9 — gave-up count | Applied: T3 builds the count from `REARM_MIN_GAPS.len()`. |
| m10 — PR #492 existence | Resolved by the controller (`gh pr view`: draft, head `lane/296-297-367-486-tidyups`); T9 step 2 records the verification. |

**Review round 2** (delta re-review of the round-1 fix; 2 findings, both applied):

| Finding | Disposition |
|---------|-------------|
| R2-1 — T0 would stop on the controller's uncommitted spec amendment; the step-3 check accepted the pre-E7 revision | Applied: the controller committed the spec amendment as `bc6657ac`; T0 step 3 now requires `git grep -n 'E7 — owner build-location directive' HEAD -- specs/2026-12-11-tidyups-296-297-367-486/spec.md` to print exactly one line, stop-and-report otherwise. |
| R2-2 — nit: a refused `thread::spawn` left `in_flight` set | Applied: T3 step 6 switched to `Builder::spawn` with explicit clear-on-Err (refined again in round 3, below). |

**Review round 3** (delta re-review of the round-2 fix; all applied):

| Finding | Disposition |
|---------|-------------|
| R3-1 — T3 step 6 snippet did not compile (`app` moved into the closure, then passed to `latch_watcher_degraded`) | Applied: clone renamed to `app_thread` and moved into the closure; the latch call was removed entirely (R3-3 option B), removing the moved-value site. |
| R3-2 — new lock site silently skipped on poison; "three lock sites" stale | Applied: the site recovers with `PoisonError::into_inner`; the plan-choice paragraph says "all four lock sites". |
| R3-3 — spawn-failure comment wrong; extra `errors.log` line contradicted T3 step 9 | Applied via option B: the latch call is removed; the branch only clears `in_flight`; the comment states the retry-after-gap semantics with no `errors.log` write. |

**Review round 4: APPROVE WITH NITS** (session `10c185ec`, 2026-12-11).
Both nits applied: the refused-spawn plan-choice sentence (T3) and this
round-log. Tier-3 plan review converged over rounds 1-4: REQUEST
CHANGES → REQUEST CHANGES → REQUEST CHANGES → APPROVE WITH NITS.
