# Opus plan-review r5 — dispositions (plan rev 5 → rev 6, FINAL ROUND)

Reviewer: opus (claude-opus-5-5), effort medium, delta mode, $0.5262 /
9 turns, session 449fa0a5-d499-430f-ac3d-1d843e7638ad. Verdict:
REQUEST CHANGES (3 findings, all mechanical). Cycle spend after r5:
$3.28 of $8 ceiling. Round 5 was the declared final round.

## Prior adjudication (r5's own audit — accepted)

- r1–r3: stand; rev 5 reopens nothing.
- 4.1 (keyring blocker): FIXED in substance — `set_privacy_mode_config`
  already takes `&dyn PairingTokenStore`, trait is `pub + Send + Sync`;
  one wording inaccuracy → 5.2 below.
- 4.2 (unawaited test body): FIXED. 4.4 (pub payloads): FIXED (type
  mismatch → 5.3). 4.5 nits: FIXED. 4.3: partly → 5.1.

## Round-5 findings

| ID | Finding (short) | Disposition | Where folded |
|---|---|---|---|
| 5.1 (Major) | Seam test cannot construct the bridge states: `CloudBridgeState`/`CloudBridgeLifecycle` are private with private tuple fields (lib.rs:331-332); external test hits E0603/E0451, and `pub fn set_privacy_mode_inner` would carry private types (private_interfaces lint). Reviewer fix: widen both types + fields `pub`; concrete placeholders | ADOPT, verified at lib.rs:331-332. Visibility note extended; placeholders replaced with `CloudBridgeState(std::sync::Mutex::new(None))` / `CloudBridgeLifecycle(tokio::sync::Mutex::new(()))` | plan Task 3 Interfaces + seam test |
| 5.2 (Minor) | Threading note wrong: the bridge-start helper has THREE callers (lib.rs:512, :5380, :5562) and TWO keyring uses inside (:471 resolve_privacy_state, :489 .get()) — swapping only :471 leaves the seam test's Connected leg reading the real keyring (live-bridge spawn risk) | ADOPT, verified by grep. Plan states both uses take the injected store and the other callers pass `&KeyringPairingTokenStore` | plan Task 3 Interfaces |
| 5.3 (Nit) | `PrivacyStatePayload.mode` is `&'static str` (lib.rs:5309) — `== Strict` won't type-check | ADOPT: `assert_eq!(res.state.mode, "strict")` with a note to confirm the exact string `privacy_state_payload` produces | plan Task 3 seam test |

No finding declined. Plan rev 6 = rev 5 + these folds. r5 also confirmed
4.1/4.2/4.4/4.5 fixed in substance and that rev 5 reopens nothing.

## Cycle-close note (controller)

Round 5 was the declared final round; verdict is REQUEST CHANGES with
three mechanical, reviewer-pre-specified fixes, all ADOPTED
controller-side in rev 6. No further self-authorized review rounds.
**Next session's gate: run ONE confirmation delta round (cap $1.50,
anchor = the four dispositions files) before dispatching implementers.**
