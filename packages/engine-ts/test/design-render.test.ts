// Design rendering (F-FIG-04 … 12, 15): shapes, the scene walk, paints, strokes, opacity, blend and masks, effects, booleans, text, components, paper and tiles.
// Screens are 200 × 200 points at scale 1 over a white canvas, so a node at (x, y) in the screen is the device pixel (x, y).
import { describe, expect, it } from "vitest";
import type { Bitmap, DesignHandle } from "@viewdocs/core";
import { at as pos, box, dropShadow, fig, figBytes, figDoc, frame, gradient, rect, rgba, solid, strokeOf, textNode, type J, type Spec } from "./fixtures/design.js";
import { png } from "./fixtures/vector.js";
import { openBytes } from "./helpers.js";

type Rgb = readonly [number, number, number];

/** Opens a document whose only screen is a 200 × 200 frame holding the children. */
async function open(children: readonly Spec[], screen: J = {}, images: Readonly<Record<string, Uint8Array>> = {}): Promise<DesignHandle> {
  const doc = figDoc([{ background: rgba(255, 255, 255), children: [frame(0, 0, 200, 200, screen, children)] }]);
  // Prepare h
  const h = await openBytes("a.figcraft", figBytes(doc, { images }));
  if (h.kind !== "design") throw new Error(`expected a design document, got ${h.kind}`);
  return h;
}
/** Renders the first screen at scale 1. */
async function draw(children: readonly Spec[], screen: J = {}): Promise<Bitmap> {
  return (await open(children, screen)).render({ page: 0, scale: 1 });
}
const px = (b: Bitmap, x: number, y: number): Rgb => { const i = (Math.floor(y) * b.width + Math.floor(x)) * 4; return [b.rgba[i]!, b.rgba[i + 1]!, b.rgba[i + 2]!]; };
const near = (a: Rgb, e: Rgb, tol = 3): boolean => a.every((v, i) => Math.abs(v - e[i]!) <= tol);
const WHITE: Rgb = [255, 255, 255], RED: Rgb = [255, 0, 0], GREEN: Rgb = [0, 255, 0], BLUE: Rgb = [0, 0, 255], BLACK: Rgb = [0, 0, 0];
const red = solid(255, 0, 0), blue = solid(0, 0, 255), black = solid(0, 0, 0);

