import { screen, fireEvent, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { PrivacyPanel } from "../components/settings/PrivacyPanel";
import { renderWithTheme } from "./test-utils";

// #447 — the old copy promised "nothing syncs"; with a sync database
// configured, sync runs in Connected (INTENT rule 11.5). Pin the honest
// sentence instead, and pin the old promise's absence.
test("mode 3 label is Connected agent with read-only disclosure", async () => {
  renderWithTheme(<PrivacyPanel />);
  expect(await screen.findByText(/Connected agent/i)).toBeInTheDocument();
  // Both non-Strict radio cards (Ephemeral + Connected) disclose the sync
  // path (INTENT rule 11.5); the Strict card must not. Scoped to the cards
  // so a future second copy of the sentence elsewhere can't skew the count.
  expect(
    screen
      .getAllByText(/CT sends every brain change to it/)
      .filter((el) => el.closest("label.privacy-option")),
  ).toHaveLength(2);
  expect(screen.queryByText(/nothing syncs/i)).not.toBeInTheDocument();
  expect(screen.queryByText(/Full cloud sync/i)).not.toBeInTheDocument();
});

test("Cloud Bridge panel disabled unless connected mode", async () => {
  renderWithTheme(<PrivacyPanel />);
  await screen.findByText(/Connected agent/i);
  expect(
    screen.getByText(/Cloud Bridge is only available in Connected agent privacy mode/i),
  ).toBeInTheDocument();
  expect(screen.getByLabelText(/Clanker pairing token/i)).toBeDisabled();
});

test("downgrade from connected to strict prompts confirm", async () => {
  vi.mocked(invoke).mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "get_privacy_mode") {
      return Promise.resolve({
        mode: "connected",
        chosen: true,
        needs_migration_disclosure: false,
        ephemeral_disclosure_acknowledged: true,
      });
    }
    if (cmd === "set_privacy_mode") {
      return Promise.resolve({
        disconnected_bridge: true,
        state: {
          mode: args?.mode,
          chosen: true,
          needs_migration_disclosure: false,
          ephemeral_disclosure_acknowledged: true,
        },
      });
    }
    if (cmd === "get_cloud_bridge_status") {
      return Promise.resolve({ configured: true, connection_status: "connected" });
    }
    return Promise.resolve(null);
  });

  const confirmSpy = vi.spyOn(window, "confirm").mockReturnValue(true);
  renderWithTheme(<PrivacyPanel />);
  await screen.findByText(/Connected agent/i);
  fireEvent.click(screen.getByLabelText(/Strict \(default\)/i));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("set_privacy_mode", { mode: "strict" }),
  );
  expect(confirmSpy).toHaveBeenCalled();
  confirmSpy.mockRestore();
});

// #455 — INTENT rule 11.3: every interactive switch into Ephemeral shows the
// acknowledgement before the mode is persisted (owner ruling 2026-12-08:
// flag-gated for both Strict → Ephemeral and Connected → Ephemeral; already
// in Ephemeral is a no-op; Cancel/Esc leave the previous mode untouched).
function mockPrivacyMode(mode: string, acknowledged: boolean) {
  vi.mocked(invoke).mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "get_privacy_mode") {
      return Promise.resolve({
        mode,
        chosen: true,
        needs_migration_disclosure: false,
        ephemeral_disclosure_acknowledged: acknowledged,
      });
    }
    if (cmd === "set_privacy_mode") {
      return Promise.resolve({
        disconnected_bridge: false,
        state: {
          mode: (args?.mode as string) ?? "strict",
          chosen: true,
          needs_migration_disclosure: false,
          ephemeral_disclosure_acknowledged: acknowledged,
        },
      });
    }
    if (cmd === "get_cloud_bridge_status") {
      return Promise.resolve({ configured: false, connection_status: "disconnected" });
    }
    return Promise.resolve(null);
  });
}

test("Strict → Ephemeral shows the acknowledgement and persists nothing until Continue", async () => {
  mockPrivacyMode("strict", false);
  renderWithTheme(<PrivacyPanel />);
  await screen.findByText(/Connected agent/i);
  fireEvent.click(screen.getByLabelText(/Ephemeral cloud inference/i));
  expect(
    await screen.findByRole("dialog", { name: /What leaves your machine/i }),
  ).toBeInTheDocument();
  expect(invoke).not.toHaveBeenCalledWith("set_privacy_mode", expect.anything());
  fireEvent.click(
    within(screen.getByRole("dialog")).getByRole("button", { name: "Continue" }),
  );
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith("acknowledge_ephemeral_disclosure");
    expect(invoke).toHaveBeenCalledWith("set_privacy_mode", { mode: "ephemeral" });
  });
});

test("Cancel leaves Strict untouched and persists nothing", async () => {
  mockPrivacyMode("strict", false);
  renderWithTheme(<PrivacyPanel />);
  await screen.findByText(/Connected agent/i);
  fireEvent.click(screen.getByLabelText(/Ephemeral cloud inference/i));
  await screen.findByRole("dialog", { name: /What leaves your machine/i });
  fireEvent.click(
    within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(invoke).not.toHaveBeenCalledWith("set_privacy_mode", expect.anything());
  expect(invoke).not.toHaveBeenCalledWith("acknowledge_ephemeral_disclosure");
});

test("Escape cancels the acknowledgement and keeps Strict", async () => {
  mockPrivacyMode("strict", false);
  renderWithTheme(<PrivacyPanel />);
  await screen.findByText(/Connected agent/i);
  fireEvent.click(screen.getByLabelText(/Ephemeral cloud inference/i));
  await screen.findByRole("dialog", { name: /What leaves your machine/i });
  fireEvent.keyDown(window, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(invoke).not.toHaveBeenCalledWith("set_privacy_mode", expect.anything());
  expect(invoke).not.toHaveBeenCalledWith("acknowledge_ephemeral_disclosure");
});

test("Connected → Ephemeral is gated while unacknowledged, then the existing disconnect confirm runs", async () => {
  mockPrivacyMode("connected", false);
  const confirmSpy = vi.spyOn(window, "confirm").mockReturnValue(true);
  renderWithTheme(<PrivacyPanel />);
  await screen.findByText(/Connected agent/i);
  fireEvent.click(screen.getByLabelText(/Ephemeral cloud inference/i));
  await screen.findByRole("dialog", { name: /What leaves your machine/i });
  expect(invoke).not.toHaveBeenCalledWith("set_privacy_mode", expect.anything());
  fireEvent.click(
    within(screen.getByRole("dialog")).getByRole("button", { name: "Continue" }),
  );
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("set_privacy_mode", { mode: "ephemeral" }),
  );
  expect(confirmSpy).toHaveBeenCalled();
  confirmSpy.mockRestore();
});

test("an acknowledged user switches into Ephemeral without the modal", async () => {
  mockPrivacyMode("strict", true);
  renderWithTheme(<PrivacyPanel />);
  await screen.findByText(/Connected agent/i);
  fireEvent.click(screen.getByLabelText(/Ephemeral cloud inference/i));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith("set_privacy_mode", { mode: "ephemeral" }),
  );
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});
