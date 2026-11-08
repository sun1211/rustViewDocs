// Vector rendering (F-VEC-03 … 10, 14, 15, 19): artboards, geometry, colour, the appearance stack, gradients, layers and clips,
// transparency, effects, images, patterns, paper themes and tiles. Artboards are 200 × 200 points at scale 1, so the document point
// (x, y) is the device pixel (x, y) (y grows downward in VectorCraft documents too).
import { describe, expect, it } from "vitest";
import type { Bitmap, VectorHandle } from "@viewdocs/core";
import { artboard, b64, box, circle, clipGroup, effect, fill, gradient, group, layer, node, none, path, png, poly, rect, red, rgb, solid, stroke, text, vectorBytes, vectorDoc, type J } from "./fixtures/vector.js";
import { openBytes } from "./helpers.js";

type Rgb = readonly [number, number, number];

/** Opens a document built from layers (and options) and returns the handle. */
async function open(layers: readonly J[], extra: Partial<Parameters<typeof vectorDoc>[0]> = {}): Promise<VectorHandle> {
  const h = await openBytes("a.vectorcraft", vectorBytes(vectorDoc({ layers: [layer(layers)], ...extra })));
  if (h.kind !== "vector") throw new Error(`expected a vector document, got ${h.kind}`);
  return h;
}
/** Renders the first artboard at scale 1. */
async function draw(layers: readonly J[], extra: Partial<Parameters<typeof vectorDoc>[0]> = {}): Promise<Bitmap> {
  return (await open(layers, extra)).render({ page: 0, scale: 1 });
}
/** RGB of the device pixel at (x, y). */
const at = (b: Bitmap, x: number, y: number): Rgb => { const i = (Math.floor(y) * b.width + Math.floor(x)) * 4; return [b.rgba[i]!, b.rgba[i + 1]!, b.rgba[i + 2]!]; };
/** True when each channel is within `tol` of the expectation. */
const near = (a: Rgb, e: Rgb, tol = 3): boolean => a.every((v, i) => Math.abs(v - e[i]!) <= tol);
const WHITE: Rgb = [255, 255, 255], RED: Rgb = [255, 0, 0], GREEN: Rgb = [0, 255, 0], BLUE: Rgb = [0, 0, 255], BLACK: Rgb = [0, 0, 0];
const blackFill = fill(solid(rgb(0, 0, 0)));

describe("F-VEC-03 artboards", () => {
  it("[F-VEC-03] makes one page per artboard, sized from its rectangle, with the art of that artboard", async () => {
    // Two artboards side by side in document space: each page shows only what lies over it, moved to the page's origin
    const h = await open([box(10, 10, 60, 60, [red]), box(410, 20, 460, 70, [fill(solid(rgb(0, 0, 255)))])], { artboards: [artboard(0, 0, 300, 100, "Poster"), artboard(400, 0, 500, 200, "Card")] });
    expect(h.pageCount).toBe(2);
    expect(h.pageSize(0)).toEqual({ w: 300, h: 100 });
    expect(h.pageSize(1)).toEqual({ w: 100, h: 200 });
    const a = await h.render({ page: 0, scale: 1 }), b = await h.render({ page: 1, scale: 1 });
    expect([a.width, a.height, b.width, b.height]).toEqual([300, 100, 100, 200]);
    // The red box is on the first artboard only, the blue one (moved by −400) on the second only
    expect(at(a, 30, 30)).toEqual(RED);
    expect(at(b, 30, 30)).toEqual(BLUE);
    expect(near(at(a, 80, 30), WHITE)).toBe(true);
    expect(h.outline().map((o) => o.title)).toEqual(["Poster", "Card"]);
  });

  it("[F-VEC-03] cuts art at the artboard edge and paints the artboard's own colour", async () => {
    // A rectangle that runs past the artboard is clipped by the bitmap; an artboard colour fills the whole page first
    const b = await draw([box(-50, -50, 250, 250, [red])], { artboards: [artboard(0, 0, 100, 100, "A", { color: rgb(10, 20, 30) })] });
    expect(b.width).toBe(100);
    expect(at(b, 99, 99)).toEqual(RED);
    const c = await draw([box(20, 20, 40, 40, [red])], { artboards: [artboard(0, 0, 100, 100, "A", { color: rgb(10, 20, 30) })] });
    expect(near(at(c, 80, 80), [10, 20, 30])).toBe(true);
  });

  it("[F-VEC-03] gives a document without artboards one around its content", async () => {
    // The reference always has an artboard; a hand-made file without one still opens, on the content's box
    const h = await open([box(100, 100, 180, 160, [red])], { artboards: [] });
    expect(h.pageCount).toBe(1);
    expect(h.pageSize(0)).toEqual({ w: 80, h: 60 });
    expect(at(await h.render({ page: 0, scale: 1 }), 40, 30)).toEqual(RED);
  });
});

