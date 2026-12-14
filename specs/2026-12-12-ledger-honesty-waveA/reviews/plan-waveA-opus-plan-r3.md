**Delta review, cycle 3: Wave A plan (`waveA-plan-review.md`)**

## Prior dispositions

- **r2-1 (test (h) reshaped): fixed, with one gap (see Finding 1).** The test now writes the file, stages the `failed` outcome through `mark_watcher_lane_synthesis_failed` (`wisdom_deposit.rs:786-793` → `flip_queued_watcher_row`), and then calls `audit_and_seed_kick` directly. That order is right. The stale check is `outcome_ms < mtime` (plan line 660), so staging the outcome after the file write never drops it. The call shape matches the real signature at `:1275-1283`.
- **r2-2 (test (e) `config.json`): fixed.** The file is written to `tmp/config.json` beside `tmp/brain.db`. That matches how `source_path_candidates` resolves the vault root (`librarian/mod.rs:193-208`).
- **r2-2b (WI-D(b) config placement): the rejection holds.** The comment explains that `llm_generation_configured` reads its config through `CURATED_BRAIN_DIR`.
- **r2-3 (WI-E(c) pending seed): fixed.** The counter now starts at 0. The worker increments it at `pipeline/mod.rs:320`, and the leg runs inside `catch_unwind` (`:329`), so a drained queue does end at 0.
- **r2-4 (missing-file stimulus): properly deferred** to Task 0 Step 3, which includes the grep and a rule to log any change to the stimulus in LEDGER.md.
- **r2 nit (m8 cost wording): fixed** (lines 102-109). A minor slip remains: the text says the reaper bounds the `deposit_kick_state` lookup. The reaper (plan lines 462-469) only prunes `deposit_pending_watcher_outcome`.

## Findings

**1. The M1 call-site change (Task 1 Step 5.5, lines 734-743) is incomplete against the real call sites, and no test covers it.**

The snippet replaces the call with `let applied_final = audit_and_seed_kick(...).await?; if !applied_final { spawn_kick_if(...) }`. The real code at `wisdom_deposit.rs:1664-1683` and `:1979-2008` differs in three ways:

- **(a) Cleanup is lost.** Both sites wrap the seed in `if let Err(e) = … { let _ = std::fs::remove_file(&validated); return Err(e); }`. A literal `.await?` drops that `remove_file`. If the seed transaction fails, the deposit file stays on disk with no ledger row, and the caller's retry hits the `deposit_exists` bail at `:1579-1580` and gets stuck.
- **(b) The kick handle is lost.** `handle` is returned in `Ok((reply, handle))` (`:1698`, `:2007`), but the snippet throws the spawn result away. The fix needs `let handle = if applied_final { None } else { spawn_kick_if(..) };`.
- **(c) The reply says the wrong thing.** The reply still says a kick started: `kick_label` is `"started"` whenever `usable` (`:1683`), and the supersession reply hard-codes `"kick": "started"` (`:2005`). When a staged `failed` outcome applies, the caller is told a kick started, but none spawned and the row is already `failed`. That breaks the comment at `:1681` ("`started` when a kick spawned").
- **Test gap.** Test (h)'s tail (`if applied {} else { spawn_kick_if(..) }`) never checks either real call site. Its comment says "this compiles only GREEN", but nothing fails if either site keeps calling `spawn_kick_if` unconditionally. Points (a) and (c) would get through every planned test.
- **Spec gap.** The spec does not say which reply label applies when the seed already ended in a terminal state. Under AGENTS.md this is a STOP-and-ask, not something the implementer should invent.

**Fix:** spell out both call sites in full, keeping the `remove_file` error arm and the `Option<KickHandle>`. Get an owner/spec ruling on the reply label. Then add a dispatch-level assertion: either a seam test on the reply's `kick` field, or restructure so the skip-and-label decision is a pure helper with its own test.

**2. (nit) Test (e)'s path matching only works if the temp directory has no symlinks.** The worker gets the uncanonicalized `vault.join(rel)` (line 1639). `source_path_candidates` strips a **canonicalized** root from it (`librarian/mod.rs:208-210`). On hosts where the temp directory sits under a symlink (macOS `/var` → `/private/var`, or a symlinked `$TMPDIR`), the prefix strip fails and the test goes RED no matter what the production code does. **Fix:** send `vault_canon.join(rel)` instead, unless the worker canonicalizes the path first.

Verdict: REQUEST CHANGES