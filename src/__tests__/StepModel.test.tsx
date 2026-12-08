import { render, screen, waitFor, fireEvent, within } from "@testing-library/react";
import { vi, describe, it, expect, beforeEach } from "vitest";
import { StepModel } from "../components/setup/StepModel";

const privacyMock = vi.hoisted(() => ({
  mode: "ephemeral" as "strict" | "ephemeral" | "connected",
  ephemeral_disclosure_acknowledged: true,
}));

vi.mock("../lib/tauri", () => ({
  downloadSidecarEngine: vi.fn().mockResolvedValue(undefined),
  downloadModelWeights: vi.fn().mockResolvedValue(undefined),
  updateProvider: vi.fn().mockResolvedValue(undefined),
  // #455 — the shared disclosure gate acknowledges via this command on Continue.
  acknowledgeEphemeralDisclosure: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("../lib/events", async (importOriginal) => ({
  safeUnlisten: (await importOriginal<typeof import("../lib/events")>()).safeUnlisten,
  onGgufDownloadProgress: vi.fn().mockResolvedValue(() => {}),
  onSidecarDownloadProgress: vi.fn().mockResolvedValue(() => {}),
  onProviderReady: vi.fn().mockImplementation((cb: () => void) => {
     cb();
     return Promise.resolve(() => {});
  }),
  onProviderError: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock("../hooks/usePrivacyMode", () => ({
  usePrivacyMode: () => ({
    mode: privacyMock.mode,
    chosen: true,
    needs_migration_disclosure: false,
    ephemeral_disclosure_acknowledged: privacyMock.ephemeral_disclosure_acknowledged,
    loading: false,
    setMode: vi.fn(),
  }),
}));

import {
  downloadSidecarEngine,
  downloadModelWeights,
  updateProvider,
} from "../lib/tauri";

describe("StepModel", () => {
  const onNext = vi.fn();

  beforeEach(() => {
    vi.resetAllMocks();
    privacyMock.mode = "ephemeral";
    privacyMock.ephemeral_disclosure_acknowledged = true;
    (downloadSidecarEngine as ReturnType<typeof vi.fn>).mockResolvedValue(undefined);
    (downloadModelWeights as ReturnType<typeof vi.fn>).mockResolvedValue(undefined);
    (updateProvider as ReturnType<typeof vi.fn>).mockResolvedValue(undefined);
  });

  it("renders two choices on load", () => {
    render(<StepModel onNext={onNext} />);
    expect(screen.getByRole("button", { name: /Auto-Install/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Skip/i })).toBeInTheDocument();
  });

  it("gates an external-provider save in onboarding behind the Ephemeral disclosure (#455 shared gate)", async () => {
    privacyMock.mode = "connected";
    privacyMock.ephemeral_disclosure_acknowledged = false;
    render(<StepModel onNext={onNext} />);
    fireEvent.click(screen.getByText(/Skip/i));
    fireEvent.change(screen.getByPlaceholderText(/http:\/\/localhost/i), {
      target: { value: "http://localhost:8080/v1" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Save & continue/i }));
    expect(
      await screen.findByRole("dialog", { name: /What leaves your machine/i }),
    ).toBeInTheDocument();
    expect(updateProvider).not.toHaveBeenCalled();
    expect(onNext).not.toHaveBeenCalled();
    fireEvent.click(
      within(screen.getByRole("dialog")).getByRole("button", { name: /Continue/i }),
    );
    await waitFor(() =>
      expect(updateProvider).toHaveBeenCalledWith(
        expect.objectContaining({ provider: "external" }),
      ),
    );
    expect(onNext).toHaveBeenCalledTimes(1);
  });

  it("Esc cancels the onboarding disclosure and leaves the wizard on the model step", async () => {
    privacyMock.mode = "ephemeral";
    privacyMock.ephemeral_disclosure_acknowledged = false;
    render(<StepModel onNext={onNext} />);
    fireEvent.click(screen.getByText(/Skip/i));
    fireEvent.change(screen.getByPlaceholderText(/http:\/\/localhost/i), {
      target: { value: "http://localhost:8080/v1" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Save & continue/i }));
    await screen.findByRole("dialog", { name: /What leaves your machine/i });
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(updateProvider).not.toHaveBeenCalled();
    expect(onNext).not.toHaveBeenCalled();
  });

  it("save with blank URL calls updateProvider with unconfigured", async () => {
    render(<StepModel onNext={onNext} />);
    fireEvent.click(screen.getByText(/Skip/i));
    fireEvent.click(screen.getByRole("button", { name: /Save & continue/i }));
    await waitFor(() =>
      expect(updateProvider).toHaveBeenCalledWith(
        expect.objectContaining({ provider: "unconfigured" }),
      ),
    );
    await waitFor(() => expect(onNext).toHaveBeenCalledOnce());
  });

  it("skip with external URL calls updateProvider with external", async () => {
    render(<StepModel onNext={onNext} />);
    fireEvent.click(screen.getByText(/Skip/i));
    const input = screen.getByPlaceholderText(/http:\/\/localhost/i);
    fireEvent.change(input, { target: { value: "http://localhost:11434/v1" } });
    fireEvent.click(screen.getByRole("button", { name: /Save & continue/i }));
    await waitFor(() =>
      expect(updateProvider).toHaveBeenCalledWith(
        expect.objectContaining({
          provider: "external",
          external_url: "http://localhost:11434/v1",
        }),
      ),
    );
  });

  it("disables auto-install when checksums are not configured", async () => {
    render(<StepModel onNext={onNext} />);
    const button = screen.getByRole("button", { name: /Auto-Install/i });
    expect(button).toBeDisabled();
    expect(screen.getByText(/Auto-install is unavailable until/i)).toBeInTheDocument();
    expect(downloadSidecarEngine).not.toHaveBeenCalled();
    expect(downloadModelWeights).not.toHaveBeenCalled();
  });
});
