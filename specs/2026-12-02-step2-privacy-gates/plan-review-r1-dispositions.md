# Opus plan-review r1 — dispositions (plan rev 1 → rev 2)

Reviewer: opus (claude-opus-5-5), effort medium, $0.8523 / 14 turns,
session a0d78b0e-2f76-4b75-bb18-c3c... r1 verdict: REQUEST CHANGES.
Controller verified every load-bearing cite against the tree before folding.

| ID | Finding (short) | Disposition | Where folded |
|---|---|---|---|
| B1 | Task 1 keeps two config loads; spec forbids | ADOPT: split `build_llm_completer` into internal `build_llm_completer_with_cause` returning `CompleterOutcome { Built, Unconfigured, PrivacyBlocked }`; External arm returns `PrivacyBlocked` from the SAME report (synthesis.rs:327); `build_llm_completer` becomes a thin wrapper; the diagnostic re-load prints only, never decides the variant | plan Task 1 Step 3 |
| B2 | Tests 2/3 won't compile (&AppHandle vs MockRuntime; pub(crate) invisible to tests/; crate:: path) | ADOPT: build-gate tests go through the headless seam `update_provider_with_brain_path(.., None)` (provider_rollback.rs:31 pattern); new `pub fn initialize_provider_headless(brain_dir, cfg)` wraps `initialize_provider_inner(.., None)` for the corrupt-config byte-exact case; `apply_privacy_transition` + `RebuiltProvider` are `pub` | plan Tasks 2, 3 |
| B3 | Rebuild test contradicts Task 2's gate (disk still Strict) | ADOPT: test writes Connected to disk before calling the transition; contract states the helper is called only AFTER the mode is persisted (mirrors production: set_privacy_mode_config writes before returning, privacy/mod.rs:109-113) | plan Task 3 contract + test |
| M1 | Sidecar-untouched invariant never tested (empty/vacuous) | ADOPT: concrete tests construct `SidecarProcess { port, child }` (public, sidecar.rs:5-8) with a trivial spawned child (`sleep 60`); assert same port, no respawn, `call_refused(sidecar, Strict) == false` | plan Tasks 3, 4 |
| M2 | Spec §6 test cases missing | ADOPT: named tests added — readiness Usable-under-Connected, marker outputs for PrivacyBlocked/Usable, generate_text Connected-proceeds (TcpListener stub), corrupt-config refusal, Sidecar-proceeds, update_provider round trip, no-event-on-eviction pin | plan Tasks 1-4 test steps |
| M3 | Task 4 integration test reads the REAL brain dir; state_into doesn't exist | ADOPT: extract `async fn generate_text_inner(sys, usr, &InferenceState, brain_dir: &Path)`; command delegates; tests call inner directly with a TempDir brain | plan Task 4 |
| M4 | Task 5 commands omit `--features test-utils` + heavy-build | ADOPT: all Task 5 commands wrapped in heavy-build; lib gate keeps `--features test-utils` | plan Task 5 |
| m1 | Task labels don't match spec | ADOPT: spec label in every heading ("Task 2 (spec T3) — ..."); Architecture paragraph uses spec labels consistently | plan headings |
| m2 | Task 3 leaves variant decision open | ADOPT: add `RebuildFailed` variant; emits nothing (same silent rule as eviction) | plan Task 3 |
| m3 | Transition keyed on `new_mode == Strict` | ADOPT: key on `!allows_external_generation(new_mode)` | plan Task 3 |
| m4 | Per-call resolve_privacy_state has side effects (keyring + config write) | ADOPT differently: T4 uses the RAW-config read (`load_lenient` + `effective_mode`), the same posture as the synthesis gate's NOTE — no keyring hit, no config write per call, unchosen config reads as Strict (fail-closed direction); documented in plan | plan Task 4 Step 3 |
| m5 | Race: update_provider passing pre-flip can install External post-eviction | ADOPT: plan states T4's per-call gate is the closure for this window | plan Task 4 note + Global Constraints |
| m6 | kick_error_marker test placement | ADOPT: assertion lives in wisdom_deposit.rs's test module from the start | plan Task 1 Step 1 |

No finding declined. Spec unchanged (B1's fix satisfies the spec's ONE-load
language without amending it). Cycle spend so far: $0.85 of $8 ceiling.
