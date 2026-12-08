import { useCallback, useRef, useState } from "react";
import type { ReactNode } from "react";
import type { PrivacyMode } from "./usePrivacyMode";
import { EphemeralDisclosureModal } from "../components/privacy/EphemeralDisclosureModal";

// #455 (owner ruling 2026-12-08) — INTENT rule 11.3 gates EVERY interactive
// path that first puts CT into a non-Strict data posture, so the intercept
// state machine lives here once instead of duplicated per panel:
//   - a privacy-mode switch into Ephemeral (Settings panel and onboarding);
//   - saving an external generation provider while Strict is not the active
//     mode (the pre-existing generation-config gate, now shared).
// The silent legacy localStorage migration inside usePrivacyMode stays out
// of scope (owner ruling: path ④ remains automatic, no disclosure).
//
// Call sites stay two lines: `gate(run, needs)` mounts the shared modal and
// holds `run` until the user acknowledges (modal → run) or dismisses
// (Cancel / Esc → nothing runs, no state flip). The mode/ack predicates are
// the single source of truth for *when* a disclosure is owed.

/** Interactive switch into Ephemeral: owed unless CT is already there (no-op). */
export function ephemeralSwitchNeedsDisclosure(
  mode: PrivacyMode,
  acknowledged: boolean,
): boolean {
  return mode !== "ephemeral" && !acknowledged;
}

/** Save of an external generation provider: owed whenever Strict is not active. */
export function externalProviderNeedsDisclosure(
  mode: PrivacyMode,
  acknowledged: boolean,
): boolean {
  return mode !== "strict" && !acknowledged;
}

/**
 * Shared Ephemeral-disclosure intercept (owner ruling 2026-12-08: one state
 * machine across Settings, Onboarding, and generation-config).
 *
 * `gate(run, needs)` runs `run` immediately when no disclosure is owed;
 * otherwise it holds `run` and renders the modal. Acknowledge (the modal's
 * only primary button) persists the acknowledgement via the backend first,
 * then applies the held action — so there is never an optimistic state flip
 * before confirmation, and Cancel/Esc leaves the previous mode untouched.
 *
 * A held action that rejects is logged, never dropped as an unhandled
 * rejection (T1.5 rung-1 finding 2); call sites that own error UI
 * (GenerationPanel's savePhase) surface it in their own panel.
 */
function safeRun(run: () => void | Promise<void>) {
  try {
    const result = run();
    if (result instanceof Promise) {
      result.catch((err) => console.error("[#455] gated action failed:", err));
    }
  } catch (err) {
    console.error("[#455] gated action failed:", err);
  }
}

export function useEphemeralDisclosureGate() {
  const [hasPending, setHasPending] = useState(false);
  const pendingRef = useRef<(() => void | Promise<void>) | null>(null);

  const gate = useCallback((run: () => void | Promise<void>, needs: boolean) => {
    if (!needs) {
      safeRun(run);
      return;
    }
    pendingRef.current = run;
    setHasPending(true);
  }, []);

  const cancel = useCallback(() => {
    pendingRef.current = null;
    setHasPending(false);
  }, []);

  const accept = useCallback(() => {
    // The modal has already persisted the acknowledgement by the time
    // onAcknowledged fires; applying the held action here is the ONLY path
    // that flips mode/config.
    const run = pendingRef.current;
    pendingRef.current = null;
    setHasPending(false);
    if (run) safeRun(run);
  }, []);

  const modal: ReactNode = hasPending ? (
    <EphemeralDisclosureModal onCancel={cancel} onAcknowledged={accept} />
  ) : null;

  return { gate, modal };
}
