# LEDGER — synthesis-ledger-honesty (#331, #396, #442)

**Standing note.** Implementation is blocked until PR C (`#476`, the `cargo fmt` sweep) merges. The lane reconciles this ledger against the disk at every
session start. If the ledger claims work that the disk does not show,
the lane trusts the disk, rolls the ledger back, and logs the
discrepancy below.

**What's in flight:** nothing. Plan awaits owner approval; PR C is open.

Tick a box only after that task's verification passes. Evidence is the
recorded test output (a log path or a PR comment link), never the
carrying commit's hash — a commit cannot cite itself.

- [x] **T0** — Prerequisites, then spec-folder staging commit + draft PR, then pre-flight reads and sweeps (pin re-anchor map, baselines, §7.5.5, §7.5.6, §12 reads, §6.1 index check, §6.3 searches, TS runner + regeneration command, §7.1.6 fixture, schema-guard name). Evidence: plan §8 (T0 results); logs `equationalapplications/prE-t0-logs/` mirrored to card workspace `t_925495e1/t0-logs/`; PR #477 draft.
- [x] **T1** — V35 migration; §7.1 tests 1–7. Evidence: RED — pre-implementation tree, 5/6 `v35_` tests + schema-guard failing at assertion level exactly as the plan predicted, test 7 passing as the keep-passing PK fixture (`equationalapplications/prE-t1-logs/t1-red-v35.log`, `t1-red-schema-guard.log`, mirrored to card workspace `t_925495e1/t1-logs/`) / GREEN — `v35_` 7/7 incl. §6 part 2, `schema_guard` GREEN, full lib 2367 passed with only the wiki-known issue-#178 parallel flake set failing, serial one-thread receipt 0 failed (accepted gate), clippy `-D warnings` clean, `cargo fmt --check` clean on both manifests (`t1-green-*.log`, `t1-green-serial-flake.log`, `t1-fmt-*.log`). Deviation receipt: §6.1 step 3 rename → fresh final CREATE (RENAME quotes stored SQL; parity erratum-E8) — `card workspace t_925495e1/t1-deviation-rebuild-final-create.md`, for T9 acceptance + T10 Errata.
- [x] **T2** — D7 reported drops, value cleaning, `has_mode_eligible_item`; §7.2 cases e, g (case h runs here, T3 owns it). Evidence: RED — pre-implementation tree, the three silent-drop reason tests failing at assertion level (`prE-t2-logs/t2-red-synth331.log`, two runs: run 1 exposed a case-g fixture bug — empty `evidence` array skips the commit, fixed to `["C1"]`; run 2 clean: 3 RED / 5 keep-passing) / GREEN — `synth331_` 7/7, full lib 2374 passed with only the wiki-known issue-#178 parallel flake set failing, serial one-thread receipt 0 failed (accepted gate), clippy `-D warnings` clean, `cargo fmt --check` clean both manifests (`t2-green-*.log`, `t2-fmt-*.log`). Pin flip recorded: `areas_write_path_candidate_gate_drop_is_reported` asserted the #396-era legacy silent drop for a plain unknown target; D7 §3 ruling 2A supersedes it — assertion updated to the D7 reason, supersession cited in the test doc (for T9 acceptance + T10 Errata). Scope note: case g's `dropped`-content half is pinned at the `validate_llm_output` unit level (house pattern for reason assertions; stderr is the only carrier on the Ok path); its completion half runs end-to-end. Case h's `ledger ingested` clause lands with the T5 kick-lane tests; here it is pinned as Ok + watermark + empty queue.
- [ ] **T3** — D6 all-dropped failure; §7.2 cases a, b, c, d, f, h, i and the ledger end-to-end pair. Evidence: _(RED link)_ / _(GREEN link)_
- [ ] **T4** — Watcher lane D4, D5.1, OQ-2 A; §7.3.2–8 (watcher side), §7.4.5. Evidence: _(RED link)_ / _(GREEN link)_
- [ ] **T5** — Kick-owned lane D3; §7.3.1, §7.3.5–7 (kick side). Evidence: _(RED link)_ / _(GREEN link)_
- [ ] **T6** — Race fix D5.2, D5.3, OQ-4 part 2; §7.4.1–4, §7.4.6–10. Evidence: _(RED link)_ / _(GREEN link)_
- [ ] **T7** — Retry-cadence pins; §7.5.1–4. Evidence: _(link)_
- [ ] **T8** — D9 documentation and §6.3 sweep fixes; §7.6.1–4. Evidence: _(RED link)_ / _(GREEN link)_
- [ ] **T9** — Independent reviewer over the full branch diff; all §7.7 gates. Evidence: _(link)_
- [ ] **T10** — Pre-merge records commit (Errata + ROADMAP done mark + in-flight line reset; plan/LEDGER stay archived in-tree; push, then HOLD: PR stays Draft — the ready flip and merge wait for owner word). The post-merge status flip is not a LEDGER box; the card tracks it. Evidence: _(link)_

## Discrepancy log

_(empty)_
