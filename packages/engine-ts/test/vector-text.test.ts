// Vector text (F-VEC-16, 17): point and area text laid out from the font pack and drawn as outlines, alignment, tracking, styles, wrapping,
// what is not drawn (text on a path), and the runs, hit testing, selection, find and copy built from the same layout.
import { describe, expect, it } from "vitest";
import type { Bitmap, VectorHandle } from "@viewdocs/core";
import { artboard, layer, node, poly, rgb, text, vectorBytes, vectorDoc, type J } from "./fixtures/vector.js";
import { openBytes } from "./helpers.js";

/** Opens a document of text nodes. */
async function open(nodes: readonly J[], extra: Partial<Parameters<typeof vectorDoc>[0]> = {}): Promise<VectorHandle> {
  const h = await openBytes("a.vectorcraft", vectorBytes(vectorDoc({ layers: [layer(nodes)], ...extra })));
  if (h.kind !== "vector") throw new Error("not a vector document");
  return h;
}
/** The box of non-white pixels, or undefined when the bitmap is blank. */
function ink(b: Bitmap): { readonly x0: number; readonly x1: number; readonly y0: number; readonly y1: number; readonly n: number } | undefined {
  let x0 = Infinity, x1 = -1, y0 = Infinity, y1 = -1, n = 0;
  // Walk the items in turn
  for (let y = 0; y < b.height; y++) for (let x = 0; x < b.width; x++) {
    const i = (y * b.width + x) * 4;
    if (b.rgba[i]! < 200 || b.rgba[i + 1]! < 200 || b.rgba[i + 2]! < 200) { n++; x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
  }
  return n > 0 ? { x0, x1, y0, y1, n } : undefined;
}
const render = async (h: VectorHandle): Promise<Bitmap> => h.render({ page: 0, scale: 1 });

describe("F-VEC-16 text drawing", () => {
  it("[F-VEC-16] draws point text as glyph outlines on its baseline in the run's colour", async () => {
    // 40-point black text with its baseline at y = 100: ink sits above the baseline (and descenders just below it), starts at x = 20
    const b = await render(await open([text(20, 100, "Hello", 40)]));
    const i = ink(b)!;
    expect(i.n).toBeGreaterThan(300);
    expect(i.x0).toBeGreaterThanOrEqual(18);
    expect(i.x0).toBeLessThanOrEqual(26);
    expect(i.y1).toBeLessThanOrEqual(104);
    expect(i.y0).toBeGreaterThan(55);
    // The run's fill colour is used
    const red = await render(await open([text(20, 100, "Hello", 40, rgb(255, 0, 0))]));
    const k = (red.rgba[(Math.floor((i.y0 + i.y1) / 2) * 200 + i.x0 + 4) * 4]!);
    expect(k).toBeGreaterThan(0);
  });

  // Tests of text drawing: draws point text as glyph outlines on its baseline in the run's colour
  it("[F-VEC-16] aligns text about its origin (left, center, right) and applies tracking, bold and all caps", async () => {
    // Centre: the ink is symmetric about the origin x = 100; right: it ends at it; tracking and bold make the text wider; all caps changes the shapes
    const aligned = async (justify: string): Promise<{ readonly x0: number; readonly x1: number }> => {
      const t = text(100, 100, "Align", 30);
      // Next step: ((t["kind"] as J)["para"] as J) = undefined as nev
      ((t["kind"] as J)["para"] as J) = undefined as never;
      (t["kind"] as J)["para"] = { justify };
      return ink(await render(await open([t])))!;
    };
    // Checks: center
    const c = await aligned("Center"), r = await aligned("Right"), l = await aligned("Left");
    expect(Math.abs((c.x0 + c.x1) / 2 - 100)).toBeLessThan(6);
    expect(Math.abs(r.x1 - 100)).toBeLessThan(6);
    expect(Math.abs(l.x0 - 100)).toBeLessThan(6);
    const width = async (style: J): Promise<number> => { const i = ink(await render(await open([text(10, 100, "Width", 30, rgb(0, 0, 0), {}, style)])))!; return i.x1 - i.x0; };
    expect(await width({ tracking: 300 })).toBeGreaterThan(await width({}) + 20);
    expect(await width({ font_style: "Bold" })).toBeGreaterThan(await width({}));
    expect(await width({ h_scale: 200 })).toBeGreaterThan((await width({})) * 1.6);
    const lower = ink(await render(await open([text(10, 100, "nnnn", 30)])))!, upper = ink(await render(await open([text(10, 100, "nnnn", 30, rgb(0, 0, 0), {}, { all_caps: true })])))!;
    expect(upper.y0).toBeLessThan(lower.y0);
  });

  // Tests of text drawing: aligns text about its origin (left, center, right) and applies tracking, bold and all caps
  it("[F-VEC-16] breaks lines at newlines and wraps area text at the frame's width", async () => {
    // Two paragraphs make two baselines one leading apart; area text in a 100-point frame wraps a long sentence into several lines
    const two = await open([text(20, 60, "one\ntwo", 20)]);
    // Checks: wraps area text at the frame's width
    const runs = two.textRuns(0);
    expect(runs.map((r) => r.text)).toEqual(["one", "two"]);
    expect(runs[1]!.rect.y - runs[0]!.rect.y).toBeCloseTo(24, 0);
    const frame = poly([[20, 20], [120, 20], [120, 180], [20, 180]]);
    const area = node({ type: "text", kind: { kind: "area", frame }, xf: [1, 0, 0, 1, 0, 0], runs: [{ text: "The quick brown fox jumps over the lazy dog", style: { font_family: "Liberation Sans", font_style: "Regular", size: 20, tracking: 0, fill: { type: "solid", color: rgb(0, 0, 0) }, stroke: { type: "none" } } }], para: { justify: "Left" } });
    const h = await open([area]);
    const lines = h.textRuns(0);
    expect(lines.length).toBeGreaterThanOrEqual(3);
    expect(lines.every((r) => r.rect.w <= 101 && r.rect.x >= 19)).toBe(true);
    expect(lines.map((r) => r.text).join(" ").replace(/\s+/g, " ").trim()).toBe("The quick brown fox jumps over the lazy dog");
    expect(ink(await render(h))!.x1).toBeLessThanOrEqual(122);
  });

  it("[F-VEC-16] draws underline and strike-through, and reports text on a path as not drawn", async () => {
    // An underline adds ink below the baseline; text on a path draws nothing and the handle reports it
    const plain = ink(await render(await open([text(20, 100, "Under", 30)])))!, under = ink(await render(await open([text(20, 100, "Under", 30, rgb(0, 0, 0), {}, { underline: true })])))!;
    expect(under.n).toBeGreaterThan(plain.n);
    const onPath = node({ type: "text", kind: { kind: "onpath", path: poly([[0, 0], [100, 100]], false), start: 0 }, xf: [1, 0, 0, 1, 0, 0], runs: [{ text: "Curved", style: { font_family: "Liberation Sans", size: 20, fill: { type: "solid", color: rgb(0, 0, 0) } } }], para: {} });
    const h = await open([onPath]);
    expect(ink(await render(h))).toBeUndefined();
    expect(h.warnings.some((w) => w.code === "feature-not-supported")).toBe(true);
  });
});

describe("F-VEC-17 text runs, find and selection", () => {
  it("[F-VEC-17] reports one run per line with its page rectangle and per-character edges, relative to the artboard", async () => {
    // On the second artboard (offset 400 in the document) the run's x is relative to that artboard
    const h = await open([text(430, 60, "Second board", 20)], { artboards: [artboard(0, 0, 200, 200, "A"), artboard(400, 0, 600, 200, "B")] });
    // Checks: per-character edges
    expect(h.textRuns(0)).toEqual([]);
    const [run] = h.textRuns(1);
    expect(run!.text).toBe("Second board");
    expect(run!.rect.x).toBeCloseTo(30, 3);
    expect(run!.edgesPt).toHaveLength("Second board".length + 1);
    expect(run!.edgesPt[0]).toBeCloseTo(30, 3);
    expect(run!.edgesPt.every((e, i, a) => i === 0 || e >= a[i - 1]!)).toBe(true);
    expect(run!.rect.w).toBeCloseTo(run!.edgesPt.at(-1)! - run!.edgesPt[0]!, 3);
  });

  // Tests of text runs, find and selection: reports one run per line with its page rectangle and per-character edges, relative to the artboard
  it("[F-VEC-17] finds text with the exact rectangle of the match, hit-tests, selects and copies", async () => {
    // "world" in "Hello world": the hit's rectangle starts at the sixth character's edge; a point inside the run hits it; the selection covers the range
    const h = await open([text(20, 100, "Hello world", 24)]);
    // Checks: hit-tests
    const [run] = h.textRuns(0);
    const hits = await h.find("world", {});
    expect(hits).toHaveLength(1);
    expect(hits[0]).toMatchObject({ kind: "paged", index: 0, text: "world" });
    expect(hits[0]!.kind === "paged" && hits[0]!.rect.x).toBeCloseTo(run!.edgesPt[6]!, 3);
    expect(await h.find("WORLD", { matchCase: true })).toHaveLength(0);
    expect(await h.find("absent", {})).toHaveLength(0);
    const hit = h.hitTest(0, { x: run!.rect.x + 3, y: run!.rect.y + 5 });
    expect(hit?.pos).toMatchObject({ page: 0, run: 0 });
    const sel = h.selectionRects({ page: 0, run: 0, offset: 0 }, { page: 0, run: 0, offset: 5 });
    expect(sel).toHaveLength(1);
    expect(sel[0]!.rect.w).toBeCloseTo(run!.edgesPt[5]! - run!.edgesPt[0]!, 3);
    expect(h.text({ from: { page: 0, run: 0, offset: 6 }, to: { page: 0, run: 0, offset: 11 } })).toBe("world");
    expect(h.text()).toBe("Hello world");
  });

  // Tests of text runs, find and selection: finds text with the exact rectangle of the match, hit-tests, selects and copies
  it("[F-VEC-17] leaves out text in hidden layers, turned text, and template layers", async () => {
    // Only visible, upright text in drawn layers can be searched
    const turned = node({ type: "text", kind: { kind: "point" }, xf: [0, 1, -1, 0, 100, 100], runs: [{ text: "turned", style: { font_family: "Liberation Sans", size: 20, fill: { type: "solid", color: rgb(0, 0, 0) } } }], para: {} });
    const h = await openBytes("a.vectorcraft", vectorBytes(vectorDoc({ layers: [layer([text(10, 50, "shown", 20), text(10, 80, "hidden", 20, rgb(0, 0, 0), { visible: false }), turned]), layer([text(10, 120, "template", 20)], {}, { template: true })] }))) as VectorHandle;
    expect(h.textRuns(0).map((r) => r.text)).toEqual(["shown"]);
    expect(h.text()).toBe("shown");
  });
});
