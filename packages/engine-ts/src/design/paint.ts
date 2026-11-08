// Paints of fills and strokes as display-list paints: gradients through the unit handle frame of the node's box (from, to, width), sampled by a
// lookup table; solid colours fold their alpha into the op's alpha.
// Engine: $FIGCRAFT render::paint (prepare, handle_frame: (0,0) → from, (1,0) → to, (0,1) → width), color::sample_sorted.

import type { FunctionShading } from "../pdf/display.js";
import type { DColor, DPaint } from "./model.js";

/** Entries of a gradient's colour table. */
const LUT = 1024;

/** The colour (r, g, b 0..255, alpha 0..1) of a gradient at `t`: stops sorted by position, the ends hold. */
function sample(stops: readonly { readonly pos: number; readonly color: DColor }[], t: number): readonly [number, number, number, number] {
  const first = stops[0], last = stops[stops.length - 1];
  // Return early for the degenerate or already-answered case
  if (!first || !last) return [0, 0, 0, 0];
  if (t <= first.pos) return [first.color.r * 255, first.color.g * 255, first.color.b * 255, first.color.a];
  if (t >= last.pos) return [last.color.r * 255, last.color.g * 255, last.color.b * 255, last.color.a];
  // The pair of neighbouring stops around t, mixed channel by channel
  for (let i = 0; i + 1 < stops.length; i++) {
    const a = stops[i]!, b = stops[i + 1]!;
    if (t <= b.pos) {
      const u = (t - a.pos) / Math.max(1e-9, b.pos - a.pos);
      const m = (x: number, y: number): number => x + (y - x) * u;
      return [m(a.color.r, b.color.r) * 255, m(a.color.g, b.color.g) * 255, m(a.color.b, b.color.b) * 255, m(a.color.a, b.color.a)];
    }
  }
  return [last.color.r * 255, last.color.g * 255, last.color.b * 255, last.color.a];
}

/**
 * A shading function in the node's space (units, y down) for a gradient paint on a `w` × `h` box. `colorAt` returns the colour with the paint's
 * opacity applied; a degenerate frame (zero length handles) paints the last stop.
 */
export function gradientShading(g: Extract<DPaint, { t: "gradient" }>, w: number, h: number): FunctionShading {
  const stops = [...g.stops].sort((a, b) => a.pos - b.pos);
  // 1. A lookup table over t in 0..1 (colour and alpha with the paint's opacity)
  const lut = new Float32Array(LUT * 4);
  for (let i = 0; i < LUT; i++) { const c = sample(stops, i / (LUT - 1)); lut[i * 4] = c[0]; lut[i * 4 + 1] = c[1]; lut[i * 4 + 2] = c[2]; lut[i * 4 + 3] = c[3] * g.opacity; }
  const at = (t: number): readonly [number, number, number, number] => {
    const i = Math.min(LUT - 1, Math.max(0, Number.isFinite(t) ? Math.round(t * (LUT - 1)) : 0)) * 4;
    return [lut[i]!, lut[i + 1]!, lut[i + 2]!, lut[i + 3]!];
  };
  // 2. The handle frame: unit (u, v) = from + u · (to − from) + v · (width − from), with the handles given in fractions of the box
  const fx = g.from[0] * w, fy = g.from[1] * h, ux = g.to[0] * w - fx, uy = g.to[1] * h - fy, vx = g.width[0] * w - fx, vy = g.width[1] * h - fy;
  const det = ux * vy - uy * vx;
  if (Math.abs(det) < 1e-12) return { kind: "function", colorAt: () => at(1), bbox: undefined, background: undefined };
  const unit = (x: number, y: number): readonly [number, number] => {
    // The inverse of the frame applied to a node-space point
    const px = x - fx, py = y - fy;
    return [(px * vy - py * vx) / det, (-px * uy + py * ux) / det];
  };
  switch (g.kind) {
    case "linear": return { kind: "function", colorAt: (x, y) => at(unit(x, y)[0]), bbox: undefined, background: undefined };
    case "radial": return { kind: "function", colorAt: (x, y) => { const [u, v] = unit(x, y); return at(Math.hypot(u, v)); }, bbox: undefined, background: undefined };
    case "angular": return { kind: "function", colorAt: (x, y) => { const [u, v] = unit(x, y); return at(((Math.atan2(v, u) / (2 * Math.PI)) + 1) % 1); }, bbox: undefined, background: undefined };
    case "diamond": return { kind: "function", colorAt: (x, y) => { const [u, v] = unit(x, y); return at(Math.abs(u) + Math.abs(v)); }, bbox: undefined, background: undefined };
  }
}
