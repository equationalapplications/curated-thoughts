# Whole-branch review r1 — PR #496 Wave A (lane/bundle2-waveA-spec @ 6aaef64e)

VERDICT: APPROVE WITH NITS

Scope: `git diff origin/main...HEAD` code in connection.rs, librarian/{mod,synthesis}.rs, mcp_server.rs,
pipeline/mod.rs, wisdom_deposit.rs, plus the #477 spec amendment lines. Docs (plan/LEDGER) read only
to check whether deviations were recorded.

Mechanisms checked and found conformant:
- WI-A: staging happens only on the two no-match arms of `flip_queued_watcher_row`. The seed-time
  apply goes through the same D5.1-guarded UPDATE, runs inside the seed tx (so a rollback also
  restores the staged row), and is best-effort (r1 M3). Stale outcomes are dropped by an mtime
  token. Both spawn sites go through the pure `kick_decision` (wisdom_deposit.rs:1588); neither
  hard-codes a label any more. The reply vocabulary is {started, no_ingest_host, skipped}, which
  matches §3.1(5).
- WI-B: routing to `reported_drops` is decided per proposal by `has_mode_eligible_item`. That is
  equivalent to the leg-level rule, because a leg with any eligible item already fails through
  `eligible > 0`. The failure predicate `!dropped.is_empty() || eligible > 0` is unchanged.
  Reported drops are still journaled to stderr (D7). Both unknown-target branches are covered (r1 M5).
- WI-C: the order is persist, then read back, then return the read state. A read-back error
  returns "failed". Tests (a)/(b)/(c) are real: (b) uses an ABORT trigger, so the persist fails
  while reads still work.
- WI-D: the gate sits after the #480 embed-recovery guard, which it leaves undisturbed, and before
  `generate_summary`. The supersession exemption uses root-stripping `is_supersession_deposit`.
  The parity test drives the real worker and the real kick. LEDGER row 6 records that the two
  §7.3.8 pinned tests needed no edits.
- WI-E: the ingest Err arm uses the `ingest_failed:` reason and the panic arm uses the neutral
  `worker_panic:` reason. Both go through the same best-effort marker, and a ledger-write failure
  is only journaled. The description and schema comment were widened per §3.5(3), and the D9 pin
  `every synthesis error ends failed` still holds.
- V37: the DDL runs ungated on every open. It is stamped only when the tail is 36, so a rootless
  open with V22 deferred never stamps past it. The reaper is bounded (LIMIT 1000), uses a 7-day
  cutoff, and runs on every open. The four rooted-fixture adjudications (INSERT version 22, then
  `migrate_open_db`) follow the documented v29 precedent and are sound: in-memory opens are
  rootless by construction, and a real kick lane runs rooted.

## Findings

1. MINOR — src-tauri/src/wisdom_deposit.rs:962/976 -> :1001-1069 (`staging_eligible` + `stage_pending_watcher_outcome`)
   The stage is check-then-insert and is not atomic against the seed. The worker runs the
   no-row check (`SELECT path FROM deposit_kick_state`) and then a separate autocommit INSERT on
   its own connection. If `audit_and_seed_kick`'s tx (on `ctx.conn`) commits between those two
   statements, two things happen. First, the seed's `apply_staged_watcher_outcome` finds nothing.
   Second, the outcome is then staged against a row that now exists, so no seed will ever consume
   it, and it sits until the 7-day reaper. The live row then proceeds as if no outcome had landed.
   In practice this falls back to the pre-WI-A fresh-kick behavior: the kick's lock retry normally
   wins once the watcher releases. The window is microseconds wide. Still, it is a residual gap in
   the claim of spec §3.1 design 3 that the strictly-transient property "becomes true including
   the pre-seed window". Suggested fix: after the INSERT, re-probe for a now-existing row and, if
   one exists, apply the outcome through the guarded flip. Alternatively, run the check and the
   INSERT under `BEGIN IMMEDIATE`. If the owner prefers to accept the gap, record it as a #477
   Errata (20) sub-note instead.

2. MINOR — src-tauri/src/wisdom_deposit.rs:6104-6108 (`wi_a_seed_applies_staged_outcome_and_dispatcher_skips_second_kick`)
   The tail `if applied { } else { spawn_kick_if(..) }` re-implements the dispatcher inside the
   test, so it asserts nothing about the real call sites. Spec §3.1 Tests (e) requires reply
   `kick` = `skipped` "(both call sites)". On this branch that is pinned only through the pure
   `wi_a_kick_decision_maps_spawn_and_label`. Nothing fails if a future edit makes
   `supersession_inner` or `deposit_inner` bypass `kick_decision`, for example by re-introducing
   `"kick": "started"`. Suggested fix (cheap, house pattern already at :7755): add a source-text pin
   asserting that both `deposit_inner` and `supersession_inner` bodies contain
   `kick_decision(applied_final` and that the production source has no `"kick": "started"`
   literal. Also delete the dead if/else, or reword its comment so it does not claim to pin the
   dispatcher.

3. NIT — src-tauri/src/wisdom_deposit.rs:1007
   `const DEPOSIT_LANE_PREFIX: &str = "immutable-source-files/agents/"` duplicates
   `crate::vault::safe_path::AGENTS_DEPOSIT_PREFIX` (vault/safe_path.rs:54). If the lane root ever
   moves, the two copies can drift silently. Reuse the existing constant.

4. NIT — src-tauri/src/wisdom_deposit.rs:962/976 + :1060
   `staging_eligible` runs twice per staged outcome: once in the flip and again at the top of
   `stage_pending_watcher_outcome`. Each run is a full `deposit_kick_state` scan plus key-form
   expansion per row. Every watcher outcome for an in-lane file pays this, including hand-written,
   non-deposit notes under `immutable-source-files/agents/procedures/`. Drop one of the two calls.

5. NIT — src-tauri/src/db/connection.rs:3770-3777
   The new `v37_upgrade_gives_a_v36_database_the_staging_table` was inserted between the existing
   `--mcp has no other migration point…` doc comment and its test. That doc block now attaches to
   the V37 test, and `migrate_open_db_upgrades_an_already_open_connection` (:3840) lost its doc.
   Move the new tests above that doc block.

6. NIT — src-tauri/src/db/connection.rs:813
   An accidental whitespace edit inside the V35 schema comment:
   `--   ingested      TERMINAL` lost one alignment space relative to its sibling state lines.
   It is comment-only and SQL-inert, but it is an unintended churn line in a migration body.

7. NIT — src-tauri/src/pipeline/mod.rs:738 (`test_only::take_injected_ingest_panic`)
   Despite its name, the function does not take: it never clears the slot, so every later
   ingest of the armed path panics again. It is also a single global slot, so a second
   concurrent `arm_ingest_panic` silently replaces the first. This is test-only, but it is a
   latent flake source. Use `Option::take` on a match, or a `HashSet<String>`.

No BLOCKER or MAJOR findings. The cross-WI interactions were checked and found consistent:
- WI-D's no-host marker can stage `no_ingest_host`, which the CHECK allows. That outcome is
  non-terminal, so `kick_decision` still spawns.
- In the pre-seed window, WI-E's ingest-Err and panic marks stage `failed`. A partial-write
  read is dropped by the mtime token.
- Staged terminal outcomes skip the spawn, so the kick's unguarded success write cannot clobber
  them (r1 M1).
