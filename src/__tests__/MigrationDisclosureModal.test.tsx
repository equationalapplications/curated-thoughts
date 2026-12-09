// #447 — the migration disclosure (INTENT rule 11.4: pre-privacy pairing
// migration into Connected) renders the Connected card summary verbatim, so
// it must carry the same honest copy: the sync sentence present, the old
// "nothing syncs" promise absent.
import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import { MigrationDisclosureModal } from "../components/privacy/MigrationDisclosureModal";

vi.mock("../lib/tauri", () => ({
  acknowledgeMigrationDisclosure: vi.fn(() => new Promise(() => {})),
}));

describe("MigrationDisclosureModal honest copy (#447)", () => {
  it("carries the INTENT 11.5 sync disclosure via the Connected summary", () => {
    render(<MigrationDisclosureModal onAcknowledged={() => {}} />);
    expect(
      screen.getByText(/CT sends every brain change to it \(CT adds no encryption of its own\)/),
    ).toBeInTheDocument();
  });

  it("no longer promises that nothing syncs", () => {
    render(<MigrationDisclosureModal onAcknowledged={() => {}} />);
    expect(screen.queryByText(/nothing syncs/i)).not.toBeInTheDocument();
  });

  it("names the embedding path for migrated users who never see the Ephemeral card", () => {
    render(<MigrationDisclosureModal onAcknowledged={() => {}} />);
    expect(
      screen.getByText(/sending text to an outside AI or embedding service/i),
    ).toBeInTheDocument();
  });
});

describe("MigrationDisclosureModal a11y + in-flight (#464)", () => {
  // Same hazard fixed for EphemeralDisclosureModal via #461: without the
  // trap, focus can stay on elements behind the backdrop and Tab cycles
  // out of the dialog while the disclosure is unanswered.
  it("moves focus into the dialog on open (#464 focus trap)", () => {
    render(<MigrationDisclosureModal onAcknowledged={() => {}} />);
    const dialog = screen.getByRole("dialog");
    expect(dialog).toContainElement(document.activeElement);
  });

  it("disables the acknowledge button while the ack is in flight (#464)", () => {
    const onAcknowledged = vi.fn();
    render(<MigrationDisclosureModal onAcknowledged={onAcknowledged} />);
    const button = screen.getByRole("button", { name: "I understand" });
    expect(button).toBeEnabled();
    fireEvent.click(button);
    // The default lib/tauri mock never resolves, so the modal stays
    // mid-ack: the button must be disabled for the whole in-flight window.
    expect(button).toBeDisabled();
    expect(onAcknowledged).not.toHaveBeenCalled();
  });

  it("stays open and surfaces an error when acknowledgement fails (#464)", async () => {
    const { acknowledgeMigrationDisclosure } = await import("../lib/tauri");
    vi.mocked(acknowledgeMigrationDisclosure).mockRejectedValueOnce(
      new Error("ack write failed"),
    );
    const onAcknowledged = vi.fn();
    render(<MigrationDisclosureModal onAcknowledged={onAcknowledged} />);
    fireEvent.click(screen.getByRole("button", { name: "I understand" }));
    expect(
      await screen.findByText(/could not save the acknowledgement/i),
    ).toBeInTheDocument();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(onAcknowledged).not.toHaveBeenCalled();
  });

  // Unlike the Ephemeral modal — where Esc cancels a VOLUNTARY mode switch
  // (#455 owner ruling) — the migration disclosure is MANDATORY: the posture
  // was set during the upgrade and must be acknowledged before the UI
  // proceeds. useFocusTrap is mounted with { active: true } and NO
  // onEscape callback (the trap dismisses on Esc only when one is passed),
  // and the component wires no Esc keydown handler of its own, so Esc
  // cannot leave the acknowledgement unanswered.
  it("does not dismiss on Escape — the acknowledgement is mandatory (#464)", () => {
    // vi.fn (not an inline no-op): if someone later wires the trap's
    // onEscape to onAcknowledged, the dialog would stay mounted but the
    // callback would fire — this pin must catch that.
    const onAcknowledged = vi.fn();
    render(<MigrationDisclosureModal onAcknowledged={onAcknowledged} />);
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(onAcknowledged).not.toHaveBeenCalled();
    expect(
      screen.queryByRole("button", { name: "I understand" }),
    ).toBeEnabled();
  });

  // PR #478 (CodeRabbit): disabling the only button while the ack persists
  // leaves the dialog with zero tab candidates and drops focus to <body> —
  // outside the trap's container, so its capture listener never sees the
  // next Tab and focus escapes the still-open mandatory modal. The dialog
  // itself is the focusable fallback (tabIndex={-1}) and focus parks there
  // for the pending window.
  it("parks focus on the dialog while the ack is in flight (PR #478)", () => {
    render(<MigrationDisclosureModal onAcknowledged={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "I understand" }));
    expect(screen.getByRole("dialog")).toBe(document.activeElement);
    expect(screen.getByRole("dialog")).toHaveFocus();
  });

  it("contains Tab against the dialog while the ack is in flight (PR #478)", () => {
    render(<MigrationDisclosureModal onAcknowledged={() => {}} />);
    const dialog = screen.getByRole("dialog");
    fireEvent.click(screen.getByRole("button", { name: "I understand" }));
    const event = new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true });
    dialog.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
  });

  it("returns focus to the re-enabled button when the ack fails (PR #478)", async () => {
    const { acknowledgeMigrationDisclosure } = await import("../lib/tauri");
    vi.mocked(acknowledgeMigrationDisclosure).mockRejectedValueOnce(
      new Error("ack write failed"),
    );
    render(<MigrationDisclosureModal onAcknowledged={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "I understand" }));
    await screen.findByText(/could not save the acknowledgement/i);
    const button = screen.getByRole("button", { name: "I understand" });
    expect(button).toBeEnabled();
    expect(button).toHaveFocus();
  });
});
