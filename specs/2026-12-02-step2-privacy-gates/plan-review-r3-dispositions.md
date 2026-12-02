# Opus plan-review r3 — dispositions (plan rev 3 → rev 4)

Reviewer: opus (claude-opus-5-5), effort medium, delta mode, $0.5797 /
6 turns, session ae8ab56e-f180-467d-afee-a47630087135. Verdict:
REQUEST CHANGES (2 findings). Cycle spend after r3: $2.15 of $8 ceiling.

## Prior adjudication (r3's own audit — accepted)

- r1 findings hold as r2 adjudicated; rev 3 reopens nothing.
- 2.1 FIXED; 2.3 FIXED. 2.2 PARTLY (leftover sentence → finding 2 below).
  2.4 NOT fixed as written → finding 1 below.

## Round-3 findings

| ID | Finding (short) | Disposition | Where folded |
|---|---|---|---|
| 3.1 (Major, blocks 2.4) | §6.4 seam test can't compile: `set_privacy_mode` is private with concrete `AppHandle<Wry>` (MockRuntime clash, same class as B2); no existing direct-command test pattern to copy; and the command path reads `get_brain_dir_inner()` so the skeleton as written would touch the REAL `~/.brain`. Fix named by reviewer: extract runtime-generic `set_privacy_mode_inner<R: tauri::Runtime>`, command = thin wrapper; test uses `app.listen_any` event counters; pin `CURATED_BRAIN_DIR`; keep bridge inert (tmp brain has no pairing token) | ADOPT ALL: plan now specifies the `set_privacy_mode_inner<R>` extraction (all logic moves in; command resolves brain dir + delegates), the seam test is `#[cfg(feature = "test-utils")]`-gated, pins `CURATED_BRAIN_DIR` to the tmp brain FIRST under the env-serialization mutex, counts provider-ready/provider-error via `app.listen_any`, and documents bridge inertness by construction. Assertion contract (silent eviction, exactly 1 provider-ready on rebuild, state transitions both ways) unchanged | plan Task 3 Interfaces + Step 1 seam test + Step 3 wiring |
| 3.1b (same finding) | Task 3 appends a `make_test_app` test to the file Task 2 declares "headless only" — contradiction | ADOPT: Task 2's Files note corrected (Task 3 appends a feature-gated seam test to the same file; expected; does not affect headless tests); Task 3's Files note states the gating | plan Task 2 Files, Task 3 Files |
| 3.2 (Minor, 2.2 leftover) | Task 4 Step 3 closing sentence still says "brain dir it resolves today" | ADOPT: replaced with the explicit `crate::retrieval::resolve_brain_paths().brain_dir` delegation per the Interfaces section | plan Task 4 Step 3 closing |

No finding declined. Plan rev 4 = rev 3 + these folds. r3 also confirmed
the Task 4 raw-config gate, fail-closed `Err → Strict`, and the
`pub mod inference` / `pub mod sidecar` paths all check out against code.