describe("F-FIG-04 shapes", () => {
  it("[F-FIG-04] draws rectangles with per-corner radii", async () => {
    // Only the top-left corner is rounded: its corner pixel shows the canvas, the other three corners are filled
    const b = await draw([rect(20, 20, 160, 160, red, { corners: { radii: [60, 0, 0, 0], smoothing: 0 } })]);
    expect(near(px(b, 21, 21), WHITE)).toBe(true);
    expect(px(b, 178, 21)).toEqual(RED);
    expect(px(b, 21, 178)).toEqual(RED);
    expect(px(b, 100, 100)).toEqual(RED);
  });

  // Tests of shapes: [F-FIG-04] draws rectangles with per-corner radii
  it("[F-FIG-04] draws ellipses, arcs and donuts", async () => {
    // A full ellipse is filled at the centre and empty at the box corner; a quarter arc covers only the bottom-right quadrant; a donut has a hole
    const full = await draw([box("ellipse", 20, 20, 160, 160, { fills: [red], start: 0, sweep: Math.PI * 2, inner: 0 })]);
    // Checks: arcs
    expect(px(full, 100, 100)).toEqual(RED);
    expect(near(px(full, 24, 24), WHITE)).toBe(true);
    const arc = await draw([box("ellipse", 20, 20, 160, 160, { fills: [red], start: 0, sweep: Math.PI / 2, inner: 0 })]);
    expect(px(arc, 140, 140)).toEqual(RED);
    expect(near(px(arc, 60, 60), WHITE)).toBe(true);
    const donut = await draw([box("ellipse", 20, 20, 160, 160, { fills: [red], start: 0, sweep: Math.PI * 2, inner: 0.5 })]);
    expect(near(px(donut, 100, 100), WHITE)).toBe(true);
    expect(px(donut, 100, 30)).toEqual(RED);
  });

  it("[F-FIG-04] draws stars, polygons and lines", async () => {
    // A five-point star: filled at the centre, empty between its upper points; a triangle's first point is at the top; a line is drawn by its stroke
    const star = await draw([box("star", 20, 20, 160, 160, { fills: [red], count: 5, inner_ratio: 0.38 })]);
    // Checks: polygons
    expect(px(star, 100, 105)).toEqual(RED);
    expect(near(px(star, 25, 60), WHITE)).toBe(true);
    const tri = await draw([box("polygon", 20, 20, 160, 160, { fills: [red], count: 3 })]);
    expect(px(tri, 100, 60)).toEqual(RED);
    expect(near(px(tri, 30, 40), WHITE)).toBe(true);
    const line = await draw([box("line", 20, 100, 160, 0, { strokes: [black], stroke: strokeOf(10, "center") })]);
    expect(near(px(line, 100, 100), BLACK)).toBe(true);
    expect(near(px(line, 100, 120), WHITE)).toBe(true);
  });

  it("[F-FIG-04] draws vector networks: filled regions from loops, curves from tangents, and open strokes", async () => {
    // A triangle region; a curved segment bulging by its tangents; an open two-segment polyline drawn only as a stroke
    const tri = { vertices: [{ x: 20, y: 20 }, { x: 180, y: 20 }, { x: 100, y: 160 }], segments: [{ a: 0, b: 1, ta: [0, 0], tb: [0, 0] }, { a: 1, b: 2, ta: [0, 0], tb: [0, 0] }, { a: 2, b: 0, ta: [0, 0], tb: [0, 0] }], regions: [{ loops: [[0, 1, 2]], winding: "nonZero" }] };
    const b = await draw([box("vector", 0, 0, 200, 200, { fills: [red], network: tri })]);
    expect(px(b, 100, 60)).toEqual(RED);
    expect(near(px(b, 30, 120), WHITE)).toBe(true);
    // A half disc: a straight edge and a curve through tangents that swing the arc downward by 80 points
    const half = { vertices: [{ x: 20, y: 100 }, { x: 180, y: 100 }], segments: [{ a: 0, b: 1, ta: [0, 0], tb: [0, 0] }, { a: 0, b: 1, ta: [0, 107], tb: [0, 107] }], regions: [{ loops: [[0, 1]], winding: "nonZero" }] };
    const c = await draw([box("vector", 0, 0, 200, 200, { fills: [red], network: half })]);
    expect(px(c, 100, 140)).toEqual(RED);
    expect(near(px(c, 100, 60), WHITE)).toBe(true);
    const open = { vertices: [{ x: 20, y: 100 }, { x: 100, y: 100 }, { x: 100, y: 180 }], segments: [{ a: 0, b: 1, ta: [0, 0], tb: [0, 0] }, { a: 1, b: 2, ta: [0, 0], tb: [0, 0] }], regions: [] };
    const d = await draw([box("vector", 0, 0, 200, 200, { strokes: [black], stroke: strokeOf(10, "center"), network: open })]);
    expect(near(px(d, 60, 100), BLACK)).toBe(true);
    expect(near(px(d, 100, 140), BLACK)).toBe(true);
    expect(near(px(d, 60, 140), WHITE)).toBe(true);
  });
});

