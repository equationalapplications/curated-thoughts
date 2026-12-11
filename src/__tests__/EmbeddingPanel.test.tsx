// #393 W6.2 (AC6.6) — Settings warning for a Strict-blocked external embedder.
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, render, screen } from "@testing-library/react";
import * as tauri from "../lib/tauri";

const listeners = new Map<string, () => void>();

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn((event: string, handler: () => void) => {
    listeners.set(event, handler);
    return Promise.resolve(() => listeners.delete(event));
  }),
}));

import { EmbeddingPanel } from "../components/settings/EmbeddingPanel";

const WARNING =
  "Search is running degraded. Strict privacy mode blocks the external embedding service in your configuration. 7 document chunks and 3 facts have no embedding. To restore semantic search, choose a local embedding model or change the privacy mode. Then run Maintenance → Re-embed — or simply keep using the app: once the block is removed, the reconcile ticks re-queue the affected documents in bounded batches and the sweeps backfill every fact automatically.";

const status = (gated: boolean): tauri.EmbeddingPrivacyStatus => ({
  profile_kind: "external",
  gated,
  fastembed_gated: false,
  unembedded_chunks: 7,
  unembedded_entries: 3,
});

describe("EmbeddingPanel privacy warning", () => {
  beforeEach(() => listeners.clear());
  afterEach(() => vi.restoreAllMocks());

  it("renders the alert when gated", async () => {
    vi.spyOn(tauri, "getEmbeddingPrivacyStatus").mockResolvedValue(status(true));
    render(<EmbeddingPanel />);
    expect(await screen.findByRole("alert")).toHaveTextContent(WARNING);
  });

  it("renders no alert when not gated", async () => {
    const read = vi
      .spyOn(tauri, "getEmbeddingPrivacyStatus")
      .mockResolvedValue(status(false));
    render(<EmbeddingPanel />);
    await act(async () => {});
    expect(read).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("re-reads on privacy-mode-changed", async () => {
    const read = vi
      .spyOn(tauri, "getEmbeddingPrivacyStatus")
      .mockResolvedValueOnce(status(false))
      .mockResolvedValue(status(true));
    render(<EmbeddingPanel />);
    await act(async () => {});
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    await act(async () => listeners.get("privacy-mode-changed")!());

    expect(read).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("alert")).toBeInTheDocument();
  });

  it("warns when Strict blocks the local model download (W8.5 c)", async () => {
    vi.spyOn(tauri, "getEmbeddingPrivacyStatus").mockResolvedValue({
      profile_kind: "local",
      gated: false,
      fastembed_gated: true,
      unembedded_chunks: 7,
      unembedded_entries: 3,
    });
    render(<EmbeddingPanel />);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Search is running degraded. Strict privacy mode blocks the local vector model download, and the model is not in the local cache. 3 facts have no embedding; new facts are still saved. To restore it, change the privacy mode and restart the app so the model can download.",
    );
  });

  it("shows the in-process hint only for a local profile", async () => {
    // Gate-review minor #2: the static "no external service" line must not
    // sit above the Strict warning about the configured external service.
    vi.spyOn(tauri, "getEmbeddingPrivacyStatus").mockResolvedValue(status(false));
    render(<EmbeddingPanel />);
    await act(async () => {});
    expect(
      screen.queryByText("Runs entirely in-process. No external service is required."),
    ).not.toBeInTheDocument();

    vi.spyOn(tauri, "getEmbeddingPrivacyStatus").mockResolvedValue({
      profile_kind: "local",
      gated: false,
      fastembed_gated: false,
      unembedded_chunks: 7,
      unembedded_entries: 3,
    });
    await act(async () => listeners.get("privacy-mode-changed")!());
    expect(
      screen.getByText("Runs entirely in-process. No external service is required."),
    ).toBeInTheDocument();
  });
});
