import type { PrivacyMode } from "../../hooks/usePrivacyMode";

// INTENT rule 11.5, verbatim. One constant so the disclosure cannot drift
// between the two non-Strict cards and the disclosure modal (#447).
export const SYNC_DISCLOSURE =
  "If you configure a sync database, CT sends every brain change to it (CT adds no encryption of its own).";

export const PRIVACY_MODES: {
  id: PrivacyMode;
  label: string;
  summary: string;
}[] = [
  {
    id: "strict",
    label: "Strict (default)",
    summary:
      "Nothing leaves this device. Chat, agent generation, and embeddings stay on-device; Cloud Bridge, sync, and direct model downloads are blocked while Strict is on.",
  },
  {
    id: "ephemeral",
    label: "Ephemeral cloud inference",
    summary:
      "Vault storage stays on this device. Generation may route to an external OpenAI-compatible API, and if you configure an outside embedding service, CT sends it text to index. CT keeps no copy on those services; what each service retains is governed by its own terms. " +
      SYNC_DISCLOSURE,
  },
  {
    id: "connected",
    label: "Connected agent (Cloud Bridge)",
    summary:
      "Everything Ephemeral allows (sending text to an outside AI or embedding service you configure), plus the Clanker Cloud Bridge: your Clanker agent may query the vault on demand over a read-only channel. Individual query results leave the machine when the agent asks, and nothing can be written back over this channel. " +
      SYNC_DISCLOSURE,
  },
];

interface Props {
  mode: PrivacyMode;
  onChange: (mode: PrivacyMode) => void;
  disabled?: boolean;
}

export function PrivacyModeCards({ mode, onChange, disabled = false }: Props) {
  return (
    <div
      className="privacy-options"
      role="radiogroup"
      aria-label="Privacy mode"
    >
      {PRIVACY_MODES.map((m) => (
        <label
          key={m.id}
          className={`privacy-option${
            mode === m.id ? " privacy-option--active" : ""
          }`}
        >
          <input
            type="radio"
            name="privacy-mode"
            value={m.id}
            checked={mode === m.id}
            disabled={disabled}
            onChange={() => onChange(m.id)}
          />
          {/* A drawn radio mark, not the platform's. The real input is
              opacity:0 (it stays focusable and screen-reader-visible), so
              without this the three cards had no radio at all — the only
              difference between selected and unselected was a fill change,
              which is a weak signal for the one control in Settings that
              governs whether data leaves the machine. */}
          <span className="privacy-option__mark" aria-hidden="true">
            <svg
              className="icon icon--sm"
              viewBox="0 0 24 24"
              focusable="false"
            >
              <circle cx="12" cy="12" r="8" />
              {mode === m.id && (
                <circle
                  cx="12"
                  cy="12"
                  r="3.4"
                  fill="currentColor"
                  stroke="none"
                />
              )}
            </svg>
          </span>
          <span className="privacy-option__text">
            <span className="privacy-option-label">{m.label}</span>
            <span className="privacy-option-summary">{m.summary}</span>
          </span>
        </label>
      ))}
    </div>
  );
}
