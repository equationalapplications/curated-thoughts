# Opus plan-review r4 — dispositions (plan rev 4 → rev 5)

Reviewer: opus (claude-opus-5-5), effort medium, delta mode, $0.6074 /
17 turns, session 25c8f651-8934-437b-a66e-d0b6083468c4. Verdict:
REQUEST CHANGES (1 blocker, 2 majors, 1 minor, nits). Cycle spend after
r4: $2.76 of $8 ceiling.

## Prior adjudication (r4's own audit — accepted)

- r1/r2 findings stand as r3 judged them; rev 4 reopens none.
- 3.2 FIXED; 3.1b FIXED; 3.1 only partly fixed (the extraction is right;
  the new test has the problems below).

## Round-4 findings

| ID | Finding (short) | Disposition | Where folded |
|---|---|---|---|
| 4.1 (BLOCKER) | The seam test can DELETE the developer's real keyring pairing token: `KeyringPairingTokenStore` is a fixed GLOBAL keyring entry (`curated-thoughts-cloud-bridge`/`clanker-pairing-token`, pairing.rs:13-14), NOT brain-scoped — tmp-brain isolation does not cover it; a Strict transition calls `token_store.delete()` (privacy/mod.rs:102-106); on CI without Secret Service the store errors and the expect fails. Fix (named by reviewer): inject `token_store: &dyn PairingTokenStore` into `set_privacy_mode_inner`; command passes the keyring store; test passes an in-memory fake (copy `InMemoryPairingTokenStore`/`NoTokenStore`); thread the store through the bridge-start helper | ADOPT ALL, verified against pairing.rs and privacy/mod.rs first. This blocker is the highest-value catch of the cycle — without it, running the §6.4 test on Kurt's machine could have wiped his real cloud pairing token | plan Task 3 Interfaces (signature + threading) + seam test + Step 3 wiring |
| 4.2 (Major) | Test body never runs: `temp_env::with_var(.., \|\| async {})` returns an unawaited future (workspace pins temp-env 0.3, no `async_closure` feature) — vacuously passing test | ADOPT: sync guard wrapping `tauri::async_runtime::block_on(async { .. })` | plan Task 3 seam test |
| 4.3 (Major) | `make_test_app` registers only DbState/VaultConfigState/EmbedProfileState/PipelineHolder — `app.state::<InferenceState>()`/CloudBridge states would PANIC | ADOPT: the three states are built as LOCALS (the inner fn takes plain references); the app is used only for its handle (emit + listen_any) | plan Task 3 seam test |
| 4.4 (Minor) | `SetPrivacyModeResult` is private with private fields — external test can't read `res.state.chosen` | ADOPT: make `SetPrivacyModeResult` and `PrivacyStatePayload` `pub` with `pub` fields | plan Task 3 Interfaces |
| 4.5 (Nits) | `tmp` undefined in sketch; start state must be Connected + External installed (else nothing to evict); `assert!(!res.state.chosen == false)` double negative | ADOPT: explicit tmp setup, Connected start state with External provider, `assert!(res.state.chosen)` + mode==Strict strengthening | plan Task 3 seam test |

No finding declined. Plan rev 5 = rev 4 + these folds. The plan's
"adapt the call mechanics" escape hatch was r4-insufficient because item
4.1 changes the inner fn's signature and safety contract — both are now
stated IN the plan, not left to the implementer.
