---
status: Draft
date: 2026-12-09
lane: PR D — issues #463 + #464 (privacy/modal follow-ups), branch `lane/privacy-modal-followups`
---

# Spec: privacy disclosure follow-ups — ack event emit + migration modal hardening

Status is carried by the frontmatter above (`Draft` until the T1.5 ladder
converges; the post-merge follow-through commit on main flips it to
`Implemented`, citing #478's merge commit — no duplicate status line here,
so frontmatter and body cannot drift). Owner directive (Kurt, Discord
msg 1580189312476250224,
2026-12-09): transition straight into PR D (#463 + #464 privacy/modal
follow-ups) from the fmt-clean main after PR #476 merges; merge held for
the owner's word. Source issues carry the verified premises (both deferred
from the #455 frontend lane, PR #461 merged c81020f3).

## 1. Scope — two scoped fixes, no more

### #463 (Rust): `acknowledge_ephemeral_disclosure` emits `privacy-mode-changed`

- Premise (issue-verified in tree): the command persists
  `ephemeral_disclosure_acknowledged = true` but emits nothing. Mounted
  `usePrivacyMode` consumers refresh their ack copy only via mount-fetch or
  the `privacy-mode-changed` event, so an already-mounted consumer (e.g.
  `GenerationPanel`) keeps stale `ack=false` and re-prompts mid-session
  (fails toward MORE prompting — safe direction; onboarding unaffected).
- Fix: extract a runtime-generic seam
  `acknowledge_ephemeral_disclosure_inner` (mirrors the
  `set_privacy_mode_inner` pattern; keyring store is GLOBAL, so the seam
  takes an injected `PairingTokenStore`), which after the ack write resolves
  the full privacy state and emits `privacy-mode-changed` with the
  standard payload (`privacy_state_payload`). Resolve + emit are
  best-effort (T1.5 r1 minor 3): the ack is on disk once the write lands,
  so a resolve failure (e.g. keyring read on the `!chosen` upgrade path)
  logs and returns Ok instead of reporting a failed save.
- Payload/name ruling (the issue's open question): the existing
  `privacy-mode-changed` payload already carries every privacy flag
  (`mode`, `chosen`, `needs_migration_disclosure`,
  `ephemeral_disclosure_acknowledged`), so the event stays correct as
  further ack flags land — no new event name, no payload change.
- The `acknowledge_migration_disclosure` command is left emit-silent: the
  issue scopes the staleness hazard to the ephemeral ack, and the migration
  modal mounts once at startup (fresh fetch); symmetry is noted in the PR
  body as an observation for review, not folded unrequested.

### #464 (frontend): `MigrationDisclosureModal` focus trap + in-flight discipline

- Premise: the modal renders a `role="dialog"` surface without the repo's
  hardened `useFocusTrap`; focus can stay behind the backdrop and Tab
  cycles out while the disclosure is unanswered (same mechanism as the
  #461 rung-2 finding).
- Fix (mirrors `EphemeralDisclosureModal` post-#461): `dialogRef` on the
  dialog surface + `useFocusTrap(dialogRef, { active: true })`; footer
  button disables while the acknowledgement command is in flight; ack
  failure stays open and surfaces a `role="alert"` error; no cancel path
  exists for this modal (posture was set during upgrade), so no Esc
  handler is added.
- Test pins mirror `src/__tests__/EphemeralDisclosureModal.test.tsx`:
  focus-into-dialog-on-open, disabled-while-in-flight, stays-open-on-failure.

## 2. Gates

Local gate chain per [[heavy-build-resource-coordination]] (wrapped):
fmt --check both manifests → clippy both manifests (`-D warnings`,
src-tauri with `test-utils,mcp-server`) → tools suite → src-tauri suite
(`test-utils,mcp-server`, `-j 2`, `--test-threads=1`, debuginfo strip).
Frontend: vitest on both disclosure-modal test files. CI runs the same
chain plus frontend + CodeQL.

## 3. Non-goals

- No change to `usePrivacyMode` listeners, no new event names, no payload
  shape changes.
- No emit added to `acknowledge_migration_disclosure`.
- No behavior change to the onboarding flow (`StepModel` remount path).
