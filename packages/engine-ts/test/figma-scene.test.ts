// The scene of a Figma file (F-FIG-19 … 21, ADR 0024): screens and what they draw from the outlines the file stores, text from stored glyph layouts, and component
// instances (override rows, derived layout, component properties). Screens are 200 × 200 points over a white frame, so a node at (x, y) is the device pixel (x, y).
import { describe, expect, it } from "vitest";
import type { Bitmap, DesignHandle } from "@viewdocs/core";
import { boxed, col, figZip, g, mat, node, oneCanvas, pathBlob, rectPath, solid, type V } from "./fixtures/figma.js";
import { openBytes } from "./helpers.js";

type Rgb = readonly [number, number, number];
const px = (b: Bitmap, x: number, y: number): Rgb => { const i = (Math.floor(y) * b.width + Math.floor(x)) * 4; return [b.rgba[i]!, b.rgba[i + 1]!, b.rgba[i + 2]!]; };
const near = (a: Rgb, e: Rgb, tol = 3): boolean => a.every((v, i) => Math.abs(v - e[i]!) <= tol);
const WHITE: Rgb = [255, 255, 255], RED: Rgb = [255, 0, 0], BLUE: Rgb = [0, 0, 255], GREEN: Rgb = [0, 255, 0];
const red = solid(255, 0, 0), blue = solid(0, 0, 255), green = solid(0, 255, 0);

/** Blob 0 is a 200 × 200 rectangle, blob 1 a 40 × 40 one, blob 2 an 80 × 40 one. */
const BLOBS = [rectPath(200, 200), rectPath(40, 40), rectPath(80, 40)];
const geom = (blob: number): V[] => [{ windingRule: "NONZERO", commandsBlob: blob }];

/** The screen: a white 200 × 200 frame (id 10) at the top of the page, holding `children`; `extra` nodes (components) come after it. */
function doc(children: readonly V[], extra: readonly V[] = [], blobs: readonly Uint8Array[] = BLOBS): V {
  return oneCanvas([boxed(10, 1, "FRAME", 0, 0, 200, 200, { fillPaints: [solid(255, 255, 255)], fillGeometry: geom(0) }, "!"), ...children, ...extra], blobs);
}
/** Opens a document and returns its design handle. */
async function open(m: V, name = "a.fig"): Promise<DesignHandle> {
  const h = await openBytes(name, figZip(m));
  if (h.kind !== "design") throw new Error(`expected a design document, got ${h.kind}`);
  return h;
}
/** Renders the first screen at scale 1. */
async function draw(m: V): Promise<Bitmap> { return (await open(m)).render({ page: 0, scale: 1 }); }
/** A 40 × 40 rectangle shape with a stored outline, filled with `fill`, at (x, y) in parent `parent`. */
const sq = (id: number, parent: number, x: number, y: number, fill: V, fields: V = {}, position = "!"): V => boxed(id, parent, "ROUNDED_RECTANGLE", x, y, 40, 40, { fillPaints: [fill], fillGeometry: geom(1), ...fields }, position);