describe("F-FIG-05 the scene walk", () => {
  it("[F-FIG-05] places nested nodes through their transforms: translation, rotation and flipping", async () => {
    // A frame at (50, 50) holds a rectangle at (10, 10); a quarter-turn rectangle and a mirrored one land where the matrices say
    const nested = await draw([frame(50, 50, 100, 100, {}, [rect(10, 10, 30, 30, red)])]);
    // Checks: rotation
    expect(px(nested, 65, 65)).toEqual(RED);
    expect(near(px(nested, 30, 30), WHITE)).toBe(true);
    const turned = await draw([box("rectangle", 0, 0, 50, 20, { transform: [0, 1, -1, 0, 100, 100], fills: [red] })]);
    expect(px(turned, 90, 125)).toEqual(RED);
    expect(near(px(turned, 125, 90), WHITE)).toBe(true);
    const mirrored = await draw([box("rectangle", 0, 0, 40, 20, { transform: [-1, 0, 0, 1, 150, 20], fills: [red] })]);
    expect(px(mirrored, 130, 30)).toEqual(RED);
    expect(near(px(mirrored, 160, 30), WHITE)).toBe(true);
  });

  // Tests of the scene walk: [F-FIG-05] places nested nodes through their transforms: translation, rotation and flipping
  it("[F-FIG-05] clips the children of a frame that clips, and skips hidden and transparent nodes", async () => {
    // The child spills out of a 100-point frame: cut with clip, whole without; hidden and zero-opacity nodes draw nothing
    const wide = rect(0, 0, 200, 40, red);
    // Checks: skips hidden
    const clipped = await draw([frame(0, 0, 100, 100, { clip: true }, [wide])]);
    expect(px(clipped, 50, 20)).toEqual(RED);
    expect(near(px(clipped, 150, 20), WHITE)).toBe(true);
    const free = await draw([frame(0, 0, 100, 100, { clip: false }, [wide])]);
    expect(px(free, 150, 20)).toEqual(RED);
    const skipped = await draw([rect(0, 0, 100, 100, red, { visible: false }), rect(100, 0, 100, 100, red, { opacity: 0 })]);
    expect(near(px(skipped, 50, 50), WHITE)).toBe(true);
    expect(near(px(skipped, 150, 50), WHITE)).toBe(true);
  });

  it("[F-FIG-12] draws components, component sets and instances as stored (their children are materialised)", async () => {
    // An instance carries its own children in the file: they draw under it; a hidden variant in a set is skipped
    const instance = fig("instance", { transform: pos(20, 20), width: 80, height: 80, component: 99, fills: [solid(240, 240, 240)] }, [rect(10, 10, 30, 30, red)]);
    // Checks: component sets
    const set = fig("componentSet", { transform: pos(100, 100), width: 90, height: 90 }, [fig("component", { transform: pos(0, 0), width: 40, height: 40, fills: [blue] }), fig("component", { transform: pos(50, 0), width: 40, height: 40, fills: [red], visible: false })]);
    const b = await draw([instance, set]);
    expect(near(px(b, 25, 25), [240, 240, 240])).toBe(true);
    expect(px(b, 40, 40)).toEqual(RED);
    expect(px(b, 120, 120)).toEqual(BLUE);
    expect(near(px(b, 170, 120), WHITE)).toBe(true);
  });
});

