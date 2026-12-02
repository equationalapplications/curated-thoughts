# Opus plan-review r2 — dispositions (plan rev 2 → rev 3)

Reviewer: opus (claude-opus-5-5), effort medium, delta mode, $0.7136 /
11 turns, session 185a2bb1-3811-4588-bdef-4f1cfb0d667c. Verdict:
REQUEST CHANGES. Cycle spend after r2: $1.57 of $8 ceiling.

## Prior-findings adjudication (r2's own audit — accepted as-is)

- B1 fixed (verified single-load: two `Ok(None)` exits at :302/:328 map to
  the two variants from the same `report`).
- B3, m1, m2, m3, m5, m6, M4 fixed as stated.
- B2/M1 fixed with a compile caveat → r2 finding 3. M3 partly → finding 2.
  m4 fixed but introduced a regression → finding 1. M2 not fully → finding 4.

## Round-2 findings

| ID | Finding (short) | Disposition | Where folded |
|---|---|---|---|
| 2.1 (Major, regression) | Task 4 Step 3 sketch bypasses `route_info()` — drops URL normalization, `"default"` model fallback, and the Sidecar request path | ADOPT: gate takes `(is_external, route)` under the lock with the EXISTING `route_info()` pipeline; gate only when `is_external`; the existing `match route` continues unchanged below. Verified: `route_info()` at `inference/mod.rs:47-74` does all three normalizations | plan Task 4 Step 3 |
| 2.2 (Minor) | "brain dir it resolves today" is wrong — `generate_text` resolves no brain dir today; name the canonical resolver | ADOPT: delegation named as `crate::retrieval::resolve_brain_paths().brain_dir` (infallible, same config `get_provider_config` reads) | plan Task 4 Interfaces |
| 2.3 (Minor) | `panic!("...{other:?}")` needs `Debug`, which `GenerationProvider` does not derive (deliberate — carries `api_key`) | ADOPT: plain panic message + explicit never-add-Debug note in the plan | plan Task 3 test |
| 2.4 (Major, process) | Spec §6.4 demands a `set_privacy_mode` command-seam test via `make_test_app`/MockRuntime + the no-event pin; plan replaced it with variant assertions and the r1 dispositions wrongly said "spec unchanged" | ADOPT: the command-seam test is restored as a REQUIRED plan test (state transition + provider-ready/error counters: eviction silent, rebuild emits exactly one provider-ready). Spec needs NO amendment because the plan now complies with §6.4 | plan Task 3 test step |

No finding declined. Plan rev 3 = rev 2 + these four folds.
