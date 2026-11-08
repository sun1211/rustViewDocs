// Gradients of vector art as shading functions: stop and midpoint sampling (padded at both ends), the fit of an unplaced
// gradient to the object's box at an angle, linear and radial geometry (aspect squash, focal point). The display list's
// `shader` paint evaluates `colorAt` per pixel through a 2048-entry lookup table.
// Engine: $VECTORCRAFT color::gradient (Gradient::sample, between(), expanded_stops, GradientGeom::{fit, radial_squash}),
// render::paint::set_paint (linear/radial with the aspect as a paint transform, a focal point as a two-point radial).

import type { FunctionShading } from "../pdf/display.js";
import { mixColors } from "./color.js";
import type { Rgb01, VGeom, VGradient, VStop } from "./model.js";

/** Entries of the colour lookup table of a gradient. */
const LUT = 2048;

/** The colour and opacity at `t` between two stops, through the first one's midpoint (`mid` maps to the half-way mix). */
function between(a: VStop, b: VStop, t: number, perceptual: boolean): readonly [Rgb01, number] {
  // 1. Position inside the span, then bent through the midpoint (the diamond on the gradient bar)
  const span = Math.max(1e-6, b.offset - a.offset);
  const u = (t - a.offset) / span;
  const m = Math.min(0.99, Math.max(0.01, a.midpoint));
  const v = u < m ? (0.5 * u) / m : 0.5 + (0.5 * (u - m)) / (1 - m);
  // 2. Colour and opacity mix independently (colour in display RGB or OKLab)
  return [mixColors(a.color, b.color, v, perceptual), a.opacity + (b.opacity - a.opacity) * v];
}

/** The gradient's colour and opacity at `t`: before the first stop and after the last the end colours hold. */
export function sampleGradient(g: VGradient, t: number): readonly [Rgb01, number] {
  // Stops sort by offset (stable, so equal offsets keep their order and make a hard edge)
  const stops = [...g.stops].sort((x, y) => x.offset - y.offset);
  const first = stops[0];
  if (!first) return [[0, 0, 0], 1];
  if (!(t > first.offset)) return [first.color, first.opacity];
  // The first pair whose end offset reaches t; past the last stop its colour holds
  for (let i = 0; i + 1 < stops.length; i++) {
    const b = stops[i + 1]!;
    if (t <= b.offset) return between(stops[i]!, b, t, g.perceptual);
  }
  const last = stops[stops.length - 1]!;
  return [last.color, last.opacity];
}

/** A lookup table of colours (r, g, b in 0..255, alpha 0..1) for t in 0..1. */
function table(g: VGradient): Float32Array {
  // 4 floats per entry
  const out = new Float32Array(LUT * 4);
  for (let i = 0; i < LUT; i++) {
    const [c, a] = sampleGradient(g, i / (LUT - 1));
    out[i * 4] = c[0] * 255; out[i * 4 + 1] = c[1] * 255; out[i * 4 + 2] = c[2] * 255; out[i * 4 + 3] = a;
  }
  return out;
}

/** The placement of a gradient fitted to a box (an unplaced gradient): linear spans the box through its centre along `angle` degrees. */
export function fitGeom(kind: VGradient["kind"], box: readonly [number, number, number, number], angle: number): VGeom {
  // 1. Direction: counter-clockwise degrees with y down, so (cos, -sin)
  const w = box[2] - box[0], h = box[3] - box[1], cx = (box[0] + box[2]) / 2, cy = (box[1] + box[3]) / 2;
  const a = (angle * Math.PI) / 180, dx = Math.cos(a), dy = -Math.sin(a);
  // 2. Radial: centred, radius half the larger side. Linear: the box corners projected on the direction cover the box
  if (kind === "radial") {
    const r = Math.max(w, h) / 2;
    return { sx: cx, sy: cy, ex: cx + dx * r, ey: cy + dy * r, aspect: 1, focal: undefined };
  }
  const half = (w * Math.abs(dx) + h * Math.abs(dy)) / 2;
  return { sx: cx - dx * half, sy: cy - dy * half, ex: cx + dx * half, ey: cy + dy * half, aspect: 1, focal: undefined };
}

/**
 * A shading function (in the object's own space) for a gradient with the given placement. Colours are r, g, b in 0..255 and
 * alpha 0..1; outside nothing is transparent (the gradient pads).
 */
export function gradientShading(g: VGradient, geom: VGeom): FunctionShading {
  const lut = table(g);
  const at = (t: number): readonly [number, number, number, number] => {
    // Clamp to the table (pad), then read the entry
    const i = Math.min(LUT - 1, Math.max(0, Number.isFinite(t) ? Math.round(t * (LUT - 1)) : 0)) * 4;
    return [lut[i]!, lut[i + 1]!, lut[i + 2]!, lut[i + 3]!];
  };
  const vx = geom.ex - geom.sx, vy = geom.ey - geom.sy;
  const len = Math.hypot(vx, vy);
  // A gradient without extent paints its last colour
  if (len < 1e-9) return { kind: "function", colorAt: () => at(1), bbox: undefined, background: undefined };
  if (g.kind !== "radial") {
    // Linear: the projection of the point on the vector, as a fraction of its length
    return { kind: "function", colorAt: (x, y) => at(((x - geom.sx) * vx + (y - geom.sy) * vy) / (len * len)), bbox: undefined, background: undefined };
  }
  // Radial: undo the squash (scale by 1/aspect across the vector), then distance from the centre over the radius; a focal point
  // moves the first stop: solve |p − f − t(c − f)| = t·r for the smallest positive t
  const ux = vx / len, uy = vy / len, aspect = Math.max(1e-3, geom.aspect);
  const local = (x: number, y: number): readonly [number, number] => {
    // Coordinates along and across the vector, the across axis stretched back
    const px = x - geom.sx, py = y - geom.sy;
    return [(px * ux + py * uy) / len, (-px * uy + py * ux) / (len * aspect)];
  };
  if (!geom.focal) return { kind: "function", colorAt: (x, y) => { const [a, b] = local(x, y); return at(Math.hypot(a, b)); }, bbox: undefined, background: undefined };
  const [fx, fy] = local(geom.focal[0], geom.focal[1]);
  // Focal point kept inside the unit circle (the reference pulls it to 0.99 of the extent)
  const fr = Math.hypot(fx, fy), k = fr > 0.99 ? 0.99 / fr : 1, f0 = fx * k, f1 = fy * k;
  return {
    kind: "function", bbox: undefined, background: undefined,
    colorAt: (x, y) => {
      // Ray from the focal point through the pixel hits the unit circle at distance d; t is |pixel − focal| / d
      const [a, b] = local(x, y);
      const dx = a - f0, dy = b - f1, dd = Math.hypot(dx, dy);
      if (dd < 1e-12) return at(0);
      const ex = dx / dd, ey = dy / dd, B = f0 * ex + f1 * ey, C = f0 * f0 + f1 * f1 - 1;
      const d = -B + Math.sqrt(Math.max(0, B * B - C));
      return at(d > 1e-12 ? dd / d : 1);
    },
  };
}