describe("F-FIG-06 paints", () => {
  const ab = [[0, rgba(255, 0, 0)], [1, rgba(0, 0, 255)]] as const;

  // Tests of paints: [F-FIG-06] draws linear gradients through the handle frame and honours paint opacity and visibility
  it("[F-FIG-06] draws linear gradients through the handle frame and honours paint opacity and visibility", async () => {
    // From the top to the bottom of the box: red at the top, purple half-way, blue at the bottom; a hidden paint draws nothing; opacity 0.5 over white is pink
    const g = gradient("linear", ab, [0.5, 0], [0.5, 1], [0, 0]);
    // Checks: honours paint opacity
    const b = await draw([rect(0, 0, 200, 200, g)]);
    expect(near(px(b, 100, 3), [250, 0, 5], 8)).toBe(true);
    expect(near(px(b, 100, 100), [128, 0, 128], 6)).toBe(true);
    expect(near(px(b, 100, 197), [5, 0, 250], 8)).toBe(true);
    const half = await draw([rect(0, 0, 200, 200, solid(255, 0, 0, 1, { opacity: 0.5 })), rect(0, 0, 50, 50, solid(0, 255, 0, 1, { visible: false }))]);
    expect(near(px(half, 100, 100), [255, 128, 128])).toBe(true);
    expect(near(px(half, 20, 20), [255, 128, 128])).toBe(true);
  });

  // Tests of paints: [F-FIG-06] draws radial, angular and diamond gradients
  it("[F-FIG-06] draws radial, angular and diamond gradients", async () => {
    // Radial: first stop at the centre, last at the box edge; angular: the first stop to the right of the centre, the middle stop to the left; diamond: along the axes
    const radial = await draw([rect(0, 0, 200, 200, gradient("radial", ab, [0.5, 0.5], [0.5, 1], [1, 0.5]))]);
    // Checks: angular
    expect(near(px(radial, 100, 100), RED, 6)).toBe(true);
    expect(near(px(radial, 100, 197), BLUE, 12)).toBe(true);
    const stops = [[0, rgba(255, 0, 0)], [0.5, rgba(0, 0, 255)], [1, rgba(255, 0, 0)]] as const;
    const angular = await draw([rect(0, 0, 200, 200, gradient("angular", stops, [0.5, 0.5], [1, 0.5], [0.5, 1]))]);
    expect(near(px(angular, 190, 100), RED, 20)).toBe(true);
    expect(near(px(angular, 10, 100), BLUE, 20)).toBe(true);
    const diamond = await draw([rect(0, 0, 200, 200, gradient("diamond", ab, [0.5, 0.5], [1, 0.5], [0.5, 1]))]);
    expect(near(px(diamond, 100, 100), RED, 6)).toBe(true);
    expect(near(px(diamond, 190, 100), BLUE, 30)).toBe(true);
    expect(near(px(diamond, 190, 190), BLUE, 6)).toBe(true);
  });

  it("[F-FIG-06] places an image paint from the archive in the node's box", async () => {
    // A 2 × 2 picture filling a 100 × 100 rectangle: its four pixels show in the four quadrants; a missing image draws nothing and is reported
    const quad = png(2, 2, (x, y) => (y === 0 ? (x === 0 ? [255, 0, 0, 255] : [0, 255, 0, 255]) : x === 0 ? [0, 0, 255, 255] : [255, 255, 255, 255]));
    // Checks: [F-FIG-06] places an image paint from the archive in the node's box
    const imageFill = (hash: string): J => ({ type: "image", image: hash, scale_mode: "fill", opacity: 1, visible: true, blend: "normal" });
    const h = await open([rect(50, 50, 100, 100, imageFill("abc")), rect(0, 0, 40, 40, imageFill("gone"))], {}, { abc: quad });
    const b = await h.render({ page: 0, scale: 1 });
    const dominant = (p: Rgb, c: number): boolean => p[c]! > 200 && p.every((v, i) => i === c || v < 80);
    expect(dominant(px(b, 75, 75), 0)).toBe(true);
    expect(dominant(px(b, 125, 75), 1)).toBe(true);
    expect(dominant(px(b, 75, 125), 2)).toBe(true);
    expect(near(px(b, 20, 20), WHITE)).toBe(true);
    expect(h.warnings.some((w) => w.code === "image-skipped")).toBe(true);
  });
});