describe("F-VEC-04 geometry", () => {
  it("[F-VEC-04] draws curves from anchors with handles, and closes an open path to fill it", async () => {
    // A circle from four Bézier anchors is filled inside and empty outside; an open triangle is filled as if closed
    const b = await draw([path(circle(100, 100, 50), [red]), path(poly([[10, 150], [60, 150], [35, 190]], false), [fill(solid(rgb(0, 0, 255)))])]);
    expect(at(b, 100, 100)).toEqual(RED);
    expect(near(at(b, 55, 55), WHITE)).toBe(true);
    expect(at(b, 100, 52)).toEqual(RED);
    expect(at(b, 35, 160)).toEqual(BLUE);
  });

  // Tests of geometry: draws curves from anchors with handles, and closes an open path to fill it
  it("[F-VEC-04] fills with the non-zero and the even-odd rule, and reads version-1 {x, y} points", async () => {
    // Two same-direction squares: non-zero fills the inner one, even-odd leaves a hole; the old point spelling draws the same
    const two = { subpaths: [...(rect(20, 20, 180, 180) as { subpaths: unknown[] }).subpaths, ...(rect(60, 60, 140, 140) as { subpaths: unknown[] }).subpaths] };
    // Checks: the even-odd rule
    const nz = await draw([path(two, [red])]);
    const eo = await draw([path(two, [red], {}, { rule: "EvenOdd" })]);
    expect(at(nz, 100, 100)).toEqual(RED);
    expect(at(eo, 100, 100)).toEqual(WHITE);
    expect(at(eo, 30, 30)).toEqual(RED);
    const v1 = { subpaths: [{ closed: true, anchors: [{ p: { x: 20, y: 20 } }, { p: { x: 180, y: 20 } }, { p: { x: 180, y: 180 } }, { p: { x: 20, y: 180 } }] }] };
    expect(at(await draw([path(v1, [red])]), 100, 100)).toEqual(RED);
  });

  it("[F-VEC-04] paints the members of a compound path as one shape", async () => {
    // A compound path takes its members' subpaths and its own appearance and rule
    const member = (p: J): J => path(p, []);
    const c = node({ type: "compound", children: [member(rect(20, 20, 180, 180)), member(rect(60, 60, 140, 140))], rule: "EvenOdd" }, [red]);
    const b = await draw([c]);
    expect(at(b, 30, 30)).toEqual(RED);
    expect(at(b, 100, 100)).toEqual(WHITE);
  });
});

describe("F-VEC-05 colour", () => {
  it("[F-VEC-05] converts CMYK, gray (ink) and Lab to sRGB, and applies object opacity", async () => {
    // The profile-free formulas: CMYK (1−c)(1−k); gray k is ink, so 0 is white; Lab 50/0/0 is a mid gray
    const swatch = (x: number, color: J, extra: J = {}): J => box(x, 0, x + 20, 20, [fill(solid(color))], extra);
    // Checks: gray (ink)
    const b = await draw([
      swatch(0, { model: "cmyk", c: 1, m: 0, y: 0, k: 0 }), swatch(20, { model: "cmyk", c: 0, m: 0, y: 0, k: 1 }), swatch(40, { model: "gray", k: 0.5 }), swatch(60, { model: "gray", k: 0 }),
      swatch(80, { model: "lab", l: 50, a: 0, b: 0 }), swatch(100, rgb(255, 0, 0), { opacity: 0.5 }),
    ]);
    expect(near(at(b, 10, 10), [0, 255, 255])).toBe(true);
    expect(near(at(b, 30, 10), BLACK)).toBe(true);
    expect(near(at(b, 50, 10), [128, 128, 128])).toBe(true);
    expect(near(at(b, 70, 10), WHITE)).toBe(true);
    expect(near(at(b, 90, 10), [119, 119, 119], 6)).toBe(true);
    expect(near(at(b, 110, 10), [255, 128, 128])).toBe(true);
  });
});

