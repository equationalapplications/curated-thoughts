// #393 W8.5 item 3(b) — the wizard shows the typed download refusals inline
// under Strict and stays navigable.
import { describe, it, expect, vi, beforeEach } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { StepFastembed } from "../components/setup/StepFastembed";
import { StepModel } from "../components/setup/StepModel";

const REFUSAL = "privacy-mode-strict: downloads are disabled";
const INSTRUCTION = /switch out of Strict to download local runtime\/model artifacts/i;

const initFastembed = vi.hoisted(() => vi.fn());

vi.mock("../lib/tauri", () => ({
  initFastembed,
  downloadSidecarEngine: vi.fn(),
  downloadModelWeights: vi.fn(),
  updateProvider: vi.fn(),
}));

vi.mock("../lib/events", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/events")>()),
  onEmbedInitDone: vi.fn().mockResolvedValue(() => {}),
  onEmbedInitError: vi.fn().mockResolvedValue(() => {}),
}));

vi.mock("../hooks/usePrivacyMode", () => ({
  usePrivacyMode: () => ({
    mode: "strict",
    chosen: true,
    needs_migration_disclosure: false,
    ephemeral_disclosure_acknowledged: true,
    loading: false,
    setMode: vi.fn(),
  }),
}));

describe("setup wizard under Strict with nothing downloaded", () => {
  const onNext = vi.fn();

  beforeEach(() => {
    onNext.mockReset();
    initFastembed.mockReset();
  });

  it("StepFastembed shows the refusal with the instruction and can continue", async () => {
    initFastembed.mockRejectedValue(REFUSAL);
    render(<StepFastembed onNext={onNext} />);

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(REFUSAL);
    expect(alert).toHaveTextContent(INSTRUCTION);

    fireEvent.click(screen.getByRole("button", { name: /Continue/i }));
    expect(onNext).toHaveBeenCalledOnce();
  });

  it("StepFastembed adds no privacy instruction to other failures", async () => {
    initFastembed.mockRejectedValue("disk full");
    render(<StepFastembed onNext={onNext} />);
    expect(await screen.findByText(/disk full/)).toBeInTheDocument();
    expect(screen.queryByText(INSTRUCTION)).not.toBeInTheDocument();
  });

  it("StepModel shows the download refusal inline and can continue", () => {
    render(<StepModel onNext={onNext} />);

    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent(REFUSAL);
    expect(alert).toHaveTextContent(INSTRUCTION);

    fireEvent.click(screen.getByRole("button", { name: /Continue|Next/i }));
    expect(onNext).toHaveBeenCalledOnce();
  });
});
