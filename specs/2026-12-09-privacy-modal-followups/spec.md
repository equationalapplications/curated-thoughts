---
status: Implemented (PR #478 merged 2026-12-09, merge commit `767decfa2b4d7acf145ba363d9f8aab171530676`)
date: 2026-12-09
lane: PR D — issues #463 + #464 (privacy/modal follow-ups), branch `lane/privacy-modal-followups`
---

# Spec: privacy disclosure follow-ups — ack event emit + migration modal hardening

Status is carried by the frontmatter above. Lifecycle path (per
AGENTS.md `Draft → Reviewed → Implemented`, matching
`specs/2026-12-08-access-pair-carry/` precedent): the frontmatter flips
to `Reviewed` only when an APPROVING review rung confirms the lane at the
final head, and the post-merge follow-through commit on main flips it to
`Implemented`, citing #478's merge commit. T3 cycle-1 correction (fold
commit 92af4b6e): folding every condition of REQUEST-CHANGES rungs is
not an approving verdict, and a status flip must not precede code that no
rung has seen — the earlier `Reviewed` flip (88e226f1) was reverted to
`Draft` on that ruling and re-flips only after the approving rung.
Owner directive (Kurt, Discord
msg 1580189312476250224,
2026-12-09): transition straight into PR D (#463 + #464 privacy/modal
follow-ups) from the fmt-clean main after PR #476 merges; merge held for
the owner's word. Source issues carry the verified premises (both deferred
from the #455 frontend lane, PR #461 merged c81020f3).

## 1. Scope — two scoped fixes, plus the Errata-approved scope amendment

Scope authority: §1 below is the original two-fix scope; the
zero-candidate focus-containment addition is governed by **Errata E2**
(single-PR divergences live in this spec's Errata per AGENTS.md "Where
decisions live") and summarized in §1c.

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
- Payload/name decision (the issue's open question, answered by
  inspection): the existing
  `privacy-mode-changed` payload already carries every privacy flag
  (`mode`, `chosen`, `needs_migration_disclosure`,
  `ephemeral_disclosure_acknowledged`), so the event stays correct as
  further ack flags land — no new event name, no payload change.
- The `acknowledge_migration_disclosure` command is left emit-silent: the
  issue scopes the staleness hazard to the ephemeral ack, and the migration
  modal mounts once at startup (fresh fetch); symmetry is noted in the PR
  body as an observation for review, not folded unrequested.

### 1a. Emit consumer audit (T1.5 r3 minor 3)

`privacy-mode-changed` listeners on main, all re-audited at `921ab96e`:

- `src/hooks/usePrivacyMode.ts:84` — replaces state wholesale from the
  payload; the intended #463 consumer.
- `src/lib/wiki.ts:593` → classifier-inputs changed handler →
  `rebuildWiki()` (new wiki instance + `scheduleSearchIndexCatchup` +
  `wiki-updated` dispatch). An ack therefore triggers one wiki rebuild.
  Accepted explicitly: the ack happens once per mode adoption, the rebuild
  is the same work a settings-mode change already triggers, and skipping
  it would leave the classifier inputs stale after an ack.
- `src/components/settings/EmbeddingPanel.tsx:30` — one extra `read()`;
  idempotent fetch, harmless.

No other listeners. Payload is the standard `PrivacyStatePayload`.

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
  handler is added. The no-Esc behaviour is an implementer decision kept
  consistent with the pre-existing mandatory modal (INTENT 11.4 requires
  the acknowledgement; it does not mandate non-dismissability) — flagged
  for owner confirmation in the PR body.
- Test pins mirror `src/__tests__/EphemeralDisclosureModal.test.tsx`:
  focus-into-dialog-on-open, disabled-while-in-flight, stays-open-on-failure.

## 1b. Review ladder composition → Errata E1

The review-ladder waiver (T1.5 instead of CONTRIBUTING's default pair) is
recorded authoritatively in **Errata E1** below; per-rung verdicts and
costs live in `LEDGER.md` (Review trail) and the PR body.

## 1c. Scope amendment: zero-candidate focus containment → Errata E2

The scope amendment is recorded authoritatively in **Errata E2** below.

## 2. Gates

- Local gate chain per AGENTS.md "Disk storage & build locations" (the
  heavy-build wrapper procedure): fmt --check both manifests → clippy both
  manifests (`-D warnings`, src-tauri with `test-utils,mcp-server`) →
  tools suite → src-tauri suite (`test-utils,mcp-server`, `-j 2`,
  `--test-threads=1`, debuginfo strip). CI runs the same chain plus
  frontend + CodeQL.

## 3. Non-goals

- No change to `usePrivacyMode` listeners, no new event names, no payload
  shape changes.
- No emit added to `acknowledge_migration_disclosure`.
- No behavior change to the onboarding flow (`StepModel` remount path).

## Errata

### E1. Review-ladder waiver (T1.5 instead of the default pair)

CONTRIBUTING's default review pair is GLM + Opus; the only ruled
substitute (owner ruling 2026-11-27) is a Fable design/code review plus
`/code-review`. This lane instead ran a **T1.5 ladder** (haiku-high →
sonnet-high → haiku-max) per the owner's explicit directive (msg
1580189312476250224: "run a proportional review ladder (e.g., T1.5 like
#461)"), then the owner's 2026-12-09 escalation order extended the ladder
through Tier 3 ("do the escalatory review ladder until tier 3 converges;
address CodeRabbit reviews as they land"). Per-rung verdicts and costs
are recorded in `LEDGER.md` (Review trail) and the PR body. The T1.5
rungs' findings were not docs-only: r1 minor 3 reshaped the seam's
resolve-failure error handling, r2 raised a compile BLOCKER (`from_slice`
on `&str`), and r3 minor 8 changed EphemeralDisclosureModal behaviour
(ackError reset on retry) — recorded here because an earlier §1b
revision claimed the code verdicts were uniformly sound, which the LEDGER
contradicts.

### E2. Scope amendment: zero-candidate focus containment (T3 cycle-1 major 2)

The owner's 2026-12-09 escalation order brought a CodeRabbit finding into
this PR's scope, and its fix grew past §1's original "two scoped fixes".
The amendment, folded at `e4084d17`:

- `useFocusTrap` (shared hook, all five consumers — `PeekPanel`,
  `UnverifiedPromptModal`, `ConfirmDenyModal`, and both disclosure
  modals): the zero-candidate branch now contains Tab inside the
  container (preventDefault + hold focus) instead of releasing it to the
  page behind the backdrop. Trigger: an active trap whose last tab stop
  disables itself mid-flight. Containers that can reach that state carry
  `tabIndex={-1}` as the focusable fallback (`ConfirmDenyModal` never
  reaches it — its Cancel stays enabled while busy; `UnverifiedPromptModal`
  already carried it).
- Both disclosure modals: focus parks on the dialog for the ack-in-flight
  window (disabling the focused button drops focus to `<body>` in real
  browsers, outside the trap's container, so its capture listener never
  sees the next Tab) and returns to the re-enabled button when a retry is
  possible. This is the class sweep of the CodeRabbit finding, which
  named only `MigrationDisclosureModal` — `EphemeralDisclosureModal`
  shares the mechanism (BOTH footer buttons disable mid-ack).
- Pins: 8 new vitest tests (trap unit + both modals) and a Rust pin for
  the seam's swallowed-resolve-failure arm.
