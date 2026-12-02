# Plan review round 6 — confirmation delta (2026-12-02)

Reviewer: Opus, effort medium, cap $1.50 → **spent $0.4538**, turns=10,
session 845f9d8c-23ad-40c2-a56c-e802c895903c. Verdict JSON:
`~/.hermes/cache/scratch/ct-step2-plan-review-r6.json` (scratch prunes in
24h — this file is the durable record).

**Verdict: APPROVE WITH NITS.** The 5-round cycle is closed; plan rev 6's
r5 folds confirmed against code by the reviewer.

## Findings + dispositions

### 1. Minor — caller list for the bridge-start helper (plan §5.2 text) — FIXED (fold, this rev)

The rev-6 text said the helper's "latter two" callers (`:5380`, `:5562`)
pass `&KeyringPairingTokenStore`. Wrong: `:5380` is the call INSIDE
`set_privacy_mode_inner` and must forward the INJECTED `token_store`;
hard-coding the keyring there would point the seam test's Connected leg
at the developer's real keyring (the exact exposure §4.1/§5.2 close).

Premise-verified controller-side before folding:
- `start_cloud_bridge_if_configured_unlocked` callers: lib.rs :512,
  :5380, :5562 (grep).
- :5380 sits inside the privacy transition (injected store scope).
- :5562 does `KeyringPairingTokenStore.set(&token)` then calls the
  helper — genuine keyring user.
- :512 sits inside `start_cloud_bridge_if_configured`, whose only other
  caller is :4871 (startup path, not the privacy inner).

Fold applied verbatim per reviewer's wording: "`:512` and `:5562` pass
`&KeyringPairingTokenStore`; the inner function forwards its injected
`token_store`" (plus a CAREFUL note naming the r6 failure scenario).

### 2. Nit — helper finds brain dir via `get_brain_dir_inner()` (:468) instead of the injected `brain_dir` — DECLINED (reviewer marked "Optional, not blocking")

r5's design deliberately scoped the injection seam to the pairing-token
store only (minimal diff, one trait). The seam test is already safe via
the `CURATED_BRAIN_DIR` tmp pin. Passing `brain_dir` through would widen
the inner function's signature for no test-safety gain. Recorded here;
if a later review tier re-raises it, it is a one-parameter widening.

### 3. Reviewer note on 5.3 — the "confirm the exact string" reminder can come out — FOLDED

Reviewer verified `privacy_mode_label` returns exactly `"strict"` for
Strict (lib.rs:5317, re-verified controller-side). Reminder removed from
the §6.4 test snippet; cite recorded in its place.

## Cycle close

Rounds r1–r6, total spend $3.73 against the $8 ceiling. Convergence:
r6 found only folds-of-fold material (one wording regression in changed
text + one optional nit) — findings are wording-and-citation only.
**Plan APPROVED. Proceeding to implementer dispatch (T1→T5) per the
owner's standing directive.**
