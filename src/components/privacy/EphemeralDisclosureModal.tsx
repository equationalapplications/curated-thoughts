import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { acknowledgeEphemeralDisclosure } from "../../lib/tauri";
import { useFocusTrap } from "../../a11y/useFocusTrap";
import { SYNC_DISCLOSURE } from "./PrivacyModeCards";

interface Props {
  onAcknowledged: () => void;
  onCancel: () => void;
}

const EPHEMERAL_OUTLINE =
  "The librarian sends your synthesis prompt plus retrieved document chunks to the configured external API. Chunks are quoted in context. CT keeps no copy on the outside service; what the service itself retains is governed by its own terms.";

export function EphemeralDisclosureModal({ onAcknowledged, onCancel }: Props) {
  // #455 (owner ruling 2026-12-08) — Esc is wired to the exact same cancel
  // handler as the Cancel button: no mode change, no acknowledgement flip.
  // Once acknowledgement is in flight the cancel path is disabled: the
  // backend is persisting the ack, so canceling then would drop the held
  // action while the flag still lands (T1.5 rung-1 finding 4).
  const acknowledgingRef = useRef(false);
  const [acknowledging, setAcknowledging] = useState(false);
  const [ackError, setAckError] = useState(false);
  // #455 (T1.5 rung-2 finding 3): trap focus inside the dialog — the radio
  // group behind the modal would otherwise stay focusable and arrow keys
  // could switch the privacy mode while the disclosure is unanswered.
  const dialogRef = useRef<HTMLDivElement | null>(null);
  useFocusTrap(dialogRef, { active: true });
  // PR #478 (CodeRabbit, class sweep from the Migration finding): BOTH
  // footer buttons disable mid-ack, so the dialog hits the same
  // zero-candidate + focus-to-body gap. Park focus on the dialog fallback
  // (tabIndex={-1}) for the pending window; hand focus back to Continue
  // when a retry is possible.
  const continueRef = useRef<HTMLButtonElement | null>(null);
  // useLayoutEffect (T3 cycle-2 minor 4): close the focus-to-<body> window
  // before paint — see MigrationDisclosureModal's note.
  useLayoutEffect(() => {
    if (acknowledging) dialogRef.current?.focus();
  }, [acknowledging]);
  useEffect(() => {
    if (ackError && !acknowledging) continueRef.current?.focus();
  }, [ackError, acknowledging]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !acknowledgingRef.current) onCancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel]);

  const handleAcknowledge = async () => {
    acknowledgingRef.current = true;
    setAcknowledging(true);
    // A retry clears the previous attempt's error — a stale alert above a
    // fresh attempt would claim the new attempt already failed (parity
    // with MigrationDisclosureModal).
    setAckError(false);
    try {
      await acknowledgeEphemeralDisclosure();
      onAcknowledged();
    } catch {
      // Stay open and say so — a silently failing ack would leave the user
      // reading a modal that never saves (T1.5 rung-1 finding 5).
      acknowledgingRef.current = false;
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
        aria-labelledby="ephemeral-disclosure-title"
        tabIndex={-1}
      >
        <header className="dialog-header">
          <span className="dialog-header__icon" aria-hidden="true">
            <svg className="icon icon--sm" viewBox="0 0 24 24" focusable="false">
              <path d="M12 3.5V10M8.2 6.2 12 3.5l3.8 2.7" />
              <path d="M5 12v6.5a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V12" />
            </svg>
          </span>
          <div className="dialog-header__text">
            <h2 id="ephemeral-disclosure-title">What leaves your machine</h2>
            <p>Read this before switching to Ephemeral cloud inference.</p>
          </div>
        </header>
        <div className="dialog-body">
          <p>{EPHEMERAL_OUTLINE}</p>
          <p>
            Vault storage remains local. If you also configure an outside
            embedding service, CT sends it text to index. {SYNC_DISCLOSURE}
          </p>
          {ackError && (
            <p role="alert" className="model-error">
              Could not save the acknowledgement. Check that CT is running, then
              try Continue again.
            </p>
          )}
        </div>
        {/* The confirming action is the only primary button in the dialog.
            Previously "Continue" and "Cancel" were two identical secondary
            buttons, so the acknowledgement read as dismissible. */}
        <footer className="dialog-footer">
          <button
            type="button"
            className="btn"
            onClick={onCancel}
            disabled={acknowledging}
          >
            Cancel
          </button>
          <button
            type="button"
            className="btn btn--primary"
            ref={continueRef}
            onClick={handleAcknowledge}
            disabled={acknowledging}
          >
            Continue
          </button>
        </footer>
      </div>
    </div>
  );
}
