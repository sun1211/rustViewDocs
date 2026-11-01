// Slide animations, transitions and SmartArt drawings (DeckCraft anim::effects, anim::transition, diagram fallback).
import { describe, expect, it } from "vitest";
import type { Bitmap, SlidesHandle } from "@viewdocs/core";
import { compositeTransition } from "../src/slides/anim.js";
import { openBytes, pixel } from "./helpers.js";
import { clickTiming, effect, pptxOf, rectShape } from "./fixtures/slides.js";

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

});
