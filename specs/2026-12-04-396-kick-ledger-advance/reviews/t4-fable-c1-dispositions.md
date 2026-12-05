# T4 Fable cycle-1 dispositions — PR #439 (2026-12-05)

Run: `opus-review --pr 439 --model fable` (effort high), $3.0874 / 38 turns, cap $8.
Verdict: REQUEST CHANGES — 1 BLOCKER / 0 MAJOR / 6 MINOR / 10 NIT.
Evidence: `t4-fable-c1.json`, `t4-fable-c1-verdict.md` (this dir).

## BLOCKER

**B1 — benchmark gate unmet + done-mark with no recorded owner waiver → OWNER.**
Premises verified against source: ROADMAP:135-139 done-mark asserts Done with the
BLOCKED note inline; spec Errata invokes "the plan's fail-open rule" (rule exists
only in the deleted plan); INTENT:303-307 makes the two-machine benchmark a must
for ingest changes; INTENT's waiver precedents are explicit owner rulings recorded
in spec + PR body. A spec cannot waive a gate above it. This is owner ground, not
in-lane code: surfaced to Kurt with options (record waiver / unblock macbook-01
and run / hold done-mark until benchmark). NOT folded by controller.

## MINOR

- **m1 done-mark shape** — DEFERRED, coupled to B1 ruling (fix shape per
  ROADMAP:40-50 model once owner rules).
- **m2 "all green" self-contradiction** — ADOPTED. Rewrite Errata gate line:
  "green except 4 base-identical lib env-flake failures" + name the four
  (ddl_compat 1, outbox 3; the 5th named flake strict_embed passed on a later
  run). Also update pipeline 8/8 → 11/11 under `--features test-utils`.
- **m3 two-tier degrade untested** — ADOPTED. New test: scratch conn
  busy_timeout 100ms; second connection holds BEGIN IMMEDIATE ~250ms on a
  thread; clean watermark document → both immediate attempts fail busy, plain
  degrade write succeeds after release → asserts `queued_watcher` despite clean
  watermark (proves the degrade tier ran, not a probe miss).
- **m4 worst-case kick latency undocumented** — ADOPTED (doc side): spec §9
  gains the ~15s worst case (2×5s BEGIN IMMEDIATE + 5s plain write, on top of
  the 2.5s lock retry, KICK_SERIAL held throughout). Timeout-shortening variant
  declined: behavior change beyond this cycle's scope; noted for #442.
- **m5 wrong spec cite** — ADOPTED. :756 comment cite §7.1 → D5/§9.
- **m6 guard poisoning + asymmetric restore** — ADOPTED. Older two guard sites
  get `.unwrap_or_else(|e| e.into_inner())`; BrainDirUnset captures
  `var_os("CURATED_BRAIN_DIR")` and restores prior value (set/remove).

## NIT (fold same pass)

- :4356 comment names the wrong tuple → name middle tuple as the overwritten
  deposit, name the last case (model mismatch).
- :4266-4271 zero-proposal fixture UPDATE hides ingest-hash invariant → assert
  ingest already stored hash == disk hash; drop the UPDATE.
- :708 `deposit_root_forms` canonicalizes before the rows query → reorder:
  query rows, early-return `Ok(0)` on empty, then canonicalize.
- :759/:788 shared "probe skipped" prefix → :788 renamed to state the attempts
  failed + degrade (verified: no test greps these strings).
- spec.md:91 revision-history ordering — ANNOTATE ("voided rounds omitted"),
  do not fabricate/reorder history.
- spec.md:149-150 duplicated hasher phrase — dedupe.
- spec.md:318 unbalanced paren — fix.
- spec.md:348 stale "above" reference — point at the actual errata text.
- spec §3 D5 pre-diff line cites — de-number the BODY cites (DB open, final
  plain write, branch-always-returns); leave revision-history sections as
  written (historical record).
- spec.md:406-407 second-rung naming — name the Tier-3 Opus full-range review
  as the standing rail for the suspended GLM tier.