describe("F-VEC-06 appearance stack", () => {
  it("[F-VEC-06] paints fills and strokes in stack order and skips hidden and empty items", async () => {
    // Fill, then a 20-point stroke over it: the stroke covers the edge; a hidden second fill and a "none" stroke change nothing
    const items = [red, stroke(solid(rgb(0, 0, 255)), 20), fill(solid(rgb(0, 255, 0)), { visible: false }), stroke(none, 30)];
    const b = await draw([box(50, 50, 150, 150, items)]);
    expect(at(b, 100, 100)).toEqual(RED);
    expect(at(b, 55, 100)).toEqual(BLUE);
    expect(near(at(b, 45, 100), BLUE)).toBe(true);
    expect(near(at(b, 35, 100), WHITE)).toBe(true);
  });

  it("[F-VEC-06] strokes with caps, joins and dashes", async () => {
    // A 20-wide line from x = 60 to 140: the butt cap stops at 60, the round and square caps reach out to about 50
    const line = async (cap: string, extra: J = {}): Promise<Bitmap> => draw([path(poly([[60, 100], [140, 100]], false), [stroke(solid(rgb(0, 0, 0)), 20, { cap, ...extra })])]);
    expect(near(at(await line("Butt"), 55, 100), WHITE, 20)).toBe(true);
    expect(near(at(await line("Round"), 55, 100), WHITE, 20)).toBe(false);
    expect(near(at(await line("Square"), 55, 100), WHITE, 20)).toBe(false);
    // Dashes [20 20] on a 160-point line: on at 30, off at 50, on at 70; an invalid pattern draws solid
    const dashed = await draw([path(poly([[20, 100], [180, 100]], false), [stroke(solid(rgb(0, 0, 0)), 10, { dash: { pattern: [20, 20], offset: 0 } })])]);
    expect(near(at(dashed, 30, 100), BLACK, 20)).toBe(true);
    expect(near(at(dashed, 50, 100), WHITE, 20)).toBe(true);
    expect(near(at(dashed, 70, 100), BLACK, 20)).toBe(true);
    const bad = await draw([path(poly([[20, 100], [180, 100]], false), [stroke(solid(rgb(0, 0, 0)), 10, { dash: { pattern: [0, 0], offset: 0 } })])]);
    expect(near(at(bad, 50, 100), BLACK, 20)).toBe(true);
  });

  it("[F-VEC-06] aligns a stroke inside or outside a closed shape", async () => {
    // A 20-wide stroke on the square 50..150: centred it straddles the edge, inside it stays within, outside it stays without
    const align = async (a: string): Promise<Bitmap> => draw([box(50, 50, 150, 150, [stroke(solid(rgb(0, 0, 0)), 20, { align: a })])]);
    const centre = await align("Center"), inside = await align("Inside"), outside = await align("Outside");
    expect([near(at(centre, 45, 100), BLACK, 20), near(at(centre, 55, 100), BLACK, 20)]).toEqual([true, true]);
    expect([near(at(inside, 45, 100), BLACK, 20), near(at(inside, 55, 100), BLACK, 20)]).toEqual([false, true]);
    expect([near(at(outside, 45, 100), BLACK, 20), near(at(outside, 55, 100), BLACK, 20)]).toEqual([true, false]);
  });
});

