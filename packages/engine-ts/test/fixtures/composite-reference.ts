// The transition compositor exactly as it was before performance round 3 (the show-frame work of N-3), kept as the REFERENCE of
// the differential test in slides-effects.test.ts (plan id F-PERF-06): the faster compositor must give these bytes for every kind
// of transition. Do not tidy this file: its whole value is that it does not change. Test-only; nothing here ships.
import type { Bitmap } from "@viewdocs/core";
import { composite3d } from "../../src/slides/transition3d.js";

/** Movement vector of a direction option. */
function vec(option: string | undefined, fallback: string): [number, number] {
  const o = option || fallback;
  return [o.includes("l") ? -1 : o.includes("r") ? 1 : 0, o.includes("u") ? -1 : o.includes("d") ? 1 : 0];
}

/** Deterministic hash of a cell index to 0..1. */
function hash01(i: number, j = 0): number {
  let hv = (Math.imul(i | 0, 73856093) ^ Math.imul(j | 0, 19349663)) >>> 0;
  hv = Math.imul(hv ^ (hv >>> 13), 0x5bd1e995) >>> 0;
  return ((hv ^ (hv >>> 15)) >>> 0) / 4294967296;
}

/** The old compositor. */
export function compositeTransitionReference(type: string, from: Bitmap, to: Bitmap, p: number, option?: string): Bitmap {
  // 3-D transitions are drawn from projected layers
  const layered = composite3d(type, option ?? "", from, to, p);
  if (layered) return layered;
  // Composite two equal-size bitmaps at progress k (0 = from, 1 = to)
  const w = to.width, h = to.height;
  const out = new Uint8Array(w * h * 4);
  const k = Math.min(1, Math.max(0, p));
  const opt = option ?? "";
  // Copy one pixel of a source bitmap (or black/white for fades through a colour); outside the bitmap is black
  const put = (b: Bitmap | "black" | "white", x: number, y: number, o: number): void => {
    // Fades through black or white use a constant colour instead of a bitmap
    if (b === "black" || b === "white") { const v = b === "black" ? 0 : 255; out[o] = v; out[o + 1] = v; out[o + 2] = v; out[o + 3] = 255; return; }
    // Outside the source bitmap (sliding transitions) shows black
    if (x < 0 || y < 0 || x >= b.width || y >= b.height) { out[o] = 0; out[o + 1] = 0; out[o + 2] = 0; out[o + 3] = 255; return; }
    const i = (y * b.width + x) * 4;
    out[o] = b.rgba[i]!; out[o + 1] = b.rgba[i + 1]!; out[o + 2] = b.rgba[i + 2]!; out[o + 3] = b.rgba[i + 3]!;
  };
  // Mix two sources pixel-wise at weight f
  const mixAt = (a: Bitmap | "black" | "white", b: Bitmap | "black" | "white", f: number, x: number, y: number, o: number): void => {
    // Read the first source, keep it, read the second, then blend channel by channel
    put(a, x, y, o);
    const r0 = out[o]!, g0 = out[o + 1]!, b0 = out[o + 2]!, a0 = out[o + 3]!;
    put(b, x, y, o);
    out[o] = Math.round(r0 * (1 - f) + out[o]! * f); out[o + 1] = Math.round(g0 * (1 - f) + out[o + 1]! * f);
    out[o + 2] = Math.round(b0 * (1 - f) + out[o + 2]! * f); out[o + 3] = Math.round(a0 * (1 - f) + out[o + 3]! * f);
  };
  const [vx, vy] = vec(opt, "l");
  const cx = w / 2, cy = h / 2;
  const black = opt.includes("throughBlack");
  // Per pixel: pick (or mix) a source by the transition's geometry
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const o = (y * w + x) * 4;
    const u = x / w, v = y / h, dx = (x - cx) / cx, dy = (y - cy) / cy;
    switch (type) {
      case "cut": if (black && k < 1) put(k < 0.5 ? from : "black", x, y, o); else put(k < 1 ? from : to, x, y, o); break;
      case "fade": if (black) { if (k < 0.5) mixAt(from, "black", k * 2, x, y, o); else mixAt("black", to, k * 2 - 1, x, y, o); } else mixAt(from, to, k, x, y, o); break;
      case "flash": if (k < 0.5) mixAt(from, "white", k * 2, x, y, o); else mixAt("white", to, k * 2 - 1, x, y, o); break;
      // Push and pan: both slides travel together in the movement direction
      case "push": case "pan": {
        const ox = Math.round(vx * k * w), oy = Math.round(vy * k * h);
        const fx = x - ox, fy = y - oy;
        if (fx >= 0 && fx < w && fy >= 0 && fy < h) put(from, fx, fy, o); else put(to, x - ox + vx * w, y - oy + vy * h, o);
        break;
      }
      // Cover: the new slide travels in over the old one
      case "cover": {
        const tx = x - Math.round(vx * (k - 1) * w), ty = y - Math.round(vy * (k - 1) * h);
        if (tx >= 0 && tx < w && ty >= 0 && ty < h) put(to, tx, ty, o); else put(from, x, y, o);
        break;
      }
      // Uncover/pull and reveal: the old slide travels away, uncovering the new one
      case "pull": case "uncover": case "reveal": {
        const fx = x - Math.round(vx * k * w), fy = y - Math.round(vy * k * h);
        if (fx >= 0 && fx < w && fy >= 0 && fy < h) put(from, fx, fy, o); else put(to, x, y, o);
        break;
      }
      // Wipe: an edge sweeps in the movement direction (diagonals sweep along both axes)
      case "wipe": {
        const [wx, wy] = vec(opt, "l");
        const along = (wx ? (wx > 0 ? u : 1 - u) : 0) + (wy ? (wy > 0 ? v : 1 - v) : 0);
        put(along / (Math.abs(wx) + Math.abs(wy) || 1) <= k ? to : from, x, y, o);
        break;
      }
      // Split: "vert"/"horz" orientation, opening "out" from the centre or closing "in" from the edges
      case "split": {
        const vert = !opt.includes("horz"), r = vert ? Math.abs(dx) : Math.abs(dy);
        put((opt.includes("in") ? r >= 1 - k : r <= k) ? to : from, x, y, o);
        break;
      }
      case "circle": put(Math.hypot(dx, dy) / Math.SQRT2 <= k ? to : from, x, y, o); break;
      case "diamond": put((Math.abs(dx) + Math.abs(dy)) / 2 <= k ? to : from, x, y, o); break;
      case "plus": put(Math.min(Math.abs(dx), Math.abs(dy)) <= k ? to : from, x, y, o); break;
      case "zoom": case "newsflash": {
        // "in": the new slide grows from the centre; "out": the old slide shrinks away
        if (opt.includes("out")) { const s = Math.max(0.001, 1 - k), sx = Math.round(cx + (x - cx) / s), sy = Math.round(cy + (y - cy) / s); if (sx >= 0 && sx < w && sy >= 0 && sy < h) put(from, sx, sy, o); else put(to, x, y, o); }
        else { const s = Math.max(0.001, k), sx = Math.round(cx + (x - cx) / s), sy = Math.round(cy + (y - cy) / s); if (sx >= 0 && sx < w && sy >= 0 && sy < h) put(to, sx, sy, o); else put(from, x, y, o); }
        break;
      }
      case "wheel": case "clock": case "wedge": {
        // Angle clockwise from 12 o'clock (counter-clockwise when asked); wedges open both ways
        let a = (Math.atan2(x - cx, cy - y) / (2 * Math.PI) + 1) % 1;
        if (opt.includes("counterClockwise")) a = 1 - a;
        if (type === "wedge" || opt.includes("wedge")) { put(Math.min(a, 1 - a) * 2 <= k ? to : from, x, y, o); break; }
        const spokes = Math.max(1, Math.min(8, Number(/\d+/.exec(opt)?.[0] ?? 1)));
        put(((a * spokes) % 1) <= k ? to : from, x, y, o);
        break;
      }
      case "blinds": put(((opt.includes("horz") ? v : u) * 6) % 1 <= k ? to : from, x, y, o); break;
      case "checker": {
        // Squares advance across (horz) or down (vert); alternate rows start half a square later
        const vert = opt.includes("vert"), along = vert ? v : u, across = vert ? u : v;
        put(((along * 8 + (Math.floor(across * 8) % 2) * 0.5) % 1) / 1.5 <= k ? to : from, x, y, o);
        break;
      }
      case "comb": {
        // Alternate bands slide in from opposite sides
        const vert = opt.includes("vert"), band = Math.floor((vert ? u : v) * 8), even = band % 2 === 0;
        const along = vert ? v : u;
        put((even ? along : 1 - along) <= k ? to : from, x, y, o);
        break;
      }
      case "strips": {
        // Diagonal sweep towards the named corner
        const [sx2, sy2] = vec(opt, "rd");
        put(((sx2 >= 0 ? u : 1 - u) + (sy2 >= 0 ? v : 1 - v)) / 2 <= k ? to : from, x, y, o);
        break;
      }
      case "randomBar": put(hash01(Math.floor((opt.includes("horz") ? v : u) * 240)) <= k ? to : from, x, y, o); break;
      case "dissolve": case "glitter": case "shred": put(hash01(Math.floor(u * 64), Math.floor(v * 48)) <= k ? to : from, x, y, o); break;
      // Fade (smoothly), the 3-D transitions not drawn from layers (ripple, vortex, honeycomb, …) and unknown ones
      default: mixAt(from, to, k, x, y, o);
    }
  }
  return { width: w, height: h, rgba: out };
}
