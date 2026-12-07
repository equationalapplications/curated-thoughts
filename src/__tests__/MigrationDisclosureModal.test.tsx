// #447 — the migration disclosure (INTENT rule 11.4: pre-privacy pairing
// migration into Connected) renders the Connected card summary verbatim, so
// it must carry the same honest copy: the sync sentence present, the old
// "nothing syncs" promise absent.
import { describe, it, expect } from "vitest";
import { render, screen } from "@testing-library/react";
import { MigrationDisclosureModal } from "../components/privacy/MigrationDisclosureModal";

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