describe("F-FIG-19 screens and drawing", () => {
  it("[F-FIG-19] makes screens of top-level frames, looks through sections and skips the internal canvas", async () => {
    // Page 1: a frame, a section holding two frames (offset by the section) and a loose rectangle; plus an internal-only canvas that must not appear
    const m = oneCanvas([
      boxed(10, 1, "FRAME", 0, 0, 100, 80, { name: "Home" }, "!"),
      boxed(11, 1, "SECTION", 500, 300, 400, 400, { name: "Flows" }, "\""),
      boxed(12, 11, "FRAME", 10, 20, 50, 60, { name: "In section A" }, "!"),
      boxed(13, 11, "FRAME", 100, 20, 70, 60, { name: "In section B" }, "\""),
      boxed(14, 1, "ROUNDED_RECTANGLE", 0, 500, 30, 30, { name: "loose" }, "#"),
      node(2, 0, "CANVAS", { name: "Internal Only Canvas", internalOnly: true, visible: false }, "\""),
      boxed(15, 2, "FRAME", 0, 0, 10, 10, { name: "cache" }),
    ]);
    const h = await open(m);
    // Three screens (the loose rectangle is not one while the page has frames), sized by their frames; the outline groups them under the page
    expect(h.pageCount).toBe(3);
    expect([0, 1, 2].map((i) => h.pageSize(i))).toEqual([{ w: 100, h: 80 }, { w: 50, h: 60 }, { w: 70, h: 60 }]);
    expect(h.outline()).toMatchObject([{ title: "Page 1", children: [{ title: "Home" }, { title: "In section A" }, { title: "In section B" }] }]);
  });

  it("[F-FIG-19] draws stored fills at the node's place, clips children to a clipping frame and not to one that does not clip", async () => {
    // Two frames hold a rectangle that sticks out: the first clips (the default), the second has its clipping switched off
    const kids = [
      boxed(20, 10, "FRAME", 10, 10, 60, 60, { fillPaints: [blue], fillGeometry: geom(3) }),
      sq(21, 20, 40, 40, red),
      boxed(22, 10, "FRAME", 110, 10, 60, 60, { fillPaints: [blue], fillGeometry: geom(3), frameMaskDisabled: true }),
      sq(23, 22, 40, 40, red),
    ];
    const b = await draw(doc(kids, [], [...BLOBS, rectPath(60, 60)]));
    // Inside the first frame: blue then red; past its box the red is cut. In the second frame (clipping off) the red spills out of the box
    expect(near(px(b, 20, 20), BLUE)).toBe(true);
    expect(near(px(b, 60, 60), RED)).toBe(true);
    expect(near(px(b, 85, 85), WHITE)).toBe(true);
    expect(near(px(b, 160, 60), RED)).toBe(true);
    expect(near(px(b, 175, 85), RED)).toBe(true);
  });

  it("[F-FIG-19] draws a stored stroke outline with the stroke paints, gradients through the paint transform and a drop shadow", async () => {
    // A ring (outer and inner square, even-odd) as the stored stroke; a left-to-right gradient; a shadowed square
    const ring = pathBlob([[1, 0, 0], [2, 40, 0], [2, 40, 40], [2, 0, 40], [0], [1, 5, 5], [2, 5, 35], [2, 35, 35], [2, 35, 5], [0]]);
    const gradient = { type: "GRADIENT_LINEAR", visible: true, opacity: 1, blendMode: "NORMAL", transform: mat(0, 0), stops: [{ color: col(255, 0, 0), position: 0 }, { color: col(0, 0, 255), position: 1 }] };
    const kids = [
      boxed(20, 10, "ROUNDED_RECTANGLE", 10, 10, 40, 40, { fillPaints: [red], fillGeometry: geom(1), strokePaints: [blue], strokeGeometry: [{ windingRule: "ODD", commandsBlob: 3 }] }),
      boxed(21, 10, "ROUNDED_RECTANGLE", 10, 100, 80, 40, { fillPaints: [gradient], fillGeometry: geom(2) }),
      sq(22, 10, 120, 20, green, { effects: [{ type: "DROP_SHADOW", color: col(0, 0, 0, 1), offset: { x: 0, y: 12 }, radius: 0, spread: 0, visible: true }] }),
    ];
    const b = await draw(doc(kids, [], [...BLOBS, ring]));
    // The ring is blue and the middle stays red; the gradient runs red to blue; the shadow shows below the square and not above it
    expect(near(px(b, 12, 30), BLUE)).toBe(true);
    expect(near(px(b, 30, 30), RED)).toBe(true);
    const left = px(b, 12, 120), right = px(b, 87, 120);
    expect(left[0]).toBeGreaterThan(right[0] + 150);
    expect(right[2]).toBeGreaterThan(left[2] + 150);
    expect(near(px(b, 140, 65), [0, 0, 0], 20)).toBe(true);
    expect(near(px(b, 140, 15), WHITE)).toBe(true);
  });

  it("[F-FIG-19] draws hidden nodes nowhere, applies opacity, and notes what it cannot draw", async () => {
    // A hidden square, a half-transparent one and one with a blend mode the display list lacks (hue)
    const kids = [sq(20, 10, 10, 10, red, { visible: false }), sq(21, 10, 60, 10, red, { opacity: 0.5 }), sq(22, 10, 110, 10, red, { blendMode: "HUE" })];
    // Open and render once, so the notes of the lowering are collected
    const h = await open(doc(kids));
    const b = await h.render({ page: 0, scale: 1 });
    expect(near(px(b, 20, 20), WHITE)).toBe(true);
    expect(near(px(b, 70, 20), [255, 128, 128], 4)).toBe(true);
    expect(near(px(b, 120, 20), RED)).toBe(true);
    expect(h.warnings.some((w) => w.code === "feature-not-supported")).toBe(true);
  });
});

