import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { acknowledgeMigrationDisclosure } from "../../lib/tauri";
import { useFocusTrap } from "../../a11y/useFocusTrap";
import { PRIVACY_MODES } from "./PrivacyModeCards";

interface Props {
  onAcknowledged: () => void;
}

export function MigrationDisclosureModal({ onAcknowledged }: Props) {
  const connected = PRIVACY_MODES.find((m) => m.id === "connected");
  // #464 — same in-flight discipline as EphemeralDisclosureModal (#461):
  // the footer button disables while the acknowledgement persists, so the
  // single confirm action cannot double-fire.
  const [acknowledging, setAcknowledging] = useState(false);
  const [ackError, setAckError] = useState(false);
  // #464 — trap focus inside the dialog (same hazard fixed for
  // EphemeralDisclosureModal via #461): without the trap, focus can stay
  // on elements behind the backdrop and Tab cycles out of the dialog while
  // the disclosure is unanswered.
  const dialogRef = useRef<HTMLDivElement | null>(null);
  useFocusTrap(dialogRef, { active: true });
  // PR #478 (CodeRabbit): disabling the only button mid-ack leaves the
  // dialog with zero tab candidates and (in a real browser) drops focus to
  // <body> — outside the trap's container, so its capture listener never
  // sees the next Tab. The dialog itself is the focusable fallback
  // (tabIndex={-1}): park focus there for the pending window and hand it
  // back to the re-enabled button when a retry is possible.
  const buttonRef = useRef<HTMLButtonElement | null>(null);
  // useLayoutEffect (T3 cycle-2 minor 4): a real browser drops focus to
  // <body> the moment the disabled attribute commits; a paint-time effect
  // would leave a pre-effect window where focus sits outside the trap's
  // container, where its capture listener can't see a Tab.
  useLayoutEffect(() => {
    if (acknowledging) dialogRef.current?.focus();
  }, [acknowledging]);
  useEffect(() => {
    if (ackError && !acknowledging) buttonRef.current?.focus();
  }, [ackError, acknowledging]);

  const handleAcknowledge = async () => {
    setAcknowledging(true);
    // A retry clears the previous attempt's error — a stale alert above a
    // fresh attempt would claim the new attempt already failed.
    setAckError(false);
    try {
      await acknowledgeMigrationDisclosure();
      onAcknowledged();
    } catch {
      // Stay open and say so — a silently failing ack would leave the user
      // reading a modal that never saves.
      setAcknowledging(false);
      setAckError(true);
    }
  };

  return (
    <div className="privacy-modal-backdrop" role="presentation">
      <div
        ref={dialogRef}
        className="dialog-surface"
        role="dialog"
        aria-modal="true"
        aria-labelledby="migration-disclosure-title"
        tabIndex={-1}
      >
        <header className="dialog-header">
          <span className="dialog-header__icon" aria-hidden="true">
            <svg className="icon icon--sm" viewBox="0 0 24 24" focusable="false">
              <path d="M12 3.5 5 6.2v5.1c0 4.3 2.9 8.1 7 9.2 4.1-1.1 7-4.9 7-9.2V6.2z" />
            </svg>
          </span>
          <div className="dialog-header__text">
            <h2 id="migration-disclosure-title">Connected agent privacy</h2>
            <p>Your posture was set for you during the upgrade.</p>
          </div>
        </header>
        <div className="dialog-body">
          <p>
            You already paired a Cloud Bridge token before privacy modes were
            enforced. Your posture has been set to Connected agent to match
            that reality.
          </p>
          <p>{connected?.summary}</p>
          <p>
            You can change this at any time in{" "}
            <strong>Settings → Privacy</strong>.
          </p>
          {ackError && (
            <p role="alert" className="model-error">
              Could not save the acknowledgement. Check that CT is running, then
              try again.
            </p>
          )}
        </div>
        <footer className="dialog-footer">
          <button
            type="button"
            ref={buttonRef}
            className="btn btn--primary"
            onClick={handleAcknowledge}
            disabled={acknowledging}
          >
            I understand
          </button>
        </footer>
      </div>
    </div>
  );
}
