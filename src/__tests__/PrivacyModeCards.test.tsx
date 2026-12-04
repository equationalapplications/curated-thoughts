// #393 W7 (AC7.1, D5) — the Strict-card copy flip. The spec pins the new
// summary VERBATIM and requires the pre-cut sentence to be gone: with W8
// landed every remote path is gated under Strict (R4/R5, residuals closed
// at the owner gate), so the card must not disclaim cloud embeddings
// anymore. Render test + data assertions so neither layer can drift.
import { describe, it, expect } from "vitest";
import { render, screen } from "@testing-library/react";
import { PrivacyModeCards, PRIVACY_MODES } from "../components/privacy/PrivacyModeCards";

const NEW_STRICT_SUMMARY =
  "Nothing leaves this device. Chat, agent generation, and embeddings stay on-device; Cloud Bridge, sync, and direct model downloads are blocked while Strict is on.";

const OLD_SENTENCE =
  "Cloud embeddings are not covered yet: if a cloud embedding endpoint is set, vault text can be sent to it.";

describe("PrivacyModeCards Strict-card flip (W7/AC7.1)", () => {
  it("the Strict summary is exactly the post-cut copy", () => {
    const strict = PRIVACY_MODES.find((m) => m.id === "strict");
    expect(strict?.summary).toBe(NEW_STRICT_SUMMARY);
  });

  it("the old not-covered-yet sentence is absent", () => {
    for (const m of PRIVACY_MODES) {
      expect(m.summary).not.toContain(OLD_SENTENCE);
      expect(m.summary).not.toContain("not covered yet");
      expect(m.summary).not.toContain("vault text can be sent");
    }
  });

  it("renders the Strict card with the new copy", () => {
    render(<PrivacyModeCards mode="strict" onChange={() => {}} />);
    const card = screen.getByRole("radio", { name: /Strict/ }).closest("label");
    expect(card).toHaveTextContent("Nothing leaves this device.");
    expect(card).toHaveTextContent("direct model downloads are blocked");
  });
});
