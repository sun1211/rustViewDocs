// Slide animations, transitions and SmartArt drawings (DeckCraft anim::effects, anim::transition, diagram fallback).
import { describe, expect, it } from "vitest";
import type { Bitmap, SlidesHandle } from "@viewdocs/core";
import { compositeTransition } from "../src/slides/anim.js";
import { motionAt, parseMotionPath } from "../src/slides/motion.js";
import { createHash } from "node:crypto";
import { openBytes, pixel, countingSlides } from "./helpers.js";
import { P_NS, clickTiming, effect, pptxOf, rectShape } from "./fixtures/slides.js";
import { PNG } from "./fixtures/ooxml.js";
import { compositeTransitionReference } from "./fixtures/composite-reference.js";

const EMU = 12700;
/** Opens a deck and returns its slides handle. */
const deck = async (bytes: Uint8Array): Promise<SlidesHandle> => (await openBytes("a.pptx", bytes)) as SlidesHandle;
/** A solid bitmap of one colour. */
const solid = (w: number, h: number, rgb: [number, number, number]): Bitmap => {
  const rgba = new Uint8Array(w * h * 4);
  for (let i = 0; i < rgba.length; i += 4) { rgba[i] = rgb[0]; rgba[i + 1] = rgb[1]; rgba[i + 2] = rgb[2]; rgba[i + 3] = 255; }
  return { width: w, height: h, rgba };
};
/** True when the pixel is mostly red. */
const isRed = (b: Bitmap, x: number, y: number): boolean => { const [r, g, bl] = pixel(b, x, y); return r > 200 && g < 80 && bl < 80; };

/** A deck with one red 200 × 200 pt square at (100, 100) pt and one click effect on it. */
async function animated(fx: string, w = 200, h = 200): Promise<SlidesHandle> {
  return deck(pptxOf([{ tree: rectShape(7, 100 * EMU, 100 * EMU, w * EMU, h * EMU, "FF0000"), timing: clickTiming(fx) }]));
}

/** Frame of the first click step at time t (scale 1: one pixel per point). */
async function frameAt(h: SlidesHandle, t: number): Promise<Bitmap> {
  h.show.start();
  h.show.next();
  return h.show.frame(t, 1);
}