describe("F-FIG-07 strokes", () => {
  it("[F-FIG-07] aligns strokes inside, centred or outside the outline", async () => {
    // A 20-wide stroke on the square 50..150: centred it straddles the edge, inside it stays within, outside it stays without
    const align = async (a: string): Promise<Bitmap> => draw([box("rectangle", 50, 50, 100, 100, { strokes: [black], stroke: strokeOf(20, a) })]);
    const centre = await align("center"), inside = await align("inside"), outside = await align("outside");
    const ink = (b: Bitmap, x: number): boolean => near(px(b, x, 100), BLACK, 20);
    expect([ink(centre, 45), ink(centre, 55)]).toEqual([true, true]);
    expect([ink(inside, 45), ink(inside, 55)]).toEqual([false, true]);
    expect([ink(outside, 45), ink(outside, 55)]).toEqual([true, false]);
  });

  // Tests of strokes: [F-FIG-07] aligns strokes inside, centred or outside the outline
  it("[F-FIG-07] draws per-side weights, dashes and round caps", async () => {
    // Only the top side has a weight: ink along the top edge and none on the left; a dashed line alternates; a round cap reaches past the end of a line
    const sides = await draw([box("rectangle", 50, 50, 100, 100, { strokes: [black], stroke: strokeOf(2, "inside", { sides: [10, 0, 0, 0] }) })]);
    // Checks: dashes
    expect(near(px(sides, 100, 55), BLACK)).toBe(true);
    expect(near(px(sides, 55, 100), WHITE)).toBe(true);
    const dashed = await draw([box("line", 20, 100, 160, 0, { strokes: [black], stroke: strokeOf(10, "center", { dashes: [20, 20] }) })]);
    expect(near(px(dashed, 30, 100), BLACK, 20)).toBe(true);
    expect(near(px(dashed, 50, 100), WHITE, 20)).toBe(true);
    expect(near(px(dashed, 70, 100), BLACK, 20)).toBe(true);
    const cap = async (c: string): Promise<boolean> => near(px(await draw([box("line", 60, 100, 80, 0, { strokes: [black], stroke: strokeOf(20, "center", { cap_start: c, cap_end: c }) })]), 55, 100), WHITE, 20);
    expect(await cap("none")).toBe(true);
    expect(await cap("round")).toBe(false);
  });
});

describe("F-FIG-08 opacity, blend and masks", () => {
  it("[F-FIG-08] composites a node's opacity as a whole layer, and blends with the separable modes", async () => {
    // A half-transparent frame over a white canvas: its two overlapping children show as one layer; multiply of cyan over yellow is green
    const layer = frame(0, 0, 200, 200, { opacity: 0.5 }, [rect(20, 20, 100, 100, red), rect(80, 80, 100, 100, blue)]);
    const b = await draw([layer]);
    expect(near(px(b, 40, 40), [255, 128, 128])).toBe(true);
    expect(near(px(b, 100, 100), [128, 128, 255])).toBe(true);
    const m = await draw([rect(0, 0, 200, 200, solid(255, 255, 0)), rect(50, 50, 100, 100, solid(0, 255, 255), { blend: "multiply" })]);
    expect(near(px(m, 100, 100), GREEN)).toBe(true);
  });

  // Tests of opacity, blend and masks: [F-FIG-08] composites a node's opacity as a whole layer, and blends with the separable modes
  it("[F-FIG-08] masks the layers above a mask node by its shape", async () => {
    // A circle mask: the square above it shows only inside the circle; layers below the mask are not masked
    const mask = box("ellipse", 50, 50, 100, 100, { is_mask: true, fills: [black], start: 0, sweep: Math.PI * 2, inner: 0 });
    const b = await draw([rect(0, 0, 200, 40, blue), mask, rect(0, 0, 200, 200, red)]);
    expect(px(b, 100, 100)).toEqual(RED);
    expect(near(px(b, 20, 120), WHITE)).toBe(true);
    expect(px(b, 20, 20)).toEqual(BLUE);
  });
});

