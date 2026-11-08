// Live objects and symbols (F-VEC-11, 12, 13): blends (step counts, interpolation, spines), repeats (radial, grid, mirror), envelope
// warps, and symbol instances. Artboards are 200 × 200 points at scale 1.
import { describe, expect, it } from "vitest";
import type { Bitmap, VectorHandle } from "@viewdocs/core";
import { expandBlend, repeatTransforms } from "../src/vector/live.js";
import { readVectorFile } from "../src/vector/read.js";
import type { VBlendSpec, VNode } from "../src/vector/model.js";
import { applyMatrix } from "../src/pdf/geometry.js";
import { box, circle, fill, group, layer, node, path, poly, red, rgb, solid, text, vectorBytes, vectorDoc, type J } from "./fixtures/vector.js";
import { LIMITS, openBytes } from "./helpers.js";

type Rgb = readonly [number, number, number];

/** Renders a one-layer document's first artboard. */
async function draw(layers: readonly J[], extra: Partial<Parameters<typeof vectorDoc>[0]> = {}): Promise<Bitmap> {
  const h = (await openBytes("a.vectorcraft", vectorBytes(vectorDoc({ layers: [layer(layers)], ...extra })))) as VectorHandle;
  return h.render({ page: 0, scale: 1 });
}
const at = (b: Bitmap, x: number, y: number): Rgb => { const i = (Math.floor(y) * b.width + Math.floor(x)) * 4; return [b.rgba[i]!, b.rgba[i + 1]!, b.rgba[i + 2]!]; };
const near = (a: Rgb, e: Rgb, tol = 3): boolean => a.every((v, i) => Math.abs(v - e[i]!) <= tol);
const WHITE: Rgb = [255, 255, 255], RED: Rgb = [255, 0, 0];
const blue = fill(solid(rgb(0, 0, 255)));

/** The nodes of a document's first layer, read through the engine's own reader. */
function nodesOf(layers: readonly J[]): readonly VNode[] {
  const doc = readVectorFile(vectorBytes(vectorDoc({ layers: [layer(layers)] })), LIMITS);
  const l = doc.layers[0]!.kind;
  return l.t === "layer" ? l.children : [];
}
/** The blend node of a document built from two key boxes and a spec. */
function blendOf(spec: J, a: J = box(0, 90, 20, 110, [red]), b: J = box(160, 90, 180, 110, [blue])): { readonly keys: readonly VNode[]; readonly spec: VBlendSpec } {
  const [n] = nodesOf([node({ type: "blend", children: [a, b], spec })]);
  if (n?.kind.t !== "blend") throw new Error("not a blend");
  return { keys: n.kind.children, spec: n.kind.spec };
}
/** The box centre of a path node. */
function centre(n: VNode): readonly [number, number] {
  if (n.kind.t !== "path") throw new Error("not a path");
  const xs = n.kind.path.subpaths.flatMap((s) => s.anchors.map((a) => a.x)), ys = n.kind.path.subpaths.flatMap((s) => s.anchors.map((a) => a.y));
  return [(Math.min(...xs) + Math.max(...xs)) / 2, (Math.min(...ys) + Math.max(...ys)) / 2];
}