describe("F-VEC-07 gradients", () => {
  const ab = [[0, rgb(255, 0, 0)], [1, rgb(0, 0, 255)]] as const;

  it("[F-VEC-07] fits a linear gradient to the box at its angle", async () => {
    // Angle 0 runs left to right; 90 runs bottom to top (counter-clockwise degrees, y down); the ends hold the stop colours
    const lr = await draw([box(0, 0, 200, 200, [fill(gradient("Linear", ab, 0))])]);
    // Checks: fits a linear gradient to the box at its angle
    expect(near(at(lr, 2, 100), [250, 0, 5], 8)).toBe(true);
    expect(near(at(lr, 100, 100), [128, 0, 128], 6)).toBe(true);
    expect(near(at(lr, 197, 100), [5, 0, 250], 8)).toBe(true);
    const up = await draw([box(0, 0, 200, 200, [fill(gradient("Linear", ab, 90))])]);
    expect(near(at(up, 100, 197), [250, 0, 5], 8)).toBe(true);
    expect(near(at(up, 100, 3), [5, 0, 250], 8)).toBe(true);
  });

  it("[F-VEC-07] draws radial gradients from the centre out, with a placed geometry when the file has one", async () => {
    // Radial: the first stop at the centre, the last at the radius (half the larger side); a placed gradient ignores the box
    const radial = await draw([box(0, 0, 200, 200, [fill(gradient("Radial", ab, 0))])]);
    expect(near(at(radial, 100, 100), RED, 6)).toBe(true);
    expect(near(at(radial, 100, 5), [13, 0, 242], 14)).toBe(true);
    const placed = await draw([box(0, 0, 200, 200, [fill(gradient("Linear", ab, 0, { geom: { start: { x: 0, y: 0 }, end: { x: 100, y: 0 } } }))])]);
    expect(near(at(placed, 50, 100), [128, 0, 128], 8)).toBe(true);
    expect(near(at(placed, 150, 100), BLUE, 6)).toBe(true);
  });

  it("[F-VEC-07] honours stop opacity and midpoints, and gradients on strokes", async () => {
    // A fully transparent first stop shows the paper; a stroke takes a gradient too (placed over the stroke's box)
    const fade = await draw([box(0, 0, 200, 200, [fill(gradient("Linear", [[0, rgb(255, 0, 0), 0], [1, rgb(255, 0, 0), 1]], 0))])]);
    expect(near(at(fade, 2, 100), WHITE, 8)).toBe(true);
    expect(near(at(fade, 197, 100), RED, 8)).toBe(true);
    const mid = await draw([box(0, 0, 200, 200, [fill({ type: "gradient", gradient: { kind: "Linear", stops: [{ offset: 0, color: rgb(0, 0, 0), opacity: 1, midpoint: 0.25 }, { offset: 1, color: rgb(255, 255, 255), opacity: 1, midpoint: 0.5 }] }, angle: 0 })])]);
    // Midpoint 0.25: the half-way colour sits a quarter of the way along
    expect(near(at(mid, 50, 100), [128, 128, 128], 8)).toBe(true);
    const s = await draw([path(poly([[0, 100], [200, 100]], false), [stroke(gradient("Linear", ab, 0), 20)])]);
    expect(near(at(s, 10, 100), RED, 30)).toBe(true);
    expect(near(at(s, 190, 100), BLUE, 30)).toBe(true);
  });
});

describe("F-VEC-07 gradient meshes", () => {
  const corner = (x: number, y: number, c: J): J => ({ p: { x, y }, color: c, opacity: 1, handles: [{ x: 0, y: 0 }, { x: 0, y: 0 }, { x: 0, y: 0 }, { x: 0, y: 0 }] });

  // Tests of gradient meshes: draws a gradient mesh: each patch blends its four corner colours bilinearly
  it("[F-VEC-07] draws a gradient mesh: each patch blends its four corner colours bilinearly", async () => {
    // A square patch with red, green, blue and white corners: the middle is the mean, each corner shows its colour; a mesh with the wrong number of points draws nothing
    const mesh = node({ type: "mesh", rows: 1, cols: 1, points: [corner(20, 20, rgb(255, 0, 0)), corner(180, 20, rgb(0, 255, 0)), corner(20, 180, rgb(0, 0, 255)), corner(180, 180, rgb(255, 255, 255))] });
    // Checks: draws a gradient mesh: each patch blends its four corner colours bilinearly
    const b = await draw([mesh]);
    expect(near(at(b, 100, 100), [128, 128, 128], 6)).toBe(true);
    expect(at(b, 25, 25)[0]).toBeGreaterThan(180);
    expect(at(b, 25, 25)[1]).toBeLessThan(60);
    expect(at(b, 175, 175).every((v) => v > 190)).toBe(true);
    expect(near(at(b, 10, 10), WHITE)).toBe(true);
    const bad = await open([node({ type: "mesh", rows: 2, cols: 2, points: [corner(0, 0, rgb(0, 0, 0))] })]);
    expect(near(at(await bad.render({ page: 0, scale: 1 }), 100, 100), WHITE)).toBe(true);
    expect(bad.warnings.some((w) => w.code === "feature-not-supported")).toBe(true);
  });
});

