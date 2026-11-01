// Animation timeline and transitions (DeckCraft anim::Timeline, ShowState; render::composite_transition).
// Shape states per click step and time; transitions composited from two slide bitmaps on the CPU.

import type { Bitmap } from "@viewdocs/core";
import type { ShapeState } from "../scene/scene.js";
import type { ClickGroup, Effect } from "./deck.js";

/** Fully visible, untransformed. */
const SHOWN: ShapeState = { visible: true, opacity: 1, dx: 0, dy: 0, scale: 1 };
const HIDDEN: ShapeState = { visible: false, opacity: 0, dx: 0, dy: 0, scale: 1 };

/** Direction of fly/wipe subtypes (Office presetSubtype bits: 1 top, 2 right, 4 bottom, 8 left). */
function dirOf(subtype: number): "top" | "right" | "bottom" | "left" {
  return subtype & 1 ? "top" : subtype & 2 ? "right" : subtype & 8 ? "left" : "bottom";
}

/** State of a shape while an entrance effect plays at progress p (0..1). Preset ids follow Office. */
function entrance(e: Effect, p: number, slideW: number, slideH: number): ShapeState {
  if (p <= 0) return HIDDEN;
  if (p >= 1) return SHOWN;
  const ease = 1 - (1 - p) * (1 - p);
  switch (e.preset) {
    case 1: return SHOWN; // Appear
    case 2: { // Fly in from the edge named by the subtype
      const d = dirOf(e.subtype);
      const off = 1 - ease;
      return { ...SHOWN, dx: d === "left" ? -slideW * off : d === "right" ? slideW * off : 0, dy: d === "top" ? -slideH * off : d === "bottom" ? slideH * off : 0 };
    }
    case 22: return { ...SHOWN, reveal: { frac: p, from: dirOf(e.subtype) === "top" ? "top" : dirOf(e.subtype) === "right" ? "right" : dirOf(e.subtype) === "bottom" ? "bottom" : "left" } }; // Wipe
    case 23: case 53: return { ...SHOWN, scale: Math.max(0.01, ease), opacity: p }; // Zoom / grow & turn
    default: return { ...SHOWN, opacity: p }; // Fade and every other entrance
  }
}

/** Exit effects mirror entrances. */
function exit(e: Effect, p: number, slideW: number, slideH: number): ShapeState {
  // Exits run the entrance backwards; the plain "appear" exit just hides
  if (p >= 1) return HIDDEN;
  if (p <= 0) return SHOWN;
  const s = entrance(e, 1 - p, slideW, slideH);
  return e.preset === 1 ? HIDDEN : s;
}

/** Emphasis effects end where they started; a pulse shows them while playing. */
function emphasis(_e: Effect, p: number): ShapeState {
  if (p <= 0 || p >= 1) return SHOWN;
  return { ...SHOWN, scale: 1 + 0.12 * Math.sin(p * Math.PI) };
}

/**
 * State per shape at click step `step` and `t` ms into that step's group (Infinity = finished).
 * Groups before the step are complete, the step's group plays at `t`, later groups have not started.
 */
export function shapeStates(groups: readonly ClickGroup[], step: number, t: number, slideW: number, slideH: number): Map<number, ShapeState> {
  const out = new Map<number, ShapeState>();
  groups.forEach((g, gi) => {
    for (const e of g.effects) {
      // Progress of this effect: done (earlier groups), playing (this group), or not started (later groups)
      const p = gi < step ? 1 : gi > step ? 0 : Math.min(1, Math.max(0, (t - e.delayMs) / Math.max(1, e.durMs)));
      // Later groups: only entrances matter (the shape is hidden until its entrance)
      if (gi > step) { if (e.cls === "entr" && !out.has(e.shape)) out.set(e.shape, HIDDEN); continue; }
      out.set(e.shape, e.cls === "entr" ? entrance(e, p, slideW, slideH) : e.cls === "exit" ? exit(e, p, slideW, slideH) : emphasis(e, p));
    }
  });
  return out;
}

/** Transition frame at progress p (0..1) from `from` to `to` (same size). Unknown types fade. */
export function compositeTransition(type: string, from: Bitmap, to: Bitmap, p: number): Bitmap {
  // Composite two equal-size bitmaps at progress k (0 = from, 1 = to)
  const w = to.width, h = to.height;
  const out = new Uint8Array(w * h * 4);
  const k = Math.min(1, Math.max(0, p));
  // Sample the old bitmap with clamping (sizes match in practice)
  const src = (b: Bitmap, x: number, y: number, o: number): void => { const i = (Math.min(b.height - 1, Math.max(0, y)) * b.width + Math.min(b.width - 1, Math.max(0, x))) * 4; out[o] = b.rgba[i]!; out[o + 1] = b.rgba[i + 1]!; out[o + 2] = b.rgba[i + 2]!; out[o + 3] = b.rgba[i + 3]!; };
  const shift = Math.round(w * k), vshift = Math.round(h * k);
  // Per pixel: pick a source by the transition's geometry
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const o = (y * w + x) * 4;
    switch (type) {
      case "cut": src(k < 1 ? from : to, x, y, o); break;
      case "push": if (x < w - shift) src(from, x + shift, y, o); else src(to, x - (w - shift), y, o); break;
      case "cover": if (x >= w - shift) src(to, x - (w - shift), y, o); else src(from, x, y, o); break;
      case "pull": case "uncover": if (x < w - shift) src(from, x + shift, y, o); else src(to, x, y, o); break;
      case "wipe": if (x < shift) src(to, x, y, o); else src(from, x, y, o); break;
      case "split": { const half = (w / 2) * k; if (Math.abs(x - w / 2) < half) src(to, x, y, o); else src(from, x, y, o); break; }
      case "blinds": if (y % Math.max(1, Math.round(h / 6)) < (h / 6) * k) src(to, x, y, o); else src(from, x, y, o); break;
      case "randomBar": case "dissolve": if (((x * 7919 + y * 104729) % 997) / 997 < k) src(to, x, y, o); else src(from, x, y, o); break;
      case "zoom": case "newsflash": { const s = 0.2 + 0.8 * k, cx = w / 2, cy = h / 2, sx = Math.round(cx + (x - cx) / s), sy = Math.round(cy + (y - cy) / s); if (sx >= 0 && sx < w && sy >= 0 && sy < h) src(to, sx, sy, o); else src(from, x, y, o); break; }
      case "strips": case "diamond": case "circle": case "plus": case "wheel": case "wedge":
        // Shape reveals: approximate with a radial reveal from the centre
        if (Math.hypot(x - w / 2, y - h / 2) < Math.hypot(w, h) * 0.5 * k) src(to, x, y, o); else src(from, x, y, o); break;
      default: {
        // Fade (and unknown or 3-D transitions): cross-fade
        for (let ch = 0; ch < 4; ch++) out[o + ch] = Math.round(from.rgba[o + ch]! * (1 - k) + to.rgba[o + ch]! * k);
      }
    }
    void vshift;
  }
  return { width: w, height: h, rgba: out };
}
