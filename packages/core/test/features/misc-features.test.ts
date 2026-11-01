import { describe, expect, it } from "vitest";
import { buildOutlineTree, flattenOutline } from "../../src/features/outline/index.js";
import { SearchSession, findInText, normalizeQuery } from "../../src/features/search/index.js";
import { orderPositions, positionAt, selectionRects, selectionText } from "../../src/features/selection/index.js";
import { parseSheetLocation, resolveNavigation } from "../../src/features/links/index.js";
import { autoAdvanceDelayMs, stepProgress } from "../../src/features/slide-show/index.js";
import { deriveCapabilities, isFeatureVisible } from "../../src/features/capabilities/index.js";
import { addRecent } from "../../src/features/recents/index.js";
import { DEFAULT_VIEW_SETTINGS, updateViewSettings, wordViewFrom } from "../../src/features/view-settings/index.js";
import { base64, drawingToSvg } from "../../src/features/draw/index.js";
import { FAKE_CAPABILITIES } from "../../src/testing/fakes.js";
import type { TextRun } from "../../src/domain/models.js";

// Two lines of text; characters are 10 pt wide
const runs: TextRun[] = [
  { rect: { x: 0, y: 0, w: 50, h: 10 }, text: "hello", edgesPt: [0, 10, 20, 30, 40, 50] },
  { rect: { x: 0, y: 12, w: 50, h: 10 }, text: "world", edgesPt: [0, 10, 20, 30, 40, 50] },
];

describe("features", () => {
  it("[F-WORD-20] nests headings, tolerating skipped levels", () => {
    // A level-3 heading under a level-1 heading still nests as its child
    const t = buildOutlineTree([{ title: "A", level: 1, target: { kind: "page", index: 0 } }, { title: "B", level: 3, target: { kind: "page", index: 1 } }, { title: "C", level: 1, target: { kind: "page", index: 2 } }]);
    expect(t.map((i) => i.title)).toEqual(["A", "C"]);
    expect(t[0]!.children[0]!.title).toBe("B");
    expect(flattenOutline(t)).toHaveLength(3);
  });
  it("[F-CORE-08] search: whole words, case, caps and wrap-around navigation", () => {
    // Whole-word skips "concat"; matchCase skips "Cat"; maxResults caps; the session wraps both ways
    expect(normalizeQuery("  a   b ")).toBe("a b");
    expect(findInText("cat concat Cat", "cat", { wholeWord: true })).toEqual([0, 11]);
    expect(findInText("cat concat Cat", "cat", { matchCase: true })).toEqual([0, 7]);
    expect(findInText("aaaa", "a", { maxResults: 2 })).toEqual([0, 1]);
    // From no current hit, previous wraps to the last and next to the first
    const s = new SearchSession("q", [1, 2]);
    expect(s.previous()).toBe(2);
    expect(s.next()).toBe(1);
  });
  it("[F-CORE-07] selection: positions, rectangles across lines, text", () => {
    // Hit test by point, then order a backwards selection before taking rectangles and text
    expect(positionAt(0, runs, { x: 26, y: 15 })).toEqual({ page: 0, run: 1, offset: 3 });
    const { from, to } = orderPositions({ page: 0, run: 1, offset: 2 }, { page: 0, run: 0, offset: 3 });
    expect(from.run).toBe(0);
    expect(selectionRects(from, to, () => runs)).toEqual([{ page: 0, rect: { x: 30, y: 0, w: 20, h: 10 } }, { page: 0, rect: { x: 0, y: 12, w: 20, h: 10 } }]);
    expect(selectionText(from, to, () => runs)).toBe("lo\nwo");
  });
  it("[F-CORE-04] resolves internal link targets", () => {
    // Bookmarks resolve through the lookup; cell refs parse quoted sheet names
    expect(resolveNavigation({ kind: "bookmark", name: "x" }, (n) => (n === "x" ? 4 : undefined))).toEqual({ kind: "page", page: 4 });
    expect(resolveNavigation({ kind: "bookmark", name: "y" }, () => undefined)).toBeUndefined();
    expect(resolveNavigation({ kind: "cell", sheet: "S", ref: "B3" }, () => undefined)).toEqual({ kind: "cell", sheet: "S", row: 2, col: 1 });
    expect(parseSheetLocation("'Bob''s'!$A$1")).toEqual({ sheet: "Bob's", ref: "A1" });
  });
  it("[F-SLIDES-10] auto-advance never cuts animations short", () => {
    // The delay is the longer of the timer and the running animations; progress handles zero length
    expect(autoAdvanceDelayMs({ slide: 0, click: 0, clicks: 0, durationMs: 3000, autoAdvanceMs: 1000 }, true)).toBe(3000);
    expect(autoAdvanceDelayMs({ slide: 0, click: 0, clicks: 0, durationMs: 0, autoAdvanceMs: 1000 }, false)).toBeUndefined();
    expect(stepProgress(500, 1000)).toBe(0.5);
    expect(stepProgress(5, 0)).toBe(1);
  });
  it("[F-CORE-12] engine facts cap platform declarations", () => {
    // Engine "none" wins over a platform "full"; print is hidden without support
    const caps = deriveCapabilities({ "sheet.recalc": "full", "slides.show": "full", "open.password": "full" }, { ...FAKE_CAPABILITIES, sheet: { ...FAKE_CAPABILITIES.sheet, recalc: false } });
    expect(caps["sheet.recalc"]).toBe("none");
    expect(caps["slides.show"]).toBe("full");
    expect(isFeatureVisible(caps, "print")).toBe(false);
  });
  it("[F-CORE-11] recents and view settings", () => {
    // Re-adding the same file replaces its entry; zoom is clamped; paper flows to the Word view
    const l = addRecent([{ name: "a", sourceId: "1", openedAt: 1 }], { name: "a", sourceId: "1", openedAt: 2 });
    expect(l).toHaveLength(1);
    expect(updateViewSettings(DEFAULT_VIEW_SETTINGS, { zoom: 99 }).zoom).toBe(8);
    expect(wordViewFrom({ ...DEFAULT_VIEW_SETTINGS, paper: "dark" }).paper).toBe("dark");
  });
  it("[F-SHEET-07] chart drawings become safe SVG", () => {
    // Hostile text, path data and image MIME types must not leak into the SVG markup
    const svg = drawingToSvg({ width: 10, height: 10, items: [
      { type: "text", x: 0, y: 0, text: "<script>&", font: { family: 'a"b', size: 10, bold: false, italic: false }, color: '"/><script>', width: 5 },
      { type: "path", d: "M0 0 L1 1\" onload=\"x", fill: "#fff" },
      { type: "image", x: 0, y: 0, w: 1, h: 1, mime: "text/html", bytes: new Uint8Array(3) },
    ] });
    expect(svg).not.toContain("<script>");
    expect(svg).not.toContain("onload");
    expect(svg).not.toContain("text/html");
    // Base64 helper used for embedded images
    expect(base64(new TextEncoder().encode("hi!?"))).toBe("aGkhPw==");
  });
});