describe("slide effects", () => {
  it("[F-SLIDES-11] a circle entrance opens from the centre of the shape", async () => {
    const h = await animated(effect(7, "entr", 6, 32, 1000, '<p:animEffect filter="circle(out)"><p:cBhvr><p:cTn id="9" dur="1000"/><p:tgtEl><p:spTgt spid="7"/></p:tgtEl></p:cBhvr></p:animEffect>'));
    const b = await frameAt(h, 500);
    // Half-way: the centre is visible, the corners are not yet
    expect(isRed(b, 200, 200)).toBe(true);
    expect(isRed(b, 105, 105)).toBe(false);
    // Finished: the whole square
    expect(isRed(await frameAt(h, 5000), 105, 105)).toBe(true);
  });

  it("[F-SLIDES-11] blinds reveal every slat at once instead of fading", async () => {
    const h = await animated(effect(7, "entr", 3, 5, 1000));
    const b = await frameAt(h, 500);
    // Vertical slats of 1/6 of the width: the first half of each slat is shown
    expect(isRed(b, 100 + 200 * 0.05, 200)).toBe(true);
    expect(isRed(b, 100 + 200 * 0.13, 200)).toBe(false);
    expect(isRed(b, 100 + 200 * (1 / 6 + 0.05), 200)).toBe(true);
  });

  it("[F-SLIDES-11] spin and grow/shrink emphases keep their end state", async () => {
    // A wide bar spun by 90° stands upright once the effect is over
    const spin = await animated(effect(7, "emph", 8, 0, 500, '<p:animRot by="5400000"><p:cBhvr><p:cTn id="9" dur="500"/><p:tgtEl><p:spTgt spid="7"/></p:tgtEl></p:cBhvr></p:animRot>'), 300, 60);
    const before = await spin.render({ slide: 0, scale: 1 });
    expect(isRed(before, 250, 70)).toBe(false);
    const after = await frameAt(spin, 10_000);
    expect(isRed(after, 250, 70)).toBe(true);
    // Grow/Shrink to 150 % covers points just outside the original square
    const grow = await animated(effect(7, "emph", 6, 0, 500, '<p:animScale><p:cBhvr><p:cTn id="9" dur="500"/><p:tgtEl><p:spTgt spid="7"/></p:tgtEl></p:cBhvr><p:by x="150000" y="150000"/></p:animScale>'));
    expect(isRed(await frameAt(grow, 10_000), 310, 200)).toBe(true);
    expect(isRed(await grow.render({ slide: 0, scale: 1 }), 310, 200)).toBe(false);
  });

  it("[F-SLIDES-11] peek in slides the shape into its own box", async () => {
    const h = await animated(effect(7, "entr", 12, 4, 1000));
    const b = await frameAt(h, 500);
    // From the bottom: the top half of the box is still empty, the bottom half shows the shape's top
    expect(isRed(b, 200, 150)).toBe(false);
    expect(isRed(b, 200, 250)).toBe(true);
    // Nothing is drawn below the box
    expect(isRed(b, 200, 320)).toBe(false);
  });

  it("[F-SLIDES-11] colour emphases mix the fill towards their colour and keep it", async () => {
    const clr = '<p:animClr clrSpc="rgb"><p:cBhvr><p:cTn id="9" dur="1000"/><p:tgtEl><p:spTgt spid="7"/></p:tgtEl><p:attrNameLst><p:attrName>fillcolor</p:attrName></p:attrNameLst></p:cBhvr><p:to><a:srgbClr val="0000FF"/></p:to></p:animClr>';
    const h = await animated(effect(7, "emph", 1, 2, 1000, clr));
    // Half-way: red and blue mixed half and half
    const [r, g, b] = pixel(await frameAt(h, 500), 200, 200);
    expect(Math.abs(r - 128)).toBeLessThan(4);
    expect(g).toBeLessThan(4);
    expect(Math.abs(b - 128)).toBeLessThan(4);
    // Finished: the new colour stays
    expect(pixel(await frameAt(h, 10_000), 200, 200).slice(0, 3)).toEqual([0, 0, 255]);
    // Darken (24) ends 40 % towards black; desaturate (25) ends grey
    expect(pixel(await frameAt(await animated(effect(7, "emph", 24, 0, 500)), 10_000), 200, 200).slice(0, 3)).toEqual([153, 0, 0]);
    const [gr, gg, gb] = pixel(await frameAt(await animated(effect(7, "emph", 25, 0, 500)), 10_000), 200, 200);
    expect(gr).toBe(gg);
    expect(gg).toBe(gb);
    // The normal view is untouched
    expect(isRed(await h.render({ slide: 0, scale: 1 }), 200, 200)).toBe(true);
  });

  it("[F-SLIDES-11] motion paths move the shape along its path and leave it there", async () => {
    const path = '<p:animMotion origin="layout" path="M 0 0 L 0.25 0 E" pathEditMode="relative"><p:cBhvr><p:cTn id="9" dur="1000"/><p:tgtEl><p:spTgt spid="7"/></p:tgtEl></p:cBhvr></p:animMotion>';
    const h = await animated(effect(7, "path", 64, 0, 1000, path));
    // A quarter of the 720 pt slide width is 180 pt: the square ends at x 280..480
    const end = await frameAt(h, 10_000);
    expect(isRed(end, 150, 200)).toBe(false);
    expect(isRed(end, 450, 200)).toBe(true);
    // Half-way (smoothstep 0.5 → 90 pt): x 190..390
    const mid = await frameAt(h, 500);
    expect(isRed(mid, 150, 200)).toBe(false);
    expect(isRed(mid, 380, 200)).toBe(true);
    expect(isRed(mid, 400, 200)).toBe(false);
  });

  it("[F-SLIDES-11] parses motion path syntax by arc length", () => {
    // Two equal legs: half-way is the corner; relative commands and curves end where they say
    const p = parseMotionPath("M 0 0 L 0.25 0 L 0.25 0.25 E");
    expect(motionAt(p, 0.5)).toEqual([0.25, 0]);
    expect(motionAt(p, 1)).toEqual([0.25, 0.25]);
    const q = parseMotionPath("m 0 0 l 0.1 0 c 0 0.1 0 0.1 0 0.2 z");
    expect(motionAt(q, 1)).toEqual([0, 0]);
    const c = parseMotionPath("M0,0C0.1,0,0.2,0.1,0.2,0.2E");
    const [cx, cy] = motionAt(c, 1);
    expect(cx).toBeCloseTo(0.2, 6);
    expect(cy).toBeCloseTo(0.2, 6);
    // Garbage yields what was read before it; an empty path stays put
    expect(motionAt(parseMotionPath("M 0 0 L 0.1 0 L 0.3 x"), 1)).toEqual([0.1, 0]);
    expect(motionAt(parseMotionPath(""), 0.7)).toEqual([0, 0]);
  });

  it("[F-SLIDES-12] transitions follow their direction and orientation options", () => {
    const red = solid(40, 20, [255, 0, 0]), blue = solid(40, 20, [0, 0, 255]);
    // Push up: the new slide comes in from the bottom
    const push = compositeTransition("push", red, blue, 0.5, "u");
    expect(pixel(push, 20, 3)[0]).toBe(255);
    expect(pixel(push, 20, 17)[2]).toBe(255);
    // Vertical split out: the centre columns first
    const split = compositeTransition("split", red, blue, 0.5, "vert-out");
    expect(pixel(split, 20, 10)[2]).toBe(255);
    expect(pixel(split, 2, 10)[0]).toBe(255);
    // Horizontal split in: the top and bottom rows first
    const splitIn = compositeTransition("split", red, blue, 0.5, "horz-in");
    expect(pixel(splitIn, 20, 1)[2]).toBe(255);
    expect(pixel(splitIn, 20, 10)[0]).toBe(255);
    // Fade through black is black half-way
    expect(pixel(compositeTransition("fade", red, blue, 0.5, "throughBlack"), 20, 10).slice(0, 3)).toEqual([0, 0, 0]);
    // Circle: the centre is new, the corner still old
    const circle = compositeTransition("circle", red, blue, 0.4);
    expect(pixel(circle, 20, 10)[2]).toBe(255);
    expect(pixel(circle, 0, 0)[0]).toBe(255);
    // Cover from the right: the left part is still the old slide
    const cover = compositeTransition("cover", red, blue, 0.5, "l");
    expect(pixel(cover, 5, 10)[0]).toBe(255);
    expect(pixel(cover, 35, 10)[2]).toBe(255);
  });

  it("[F-SLIDES-12] draws 3-D transitions from projected layers", () => {
    const red = solid(160, 90, [255, 0, 0]), blue = solid(160, 90, [0, 0, 255]);
    const mid = (b: Bitmap): [number, number, number] => { const [r, g, bl] = pixel(b, 80, 45); return [r, g, bl]; };
    // Every 3-D kind starts on the old slide and ends on the new one
    for (const [kind, opt] of [["flip", "r"], ["prism", "l"], ["prism", "u-inverted"], ["prism", "content"], ["gallery", "l"], ["conveyor", "r"], ["switch", "r"], ["doors", "horz"], ["window", "vert"], ["ferris", "l"], ["flythrough", "out-bounce"], ["fallOver", ""], ["drape", "invX"], ["curtains", ""], ["wind", ""], ["prestige", ""]] as const) {
      expect([kind, mid(compositeTransition(kind, red, blue, 0, opt))]).toEqual([kind, [255, 0, 0]]);
      expect([kind, mid(compositeTransition(kind, red, blue, 1, opt))]).toEqual([kind, [0, 0, 255]]);
    }
    // Flip a quarter of the way: the card has turned and moved back, so black shows at the left and right edges
    const f = compositeTransition("flip", red, blue, 0.3, "r");
    // (the turned card is shaded a little)
    expect(isRed(f, 80, 45)).toBe(true);
    expect(pixel(f, 1, 45).slice(0, 3)).toEqual([0, 0, 0]);
    // After the flip the new slide reads the right way round (its green left half stays on the left)
    const two = solid(160, 90, [0, 0, 255]);
    for (let y = 0; y < 90; y++) for (let x = 0; x < 80; x++) { const o = (y * 160 + x) * 4; two.rgba[o] = 0; two.rgba[o + 1] = 255; two.rgba[o + 2] = 0; }
    const late = compositeTransition("flip", red, two, 0.9, "r");
    expect(pixel(late, 60, 45)[1]).toBeGreaterThan(150);
    expect(pixel(late, 100, 45)[2]).toBeGreaterThan(150);
    // Cube half-way: both faces show, the old one on the side it turns towards
    const cube = compositeTransition("prism", red, blue, 0.5, "l");
    expect(pixel(cube, 30, 45)[0]).toBeGreaterThan(100);
    expect(pixel(cube, 130, 45)[2]).toBeGreaterThan(100);
  });

  it("[F-SLIDES-12] reads the 3-D transition variants", async () => {
    // One slide per variant: a p14 prism and a p15 preset
    const P14 = 'xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main"', P15 = 'xmlns:p15="http://schemas.microsoft.com/office/powerpoint/2012/main"';
    const h = await deck(pptxOf([
      { tree: rectShape(2, 0, 0, 720 * EMU, 540 * EMU, "FF0000"), transition: `<p:transition><p14:prism ${P14} dir="u" isContent="1" isInverted="1"/></p:transition>` },
      { tree: rectShape(2, 0, 0, 720 * EMU, 540 * EMU, "0000FF"), transition: `<p:transition><p15:prstTrans ${P15} prst="fallOver" invX="1"/></p:transition>` },
    ]));
    // Orbit (content + inverted prism) upwards, and the right-hand fall over
    expect(h.slideInfo(0).transition).toMatchObject({ type: "prism", option: "u-content-inverted" });
    expect(h.slideInfo(1).transition).toMatchObject({ type: "fallOver", option: "invX" });
  });

  it("[F-SLIDES-12] morphs matched shapes from their old box to their new one", async () => {
    // Slide 1: a red square S7 at (100, 100); slide 2: S7 blue at (400, 300) and 200 pt wide, plus a new green S9
    const morph = '<p:transition spd="slow"><p159:morph xmlns:p159="http://schemas.microsoft.com/office/powerpoint/2015/09/main" option="byObject"/></p:transition>';
    const h = await deck(pptxOf([
      { tree: rectShape(7, 100 * EMU, 100 * EMU, 100 * EMU, 100 * EMU, "FF0000") },
      { tree: rectShape(7, 400 * EMU, 300 * EMU, 200 * EMU, 100 * EMU, "0000FF") + rectShape(9, 50 * EMU, 400 * EMU, 100 * EMU, 100 * EMU, "00FF00"), transition: morph },
    ]));
    h.show.start();
    h.show.next();
    // Half-way: the square is between its boxes (centre 375, 250, 150 pt wide), in neither end position
    const b = await h.show.frame(500, 1);
    const [r, , bl] = pixel(b, 375, 250);
    expect(r + bl).toBeGreaterThan(200);
    expect(pixel(b, 120, 120).slice(0, 3)).toEqual([255, 255, 255]);
    expect(pixel(b, 580, 380).slice(0, 3)).toEqual([255, 255, 255]);
    // The unmatched new shape fades in: half green
    const [gr, gg] = pixel(b, 100, 450);
    expect(gg).toBe(255);
    expect(gr).toBeGreaterThan(80);
    expect(gr).toBeLessThan(180);
    // At the start the old slide, near the end the new one
    expect(isRed(await h.show.frame(0, 1), 150, 150)).toBe(true);
    expect(pixel(await h.show.frame(999, 1), 500, 350)[2]).toBeGreaterThan(240);
  });

  it("[F-SLIDES-12] reads transition options and plays them in the show", async () => {
    // A red slide, then a blue slide entered with a slow vertical "split out"
    const h = await deck(pptxOf([
      { tree: rectShape(2, 0, 0, 720 * EMU, 540 * EMU, "FF0000") },
      { tree: rectShape(2, 0, 0, 720 * EMU, 540 * EMU, "0000FF"), transition: '<p:transition spd="slow"><p:split orient="vert" dir="out"/></p:transition>' },
    ]));
    expect(h.slideInfo(1).transition).toMatchObject({ type: "split", option: "vert-out", durationMs: 1000 });
    // Move from slide 1 to slide 2 and sample the transition half-way
    h.show.start();
    h.show.next();
    const b = await h.show.frame(500, 0.25);
    // Half-way through the split: blue in the middle, red at the left edge
    expect(pixel(b, 90, 67)[2]).toBeGreaterThan(200);
    expect(pixel(b, 3, 67)[0]).toBeGreaterThan(200);
  });

  it("[F-SLIDES-16] draws outer shadows offset, blurred and translucent", async () => {
    // A white square with a 50 % black shadow 12 pt away towards the bottom-right, 6 pt blur
    const sp = rectShape(3, 100 * EMU, 100 * EMU, 100 * EMU, 100 * EMU, "FFFFFF").replace("</a:solidFill></p:spPr>", `</a:solidFill><a:effectLst><a:outerShdw blurRad="${6 * EMU}" dist="${12 * EMU}" dir="2700000"><a:srgbClr val="000000"><a:alpha val="50000"/></a:srgbClr></a:outerShdw></a:effectLst></p:spPr>`);
    const h = await deck(pptxOf([{ tree: sp }]));
    const b = await h.render({ slide: 0, scale: 1 });
    // Inside the shadow's core (below-right of the square): about half grey
    const [r] = pixel(b, 190 + 8, 195 + 8);
    expect(r).toBeGreaterThan(80);
    expect(r).toBeLessThan(200);
    // The square itself stays white on top; far away the slide is untouched
    expect(pixel(b, 150, 150)[0]).toBe(255);
    expect(pixel(b, 300, 300)[0]).toBe(255);
    // The blur makes the shadow edge soft: grey fades out over several pixels
    const edge = [0, 2, 4, 6].map((d) => pixel(b, 150, 100 + 100 + 12 + d - 3)[0]);
    expect(edge[0]! < edge[3]!).toBe(true);
    expect(h.warnings.find((w) => w.code === "effect-not-drawn")).toBeUndefined();
  });

  it("[F-SLIDES-16] draws glow, soft edges and reflections", async () => {
    /** A red 200 pt square at (100, 100) pt with the given effect list. */
    const withFx = (fx: string): Promise<SlidesHandle> => deck(pptxOf([{ tree: rectShape(3, 100 * EMU, 100 * EMU, 200 * EMU, 200 * EMU, "FF0000").replace("</a:solidFill></p:spPr>", `</a:solidFill><a:effectLst>${fx}</a:effectLst></p:spPr>`) }]));
    // Glow of 12 pt in blue: blue just outside the square, gone 20 pt out, the square still red
    const glow = await withFx(`<a:glow rad="${12 * EMU}"><a:srgbClr val="0000FF"/></a:glow>`);
    const g = await glow.render({ slide: 0, scale: 1 });
    const [gr, , gb] = pixel(g, 303, 200);
    expect(gb).toBeGreaterThan(200);
    expect(gr).toBeLessThan(160);
    expect(pixel(g, 322, 200).slice(0, 3)).toEqual([255, 255, 255]);
    expect(isRed(g, 200, 200)).toBe(true);
    // Soft edges of 20 pt: nearly white on the outline, full red well inside
    const soft = await (await withFx(`<a:softEdge rad="${20 * EMU}"/>`)).render({ slide: 0, scale: 1 });
    expect(pixel(soft, 101, 200)[1]).toBeGreaterThan(200);
    expect(isRed(soft, 200, 200)).toBe(true);
    const mid = pixel(soft, 110, 200)[1];
    expect(mid).toBeGreaterThan(20);
    expect(mid).toBeLessThan(230);
    // Reflection at 50 % fading to nothing over its height: pink just below the square, white far below
    const refl = await withFx('<a:reflection stA="50000" endA="0" endPos="100000" dist="0" dir="5400000" sy="-100000" algn="bl" rotWithShape="0"/>');
    const rb = await refl.render({ slide: 0, scale: 1 });
    const [rr, rg] = pixel(rb, 200, 303);
    expect(rr).toBeGreaterThan(240);
    expect(rg).toBeGreaterThan(100);
    expect(rg).toBeLessThan(160);
    expect(pixel(rb, 200, 495)[1]).toBeGreaterThan(245);
    expect(isRed(rb, 200, 200)).toBe(true);
    // A blurred reflection spreads past its sides; the sharp one does not
    const blurred = await (await withFx(`<a:reflection blurRad="${8 * EMU}" stA="50000" endA="0" endPos="100000" sy="-100000"/>`)).render({ slide: 0, scale: 1 });
    expect(pixel(blurred, 97, 320)[1]).toBeLessThan(252);
    expect(pixel(rb, 97, 320)[1]).toBe(255);
    // None of these is reported as an effect that is not drawn
    for (const h of [glow, refl]) expect(h.warnings.find((w) => w.code === "effect-not-drawn")).toBeUndefined();
  });

  it("[F-SLIDES-17] draws SmartArt from its saved drawing, as one shape", async () => {
    const frame = `<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Diagram"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="${100 * EMU}" y="${100 * EMU}"/><a:ext cx="${300 * EMU}" cy="${200 * EMU}"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:relIds xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" r:dm="rId2" r:lo="rId3" r:qs="rId4" r:cs="rId5"/></a:graphicData></a:graphic></p:graphicFrame>`;
    const data = `<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" ${P_NS}><dgm:ptLst/><dgm:extLst><a:ext uri="x"><dsp:dataModelExt xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" relId="rId6"/></a:ext></dgm:extLst></dgm:dataModel>`;
    const drawing = `<dsp:drawing xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" ${P_NS}><dsp:spTree><dsp:nvGrpSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr/><dsp:sp modelId="{1}"><dsp:nvSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm><a:off x="${20 * EMU}" y="${20 * EMU}"/><a:ext cx="${100 * EMU}" cy="${60 * EMU}"/></a:xfrm><a:prstGeom prst="roundRect"/><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></dsp:spPr><dsp:txBody><a:bodyPr anchor="ctr"/><a:p><a:r><a:rPr sz="1400"/><a:t>Step one</a:t></a:r></a:p></dsp:txBody></dsp:sp></dsp:spTree></dsp:drawing>`;
    const h = await deck(pptxOf([{
      tree: frame,
      rels: [["rId2", "diagramData", "../diagrams/data1.xml"], ["rId6", "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing", "../diagrams/drawing1.xml"]],
      parts: { "ppt/diagrams/data1.xml": data, "ppt/diagrams/drawing1.xml": drawing },
    }]));
    const b = await h.render({ slide: 0, scale: 1 });
    // The diagram's shape sits at frame offset + its own offset; its text is in the text layer
    expect(isRed(b, 100 + 20 + 50, 100 + 20 + 5)).toBe(true);
    expect(h.textRuns(0).map((r) => r.text)).toContain("Step one");
    // One hit area: the frame
    expect(h.hitTest(0, { x: 170, y: 125 })?.shapeId).toBe(4);
    expect(h.warnings.find((w) => w.code === "object-not-drawn")).toBeUndefined();
  });
});