describe("F-VEC-11 live blends", () => {
  it("[F-VEC-11] puts the requested number of steps between the keys, colours and positions evenly interpolated", async () => {
    // Three steps between red and blue boxes: five boxes in all, the middle one halfway in position and colour
    const { keys, spec } = blendOf({ spacing: { steps: 3 }, orientation: "alignToPage" });
    // Checks: colours
    const nodes = expandBlend(keys, spec, () => undefined);
    expect(nodes).toHaveLength(5);
    expect(centre(nodes[2]!)[0]).toBeCloseTo(90, 5);
    const b = await draw([node({ type: "blend", children: [box(0, 90, 20, 110, [red]), box(160, 90, 180, 110, [blue])], spec: { spacing: { steps: 3 } } })]);
    expect(near(at(b, 90, 100), [128, 0, 128], 3)).toBe(true);
    expect(near(at(b, 10, 100), RED)).toBe(true);
    expect(near(at(b, 170, 100), [0, 0, 255])).toBe(true);
  });

  it("[F-VEC-11] counts steps by distance and from the colour difference (smooth colour)", () => {
    // Distance 40 over 160 points of centre spacing is 160 / 40 − 1 = 3 steps; smooth colour between red and blue hits the 254-step cap
    const byDistance = blendOf({ spacing: { distance: 40 } });
    expect(expandBlend(byDistance.keys, byDistance.spec, () => undefined)).toHaveLength(5);
    const smooth = blendOf({ spacing: "smoothColor" });
    expect(expandBlend(smooth.keys, smooth.spec, () => undefined)).toHaveLength(256);
    // Same colours: the steps follow the distance between the boxes instead (160 apart for 20-wide boxes: 160 / 20 − 1 = 7 steps)
    const same = blendOf({ spacing: "smoothColor" }, box(0, 90, 20, 110, [red]), box(160, 90, 180, 110, [red]));
    expect(expandBlend(same.keys, same.spec, () => undefined)).toHaveLength(9);
  });

  it("[F-VEC-11] matches paths with different numbers of anchors by inserting anchors", () => {
    // A triangle blended into a square: every step has four anchors (the shorter path grew by splitting its longest segment)
    const { keys, spec } = blendOf({ spacing: { steps: 2 } }, path(poly([[0, 100], [20, 100], [10, 80]]), [red]), box(160, 90, 180, 110, [blue]));
    const nodes = expandBlend(keys, spec, () => undefined);
    expect(nodes).toHaveLength(4);
    expect(nodes[1]!.kind.t === "path" && nodes[1]!.kind.path.subpaths[0]!.anchors.length).toBe(4);
  });

  it("[F-VEC-11] places steps along a replaced spine and turns them with it when aligned to the path", () => {
    // A spine bent through (100, 20): the single step between two keys sits at the middle of the spine's length
    const bent = poly([[0, 100], [100, 20], [200, 100]], false);
    // Checks: turns them with it when aligned to the path
    const { keys, spec } = blendOf({ spacing: { steps: 1 }, orientation: "alignToPath", spine: bent });
    const nodes = expandBlend(keys, spec, () => undefined);
    expect(nodes).toHaveLength(3);
    const [x, y] = centre(nodes[1]!);
    expect(Math.abs(x - 100)).toBeLessThan(2);
    expect(Math.abs(y - 20)).toBeLessThan(2);
  });

  it("[F-VEC-11] caps the number of steps and keeps non-path keys as keys only", () => {
    // A thousand steps between several keys is cut to the engine's cap (and reported); keys that are groups are not interpolated
    const keys = [0, 1, 2, 3].map((i) => box(i * 40, 90, i * 40 + 20, 110, [red]));
    // Checks: keeps non-path keys as keys only
    const notes: string[] = [];
    const doc = nodesOf([node({ type: "blend", children: keys, spec: { spacing: { steps: 1000 } } })]);
    const n = doc[0]!;
    if (n.kind.t !== "blend") throw new Error("not a blend");
    const out = expandBlend(n.kind.children, n.kind.spec, (w) => notes.push(w));
    expect(out.length).toBeLessThanOrEqual(2000);
    expect(notes).toContain("blend-steps-capped");
    const g = blendOf({ spacing: { steps: 2 } }, group([box(0, 0, 10, 10, [red])]), group([box(50, 0, 60, 10, [red])]));
    const kept = expandBlend(g.keys, g.spec, (w) => notes.push(w));
    expect(kept).toHaveLength(2);
    expect(notes).toContain("blend-key:group");
  });
});