describe("F-VEC-08 layers, groups and clips", () => {
  it("[F-VEC-08] skips hidden objects, template layers and guides", async () => {
    // Nothing of a hidden node, a template layer or a guide path is drawn; the visible one is
    const h = await openBytes("a.vectorcraft", vectorBytes(vectorDoc({ layers: [
      layer([box(0, 0, 100, 100, [red], { visible: false }), path(rect(100, 0, 200, 100), [red], {}, { guide: true }), box(0, 100, 100, 200, [red])]),
      layer([box(100, 100, 200, 200, [red])], {}, { template: true }),
    ] })));
    // Checks: template layers
    const b = await (h as VectorHandle).render({ page: 0, scale: 1 });
    expect([near(at(b, 50, 50), WHITE), near(at(b, 150, 50), WHITE), near(at(b, 150, 150), WHITE)]).toEqual([true, true, true]);
    expect(at(b, 50, 150)).toEqual(RED);
  });

  // Tests of layers, groups and clips: skips hidden objects, template layers and guides
  it("[F-VEC-08] clips a group by its first object, nested clips intersect", async () => {
    // The circle clips the square that spreads over the whole artboard; a second clip group inside narrows it to a band
    const clipped = clipGroup(path(circle(100, 100, 50), []), [box(0, 0, 200, 200, [red])]);
    // Checks: nested clips intersect
    const b = await draw([clipped]);
    expect(at(b, 100, 100)).toEqual(RED);
    expect(near(at(b, 30, 30), WHITE)).toBe(true);
    const nested = clipGroup(path(circle(100, 100, 50), []), [clipGroup(box(0, 90, 200, 110, []), [box(0, 0, 200, 200, [red])])]);
    const c = await draw([nested]);
    expect(at(c, 100, 100)).toEqual(RED);
    expect(near(at(c, 100, 60), WHITE)).toBe(true);
    expect(near(at(c, 20, 100), WHITE)).toBe(true);
  });
});

describe("F-VEC-09 transparency", () => {
  it("[F-VEC-09] composites a group's opacity as a whole, not per object", async () => {
    // Two overlapping opaque rectangles in a half-transparent group: the overlap shows the top rectangle's colour at 50 %, not a mix of both
    const g = group([box(20, 20, 120, 120, [red]), box(80, 80, 180, 180, [fill(solid(rgb(0, 0, 255)))])], { opacity: 0.5 });
    const b = await draw([g]);
    expect(near(at(b, 50, 50), [255, 128, 128])).toBe(true);
    expect(near(at(b, 100, 100), [128, 128, 255])).toBe(true);
    // The same opacity on each rectangle lets the lower one show through the upper one
    const each = await draw([box(20, 20, 120, 120, [red], { opacity: 0.5 }), box(80, 80, 180, 180, [fill(solid(rgb(0, 0, 255)))], { opacity: 0.5 })]);
    expect(near(at(each, 100, 100), [128, 64, 191], 4)).toBe(true);
  });

  it("[F-VEC-09] blends with the separable blend modes and notes the ones it cannot draw", async () => {
    // Multiply of cyan over yellow is green; a mode the display list lacks (Hue) draws as Normal and is reported
    const back = box(0, 0, 200, 200, [fill(solid(rgb(255, 255, 0)))]);
    const multiply = await draw([back, box(50, 50, 150, 150, [fill(solid(rgb(0, 255, 255)))], { blend: "Multiply" })]);
    expect(near(at(multiply, 100, 100), GREEN)).toBe(true);
    const h = await open([back, box(50, 50, 150, 150, [fill(solid(rgb(0, 255, 255)))], { blend: "Hue" })]);
    expect(near(at(await h.render({ page: 0, scale: 1 }), 100, 100), [0, 255, 255])).toBe(true);
    expect(h.warnings.some((w) => w.code === "feature-not-supported")).toBe(true);
  });

  it("[F-VEC-09] masks an object by the luminosity of its mask art, with Clip and Invert", async () => {
    // White left half and black right half: the right half of the red square is hidden; Invert swaps the halves
    const maskArt = (): J => group([box(0, 0, 100, 200, [fill(solid(rgb(255, 255, 255)))]), box(100, 0, 200, 200, [fill(solid(rgb(0, 0, 0)))])]);
    // Checks: with Clip
    const masked = (extra: J = {}): J => box(0, 0, 200, 200, [red], { mask: { art: maskArt(), clip: true, invert: false, disabled: false, ...extra } });
    const plain = await draw([masked()]);
    expect(near(at(plain, 50, 100), RED, 6)).toBe(true);
    expect(near(at(plain, 150, 100), WHITE, 6)).toBe(true);
    const inverted = await draw([masked({ invert: true })]);
    expect(near(at(inverted, 50, 100), WHITE, 6)).toBe(true);
    expect(near(at(inverted, 150, 100), RED, 6)).toBe(true);
    const off = await draw([masked({ disabled: true })]);
    expect(near(at(off, 150, 100), RED, 6)).toBe(true);
  });
});