describe("slide-show transitions draw each slide once", () => {
  /** Two slides that each draw a picture (so a draw is observable through the picture cache); slide 2 fades, pushes or wipes in. */
  const transitionDeck = (inner: string): Uint8Array => {
    // Both slides carry the same small PNG, so every slide draw goes through the picture cache once
    const pic = (id: number): string => `<p:pic><p:nvPicPr><p:cNvPr id="${id}" name="Pic"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/></p:blipFill><p:spPr><a:xfrm><a:off x="${100 * EMU}" y="${100 * EMU}"/><a:ext cx="${200 * EMU}" cy="${200 * EMU}"/></a:xfrm></p:spPr></p:pic>`;
    const shared = { rels: [["rId2", "image", "../media/p.png"]] as const, parts: { "ppt/media/p.png": PNG } };
    return pptxOf([
      { tree: rectShape(5, 0, 0, 300 * EMU, 300 * EMU, "2255CC") + pic(6), ...shared },
      { tree: rectShape(5, 200 * EMU, 100 * EMU, 400 * EMU, 300 * EMU, "CC5522") + pic(6), transition: `<p:transition dur="800">${inner}</p:transition>`, ...shared },
    ]);
  };
  /** SHA-256 of bytes (short). */
  const sha = (b: Uint8Array): string => createHash("sha256").update(b).digest("hex").slice(0, 16);
  const KINDS: readonly (readonly [string, string])[] = [["fade", "<p:fade/>"], ["push", '<p:push dir="l"/>'], ["wipe", '<p:wipe dir="r"/>'], ["circle", "<p:circle/>"]];

  it("[F-PERF-06] every frame of a fade, push, wipe and circle equals the frame an uncached controller draws, and the two slides are drawn once", async () => {
    for (const [name, inner] of KINDS) {
      const bytes = transitionDeck(inner);
      const cached = countingSlides(bytes);
      cached.handle.show.start();
      const step = cached.handle.show.next()!;
      const duration = step.transition!.durationMs;
      expect(step.transition?.type, name).toBe(name);
      // Frames over the transition, on one controller: the cache fills on the first and serves the rest
      const fractions = [0, 0.25, 0.5, 0.75, 0.99];
      const frames: Bitmap[] = [];
      for (const f of fractions) frames.push(await cached.handle.show.frame(f * duration, 1));
      // Two slides, one picture each, drawn once for the whole transition (before the change: twice per frame)
      expect(cached.images.draws, `${name}: slide draws`).toBe(2);
      // A fresh controller per frame has nothing cached: its pixels are the reference
      for (const [i, f] of fractions.entries()) {
        const fresh = countingSlides(bytes);
        fresh.handle.show.start(); fresh.handle.show.next();
        const reference = await fresh.handle.show.frame(f * duration, 1);
        expect(sha(frames[i]!.rgba), `${name} at ${f}`).toBe(sha(reference.rgba));
      }
    }
  });

  it("[F-PERF-06] a step change, another scale and the end of the transition all drop the cached pair", async () => {
    const h = countingSlides(transitionDeck("<p:fade/>"));
    h.handle.show.start(); h.handle.show.next();
    const first = await h.handle.show.frame(200, 1);
    expect(h.images.draws).toBe(2);
    // A different scale is a different pair: both slides are drawn again at that size
    const small = await h.handle.show.frame(200, 0.5);
    expect(h.images.draws).toBe(4);
    expect(small.width).toBeLessThan(first.width);
    // Going back and entering again rebuilds the pair (the step changed in between) and gives the same pixels
    h.handle.show.previous(); h.handle.show.next();
    const again = await h.handle.show.frame(200, 1);
    expect(h.images.draws).toBe(6);
    expect(sha(again.rgba)).toBe(sha(first.rgba));
    // The settled frame after the transition is not a composite, and it releases the pair
    const settled = await h.handle.show.frame(900, 1);
    expect(settled.width).toBe(first.width);
  });

  it("[F-PERF-06] compositing never writes into the two bitmaps it is given", () => {
    // The cache hands the same two bitmaps to every frame, so a writer would corrupt the next frame
    const a = solid(40, 30, [200, 20, 20]), b = solid(40, 30, [20, 20, 200]);
    for (const type of ["fade", "push", "wipe", "circle", "flash", "split", "checker", "zoom", "cube", "flip"]) {
      const before = [sha(a.rgba), sha(b.rgba)];
      compositeTransition(type, a, b, 0.4, "");
      expect([sha(a.rgba), sha(b.rgba)], type).toEqual(before);
    }
  });

  it("[F-PERF-06] every kind of transition composites the bytes of the per-pixel compositor, for every option and progress", () => {
    // Positional kinds, kinds drawn from layers (3-D), kinds the compositor does not know (they fade), and the options that steer them
    const types = ["cut", "fade", "flash", "push", "pan", "cover", "pull", "uncover", "reveal", "wipe", "split", "circle", "diamond", "plus", "zoom", "newsflash", "wheel", "clock", "wedge", "blinds", "checker", "comb", "strips", "randomBar", "dissolve", "glitter", "shred", "cube", "flip", "ripple", "vortex", "honeycomb", "doors", "window", "ferris", "gallery", "conveyor", "rotate", "orbit", "flythrough", "unknownKind", ""];
    const options = ["", "l", "r", "u", "d", "lu", "rd", "ru", "ld", "horz", "vert", "in", "out", "horzin", "vertout", "throughBlack", "2", "8", "counterClockwise", "wedge"];
    const progress = [0, 0.04, 0.25, 0.5, 0.77, 0.99, 1, -0.5, 1.5, Number.NaN];
    let n = 0;
    for (const type of types) for (const option of options) {
      // A different small bitmap for each combination, so a mix-up between the two frames or two pixels shows
      const next = ((): (() => number) => { let r = (++n * 2654435761) >>> 0 || 1; return () => { r ^= r << 13; r >>>= 0; r ^= r >>> 17; r ^= r << 5; r >>>= 0; return r / 4294967296; }; })();
      const w = 1 + Math.floor(next() * 23), h = 1 + Math.floor(next() * 23);
      const frame = (fw: number, fh: number): Bitmap => ({ width: fw, height: fh, rgba: Uint8Array.from({ length: fw * fh * 4 }, (_, i) => (i % 4 === 3 ? (next() < 0.9 ? 255 : Math.floor(next() * 256)) : Math.floor(next() * 256))) });
      const to = frame(w, h);
      // One combination in eight has a `from` of another size, and one in eleven a misaligned or short buffer (hostile inputs)
      const from = n % 8 === 0 ? frame(1 + Math.floor(next() * 23), 1 + Math.floor(next() * 23)) : frame(w, h);
      const odd = n % 11 === 0 ? { width: w, height: h, rgba: new Uint8Array(from.rgba.length + 1).subarray(1) } : n % 13 === 0 ? { width: from.width, height: from.height, rgba: from.rgba.subarray(0, Math.floor(from.rgba.length / 2)) } : from;
      if (odd !== from && odd.rgba.length === from.rgba.length) odd.rgba.set(from.rgba);
      for (const p of progress) {
        const got = compositeTransition(type, odd, to, p, option), want = compositeTransitionReference(type, odd, to, p, option);
        expect([got.width, got.height], `${type} ${option} ${p}`).toEqual([want.width, want.height]);
        // Native comparison; only a mismatch pays for the readable diff
        if (Buffer.compare(Buffer.from(got.rgba), Buffer.from(want.rgba)) !== 0) expect(got.rgba, `${type} "${option}" at ${p} (${w}x${h}, case ${n})`).toEqual(want.rgba);
      }
    }
  }, 120_000);
});
