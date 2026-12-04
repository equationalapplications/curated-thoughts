import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import * as tauri from "../lib/tauri";

vi.mock("../hooks/useVaultFiles", () => ({ useVaultFiles: () => [] }));
vi.mock("../components/shell/EditorPane", () => ({ EditorPane: () => null }));
vi.mock("../components/shell/RelatedNotes", () => ({ RelatedNotes: () => null }));

import { LibraryMode } from "../components/modes/LibraryMode";

const NOTICE =
  "Search is unavailable. Strict privacy mode blocks non-loopback and external embedding endpoints. To search, switch to a local (on-device) embed profile, point a local Ollama profile at a loopback host, or change the privacy mode in Settings.";

const renderMode = (selectedDoc: string | null = null) =>
  render(
    <LibraryMode
      vaultPath="/vault"
      selectedDoc={selectedDoc}
      onDocSelect={vi.fn()}
      onPickFile={vi.fn()}
    />,
  );

describe("LibraryMode first-run empty state", () => {
  it("does not promise local-only processing, which depends on the privacy mode", () => {
    renderMode();
    expect(screen.getByText("Drop your first document")).toBeInTheDocument();
    expect(screen.getByText(/the files stay where they are/)).toBeInTheDocument();
    expect(screen.queryByText(/leaves your machine/)).not.toBeInTheDocument();
  });
});

// #393 W5.2 (AC5.8)
describe("LibraryMode privacy-blocked search notice", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.spyOn(tauri, "getStructuralNeighbors").mockResolvedValue([]);
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  const search = async () => {
    // A selected doc skips the first-run pane, so the search box renders.
    renderMode("/vault/documents/a.md");
    fireEvent.change(screen.getByPlaceholderText("Search documents..."), {
      target: { value: "hello" },
    });
    await act(async () => vi.advanceTimersByTimeAsync(300));
  };

  it("shows the notice when the search is refused by Strict mode", async () => {
    vi.spyOn(tauri, "searchVault").mockRejectedValue(
      tauri.EMBED_PRIVACY_REFUSAL_MSG,
    );
    await search();
    expect(screen.getByRole("status")).toHaveTextContent(NOTICE);
  });

  it("shows no notice for a genuine zero-result search", async () => {
    vi.spyOn(tauri, "searchVault").mockResolvedValue([]);
    await search();
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();
  });

  it("shows no notice for other errors", async () => {
    vi.spyOn(tauri, "searchVault").mockRejectedValue("connection refused");
    await search();
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();
  });
});