describe("F-VEC-10 effects", () => {
  const square = (effects: readonly J[], items: readonly J[] = [blackFill]): J => box(60, 60, 140, 140, items, { appearance: { items, effects } });

  // Tests of effects: blurs an object with the Gaussian blur effect (σ = radius / 2)
  it("[F-VEC-10] blurs an object with the Gaussian blur effect (σ = radius / 2)", async () => {
    // The edge turns to a mid gray, the far outside stays paper, the deep inside stays dark
    const b = await draw([square([effect("blur.gaussian", { radius: 20 })])]);
    const edge = at(b, 60, 100)[0];
    expect(edge).toBeGreaterThan(90);
    expect(edge).toBeLessThan(170);
    expect(near(at(b, 10, 100), WHITE, 6)).toBe(true);
    expect(at(b, 100, 100)[0]).toBeLessThan(40);
  });

  it("[F-VEC-10] draws a drop shadow below the object, offset and in its blend mode", async () => {
    // A sharp shadow moved 30 right: black where only the shadow reaches, the red object on top of it
    const b = await draw([box(40, 60, 120, 140, [red], { appearance: { items: [red], effects: [effect("stylize.dropShadow", { x: 30, y: 0, blur: 0, opacity: 100, mode: "normal", color: "#000000" })] } })]);
    expect(near(at(b, 135, 100), BLACK, 6)).toBe(true);
    expect(near(at(b, 80, 100), RED, 6)).toBe(true);
    expect(near(at(b, 160, 100), WHITE, 6)).toBe(true);
  });

  it("[F-VEC-10] draws outer and inner glows, and feathers an edge", async () => {
    // The outer glow tints the paper just outside the edge; the inner glow lightens the inside near the edge; feather fades the edge inward
    const outer = await draw([square([effect("stylize.outerGlow", { blur: 10, opacity: 100, mode: "normal", color: "#0000ff" })])]);
    // Checks: inner glows
    expect(at(outer, 144, 100)[0]).toBeLessThan(235);
    expect(at(outer, 144, 100)[2]).toBeGreaterThan(240);
    const inner = await draw([square([effect("stylize.innerGlow", { blur: 10, opacity: 100, mode: "normal", color: "#ffffff" })])]);
    expect(at(inner, 63, 100)[0]).toBeGreaterThan(at(inner, 100, 100)[0] + 40);
    const feather = await draw([square([effect("stylize.feather", { radius: 20 })])]);
    expect(at(feather, 62, 100)[0]).toBeGreaterThan(at(feather, 100, 100)[0] + 60);
  });

  it("[F-VEC-10] leaves unsupported effects out, draws the object and reports them once", async () => {
    // Roughen and 3-D revolve are not drawn; the plain shape still is, and the handle reports an effect that was not drawn
    const h = await open([square([effect("distort.roughen"), effect("threeD.revolve"), effect("distort.roughen")])]);
    const b = await h.render({ page: 0, scale: 1 });
    expect(near(at(b, 100, 100), BLACK, 6)).toBe(true);
    expect(h.warnings).toContainEqual({ code: "effect-not-drawn", count: 2 });
  });
});

