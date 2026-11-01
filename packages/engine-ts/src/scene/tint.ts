// Colour emphases of slide shapes: recolours a scene item's paints by the shape's animation tints.
// Engine: $DECKCRAFT anim::effects emphasis (colorPulse, desaturate, darken, lighten, object/fill/line/font colour,
// complementaryColor, boldFlash) and render::renderer (the tint replaces the shape's fill).
// Deliberate difference: every paint of the shape is mixed (gradient stops, outline, text) instead of replacing the
// fill with one solid colour derived from the shape's base colour; pictures are not recoloured (as in the reference).

import { mix, rgb, toHex } from "../color.js";
import type { Paint, SceneItem, Tint } from "./scene.js";

/** A hex colour with an optional alpha byte. */
const HEXA = /^#[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?$/;

/** One colour after a tint: mixed by `f` towards the tint colour, its grey, or its complement. */
export function recolor(color: string, t: Tint): string {
  // Only hex colours are recoloured; the alpha byte is kept
  if (!HEXA.test(color)) return color;
  const base = color.slice(0, 7).toLowerCase(), alpha = color.slice(7);
  const f = Number.isFinite(t.f) ? Math.min(1, Math.max(0, t.f)) : 0;
  const [r, g, b] = rgb(base);
  // Grey keeps the luma (Rec. 601 weights); the complement inverts each channel
  const l = 0.299 * r + 0.587 * g + 0.114 * b;
  const to = t.op === "gray" ? toHex(l, l, l) : t.op === "invert" ? toHex(255 - r, 255 - g, 255 - b) : t.color && HEXA.test(t.color) ? t.color.slice(0, 7) : base;
  return `${mix(base, to, f)}${alpha}`;
}

/** The item with each paint of the named parts recoloured by the tints in order. */
export function tintItem(it: SceneItem, tints: readonly Tint[]): SceneItem {
  // A colour runs through every tint that covers its part
  const on = (part: Tint["parts"], c: string): string => tints.reduce((acc, t) => (t.parts === "all" || t.parts === part ? recolor(acc, t) : acc), c);
  // Gradients recolour each stop
  const paint = (p: Paint): Paint => (typeof p === "string" ? on("fill", p) : { ...p, stops: p.stops.map((s) => ({ ...s, color: on("fill", s.color) })) });
  switch (it.type) {
    case "rect": return { ...it, ...(it.fill !== undefined ? { fill: paint(it.fill) } : {}), ...(it.stroke !== undefined ? { stroke: on("line", it.stroke) } : {}) };
    case "path": return { ...it, ...(it.fill !== undefined ? { fill: paint(it.fill) } : {}), ...(it.stroke !== undefined ? { stroke: on("line", it.stroke) } : {}) };
    case "line": return { ...it, color: on("line", it.color) };
    case "text": return { ...it, color: on("text", it.color) };
    // Pictures keep their pixels
    case "image": return it;
  }
}