describe("F-VEC-12 repeats and symbols", () => {
  const dot = (x: number, y: number): J => box(x, y, x + 20, y + 20, [red]);

  it("[F-VEC-12] places radial copies around the centre, a quarter turn apart", async () => {
    // Four copies of a square 50 above the centre (100, 100): at the top, the right, the bottom and the left
    const b = await draw([node({ type: "repeat", kind: { type: "radial", instances: 4, radius: 50, center: [100, 100], startAngle: 0, endAngle: 360 }, source: [dot(90, 40)] })]);
    expect([near(at(b, 100, 50), RED), near(at(b, 150, 100), RED), near(at(b, 100, 150), RED), near(at(b, 50, 100), RED)]).toEqual([true, true, true, true]);
    expect(near(at(b, 100, 100), WHITE)).toBe(true);
  });

  it("[F-VEC-12] places grid copies on the source box plus spacing, and mirrored copies across a line", async () => {
    // A 20-point square on a 3 × 2 grid with 10 spacing; the mirror about the vertical line x = 100 reflects the square at 120..140 to 60..80
    const grid = await draw([node({ type: "repeat", kind: { type: "grid", hSpacing: 10, vSpacing: 10, rows: 2, cols: 3 }, source: [dot(10, 10)] })]);
    expect([near(at(grid, 20, 20), RED), near(at(grid, 50, 20), RED), near(at(grid, 80, 20), RED), near(at(grid, 20, 50), RED), near(at(grid, 80, 50), RED)]).toEqual([true, true, true, true, true]);
    expect(near(at(grid, 35, 20), WHITE)).toBe(true);
    expect(near(at(grid, 20, 80), WHITE)).toBe(true);
    const mirror = await draw([node({ type: "repeat", kind: { type: "mirror", angle: 90, center: [100, 100] }, source: [dot(120, 40)] })]);
    expect([near(at(mirror, 130, 50), RED), near(at(mirror, 70, 50), RED), near(at(mirror, 100, 50), WHITE)]).toEqual([true, true, true]);
  });

  it("[F-VEC-12] computes the placements of a radial repeat (rotation about the centre, reversed overlap, partial sweep)", () => {
    // Without a full turn the copies spread over the sweep including both ends; reverse overlap reverses the order
    const box0: readonly [number, number, number, number] = [90, 40, 110, 60];
    const kind = { t: "radial", instances: 3, radius: 50, cx: 100, cy: 100, reverseOverlap: false, start: 0, end: 180 } as const;
    const ms = repeatTransforms(kind, box0);
    expect(ms).toHaveLength(3);
    // The source centre (100, 50) turned by 0, 90 and 180 degrees about (100, 100): top, right, bottom
    const pts = ms.map((m) => applyMatrix(m, 100, 50));
    expect(pts[0]![0]).toBeCloseTo(100, 6); expect(pts[0]![1]).toBeCloseTo(50, 6);
    expect(pts[1]![0]).toBeCloseTo(150, 6); expect(pts[1]![1]).toBeCloseTo(100, 6);
    expect(pts[2]![0]).toBeCloseTo(100, 6); expect(pts[2]![1]).toBeCloseTo(150, 6);
    const reversed = repeatTransforms({ ...kind, reverseOverlap: true }, box0).map((m) => applyMatrix(m, 100, 50));
    expect(reversed[0]![1]).toBeCloseTo(150, 6);
  });

  it("[F-VEC-12] draws symbol instances under their matrix and survives a symbol that contains itself", async () => {
    // A symbol's art (a red square at the origin) moved by the instance matrix; a symbol that instances itself stops at a depth bound
    const art = box(0, 0, 40, 40, [red]);
    // Checks: survives a symbol that contains itself
    const b = await draw([node({ type: "symbolinstance", symbol: "sq", xf: [1, 0, 0, 1, 100, 100] })], { symbols: [{ name: "sq", art }] });
    expect(near(at(b, 120, 120), RED)).toBe(true);
    expect(near(at(b, 20, 20), WHITE)).toBe(true);
    const loop = group([node({ type: "symbolinstance", symbol: "loop", xf: [1, 0, 0, 1, 10, 0] }), box(0, 0, 10, 10, [red])]);
    const h = (await openBytes("a.vectorcraft", vectorBytes(vectorDoc({ layers: [layer([node({ type: "symbolinstance", symbol: "loop", xf: [1, 0, 0, 1, 0, 0] })])], symbols: [{ name: "loop", art: loop }] })))) as VectorHandle;
    const c = await h.render({ page: 0, scale: 1 });
    expect(near(at(c, 5, 5), RED)).toBe(true);
    expect(h.warnings.some((w) => w.code === "feature-not-supported")).toBe(true);
  });
});

