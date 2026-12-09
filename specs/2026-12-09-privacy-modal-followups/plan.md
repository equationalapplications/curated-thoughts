# Plan: privacy disclosure follow-ups (#463 + #464)

Lane: PR D, branch `lane/privacy-modal-followups` off `13cd614e`
(post-#476 fmt-clean main). Owner directive msg 1580189312476250224.

## T1 — Premise verification (from the issues, re-verified in tree)

- #463 premise: `acknowledge_ephemeral_disclosure` (privacy/mod.rs) writes
  the flag only; the command wrapper in lib.rs emitted nothing. Verified
  against `usePrivacyMode.ts:84` (event-driven refresh) and the #461 owner
  ruling (onboarding remount unaffected).
- #464 premise: `MigrationDisclosureModal` rendered a `role="dialog"`
  surface with no `useFocusTrap` and no in-flight disable. Verified against
  the hardened `EphemeralDisclosureModal` (post-#461).

## T2 — #463 implementation

1. Extract `acknowledge_ephemeral_disclosure_inner<R>` (runtime-generic;
   injected `PairingTokenStore` — keyring store is GLOBAL).
2. After the ack write: resolve the full privacy state, emit
   `privacy-mode-changed` with `privacy_state_payload`. Best-effort per
   T1.5 r1 minor 3 — a resolve failure (keyring on the `!chosen` upgrade
   path) logs and returns Ok; the ack is already on disk.
3. Payload/name decision: existing payload carries every privacy flag; no
   new event name.
4. Migration ack stays emit-silent (scope; noted for review).

## T3 — #464 implementation

1. `MigrationDisclosureModal`: `dialogRef` + `useFocusTrap(dialogRef,
   { active: true })` — deliberately NO `onEscape` (mandatory
   acknowledgement; Esc falls through and the trap ignores it).
2. In-flight disable on the footer button; failure stays open with
   `role="alert"`.
3. Test pins mirroring the Ephemeral suite + the mandatory-Esc pin.

## T4 — Gates

- vitest both disclosure suites (22/22 at the fold head after the
  CodeRabbit-round a11y pins; was 16/16 when this plan was written).
- Wrapped heavy-build chain: fmt --check → clippy (both manifests) →
  tools suite → src-tauri suite (test-utils,mcp-server, -j 2). Placeholder
  sidecar binary pre-created (tauri-build externalBin validation — ci.yml
  parity; attempts 1–2 failed without it).
- CI (authoritative): rust-ubuntu, rust-macos, frontend, CodeQL, CodeRabbit.

## T5 — Closeout (post-merge, owner word gated)

1. `--merge` (never squash) once CI green + ladder converged + owner word.
2. Follow-through commit on main: flip this spec's status line to
   `Implemented` citing the merge commit.
3. Worktree + branch cleanup; board card closeout.
