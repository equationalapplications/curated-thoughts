import { useState } from "react";
import { usePrivacyMode } from "../../hooks/usePrivacyMode";
import {
  ephemeralSwitchNeedsDisclosure,
  useEphemeralDisclosureGate,
} from "../../hooks/useEphemeralDisclosureGate";
import { PrivacyModeCards } from "../privacy/PrivacyModeCards";
import type { PrivacyMode } from "../../hooks/usePrivacyMode";
import { WizardStep } from "./WizardStep";

interface Props {
  onNext: () => void;
}

export function StepPrivacy({ onNext }: Props) {
  const { mode, setMode, loading, ephemeral_disclosure_acknowledged } = usePrivacyMode();
  const { gate, modal } = useEphemeralDisclosureGate();
  const [selected, setSelected] = useState<PrivacyMode>(mode);
  const [busy, setBusy] = useState(false);

  // #455 — INTENT 11.3 gates the onboarding choice too (owner ruling
  // 2026-12-08): choosing Ephemeral during setup shows the shared disclosure
  // before anything is saved; Cancel/Esc must neither save Ephemeral nor
  // advance the wizard, so `onNext` only runs inside the held action.
  const handleContinue = () => {
    if (busy) return;
    gate(
      async () => {
        setBusy(true);
        try {
          await setMode(selected);
          onNext();
        } finally {
          setBusy(false);
        }
      },
      selected === "ephemeral" &&
        ephemeralSwitchNeedsDisclosure(mode, ephemeral_disclosure_acknowledged),
    );
  };

  return (
    <WizardStep
      title="Choose your privacy posture"
      subtitle="This controls whether external APIs and the Clanker Cloud Bridge can run. You can change it later in Settings → Privacy."
      onNext={handleContinue}
      nextDisabled={busy || loading || !selected}
      isLoading={busy}
    >
      {loading ? (
        <p>Loading…</p>
      ) : (
        <PrivacyModeCards mode={selected} onChange={setSelected} />
      )}
      {modal}
    </WizardStep>
  );
}
