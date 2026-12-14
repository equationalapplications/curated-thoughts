I'm checking the r3 fix and the owner-ruling changes against `wisdom_deposit.rs`. The review is done; findings follow.

# Wave A plan review, r4 delta: approve with nits (two small fixes needed before implementation)

**Prior dispositions.** The r1 and r2 dispositions still hold; r3 had already confirmed r2, and none of the changed text reopens r1. For r3-1:
- **(a) Seed-failure cleanup: fixed.** The `remove_file(&validated)` arm is kept in the site-1 snippet (plan lines 756-765). This matches the real code at `wisdom_deposit.rs:1979-1992`.
- **(b) Kick handle: fixed.** The helper returns `Option<KickHandle>`, which matches `KickHandle`/`spawn_kick_if` at `:1264` and `:1390`, so `Ok((reply, handle))` keeps its shape.
- **(c) Reply label: fixed.** The owner ruling (`"skipped"`) appears the same way in spec §3.1 item 5, in the plan's constant, and in the resolved STOP gate.

The r3 nit (canonicalized vault path in test (e)) and the reaper-bounds wording slip are both fixed.

**Problems introduced by the r3 fold:**

1. **Test (i) asserts the wrong result for `usable=false`, so it can never pass as written** (plan lines 804-805). The plan expects `spawn_decision(false, usable=false, ..)` to return `(Some(_), "no_ingest_host")`. But `spawn_kick_if` returns `None` when `generation_configured` is false (`wisdom_deposit.rs:1391-1393`), so the helper returns `(None, "no_ingest_host")`.
   - **What goes wrong:** the implementer writes the test exactly as planned and it fails. They then have to either "fix" the helper so it spawns without a configured provider, or quietly edit the test, which is the invent-it-yourself outcome the authority chain forbids.
   - **Fix:** expect `(None, "no_ingest_host")`.

2. **The "pure" helper isn't pure, so test (i) can't run as a plain unit test** (plan lines 766, 785-799). `spawn_decision` calls `spawn_kick_if`, which runs `tokio::task::spawn_blocking(run_kick(db_path, vault, rel, profile))` (`:1400-1404`).
   - **What goes wrong:** test (i) with `usable=true` needs a real `ToolDispatchContext` and a tokio runtime. It panics in a plain `#[test]` ("no reactor running"). Under `#[tokio::test]` it starts a real `run_kick` against whatever db the fixture provides.
   - The snippet also uses `Ctx`, but the real type is `ToolDispatchContext`, and it calls `kick_label_for`, which doesn't exist in the source and isn't defined in the plan.
   - **Fix:** split out a truly pure `kick_decision(applied_final, usable) -> (spawn: bool, &'static str)` and test that. Then `spawn_decision` (or each call site) does `if spawn { spawn_kick_if(..) } else { None }`. Either define the label mapping inline or rename the call to match the existing `:1683` logic.

3. **Nit: spec test (e) asks for a check at both call sites, but the plan only tests the helper.** Spec §3.1 test (e) says the reply `kick` is `skipped` at both call sites. The plan covers only the helper (test (i)) plus the seed-level test (h). Nothing asserts that the supersession reply actually stopped hard-coding `"kick": "started"` (`:2005`).
   - **What goes wrong:** if site 2 is left unchanged, every planned test still passes.
   - **Fix (either is fine):** add one code-search check in Task 0 or Step 6 that no `"kick": "started"` literal remains in `wisdom_deposit.rs`. Or record in the spec's Errata that the helper test stands in for the per-call-site check.

All three fixes only touch the plan text and the test's expected values; none changes the design or the owner ruling.

**Verdict: APPROVE WITH NITS.** Apply fixes 1 and 2, which are required; 3 is optional.