describe("F-FIG-09 effects", () => {
  const square = (effects: readonly J[], fill: J = red): Spec => rect(60, 60, 80, 80, fill, { effects });

  // Tests of effects: [F-FIG-09] casts a drop shadow under a node, offset, spread and knocked out behind it
  it("[F-FIG-09] casts a drop shadow under a node, offset, spread and knocked out behind it", async () => {
    // A sharp shadow moved 30 right shows where only it reaches; a spread of 10 widens it; a translucent fill shows the shadow behind it only with show_behind
    const black100 = rgba(0, 0, 0, 1);
    // Checks: offset
    const b = await draw([square([dropShadow(black100, 30, 0, 0)])]);
    expect(near(px(b, 160, 100), BLACK, 6)).toBe(true);
    expect(near(px(b, 180, 100), WHITE, 6)).toBe(true);
    const wide = await draw([square([dropShadow(black100, 30, 0, 0, { spread: 10 })])]);
    expect(near(px(wide, 175, 100), BLACK, 6)).toBe(true);
    const glass = solid(255, 0, 0, 0.3);
    const knocked = await draw([square([dropShadow(black100, 0, 0, 0, { spread: 10 })], glass)]);
    const behind = await draw([square([dropShadow(black100, 0, 0, 0, { spread: 10, show_behind: true })], glass)]);
    expect(px(knocked, 100, 100)[1]).toBeGreaterThan(160);
    expect(px(behind, 100, 100)[1]).toBeLessThan(px(knocked, 100, 100)[1] - 20);
  });

  // Tests of effects: [F-FIG-09] draws inner shadows inside the edge and blurs the layer
  it("[F-FIG-09] draws inner shadows inside the edge and blurs the layer", async () => {
    // An inner shadow moved down darkens the top edge inside the node; a layer blur softens the edge of a dark square
    const inner = await draw([square([{ type: "innerShadow", color: rgba(0, 0, 0, 1), offset: [0, 12], radius: 6, spread: 0, blend: "normal", show_behind: false, visible: true }], solid(255, 255, 255))]);
    // Checks: blurs the layer
    expect(px(inner, 100, 62)[0]).toBeLessThan(120);
    expect(px(inner, 100, 130)[0]).toBeGreaterThan(240);
    const blurred = await draw([square([{ type: "layerBlur", radius: 20, blur_type: "uniform", visible: true }], black)]);
    const edge = px(blurred, 60, 100)[0];
    expect(edge).toBeGreaterThan(90);
    expect(edge).toBeLessThan(170);
    expect(px(blurred, 100, 100)[0]).toBeLessThan(60);
  });

  it("[F-FIG-09] blurs the backdrop under a node's shape (background blur) and reports the glass shader as approximated", async () => {
    // Red left, blue right, split at x = 100: under a translucent frame with a background blur the split is smooth; outside the frame it stays sharp
    const back = [rect(0, 0, 100, 200, red), rect(100, 0, 100, 200, blue)];
    // Checks: reports the glass shader as approximated
    const veil = rect(50, 50, 100, 100, solid(255, 255, 255, 0.1), { effects: [{ type: "backgroundBlur", radius: 40, blur_type: "uniform", visible: true }] });
    const b = await draw([...back, veil]);
    const inside = px(b, 98, 100);
    expect(inside[0]).toBeLessThan(235);
    expect(inside[2]).toBeGreaterThan(40);
    expect(near(px(b, 20, 100), RED)).toBe(true);
    expect(near(px(b, 98, 20), RED)).toBe(true);
    const h = await open([...back, rect(50, 50, 100, 100, solid(255, 255, 255, 0.1), { effects: [{ type: "glass", light_angle: -45, light_intensity: 0.7, refraction: 0.6, depth: 24, dispersion: 0.3, frost: 18, splay: 0.2, visible: true }, { type: "noise", visible: true }] })]);
    await h.render({ page: 0, scale: 1 });
    expect(h.warnings).toContainEqual({ code: "effect-not-drawn", count: 2 });
  });
});