describe("F-VEC-14 images", () => {
  const image = (key: string, xf: readonly number[]): J => node({ type: "image", key, width: 2, height: 2, xf });
  // Tests of images: places an inline base64 image under its matrix
  const quad = png(2, 2, (x, y) => (y === 0 ? (x === 0 ? [255, 0, 0, 255] : [0, 255, 0, 255]) : x === 0 ? [0, 0, 255, 255] : [255, 255, 255, 255]));

  it("[F-VEC-14] places an inline base64 image under its matrix", async () => {
    // The 2 × 2 picture scaled to 100 × 100 at (50, 50): its four quadrants show its four pixels
    const b = await draw([image("i1", [50, 0, 0, 50, 50, 50])], { images: { i1: { mime: "image/png", data: b64(quad) } } });
    const dominant = (p: Rgb, c: number): boolean => p[c]! > 200 && p.every((v, i) => i === c || v < 80);
    expect(dominant(at(b, 70, 70), 0)).toBe(true);
    expect(dominant(at(b, 130, 70), 1)).toBe(true);
    expect(dominant(at(b, 70, 130), 2)).toBe(true);
    expect(near(at(b, 20, 20), WHITE)).toBe(true);
  });

  it("[F-VEC-14] reads images from the binary tail of a version 4 file and reports a missing one", async () => {
    // The entry says [offset, length] into the data after the marker; a key with no image draws nothing and is reported
    const doc = vectorDoc({ layers: [layer([image("t1", [50, 0, 0, 50, 50, 50]), image("gone", [10, 0, 0, 10, 0, 0])])], images: { t1: { mime: "image/png", blob: [0, quad.length] } } });
    const h = (await openBytes("a.vectorcraft", vectorBytes(doc, { tail: quad }))) as VectorHandle;
    const b = await h.render({ page: 0, scale: 1 });
    expect(at(b, 70, 70)[0]).toBeGreaterThan(200);
    expect(h.warnings.some((w) => w.code === "image-skipped")).toBe(true);
  });
});

describe("F-VEC-15 patterns", () => {
  it("[F-VEC-15] repeats a pattern tile over a fill", async () => {
    // A 20 × 20 tile with a 10 × 10 red square in its corner: red at (5, 5), paper at (15, 15), red again at (25, 5) and (5, 25)
    const tile = { name: "dots", tile: { x0: 0, y0: 0, x1: 20, y1: 20 }, art: [box(0, 0, 10, 10, [red])] };
    // Checks: repeats a pattern tile over a fill
    const b = await draw([box(0, 0, 100, 100, [fill({ type: "pattern", pattern: "dots" })])], { patterns: [tile] });
    expect(at(b, 5, 5)).toEqual(RED);
    expect(near(at(b, 15, 15), WHITE)).toBe(true);
    expect(at(b, 25, 5)).toEqual(RED);
    expect(at(b, 5, 25)).toEqual(RED);
    expect(near(at(b, 150, 150), WHITE)).toBe(true);
  });
});

describe("F-VEC-19 view", () => {
  it("[F-VEC-19] draws on the paper theme, scales, and renders tiles equal to the same area of the whole page", async () => {
    // Dark paper maps the white page to #1e1e1e; at scale 2 the bitmap doubles; a tile is the crop of the full render
    const h = await open([box(40, 40, 120, 120, [red]), text(20, 180, "Tile", 24)]);
    // Checks: scales
    h.setView({ paper: "dark" });
    expect(near(at(await h.render({ page: 0, scale: 1 }), 190, 10), [30, 30, 30])).toBe(true);
    h.setView({ paper: "light" });
    const full = await h.render({ page: 0, scale: 2 });
    expect([full.width, full.height]).toEqual([400, 400]);
    const tile = await h.renderArea({ page: 0, scale: 2, area: { x: 50, y: 50, w: 60, h: 40 } });
    expect([tile.width, tile.height]).toEqual([120, 80]);
    let same = true;
    for (let y = 0; y < 80 && same; y += 7) for (let x = 0; x < 120 && same; x += 7) same = near(at(tile, x, y), at(full, x + 100, y + 100), 1);
    expect(same).toBe(true);
  });
});
