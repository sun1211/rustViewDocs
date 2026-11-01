import { describe, expect, it } from "vitest";
import { classifyLink } from "../../src/formats/links.js";
import { limitsFor, resolveLimits } from "../../src/formats/limits.js";

describe("classifyLink", () => {
  it.each([
    // Web and mail links are external, fragments internal; every other scheme or shape is blocked
    ["https://a.com/x", "external"], ["http://a.b", "external"], ["mailto:a@b.c", "external"], ["#top", "internal"],
    ["javascript:alert(1)", "blocked"], ["file:///etc/passwd", "blocked"], ["java\tscript:x", "blocked"], ["data:text/html,hi", "blocked"],
    ["relative/path", "blocked"], ["https://", "blocked"], ["ms-word:ofe|u|x", "blocked"],
  ])("[F-CORE-04] %s → %s", (u, t) => expect(classifyLink(u).type).toBe(t));
});

describe("limits", () => {
  it("[F-CORE-03] mobile caps are tighter than desktop", () => {
    // Every hostile-input cap is tighter on mobile
    const d = limitsFor("desktop"), m = limitsFor("mobile");
    expect(m.maxFileBytes).toBeLessThan(d.maxFileBytes);
    expect(m.maxBitmapSide).toBeLessThan(d.maxBitmapSide);
    expect(m.maxCellWindow).toBeLessThan(d.maxCellWindow);
  });
  it("[F-CORE-03] ignores overrides that would disable a check", () => {
    // Zero and NaN overrides are ignored; a valid tightening applies
    const r = resolveLimits(limitsFor("desktop"), { maxPages: 0, maxFileBytes: Number.NaN, maxCellWindow: 10 });
    expect(r.maxPages).toBe(limitsFor("desktop").maxPages);
    expect(r.maxFileBytes).toBe(limitsFor("desktop").maxFileBytes);
    expect(r.maxCellWindow).toBe(10);
  });
});
