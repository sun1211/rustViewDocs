// Hostile FigCraft files (F-FIG-16): archive bombs, node-count and depth caps, cycles and shared children in the node graph, wrong-typed fields, damaged
// archives, a seeded mutation fuzz, page truncation, absurd screen sizes, text links. Opening must end in a typed error or a handle whose screens render;
// nothing may crash, hang or read outside the bytes.
import { describe, expect, it } from "vitest";
import { CorruptDocumentError, LimitError, ViewDocsError, type DesignHandle } from "@viewdocs/core";
import { strToU8, zipSync } from "fflate";
import { box, dropShadow, figBytes, figDoc, frame, gradient, rect, rgba, solid, strokeOf, textNode, type J } from "./fixtures/design.js";
import { LIMITS, engine, openBytes } from "./helpers.js";

/** Opens and renders every screen; returns the handle. */
async function drawAll(bytes: Uint8Array, limits = LIMITS): Promise<DesignHandle> {
  const h = await (await engine()).open({ name: "a.figcraft", bytes, limits });
  // Handle the special case first
  if (h.kind !== "design") throw new Error("not a design document");
  for (let i = 0; i < h.pageCount; i++) await h.render({ page: i, scale: 1 });
  return h;
}

describe("F-FIG-16 hostile input", () => {
  it("[F-FIG-16] refuses an archive whose document.json would unpack past the limits", async () => {
    // 5 MB of zeros packs to a few KB: the part limit stops it (a typed error), whatever the compression ratio
    const bomb = zipSync({ "document.json": new Uint8Array(5_000_000) });
    expect(bomb.length).toBeLessThan(20_000);
    await expect((await engine()).open({ name: "a.figcraft", bytes: bomb, limits: { ...LIMITS, maxPartBytes: 1_000_000 } })).rejects.toBeInstanceOf(ViewDocsError);
    await expect(openBytes("a.figcraft", bomb)).rejects.toBeInstanceOf(ViewDocsError);
  });

  // Tests of hostile input: [F-FIG-16] refuses an archive whose document.json would unpack past the limits
  it("[F-FIG-16] caps the number of nodes", async () => {
    // 200 100 minimal nodes pass the cap of 200 000 only if refused
    const nodes: Record<string, J> = {};
    for (let i = 1; i <= 200_100; i++) nodes[String(i)] = { id: i, type: "rectangle" };
    const doc = { format: "figcraft", version: 1, name: "x", pages: [], nodes };
    await expect(openBytes("a.figcraft", figBytes(doc, { zip: false }))).rejects.toBeInstanceOf(CorruptDocumentError);
  });

  it("[F-FIG-16] survives cycles, shared children, missing ids and a chain deeper than the cap", async () => {
    // A frame that lists itself and its parent as children, one child listed under two parents, ids that do not exist, and 100 nested frames
    const doc = figDoc([{ background: rgba(255, 255, 255), children: [frame(0, 0, 100, 100, { fills: [solid(255, 0, 0)] }), frame(0, 100, 100, 100, {})] }]);
    // Checks: shared children
    const nodes = doc["nodes"] as Record<string, J>;
    const [first, second] = (nodes["1"]!["children"] as number[]);
    nodes[String(first)]!["children"] = [first, 1, second, 9999];
    nodes[String(second)]!["children"] = [first];
    const h = await drawAll(figBytes(doc));
    expect(h.pageCount).toBe(2);
    let deep: ReturnType<typeof rect> = rect(0, 0, 10, 10, solid(255, 0, 0));
    for (let i = 0; i < 100; i++) deep = frame(0, 0, 100, 100, {}, [deep]);
    expect((await drawAll(figBytes(figDoc([{ children: [deep] }])))).pageCount).toBe(1);
  });

  // Tests of hostile input: [F-FIG-16] caps the number of nodes
  it("[F-FIG-16] reads wrong-typed and out-of-range fields as their defaults", async () => {
    // Strings where numbers belong, huge sizes, broken transforms, unknown paint and effect kinds: opens, draws, never throws
    const odd = box("rectangle", 0, 0, 80, 80, {
      width: "wide", height: 1e308, transform: [1, "x", 0, 1], fills: [{ type: "solid", color: "red", opacity: "half" }, { type: "plaid" }, 7, gradient("linear", [], [0, 0], [0, 0], [0, 0])], strokes: "none",
      stroke: { weight: -5, align: "diagonal", sides: [1], dashes: [-1, "a"] }, effects: [{ type: "fireworks" }, dropShadow(rgba(0, 0, 0, 1), 1e9, 1e9, 1e9, { spread: 1e12 })], blend: "bogus", corners: { radii: ["a"] },
    });
    // Checks: out-of-range fields as their defaults
    const h = await drawAll(figBytes(figDoc([{ children: [frame(0, 0, 100, 100, {}, [odd, rect(10, 10, 40, 40, solid(255, 0, 0))])] }])));
    expect(h.pageCount).toBe(1);
    expect(h.warnings.length).toBeGreaterThan(0);
  });

  it("[F-FIG-16] never throws for mutated documents (seeded fuzz): a typed error or a screen that renders", async () => {
    // 120 mutations of a document with every feature: random values replace random members; each outcome is a ViewDocsError or a drawn screen
    const base = figDoc([{ children: [frame(0, 0, 200, 200, { clip: true, fills: [solid(255, 255, 255)], effects: [dropShadow(rgba(0, 0, 0, 0.5), 0, 4, 8)] }, [
      rect(10, 10, 80, 80, gradient("radial", [[0, rgba(255, 0, 0)], [1, rgba(0, 0, 255)]], [0.5, 0.5], [0.5, 1], [1, 0.5]), { strokes: [solid(0, 0, 0)], stroke: strokeOf(3, "outside", { dashes: [4, 2] }), corners: { radii: [8, 8, 8, 8], smoothing: 0 } }),
      box("booleanOp", 100, 10, 80, 80, { op: "subtract", fills: [solid(0, 128, 0)] }, [rect(0, 0, 50, 50, solid(0, 0, 0)), rect(25, 25, 50, 50, solid(0, 0, 0))]),
      box("vector", 10, 100, 80, 80, { fills: [solid(255, 0, 0)], network: { vertices: [{ x: 0, y: 0 }, { x: 80, y: 0 }, { x: 40, y: 80 }], segments: [{ a: 0, b: 1, ta: [0, 0], tb: [0, 0] }, { a: 1, b: 2, ta: [0, 0], tb: [0, 0] }, { a: 2, b: 0, ta: [0, 0], tb: [0, 0] }], regions: [{ loops: [[0, 1, 2]], winding: "nonZero" }] } }),
      textNode(100, 110, 90, 60, "Fuzz text that wraps", 14),
      box("ellipse", 120, 120, 40, 40, { is_mask: true, fills: [solid(0, 0, 0)], start: 0, sweep: 6.28, inner: 0.3 }), rect(100, 100, 100, 100, solid(255, 0, 255)),
    ])] }]);
    // Checks: [F-FIG-16] never throws for mutated documents (seeded fuzz): a typed error or a screen that renders
    let seed = 777;
    const rnd = (n: number): number => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed % n; };
    const values: unknown[] = [undefined, "x", -1, 0, 1e308, [], {}, [1, 2, 3], true, { type: "solid" }, "NaN", 2 ** 53, [0, 0, 0, 0, 0, 0]];
    const places = (v: unknown, out: { o: Record<string, unknown>; k: string }[]): void => {
      // Every member of every object and array, as a place that can be overwritten
      if (typeof v !== "object" || v === undefined) return;
      const o = v as Record<string, unknown>;
      for (const k of Object.keys(o)) { out.push({ o, k }); places(o[k], out); }
    };
    let typed = 0, drawn = 0;
    for (let n = 0; n < 120; n++) {
      const doc = JSON.parse(JSON.stringify(base)) as J;
      const all: { o: Record<string, unknown>; k: string }[] = [];
      places(doc["nodes"], all);
      for (let m = 0; m < 3; m++) { const p = all[rnd(all.length)]!; p.o[p.k] = values[rnd(values.length)]; }
      try {
        const h = await drawAll(strToU8(JSON.stringify(doc)));
        h.textRuns(0); await h.find("a", {}); h.text(); h.outline();
        drawn++;
      } catch (e) {
        // Only typed errors are acceptable
        expect(e).toBeInstanceOf(ViewDocsError);
        typed++;
      }
    }
    expect(typed + drawn).toBe(120);
    expect(drawn).toBeGreaterThan(40);
  }, 60_000);

  it("[F-FIG-16] truncates screens past the page limit, refuses absurd bitmaps, and makes no links from text", async () => {
    // Five screens with a limit of two; a screen 150 000 points wide cannot be drawn at scale 1; text with a link field has no link regions
    const doc = figDoc([{ children: Array.from({ length: 5 }, (_, i) => frame(i * 300, 0, 100, 100, {})) }]);
    // Checks: refuses absurd bitmaps
    const h = await drawAll(figBytes(doc), { ...LIMITS, maxPages: 2 });
    expect(h.pageCount).toBe(2);
    expect(h.warnings).toContainEqual({ code: "pages-truncated", count: 1 });
    const huge = await openBytes("a.figcraft", figBytes(figDoc([{ children: [frame(0, 0, 150_000, 100, {})] }]))) as DesignHandle;
    await expect(huge.render({ page: 0, scale: 1 })).rejects.toBeInstanceOf(LimitError);
    const link = await openBytes("a.figcraft", figBytes(figDoc([{ children: [frame(0, 0, 200, 50, {}, [textNode(0, 0, 200, 50, "click", 20, solid(0, 0, 0), {}, { link: "https://example.org/" })])] }]))) as DesignHandle;
    expect(link.links(0)).toEqual([]);
  });
});