describe("F-VEC-13 envelope warps", () => {
  const warp = (style: string, bend: number, extra: J = {}): J => node({ type: "envelope", content: [box(40, 80, 160, 120, [red])], kind: { type: "warp", style, bend, h: 0, v: 0, horizontal: true, ...extra }, fidelity: 50 });

  // Tests of envelope warps: bends the content by a warp style: the flag waves the rectangle's edges
  it("[F-VEC-13] bends the content by a warp style: the flag waves the rectangle's edges", async () => {
    // Flag at full bend moves the right quarter down and the left quarter up by a quarter of the height (10 points)
    const b = await draw([warp("flag", 100)]);
    // Checks: bends the content by a warp style: the flag waves the rectangle's edges
    expect(near(at(b, 130, 127), RED, 10)).toBe(true);
    expect(near(at(b, 70, 73), RED, 10)).toBe(true);
    expect(near(at(b, 70, 127), WHITE, 10)).toBe(true);
    expect(near(at(b, 100, 100), RED, 10)).toBe(true);
    const flat = await draw([warp("flag", 0)]);
    expect(near(at(flat, 130, 127), WHITE)).toBe(true);
  });

  it("[F-VEC-13] draws other warp styles, and leaves envelopes of other kinds undistorted with a warning", async () => {
    // Arc bends the box (its ends swing down, so the picture differs a lot from the flat one); a mesh envelope keeps the content and reports it
    const arc = await draw([warp("arc", 100)]), flat = await draw([warp("arc", 0)]);
    // Checks: leaves envelopes of other kinds undistorted with a warning
    let differing = 0;
    for (let i = 0; i < arc.rgba.length; i += 4) if (arc.rgba[i + 1] !== flat.rgba[i + 1]) differing++;
    expect(differing).toBeGreaterThan(1000);
    expect(near(at(arc, 100, 100), RED, 10)).toBe(true);
    const h = (await openBytes("a.vectorcraft", vectorBytes(vectorDoc({ layers: [layer([node({ type: "envelope", content: [box(40, 80, 160, 120, [red])], kind: { type: "mesh", rows: 2, cols: 2, points: [] }, fidelity: 50 })])] })))) as VectorHandle;
    const b = await h.render({ page: 0, scale: 1 });
    expect(near(at(b, 100, 100), RED)).toBe(true);
    expect(h.warnings.some((w) => w.code === "feature-not-supported")).toBe(true);
  });

  it("[F-VEC-13] bends text in the envelope too: its letters are converted to outlines first", async () => {
    // Four letters across a flag at full bend: the ink spans more rows than the same letters without the bend
    const word = (bend: number): J => node({ type: "envelope", content: [text(30, 120, "HHHH", 60)], kind: { type: "warp", style: "flag", bend, h: 0, v: 0, horizontal: true }, fidelity: 50 });
    const rows = (b: Bitmap): number => { const ys: number[] = []; for (let y = 0; y < b.height; y++) for (let x = 0; x < b.width; x++) if (at(b, x, y)[0] < 128) { ys.push(y); break; } return ys.length; };
    const flat = rows(await draw([word(0)])), bent = rows(await draw([word(100)]));
    expect(flat).toBeGreaterThan(30);
    expect(bent).toBeGreaterThan(flat + 10);
  });

  it("[F-VEC-13] keeps curves smooth by cutting segments into pieces before mapping", async () => {
    // A circle under a warp stays a closed shape: the centre is filled and the far corners stay empty
    const c = node({ type: "envelope", content: [path(circle(100, 100, 40), [red])], kind: { type: "warp", style: "bulge", bend: 50, h: 0, v: 0, horizontal: true }, fidelity: 50 });
    const b = await draw([c]);
    expect(near(at(b, 100, 100), RED)).toBe(true);
    expect(near(at(b, 20, 20), WHITE)).toBe(true);
  });
});
