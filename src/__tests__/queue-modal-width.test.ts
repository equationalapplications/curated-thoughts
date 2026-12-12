// #296 — the queue modal must be wide enough for long facts. jsdom
// computes no layout, so this test pins the rule text in src/index.css
// (spec 2026-12-11-tidyups-296-297-367-486 §5.2, WI-A).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const ROOT = join(__dirname, "..", "..");
const indexCss = readFileSync(join(ROOT, "src", "index.css"), "utf8");

function queueModalRule(): string {
  const match = indexCss.match(/^\.queue-modal \{([^}]*)\}/m);
  if (!match) throw new Error(".queue-modal rule not found in src/index.css");
  return match[1];
}

describe(".queue-modal width (#296)", () => {
  it("is 48rem wide and bounded by 92vw", () => {
    const body = queueModalRule();
    expect(body).toContain("max-width: 48rem");
    expect(body).toContain("width: min(48rem, 92vw)");
  });

  it("keeps the 80vh height cap and the vertical scroll", () => {
    const body = queueModalRule();
    expect(body).toContain("max-height: 80vh");
    expect(body).toContain("overflow-y: auto");
  });

  it("wraps long paths and URLs inside the box", () => {
    expect(queueModalRule()).toContain("overflow-wrap: anywhere");
  });
});
