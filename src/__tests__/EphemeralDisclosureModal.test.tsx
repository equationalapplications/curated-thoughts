// #447 — the Ephemeral disclosure modal must describe every network path
// that leaving Strict unblocks, and must not make retention promises about
// the remote service that CT cannot enforce (INTENT rule 11.3: what the
// service retains is governed by its own terms; rule 11.5 for sync).
// Render test + verbatim copy pins so neither layer can drift.
import { describe, it, expect } from "vitest";
import { render, screen } from "@testing-library/react";
import { EphemeralDisclosureModal } from "../components/privacy/EphemeralDisclosureModal";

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