/** A text node with a stored layout: one glyph (a 0.5 × 0.7 em box) for each character at 20 per em; the characters are "Hi". */
function stored(extra: V = {}): V {
  // One glyph: a blob placed on the baseline at 20 points per em
  const glyph = (blob: number, x: number, first: number): V => ({ commandsBlob: blob, position: { x, y: 25 }, fontSize: 20, firstCharacter: first });
  // The node: a black fill, the characters and the stored layout
  return boxed(20, 10, "TEXT", 10, 10, 60, 30, {
    fillPaints: [solid(0, 0, 0)], fontSize: 20, fontName: { family: "Inter", style: "Regular" }, textData: { characters: "Hi" },
    derivedTextData: {
      glyphs: [glyph(4, 0, 0), glyph(4, 12, 1)], baselines: [{ position: { x: 0, y: 25 }, width: 22, lineY: 0, lineHeight: 30, firstCharacter: 0, endCharacter: 2 }],
      logicalIndexToCharacterOffsetMap: [0, 12],
    }, ...extra,
  });
}
const glyphBlob = pathBlob([[1, 0, 0], [2, 0.5, 0], [2, 0.5, 0.7], [2, 0, 0.7], [0]]);

describe("F-FIG-20 text", () => {
  it("[F-FIG-20] draws the glyph outlines the file stores, and offers the lines for search, copy and selection", async () => {
    // Two box glyphs: the first spans x 10..20 and y 11..25 on the page (the baseline is y 35); the lines come from the stored baselines
    const h = await open(doc([stored()], [], [...BLOBS, pathBlob([]), glyphBlob]));
    const b = await h.render({ page: 0, scale: 1 });
    expect(near(px(b, 15, 28), [0, 0, 0])).toBe(true);
    expect(near(px(b, 35, 28), WHITE)).toBe(true);
    // The run: text "Hi", the rectangle of its line, one edge for each character and the end of the line
    const runs = h.textRuns(0);
    expect(runs).toHaveLength(1);
    expect(runs[0]).toMatchObject({ text: "Hi", edgesPt: [10, 22, 32] });
    expect(h.text()).toBe("Hi");
    const hits = await h.find("i", { caseSensitive: false, wholeWord: false }, undefined);
    expect(hits).toHaveLength(1);
    expect(hits[0]).toMatchObject({ kind: "paged", index: 0, text: "i" });
  });

  it("[F-FIG-20] lays text out itself when the file stores no layout", async () => {
    // No derived data: the engine's own layout with the substitute font (ink appears, the text is searchable)
    const plain = boxed(20, 10, "TEXT", 10, 10, 120, 30, { fillPaints: [solid(0, 0, 0)], fontSize: 20, fontName: { family: "Inter", style: "Regular" }, textData: { characters: "Hello" } });
    const h = await open(doc([plain]));
    const b = await h.render({ page: 0, scale: 1 });
    // Count dark pixels inside the text box
    let ink = 0;
    for (let y = 10; y < 40; y++) for (let x = 10; x < 130; x++) if (px(b, x, y)[0] < 100) ink++;
    expect(ink).toBeGreaterThan(50);
    expect(h.textRuns(0).map((r) => r.text)).toEqual(["Hello"]);
  });
});

/** A component (id 40) holding a 40 × 40 red square (id 41); the screen holds an instance (id 30) of it at (10, 10). The component is itself a screen after the frame. */
function withInstance(instance: V = {}, symbol: V[] = [], square: V = {}): V {
  // The screen holds the instance; the component and its square come after it
  return doc(
    [boxed(30, 10, "INSTANCE", 10, 10, 40, 40, { symbolData: { symbolID: g(40) }, ...instance }, "!")],
    [boxed(40, 1, "SYMBOL", 300, 0, 40, 40, {}, "\""), sq(41, 40, 0, 0, red, square), ...symbol],
  );
}

