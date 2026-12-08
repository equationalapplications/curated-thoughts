// #455 — INTENT rule 11.3 gates the onboarding privacy step too (owner
// ruling 2026-12-08): choosing Ephemeral during first-run setup shows the
// same disclosure modal before the mode is saved, and cancel/Esc must
// neither save Ephemeral nor advance the wizard.
import { screen, fireEvent, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { StepPrivacy } from "../components/setup/StepPrivacy";
import { renderWithTheme } from "./test-utils";

function mockPrivacy(mode: string, acknowledged: boolean) {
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
    return Promise.resolve(null);
  });
}

test("choosing Ephemeral in onboarding shows the disclosure before saving", async () => {
  mockPrivacy("strict", false);
  const onNext = vi.fn();
  renderWithTheme(<StepPrivacy onNext={onNext} />);
  await screen.findByText(/Choose your privacy posture/i);
  fireEvent.click(screen.getByLabelText(/Ephemeral cloud inference/i));
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  expect(
    await screen.findByRole("dialog", { name: /What leaves your machine/i }),
  ).toBeInTheDocument();
  expect(onNext).not.toHaveBeenCalled();
  expect(invoke).not.toHaveBeenCalledWith("set_privacy_mode", expect.anything());
});

test("Esc cancels the disclosure and the wizard stays on the privacy step", async () => {
  mockPrivacy("strict", false);
  const onNext = vi.fn();
  renderWithTheme(<StepPrivacy onNext={onNext} />);
  await screen.findByText(/Choose your privacy posture/i);
  fireEvent.click(screen.getByLabelText(/Ephemeral cloud inference/i));
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  await screen.findByRole("dialog", { name: /What leaves your machine/i });
  fireEvent.keyDown(window, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(onNext).not.toHaveBeenCalled();
  expect(invoke).not.toHaveBeenCalledWith("set_privacy_mode", expect.anything());
  // The step is still completable after cancelling: Continue re-gates, and
  // acknowledging this time saves Ephemeral and advances the wizard.
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  await screen.findByRole("dialog", { name: /What leaves your machine/i });
  fireEvent.click(
    within(screen.getByRole("dialog")).getByRole("button", { name: "Continue" }),
  );
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith("acknowledge_ephemeral_disclosure");
    expect(invoke).toHaveBeenCalledWith("set_privacy_mode", { mode: "ephemeral" });
    expect(onNext).toHaveBeenCalledTimes(1);
  });
});

test("a held action that rejects is logged, never surfaced as an unhandled rejection", async () => {
  mockPrivacy("strict", false);
  const errorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
  // set_privacy_mode rejects after acknowledgement (ack succeeds).
  vi.mocked(invoke).mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    if (cmd === "get_privacy_mode") {
      return Promise.resolve({
        mode: "strict",
        chosen: true,
        needs_migration_disclosure: false,
        ephemeral_disclosure_acknowledged: false,
      });
    }
    if (cmd === "acknowledge_ephemeral_disclosure") return Promise.resolve();
    if (cmd === "set_privacy_mode") {
      return Promise.reject(new Error("mode write failed"));
    }
    return Promise.resolve(null);
  });
  const onNext = vi.fn();
  renderWithTheme(<StepPrivacy onNext={onNext} />);
  await screen.findByText(/Choose your privacy posture/i);
  fireEvent.click(screen.getByLabelText(/Ephemeral cloud inference/i));
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  await screen.findByRole("dialog", { name: /What leaves your machine/i });
  fireEvent.click(
    within(screen.getByRole("dialog")).getByRole("button", { name: "Continue" }),
  );
  await waitFor(() => expect(errorSpy).toHaveBeenCalled());
  expect(onNext).not.toHaveBeenCalled();
  expect(String(errorSpy.mock.calls[0]?.[0])).toContain("#455");
  errorSpy.mockRestore();
});

test("Strict selection advances the wizard without a modal", async () => {
  mockPrivacy("strict", false);
  const onNext = vi.fn();
  renderWithTheme(<StepPrivacy onNext={onNext} />);
  await screen.findByText(/Choose your privacy posture/i);
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  await waitFor(() => expect(onNext).toHaveBeenCalledTimes(1));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});
