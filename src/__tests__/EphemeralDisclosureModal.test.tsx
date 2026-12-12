// #447 — the Ephemeral disclosure modal must describe every network path
// that leaving Strict unblocks, and must not make retention promises about
// the remote service that CT cannot enforce (INTENT rule 11.3: what the
// service retains is governed by its own terms; rule 11.5 for sync).
// Render test + verbatim copy pins so neither layer can drift.
import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { EphemeralDisclosureModal } from "../components/privacy/EphemeralDisclosureModal";

vi.mock("../lib/tauri", () => ({
  acknowledgeEphemeralDisclosure: vi.fn(() => new Promise(() => {})),
}));

const OUTLINE =
  "The librarian sends your synthesis prompt plus retrieved document chunks to the configured external API. Chunks are quoted in context. CT keeps no copy on the outside service; what the service itself retains is governed by its own terms.";

describe("EphemeralDisclosureModal honest disclosure (#447)", () => {
  it("the outline makes no remote-retention promise", () => {
    render(
      <EphemeralDisclosureModal onAcknowledged={() => {}} onCancel={() => {}} />,
    );
    expect(screen.getByText(OUTLINE)).toBeInTheDocument();
  });

  it("does not claim the service stores nothing beyond the request", () => {
    render(
      <EphemeralDisclosureModal onAcknowledged={() => {}} onCancel={() => {}} />,
    );
    expect(
      screen.queryByText(/nothing is stored on the remote service/i),
    ).not.toBeInTheDocument();
    expect(screen.queryByText(/beyond the transient request/i)).not.toBeInTheDocument();
  });

  it("discloses that embeddings are not guaranteed local (INTENT 11.3)", () => {
    render(
      <EphemeralDisclosureModal onAcknowledged={() => {}} onCancel={() => {}} />,
    );
    expect(
      screen.getByText(/if you also configure an outside embedding service/i),
    ).toBeInTheDocument();
    expect(screen.queryByText(/embeddings and vault storage remain local/i)).not.toBeInTheDocument();
    expect(screen.queryByText(/only generation requests use the external api/i)).not.toBeInTheDocument();
  });

  it("discloses the sync path that leaving Strict unblocks (INTENT 11.5, verbatim)", () => {
    render(
      <EphemeralDisclosureModal onAcknowledged={() => {}} onCancel={() => {}} />,
    );
    expect(
      screen.getByText(/CT sends every brain change to it \(CT adds no encryption of its own\)/),
    ).toBeInTheDocument();
  });
});

// #455 (owner ruling 2026-12-08) — Esc is wired to the exact same cancel
// handler as the Cancel button: no mode change, no acknowledgement flip.
describe("EphemeralDisclosureModal dismissal (#455)", () => {
  it("Escape cancels without acknowledging", () => {
    const onCancel = vi.fn();
    const onAcknowledged = vi.fn();
    render(<EphemeralDisclosureModal onAcknowledged={onAcknowledged} onCancel={onCancel} />);
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(onAcknowledged).not.toHaveBeenCalled();
  });

  it("Escape is ignored once acknowledgement is in flight (#455: no cancel-after-ack race)", async () => {
    // Acknowledge hangs in flight; Esc during that window must NOT cancel,
    // otherwise the ack persists while the held action is silently dropped.
    const onCancel = vi.fn();
    render(
      <EphemeralDisclosureModal
        onAcknowledged={() => {}}
        onCancel={onCancel}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    fireEvent.keyDown(window, { key: "Escape" });
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("the Cancel button is disabled while the acknowledgement is in flight (#455)", () => {
    // Same race as the Esc variant, via the Cancel button: canceling while
    // the backend persists the ack would drop the held action anyway.
    const onCancel = vi.fn();
    render(
      <EphemeralDisclosureModal
        onAcknowledged={() => {}}
        onCancel={onCancel}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    const cancelBtn = screen.getByRole("button", { name: "Cancel" });
    expect(cancelBtn).toBeDisabled();
    fireEvent.click(cancelBtn);
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("moves focus into the dialog on open (#455 focus trap)", () => {
    render(
      <EphemeralDisclosureModal onAcknowledged={() => {}} onCancel={() => {}} />,
    );
    const dialog = screen.getByRole("dialog");
    expect(dialog).toContainElement(document.activeElement);
  });

  it("stays open and surfaces an error when acknowledgement fails (#455)", async () => {
    const { acknowledgeEphemeralDisclosure } = await import("../lib/tauri");
    vi.mocked(acknowledgeEphemeralDisclosure).mockRejectedValueOnce(
      new Error("ack write failed"),
    );
    const onAcknowledged = vi.fn();
    render(<EphemeralDisclosureModal onAcknowledged={onAcknowledged} onCancel={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    expect(
      await screen.findByText(/could not save the acknowledgement/i),
    ).toBeInTheDocument();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(onAcknowledged).not.toHaveBeenCalled();
  });

  // PR #478 (CodeRabbit, class sweep from the Migration finding): BOTH
  // footer buttons disable while the ack persists, so the dialog hits the
  // same zero-candidate + focus-to-body gap. Same fix shape: dialog
  // fallback holds focus for the pending window, Tab is contained, and the
  // re-enabled Continue button gets focus back on failure.
  it("parks focus on the dialog while the ack is in flight (PR #478)", () => {
    render(<EphemeralDisclosureModal onAcknowledged={() => {}} onCancel={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    expect(screen.getByRole("dialog")).toHaveFocus();
  });

  it("contains Tab against the dialog while the ack is in flight (PR #478)", () => {
    render(<EphemeralDisclosureModal onAcknowledged={() => {}} onCancel={() => {}} />);
    const dialog = screen.getByRole("dialog");
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    const event = new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true });
    dialog.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
  });

  it("returns focus to the re-enabled Continue button when the ack fails (PR #478)", async () => {
    const { acknowledgeEphemeralDisclosure } = await import("../lib/tauri");
    vi.mocked(acknowledgeEphemeralDisclosure).mockRejectedValueOnce(
      new Error("ack write failed"),
    );
    render(<EphemeralDisclosureModal onAcknowledged={() => {}} onCancel={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    await screen.findByText(/could not save the acknowledgement/i);
    const button = screen.getByRole("button", { name: "Continue" });
    expect(button).toBeEnabled();
    await waitFor(() => expect(button).toHaveFocus());
  });
});