describe("F-FIG-10 boolean operations", () => {
  const two = (op: string): Spec => box("booleanOp", 0, 0, 200, 200, { op, fills: [red] }, [rect(20, 20, 100, 100, solid(0, 0, 0)), rect(80, 80, 100, 100, solid(0, 0, 0))]);

  // Tests of boolean operations: [F-FIG-10] combines the operands' shapes: union, subtract, intersect and exclude
  it("[F-FIG-10] combines the operands' shapes: union, subtract, intersect and exclude", async () => {
    // Squares A (20..120) and B (80..180) overlap in 80..120: only-A (40,40), overlap (100,100), only-B (160,160)
    const probe = async (op: string): Promise<[boolean, boolean, boolean]> => {
      const b = await draw([two(op)]);
      const inked = (p: Rgb): boolean => near(p, RED, 12);
      return [inked(px(b, 40, 40)), inked(px(b, 100, 100)), inked(px(b, 160, 160))];
    };
    // Checks: subtract
    expect(await probe("union")).toEqual([true, true, true]);
    expect(await probe("subtract")).toEqual([true, false, false]);
    expect(await probe("intersect")).toEqual([false, true, false]);
    expect(await probe("exclude")).toEqual([true, false, true]);
  });
});

describe("F-FIG-11 text", () => {
  /** The box of dark pixels, or undefined when the bitmap has none. */
  const ink = (b: Bitmap): { readonly x0: number; readonly x1: number; readonly y0: number; readonly y1: number; readonly n: number } | undefined => {
    let x0 = 1e9, x1 = -1, y0 = 1e9, y1 = -1, n = 0;
    for (let y = 0; y < b.height; y++) for (let x = 0; x < b.width; x++) if (px(b, x, y)[0] < 128) { n++; x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
    return n > 0 ? { x0, x1, y0, y1, n } : undefined;
  };

  // Tests of text: [F-FIG-11] draws text from the stored box: glyph ink at the box's top left, in the fill colour
  it("[F-FIG-11] draws text from the stored box: glyph ink at the box's top left, in the fill colour", async () => {
    // A 24-point label at (20, 30): ink starts near the box's left edge and below its top; a red fill makes red glyphs
    const b = await draw([textNode(20, 30, 160, 30, "Hello", 24)]);
    // Checks: in the fill colour
    const i = ink(b)!;
    expect(i.n).toBeGreaterThan(150);
    expect(i.x0).toBeGreaterThanOrEqual(18);
    expect(i.x0).toBeLessThanOrEqual(28);
    expect(i.y0).toBeGreaterThan(30);
    expect(i.y1).toBeLessThan(62);
    const c = await draw([textNode(20, 30, 160, 30, "Hello", 24, solid(255, 0, 0))]);
    expect(c.rgba[(Math.floor((i.y0 + i.y1) / 2) * 200 + i.x0 + 4) * 4]!).toBeGreaterThan(0);
  });

  // Tests of text: [F-FIG-11] wraps inside the box width, aligns, spaces letters, and applies case and decoration
  it("[F-FIG-11] wraps inside the box width, aligns, spaces letters, and applies case and decoration", async () => {
    // A 100-wide box wraps a long sentence into several lines inside it; centre alignment centres a line; letter spacing, upper case and underline change the ink
    const h = await open([textNode(20, 20, 100, 160, "The quick brown fox jumps over the lazy dog", 18)]);
    // Checks: aligns
    const lines = h.textRuns(0);
    expect(lines.length).toBeGreaterThanOrEqual(3);
    expect(lines.every((r) => r.rect.w <= 101 && r.rect.x >= 19)).toBe(true);
    const centred = ink(await draw([textNode(0, 50, 200, 30, "Mid", 24, solid(0, 0, 0), { align_h: "center" })]))!;
    expect(Math.abs((centred.x0 + centred.x1) / 2 - 100)).toBeLessThan(6);
    const width = async (style: J, extra: J = {}): Promise<number> => { const i = ink(await draw([textNode(10, 50, 190, 30, "Width", 24, solid(0, 0, 0), extra, style)]))!; return i.x1 - i.x0; };
    expect(await width({ letter_spacing: { unit: "percent", value: 30 } })).toBeGreaterThan((await width({})) + 15);
    const lower = ink(await draw([textNode(10, 50, 190, 30, "nnnn", 24)]))!, upper = ink(await draw([textNode(10, 50, 190, 30, "nnnn", 24, solid(0, 0, 0), {}, { case: "upper" })]))!;
    expect(upper.y0).toBeLessThan(lower.y0);
    const under = ink(await draw([textNode(10, 50, 190, 30, "Under", 24, solid(0, 0, 0), {}, { decoration: "underline" })]))!;
    expect(under.n).toBeGreaterThan((ink(await draw([textNode(10, 50, 190, 30, "Under", 24)]))!).n);
  });

  it("[F-FIG-13] reports text lines as runs with exact character edges, finds, hit-tests, selects and copies", async () => {
    // "world" in "Hello world": the hit's rectangle starts at the sixth character's edge; a point in the run hits it; a rotated text has no runs
    const h = await open([textNode(20, 40, 160, 30, "Hello world", 24), box("text", 100, 100, 80, 20, { transform: [0, 1, -1, 0, 150, 100], characters: "turned", fills: [black], style: { font_family: "Inter", font_style: "Regular", font_size: 14, line_height: { unit: "percent", value: 120 }, letter_spacing: { unit: "percent", value: 0 }, decoration: "none", case: "original" } })]);
    // Checks: finds
    const runs = h.textRuns(0);
    expect(runs.map((r) => r.text)).toEqual(["Hello world"]);
    const run = runs[0]!;
    expect(run.edgesPt).toHaveLength("Hello world".length + 1);
    expect(run.rect.x).toBeCloseTo(20, 3);
    const hits = await h.find("world", {});
    expect(hits).toHaveLength(1);
    expect(hits[0]!.kind === "paged" && hits[0]!.rect.x).toBeCloseTo(run.edgesPt[6]!, 3);
    expect(await h.find("WORLD", { matchCase: true })).toHaveLength(0);
    expect(h.hitTest(0, { x: run.rect.x + 3, y: run.rect.y + 5 })?.pos).toMatchObject({ page: 0, run: 0 });
    const sel = h.selectionRects({ page: 0, run: 0, offset: 0 }, { page: 0, run: 0, offset: 5 });
    expect(sel[0]!.rect.w).toBeCloseTo(run.edgesPt[5]! - run.edgesPt[0]!, 3);
    expect(h.text({ from: { page: 0, run: 0, offset: 6 }, to: { page: 0, run: 0, offset: 11 } })).toBe("world");
    expect(h.text()).toBe("Hello world");
  });
});

describe("F-FIG-15 view", () => {
  it("[F-FIG-15] draws on the paper theme, scales, and renders tiles equal to the same area of the whole page", async () => {
    // Dark paper remaps the white canvas colour (a document colour) to black; at scale 2 the bitmap doubles; a tile is the crop of the full render
    const h = await open([rect(40, 40, 80, 80, red), textNode(20, 150, 160, 30, "Tile", 24)], { fills: [solid(255, 255, 255)] });
    // Checks: scales
    h.setView({ paper: "dark" });
    expect(near(px(await h.render({ page: 0, scale: 1 }), 190, 10), [0, 0, 0])).toBe(true);
    h.setView({ paper: "light" });
    const full = await h.render({ page: 0, scale: 2 });
    expect([full.width, full.height]).toEqual([400, 400]);
    const tile = await h.renderArea({ page: 0, scale: 2, area: { x: 50, y: 50, w: 60, h: 40 } });
    expect([tile.width, tile.height]).toEqual([120, 80]);
    let same = true;
    for (let y = 0; y < 80 && same; y += 7) for (let x = 0; x < 120 && same; x += 7) same = near(px(tile, x, y), px(full, x + 100, y + 100), 1);
    expect(same).toBe(true);
  });
});
