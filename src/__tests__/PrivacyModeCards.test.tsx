// #393 W7 (AC7.1, D5) — the Strict-card copy flip. The spec pins the new
// summary VERBATIM and requires the pre-cut sentence to be gone: with W8
// landed every remote path is gated under Strict (R4/R5, residuals closed
// at the owner gate), so the card must not disclaim cloud embeddings
// anymore. Render test + data assertions so neither layer can drift.
// #447 — the Ephemeral and Connected card summaries must honestly describe
// what the enforced code does: external embeddings may leave in Ephemeral
// (privacy/enforce.rs allows_external_embedding, ruling R3), sync runs in
// every non-Strict mode when a sync database is configured (outbox
// network_allowed; INTENT rule 11.5), and CT makes no remote-retention
// promise (INTENT rule 11.3). Verbatim pins so copy cannot drift.
import { describe, it, expect } from "vitest";
import { render, screen } from "@testing-library/react";
import { PrivacyModeCards, PRIVACY_MODES } from "../components/privacy/PrivacyModeCards";

const NEW_STRICT_SUMMARY =
  "Nothing leaves this device. Chat, agent generation, and embeddings stay on-device; Cloud Bridge, sync, and direct model downloads are blocked while Strict is on.";

const OLD_SENTENCE =
  "Cloud embeddings are not covered yet: if a cloud embedding endpoint is set, vault text can be sent to it.";

describe("PrivacyModeCards Strict-card flip (W7/AC7.1)", () => {
  it("the Strict summary is exactly the post-cut copy", () => {
    const strict = PRIVACY_MODES.find((m) => m.id === "strict");
    expect(strict?.summary).toBe(NEW_STRICT_SUMMARY);
  });

  it("the old not-covered-yet sentence is absent", () => {
    for (const m of PRIVACY_MODES) {
      expect(m.summary).not.toContain(OLD_SENTENCE);
      expect(m.summary).not.toContain("not covered yet");
      expect(m.summary).not.toContain("vault text can be sent");
    }
  });

  it("renders the Strict card with the new copy", () => {
    render(<PrivacyModeCards mode="strict" onChange={() => {}} />);
    const card = screen.getByRole("radio", { name: /Strict/ }).closest("label");
    expect(card).toHaveTextContent("Nothing leaves this device.");
    expect(card).toHaveTextContent("direct model downloads are blocked");
  });
});

const SYNC_SENTENCE =
  "If you configure a sync database, CT sends every brain change to it (CT adds no encryption of its own).";

describe("PrivacyModeCards honest copy (#447)", () => {
  it("the Ephemeral summary is exactly the honest copy", () => {
    const ephemeral = PRIVACY_MODES.find((m) => m.id === "ephemeral");
    expect(ephemeral?.summary).toBe(
      "Vault storage stays on this device. Generation may route to an external OpenAI-compatible API, and if you configure an outside embedding service, CT sends it text to index. CT keeps no copy on those services; what each service retains is governed by its own terms. " +
        SYNC_SENTENCE,
    );
  });

  it("the Connected summary is exactly the honest copy", () => {
    const connected = PRIVACY_MODES.find((m) => m.id === "connected");
    expect(connected?.summary).toBe(
      "Everything Ephemeral allows (sending text to an outside AI or embedding service you configure), plus the Clanker Cloud Bridge: your Clanker agent may query the vault on demand over a read-only channel. Individual query results leave the machine when the agent asks, and nothing can be written back over this channel. " +
        SYNC_SENTENCE,
    );
  });

  it("the retention sentence keeps INTENT 11.3's on-the-service qualifier", () => {
    // The Ephemeral card restates the retention sentence; Connected inherits
    // it through "Everything Ephemeral allows" (INTENT 11.4) and is held by
    // its exact-string pin above.
    const ephemeral = PRIVACY_MODES.find((m) => m.id === "ephemeral");
    expect(ephemeral?.summary).toContain("keeps no copy on");
    // The blanket form reads as "CT retains nothing anywhere", which is
    // false: embedding text stays locally as searchable chunks.
    for (const m of PRIVACY_MODES) {
      expect(m.summary).not.toContain("CT keeps no copy of what it sends");
    }
  });

  it("no card claims sync never happens or embeddings stay local in Ephemeral", () => {
    for (const m of PRIVACY_MODES) {
      expect(m.summary).not.toContain("nothing syncs");
      expect(m.summary).not.toContain("never stored remotely");
      expect(m.summary).not.toContain("Local storage and embeddings");
    }
  });

  it("renders the sync disclosure on the Connected card", () => {
    render(<PrivacyModeCards mode="connected" onChange={() => {}} />);
    const card = screen.getByRole("radio", { name: /Connected/ }).closest("label");
    expect(card).toHaveTextContent(
      "CT sends every brain change to it (CT adds no encryption of its own)",
    );
  });
});