describe("F-FIG-21 component instances", () => {
  it("[F-FIG-21] draws an instance from its main component", async () => {
    // The instance shows the main's red square at the instance's own place
    const b = await draw(withInstance());
    expect(near(px(b, 20, 20), RED)).toBe(true);
    expect(near(px(b, 60, 20), WHITE)).toBe(true);
  });

  it("[F-FIG-21] applies override rows by id path (by current id or by the old override key) and derived layout rows", async () => {
    // A fill override, an override addressed by the layer's old key, and a derived row that moves and widens the layer
    const byId = await draw(withInstance({ symbolData: { symbolID: g(40), symbolOverrides: [{ guidPath: { guids: [g(41)] }, fillPaints: [blue] }] } }));
    expect(near(px(byId, 20, 20), BLUE)).toBe(true);
    const byKey = await draw(withInstance({ symbolData: { symbolID: g(40), symbolOverrides: [{ guidPath: { guids: [g(900)] }, fillPaints: [green] }] } }, [], { overrideKey: g(900) }));
    expect(near(px(byKey, 20, 20), GREEN)).toBe(true);
    // The derived row replaces the layer's outline and place: an 80 × 40 outline moved 20 to the right (the instance does not clip, so it shows)
    const derived = await draw(withInstance({ frameMaskDisabled: true, derivedSymbolData: [{ guidPath: { guids: [g(41)] }, transform: mat(20, 0), size: { x: 80, y: 40 }, fillGeometry: geom(2) }] }));
    expect(near(px(derived, 15, 20), WHITE)).toBe(true);
    expect(near(px(derived, 100, 20), RED)).toBe(true);
  });

  it("[F-FIG-21] follows nested instances (outer rows win), component properties, and ignores recursion and missing mains", async () => {
    // Nested: component 50 holds an instance (51) of component 40; the screen's instance of 50 overrides the square through the path [51, 41]
    const nested = withInstance({ symbolData: { symbolID: g(50), symbolOverrides: [{ guidPath: { guids: [g(51), g(41)] }, fillPaints: [green] }] } }, [
      boxed(50, 1, "SYMBOL", 400, 0, 40, 40, {}, "#"),
      boxed(51, 50, "INSTANCE", 0, 0, 40, 40, { symbolData: { symbolID: g(40) } }),
    ]);
    const b1 = await draw(nested);
    expect(near(px(b1, 20, 20), GREEN)).toBe(true);
    // Property values: a boolean hides the layer that refers to it; a text value replaces the characters
    const hidden = await draw(withInstance({ componentPropAssignments: [{ defID: g(500), value: { boolValue: false } }] }, [], { componentPropRefs: [{ defID: g(500), componentPropNodeField: "VISIBLE" }] }));
    expect(near(px(hidden, 20, 20), WHITE)).toBe(true);
    const shown = await draw(withInstance({ componentPropAssignments: [{ defID: g(500), value: { boolValue: true } }] }, [], { componentPropRefs: [{ defID: g(500), componentPropNodeField: "VISIBLE" }] }));
    expect(near(px(shown, 20, 20), RED)).toBe(true);
    // A component that holds an instance of itself, and an instance of a component the file does not have: both open and draw
    const loop = await open(withInstance({}, [boxed(42, 40, "INSTANCE", 0, 0, 10, 10, { symbolData: { symbolID: g(40) } })]));
    expect((await loop.render({ page: 0, scale: 1 })).width).toBe(200);
    const missing = await open(withInstance({ symbolData: { symbolID: g(999) } }));
    const bm = await missing.render({ page: 0, scale: 1 });
    expect(near(px(bm, 20, 20), WHITE)).toBe(true);
    expect(missing.warnings.some((w) => w.code === "feature-not-supported")).toBe(true);
  });

  it("[F-FIG-21] replaces the text of a text layer through a text property, and drops a stored layout that is stale", async () => {
    // The main holds a text layer "Hi" with a stored layout and a text property; the instance sets "Yo": the stored glyphs no longer fit, so the engine lays "Yo" out itself
    const label = boxed(41, 40, "TEXT", 0, 0, 80, 30, {
      fillPaints: [solid(0, 0, 0)], fontSize: 20, fontName: { family: "Inter", style: "Regular" }, textData: { characters: "Hi" },
      derivedTextData: { glyphs: [{ commandsBlob: 4, position: { x: 0, y: 25 }, fontSize: 20, firstCharacter: 0 }], baselines: [{ position: { x: 0, y: 25 }, width: 12, lineY: 0, lineHeight: 30, firstCharacter: 0, endCharacter: 2 }] },
      componentPropRefs: [{ defID: g(501), componentPropNodeField: "TEXT_DATA" }],
    });
    // The screen holds an instance that sets the text property
    const m = doc([boxed(30, 10, "INSTANCE", 10, 10, 80, 30, { symbolData: { symbolID: g(40) }, componentPropAssignments: [{ defID: g(501), value: { textValue: { characters: "Yo" } } }] }, "!")], [boxed(40, 1, "SYMBOL", 300, 0, 80, 30, {}, "\""), label], [...BLOBS, pathBlob([]), glyphBlob]);
    const h = await open(m);
    expect(h.textRuns(0).map((r) => r.text)).toEqual(["Yo"]);
  });
});
