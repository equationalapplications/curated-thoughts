import { usePrivacyMode } from "../../hooks/usePrivacyMode";
import {
  ephemeralSwitchNeedsDisclosure,
  useEphemeralDisclosureGate,
} from "../../hooks/useEphemeralDisclosureGate";
import { CloudBridgePanel } from "./CloudBridgePanel";
import { PrivacyModeCards } from "../privacy/PrivacyModeCards";
import type { PrivacyMode } from "../../hooks/usePrivacyMode";

export function PrivacyPanel() {
  const { mode, setMode, loading, ephemeral_disclosure_acknowledged } = usePrivacyMode();
  const { gate, modal } = useEphemeralDisclosureGate();

  // #455 — INTENT 11.3: the interactive switch into Ephemeral is gated by the
  // shared disclosure (owner ruling 2026-12-08: both Strict → Ephemeral and
  // Connected → Ephemeral; already-Ephemeral is a no-op). The held action
  // only runs on acknowledge; Cancel/Esc leaves the current mode untouched.
  const applyModeChange = async (next: PrivacyMode) => {
    // Ordering note (T1.5 rung-1 finding 1): the acknowledgement is a one-time
    // "has read the disclosure" record, independent of the mode change — on
    // Connected → Ephemeral the disconnect confirm runs AFTER it, so a
    // declined confirm leaves the ack set and the mode untouched. That is
    // intended: INTENT 11.3 gates reading the disclosure, not confirming the
    // disconnect.
    if (mode === "connected" && next === "strict") {
      const ok = window.confirm(
        "Disconnect cloud bridge and clear remote config?",
      );
      if (!ok) return;
    } else if (mode === "connected" && next === "ephemeral") {
      const ok = window.confirm(
        "Disconnect cloud bridge and clear pairing token?",
      );
      if (!ok) return;
    }

    await setMode(next);
  };

  const handleModeChange = (next: PrivacyMode) => {
    if (next === mode) return;
    if (
      next === "ephemeral" &&
      ephemeralSwitchNeedsDisclosure(mode, ephemeral_disclosure_acknowledged)
    ) {
      gate(() => applyModeChange(next), true);
      return;
    }
    void applyModeChange(next);
  };

  return (
    <div className="settings-section">
      <h3>Privacy</h3>
      <p className="settings-hint">
        Choose your data posture. This setting gates external APIs and the Cloud
        Bridge — not just how settings are displayed.
      </p>
      {loading ? (
        <p className="settings-hint">Loading privacy settings…</p>
      ) : (
        <PrivacyModeCards mode={mode} onChange={handleModeChange} />
      )}
      <CloudBridgePanel disabled={mode !== "connected"} />
      {modal}
    </div>
  );
}
