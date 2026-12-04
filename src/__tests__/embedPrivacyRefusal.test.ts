import { describe, expect, it } from "vitest";
import { EMBED_PRIVACY_REFUSAL_MSG } from "../lib/tauri";

describe("embedding privacy refusal (#393 AC3.4)", () => {
  // The Rust half is `embed_refusal_display_is_the_pinned_literal` in
  // src-tauri/src/embedder/mod.rs; both pin the same literal.
  it("matches the Rust constant", () => {
    expect(EMBED_PRIVACY_REFUSAL_MSG).toBe(
      "privacy-mode-strict: external embedding is disabled",
    );
  });
});
