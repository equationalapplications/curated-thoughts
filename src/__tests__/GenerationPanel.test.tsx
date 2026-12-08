import { render, screen, waitFor, fireEvent, act, within } from "@testing-library/react";
import { vi, describe, it, expect, beforeEach } from "vitest";

const privacyMock = vi.hoisted(() => ({
  mode: "ephemeral" as "strict" | "ephemeral" | "connected",
  ephemeral_disclosure_acknowledged: true,
}));

import { GenerationPanel } from "../components/settings/GenerationPanel";

// Mock the tauri module
vi.mock("../lib/tauri", () => ({
  getProviderConfig: vi.fn().mockResolvedValue({
    generation: {
      provider: "sidecar",
      model_path: "models/llama-3.2-3b.gguf",
      external_url: null,
      api_key: null,
      model_name: null,
    },
  }),
  updateProvider: vi.fn().mockResolvedValue(undefined),
  // #455 — the shared disclosure gate acknowledges via this command on Continue.
  acknowledgeEphemeralDisclosure: vi.fn().mockResolvedValue(undefined),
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

// Mock the events module
vi.mock("../lib/events", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/events")>();
  // The event functions return Promise<UnlistenFn>
  // UnlistenFn is a function that when called, unsubscribes
  const unlistenFn = vi.fn();
  return {
    ...actual,
    onProviderLoading: vi.fn(() => Promise.resolve(unlistenFn)),
    onProviderReady: vi.fn(() => Promise.resolve(unlistenFn)),
    onProviderError: vi.fn(() => Promise.resolve(unlistenFn)),
  };
});

import { getProviderConfig, updateProvider } from "../lib/tauri";
import * as events from "../lib/events";

describe("GenerationPanel", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    privacyMock.mode = "ephemeral";
    privacyMock.ephemeral_disclosure_acknowledged = true;
    (getProviderConfig as ReturnType<typeof vi.fn>).mockResolvedValue({
      generation: {
        provider: "sidecar",
        model_path: "models/llama-3.2-3b.gguf",
        external_url: null,
        api_key: null,
        model_name: null,
      },
    });
    (updateProvider as ReturnType<typeof vi.fn>).mockResolvedValue(undefined);
  });

  it("switches from sidecar to external and calls updateProvider with correct payload", async () => {
    render(<GenerationPanel />);
    
    // Wait for config to load
    await waitFor(() => expect(getProviderConfig).toHaveBeenCalled());
    
    // Fill in external URL
    const urlInput = screen.getByPlaceholderText(/http:\/\/localhost/i);
    fireEvent.change(urlInput, { target: { value: "http://localhost:8080/v1" } });
    
    // Fill in API key (optional)
    const keyInput = screen.getByPlaceholderText(/sk-/i);
    fireEvent.change(keyInput, { target: { value: "test-key" } });
    
    // Click save
    const saveButton = screen.getByRole("button", { name: /Save/i });
    fireEvent.click(saveButton);
    
    await waitFor(() =>
      expect(updateProvider).toHaveBeenCalledWith(
        expect.objectContaining({
          provider: "external",
          external_url: "http://localhost:8080/v1",
          api_key: "test-key",
        })
      )
    );
  });

  it("keeps gating an external-provider save behind the Ephemeral disclosure while unacknowledged (#455 shared gate)", async () => {
    privacyMock.mode = "ephemeral";
    privacyMock.ephemeral_disclosure_acknowledged = false;
    render(<GenerationPanel />);
    await waitFor(() => expect(getProviderConfig).toHaveBeenCalled());
    fireEvent.change(screen.getByPlaceholderText(/http:\/\/localhost/i), {
      target: { value: "http://localhost:8080/v1" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Save/i }));
    expect(
      await screen.findByRole("dialog", { name: /What leaves your machine/i }),
    ).toBeInTheDocument();
    expect(updateProvider).not.toHaveBeenCalled();
    fireEvent.click(
      within(screen.getByRole("dialog")).getByRole("button", { name: /Continue/i }),
    );
    await waitFor(() =>
      expect(updateProvider).toHaveBeenCalledWith(
        expect.objectContaining({ provider: "external" }),
      ),
    );
  });

  it("Escape cancels the disclosure and leaves the saved provider untouched", async () => {
    privacyMock.mode = "ephemeral";
    privacyMock.ephemeral_disclosure_acknowledged = false;
    render(<GenerationPanel />);
    await waitFor(() => expect(getProviderConfig).toHaveBeenCalled());
    fireEvent.change(screen.getByPlaceholderText(/http:\/\/localhost/i), {
      target: { value: "http://localhost:8080/v1" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Save/i }));
    await screen.findByRole("dialog", { name: /What leaves your machine/i });
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(updateProvider).not.toHaveBeenCalled();
  });

  it("maps ProviderNotReady to spinner, not error toast", async () => {
    // Mock provider-not-ready error
    (updateProvider as ReturnType<typeof vi.fn>).mockRejectedValue(
      new Error("provider-not-ready")
    );
    
    render(<GenerationPanel />);
    
    await waitFor(() => expect(getProviderConfig).toHaveBeenCalled());
    
    // Try to save with external URL
    const urlInput = screen.getByPlaceholderText(/http:\/\/localhost/i);
    fireEvent.change(urlInput, { target: { value: "http://localhost:8080/v1" } });
    
    const saveButton = screen.getByRole("button", { name: /Save/i });
    fireEvent.click(saveButton);
    
    // Should NOT show error toast/message for provider-not-ready
    await waitFor(() => {
      expect(screen.queryByText(/Failed to save/i)).not.toBeInTheDocument();
    });
  });

  it("shows red toast on settings save failure", async () => {
    (updateProvider as ReturnType<typeof vi.fn>).mockRejectedValue(
      new Error("disk write failed")
    );
    
    render(<GenerationPanel />);
    
    await waitFor(() => expect(getProviderConfig).toHaveBeenCalled());
    
    const urlInput = screen.getByPlaceholderText(/http:\/\/localhost/i);
    fireEvent.change(urlInput, { target: { value: "http://localhost:8080/v1" } });
    
    const saveButton = screen.getByRole("button", { name: /Save/i });
    fireEvent.click(saveButton);
    
    await waitFor(() => {
      expect(screen.getByText(/Failed to save settings to disk/i)).toBeInTheDocument();
    });
  });

  it("shows 'Waking up the Librarian' spinner during provider-loading", async () => {
    // Mock loading state by having onProviderLoading trigger immediately
    let loadingCallback: (() => void) | null = null;
    (events.onProviderLoading as ReturnType<typeof vi.fn>).mockImplementation((cb: () => void) => {
      loadingCallback = cb;
      return Promise.resolve(vi.fn());
    });
    
    render(<GenerationPanel />);
    
    // Simulate provider-loading event
    if (loadingCallback) {
      act(() => {
        loadingCallback!();
      });
    }
    
    expect(screen.getByText(/Waking up the Librarian/i)).toBeInTheDocument();
  });

  it("disables external URL fields in strict mode", async () => {
    privacyMock.mode = "strict";
    render(<GenerationPanel />);
    await waitFor(() => expect(getProviderConfig).toHaveBeenCalled());
    expect(screen.getByLabelText(/External base URL/i)).toBeDisabled();
    expect(screen.getByRole("button", { name: /Save/i })).toBeDisabled();
  });

  it("unlistens surviving subscriptions when one listen() rejects", async () => {
    // Regression (#236): the old Promise.all shape rejected as soon as one
    // subscription failed, so the survivors' unlisten fns were never
    // awaited or cleaned up — a held-promise leak. Each subscription must
    // be guarded individually: the rejection logs once, and the survivors
    // still unlisten on unmount.
    const unlistenReady = vi.fn();
    const unlistenError = vi.fn();
    let resolveReady!: (fn: () => void) => void;
    let resolveError!: (fn: () => void) => void;
    (events.onProviderLoading as ReturnType<typeof vi.fn>).mockImplementation(
      () => Promise.reject(new Error("listen boom")),
    );
    (events.onProviderReady as ReturnType<typeof vi.fn>).mockImplementation(
      () => new Promise((r) => (resolveReady = r)),
    );
    (events.onProviderError as ReturnType<typeof vi.fn>).mockImplementation(
      () => new Promise((r) => (resolveError = r)),
    );

    const { unmount } = render(<GenerationPanel />);
    await waitFor(() =>
      expect(events.onProviderLoading).toHaveBeenCalledOnce(),
    );
    unmount();

    // Resolving after unmount must still drive each survivor's unlisten.
    resolveReady(unlistenReady);
    resolveError(unlistenError);

    await waitFor(() => {
      expect(unlistenReady).toHaveBeenCalledOnce();
      expect(unlistenError).toHaveBeenCalledOnce();
    });
  });
});
