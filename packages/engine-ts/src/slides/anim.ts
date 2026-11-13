// Animation timeline and transitions. Shape states per click step and time; transitions composited from two slide
// bitmaps on the CPU.
// Engine: $DECKCRAFT anim::effects (Effect::state, entrance, emphasis, end_state), model::anim::ANIMATIONS (preset
// ids), pptx::maps SUBTYPES (presetSubtype → option), anim::transition (kinds and options), AnimState::compose
// (several effects on one shape), anim::path (motion paths, see motion.ts).
// Deliberate differences: blinds, checkerboard, random bars, dissolve, wheel and wedge use real reveal masks where
// the reference fades; colour emphases mix each of the shape's colours (see scene/tint.ts) and several of them stack.

import type { Bitmap } from "@viewdocs/core";
import type { BoxPt, ShapeMask, ShapeState, Tint } from "../scene/scene.js";
import type { ClickGroup, Effect } from "./deck.js";
import { motionAt, parseMotionPath, type MotionPath } from "./motion.js";
import { composite3d } from "./transition3d.js";

/** Fully visible, untransformed. */
const SHOWN: ShapeState = { visible: true, opacity: 1, dx: 0, dy: 0, sx: 1, sy: 1, rotate: 0 };
/** Not drawn at all. */
const HIDDEN: ShapeState = { ...SHOWN, visible: false, opacity: 0 };

/** Slide size and the shape's own box, which several effects move relative to. */
interface Geometry { readonly slideW: number; readonly slideH: number; readonly box: BoxPt }

/** Direction bits of presetSubtype (1 top, 2 right, 4 bottom, 8 left) → option letters ("t", "rb", …). */
function dirOf(subtype: number, fallback: string): string {
  // Combined bits give the diagonal directions (9 = left-top, 3 = right-top, 12 = left-bottom, 6 = right-bottom)
  const s = `${subtype & 8 ? "l" : subtype & 2 ? "r" : ""}${subtype & 1 ? "t" : subtype & 4 ? "b" : ""}`;
  return s || fallback;
}

/** "In" (16) or "out" (32) variants of the shape, box, zoom and split effects. */
const isIn = (subtype: number): boolean => subtype === 16 || subtype === 21 || subtype === 26;

/** Ease-out bounce used by the Bounce entrance (Penner's bounceOut). */
function bounceOut(p: number): number {
  // Four parabolic arcs of decreasing height
  const n = 7.5625, d = 2.75;
  if (p < 1 / d) return n * p * p;
  if (p < 2 / d) { const q = p - 1.5 / d; return n * q * q + 0.75; }
  if (p < 2.5 / d) { const q = p - 2.25 / d; return n * q * q + 0.9375; }
  const q = p - 2.625 / d;
  return n * q * q + 0.984375;
}

/** A reveal mask at fraction f, with the shape filter (circle, box, diamond, plus) and in/out variant. */
function maskOf(kind: ShapeMask["kind"], f: number, extra: Partial<ShapeMask> = {}): ShapeState {
  return { ...SHOWN, mask: { kind, frac: f, ...extra } };
}

/**
 * State of a shape while an entrance effect plays at progress p (0..1). Exits call this with 1 − p and `exit` set.
 * Preset ids follow PowerPoint (`presetID`), options come from `presetSubtype` or the animEffect filter.
 */
function entrance(e: Effect, p: number, g: Geometry, exit: boolean): ShapeState {
  if (p <= 0) return HIDDEN;
  if (p >= 1) return SHOWN;
  // Linear progress and its complement; fly uses an ease-out so the shape settles softly
  const q = 1 - p;
  const { x, y, w, h } = g.box;
  switch (e.preset) {
    case 1: return SHOWN; // Appear
    case 2: { // Fly in from the edge(s) named by the subtype, starting just off the slide
      const o = dirOf(e.subtype, "b"), k = (1 - p) * (1 - p);
      return {
        ...SHOWN,
        dx: o.includes("l") ? -(x + w) * k : o.includes("r") ? (g.slideW - x) * k : 0,
        dy: o.includes("t") ? -(y + h) * k : o.includes("b") ? (g.slideH - y) * k : 0,
      };
    }
    case 42: case 47: case 37: { // Float in (up or down) and Rise up: a short slide plus a fade
      const down = e.preset === 47 || e.subtype === 4;
      const dir = (down ? -1 : 1) * (exit ? -1 : 1);
      return { ...SHOWN, dy: dir * 0.1 * g.slideH * q, opacity: p };
    }
    case 16: // Split: 21/42 horizontal in/out, 26/37 vertical in/out
      return maskOf("split", p, { vertical: e.subtype === 26 || e.subtype === 37, inward: isIn(e.subtype) });
    case 22: { // Wipe from the named edge
      const o = dirOf(e.subtype, "b");
      const clip: [number, number, number, number] = o === "l" ? [0, 0, p, 1] : o === "t" ? [0, 0, 1, p] : o === "r" ? [1 - p, 0, 1, 1] : [0, 1 - p, 1, 1];
      return { ...SHOWN, clip };
    }
    case 6: case 4: case 8: case 13: { // Shape (filter names the shape), Box, Diamond, Plus
      const f = (e.filter ?? "").toLowerCase();
      const kind: ShapeMask["kind"] = e.preset === 4 || f.startsWith("box") ? "box" : e.preset === 8 || f.startsWith("diamond") ? "diamond" : e.preset === 13 || f.startsWith("plus") ? "plus" : "circle";
      return maskOf(kind, p, { inward: isIn(e.subtype) || f.includes("(in)") });
    }
    case 21: return maskOf("wheel", p, { spokes: Math.min(8, Math.max(1, e.subtype || 1)) }); // Wheel
    case 20: return maskOf("wedge", p); // Wedge
    case 3: return maskOf("blinds", p, { vertical: e.subtype === 5 }); // Blinds: 10 horizontal, 5 vertical
    case 5: return maskOf("checker", p, { vertical: e.subtype === 5 }); // Checkerboard: 10 across, 5 down
    case 14: return maskOf("bars", p, { vertical: e.subtype === 5 }); // Random bars
    case 9: return maskOf("dissolve", p); // Dissolve in
    case 18: { // Strips: a corner reveal growing towards the named diagonal (reference approximation)
      const clip: [number, number, number, number] = e.subtype === 3 ? [0, q, p, 1] : e.subtype === 12 ? [q, 0, 1, p] : e.subtype === 6 ? [0, 0, p, p] : [q, q, 1, 1];
      return { ...SHOWN, clip };
    }
    case 12: { // Peek in: slides in from the edge, clipped to its final box
      const o = dirOf(e.subtype, "b");
      if (o === "l") return { ...SHOWN, dx: -w * q, clip: [q, 0, 1, 1] };
      if (o === "r") return { ...SHOWN, dx: w * q, clip: [0, 0, p, 1] };
      if (o === "t") return { ...SHOWN, dy: -h * q, clip: [0, q, 1, 1] };
      return { ...SHOWN, dy: h * q, clip: [0, 0, 1, p] };
    }
    case 31: return { ...SHOWN, sx: p, sy: p, rotate: -90 * q, opacity: p }; // Grow & turn
    case 23: case 53: { // Zoom: "in" grows from nothing, "out" shrinks from four times the size
      const s = e.subtype === 32 ? 1 + 3 * q : p;
      return { ...SHOWN, sx: s, sy: s, opacity: p };
    }
    case 45: { // Swivel: spins about the vertical (or horizontal) axis while it fades in
      const s = p * Math.cos(q * 2.5 * Math.PI);
      return e.subtype === 5 ? { ...SHOWN, sy: s, opacity: p } : { ...SHOWN, sx: s, opacity: p };
    }
    case 26: return { ...SHOWN, dy: -(0.25 * g.slideH) * (1 - bounceOut(p)), dx: -0.1 * g.slideW * q, opacity: Math.min(1, p * 4) }; // Bounce
    case 55: return { ...SHOWN, sx: 0.3 + 0.7 * p, opacity: p }; // Expand
    case 17: return { ...SHOWN, sx: p }; // Stretch across
    case 49: return { ...SHOWN, rotate: 360 * q, sx: 0.5 + 0.5 * p, sy: 0.5 + 0.5 * p, opacity: p }; // Spinner
    default: return { ...SHOWN, opacity: p }; // Fade (10) and every other entrance
  }
}

/**
 * Emphasis effects whose final state stays after they finish (reference `emphasis_persists`): spin, grow/shrink,
 * transparency and the colour changes (fill 1, font 3, line 7, object 19, complementary 21, darken 24,
 * desaturate 25, lighten 30).
 */
const PERSISTS = new Set([8, 6, 9, 1, 3, 7, 19, 21, 24, 25, 30]);

/** Default target of a colour emphasis without its own colour (the reference's dark red). */
const DEFAULT_EMPHASIS_COLOR = "#c00000";

/** A state that only tints the shape. */
const tinted = (t: Tint): ShapeState => ({ ...SHOWN, tints: [t] });

/** Emphasis state at progress p; spin, grow/shrink, transparency and colour changes keep their end state. */
function emphasis(e: Effect, p: number, g: Geometry, color: string | undefined): ShapeState {
  // A bump that rises and falls over the effect, for the "flash" style emphases
  const k = Math.min(1, Math.max(0, p)), bump = Math.sin(k * Math.PI), to = color ?? DEFAULT_EMPHASIS_COLOR;
  switch (e.preset) {
    // Colour changes: mix towards the target colour (fill, font, line, object), a pulse there and back
    case 1: case 19: return tinted({ op: "to", color: to, f: k, parts: "fill" });
    case 3: return tinted({ op: "to", color: to, f: k, parts: "text" });
    case 7: return tinted({ op: "to", color: to, f: k, parts: "line" });
    case 27: return tinted({ op: "to", color: to, f: bump, parts: "fill" });
    // Whole-shape colour effects: complement, darken and lighten (40 %), desaturate
    case 21: return tinted({ op: "invert", f: k, parts: "all" });
    case 24: return tinted({ op: "to", color: "#000000", f: 0.4 * k, parts: "all" });
    case 30: return tinted({ op: "to", color: "#ffffff", f: 0.4 * k, parts: "all" });
    case 25: return tinted({ op: "gray", f: k, parts: "all" });
    case 8: return { ...SHOWN, rotate: (e.subtype === 2 ? -1 : 1) * Math.min(36_000, Math.max(-36_000, e.amount ?? 360)) * k }; // Spin
    case 6: { // Grow/Shrink to `amount` (default 150 %), both axes unless the subtype names one
      const s = 1 + (Math.min(100, Math.max(0, e.amount ?? 1.5)) - 1) * k;
      return e.subtype === 10 ? { ...SHOWN, sx: s } : e.subtype === 5 ? { ...SHOWN, sy: s } : { ...SHOWN, sx: s, sy: s };
    }
    case 9: return { ...SHOWN, opacity: 1 - Math.min(1, Math.max(0, e.amount ?? 0.5)) * k }; // Transparency
    case 32: return { ...SHOWN, rotate: 8 * Math.sin(k * 4 * Math.PI) * (1 - k * 0.5) }; // Teeter
    case 34: return { ...SHOWN, dy: -0.02 * g.slideH * bump, sy: 1 + 0.05 * bump }; // Wave
    case 10: return { ...SHOWN, sx: 1 + 0.04 * bump, sy: 1 + 0.04 * bump, tints: [{ op: "to", color: "#000000", f: 0.3 * bump, parts: "text" }] }; // Bold flash
    case 18: return { ...SHOWN, sx: 1 + 0.04 * bump, sy: 1 + 0.04 * bump }; // Underline
    default: return { ...SHOWN, sx: 1 + 0.1 * bump, sy: 1 + 0.1 * bump }; // Pulse (26) and every other emphasis
  }
}

/** Parsed motion paths per effect (effects are immutable and live as long as their deck). */
const PATHS = new WeakMap<Effect, MotionPath>();

/** Smoothstep: the default easing of motion paths in the reference. */
const smooth = (p: number): number => p * p * (3 - 2 * p);

/** Motion path state at progress p: the offset along the effect's path, scaled from slide fractions to points. */
function motion(e: Effect, p: number, g: Geometry): ShapeState {
  // Parse once per effect; an effect without a path does not move
  let mp = PATHS.get(e);
  if (!mp) { mp = parseMotionPath(e.path ?? ""); PATHS.set(e, mp); }
  const [fx, fy] = motionAt(mp, smooth(Math.min(1, Math.max(0, p))));
  return { ...SHOWN, dx: fx * g.slideW, dy: fy * g.slideH };
}

/** Most colour tints kept on one shape (each later effect adds one). */
const MAX_TINTS = 16;

/**
 * The state after applying effect state `b` on top of `a` (reference AnimState::compose): visibility and opacity
 * multiply, offsets and rotations add, scales multiply, clips intersect, the newer mask wins and tints stack.
 */
function combine(a: ShapeState, b: ShapeState): ShapeState {
  // Clip rectangles intersect; a mask or clip of only one side is kept
  const clip: readonly [number, number, number, number] | undefined = a.clip && b.clip ? [Math.max(a.clip[0], b.clip[0]), Math.max(a.clip[1], b.clip[1]), Math.min(a.clip[2], b.clip[2]), Math.min(a.clip[3], b.clip[3])] : a.clip ?? b.clip;
  const mask = b.mask ?? a.mask, tints = [...(a.tints ?? []), ...(b.tints ?? [])].slice(-MAX_TINTS);
  return {
    visible: a.visible && b.visible, opacity: a.opacity * b.opacity, dx: a.dx + b.dx, dy: a.dy + b.dy, sx: a.sx * b.sx, sy: a.sy * b.sy, rotate: a.rotate + b.rotate,
    ...(clip ? { clip } : {}), ...(mask ? { mask } : {}), ...(tints.length ? { tints } : {}),
  };
}

/** A state with entrance/exit parts reset (visibility, opacity, clip, mask): the next entrance or exit decides them. */
const reopened = (s: ShapeState): ShapeState => ({ visible: true, opacity: 1, dx: s.dx, dy: s.dy, sx: s.sx, sy: s.sy, rotate: s.rotate, ...(s.tints ? { tints: s.tints } : {}) });

/**
 * State per shape at click step `step` and `t` ms into that step's group (Infinity = finished).
 * Groups before the step are complete, the step's group plays at `t`, later groups have not started.
 * `boxes` gives each shape's rectangle on the slide (effects move relative to it; it is also the pivot).
 * `colorTo` resolves a colour emphasis's target colour. Effects on one shape compose in timeline order.
 */
export function shapeStates(groups: readonly ClickGroup[], step: number, t: number, slideW: number, slideH: number, boxes: ReadonlyMap<number, BoxPt> = new Map(), colorTo: (e: Effect) => string | undefined = () => undefined): Map<number, ShapeState> {
  const out = new Map<number, ShapeState>();
  groups.forEach((g, gi) => {
    for (const e of g.effects) {
      // Geometry of the targeted shape (a zero box when the shape was not placed, e.g. hidden)
      const box = boxes.get(e.shape) ?? { x: 0, y: 0, w: 0, h: 0 };
      const geo: Geometry = { slideW, slideH, box };
      // Progress of this effect: done (earlier groups), playing (this group), or not started (later groups)
      const p = gi < step ? 1 : gi > step ? 0 : Math.min(1, Math.max(0, (t - e.delayMs) / Math.max(1, e.durMs)));
      // Later groups: only entrances matter (the shape is hidden until its entrance)
      if (gi > step) { if (e.cls === "entr" && !out.has(e.shape)) out.set(e.shape, HIDDEN); continue; }
      let st: ShapeState;
      if (e.cls === "entr") st = entrance(e, p, geo, false);
      else if (e.cls === "exit") st = p >= 1 ? HIDDEN : p <= 0 ? SHOWN : e.preset === 1 ? HIDDEN : entrance(e, 1 - p, geo, true);
      // Finished emphases keep their end state only when the effect persists
      else if (e.cls === "emph") st = p >= 1 && !PERSISTS.has(e.preset) ? SHOWN : p <= 0 ? SHOWN : emphasis(e, p, geo, colorTo(e));
      // Motion paths stay at the end of their path
      else if (e.cls === "path") st = p <= 0 ? SHOWN : motion(e, p, geo);
      else st = SHOWN;
      // Compose with what earlier effects left; an entrance or exit decides visibility anew (an entrance after an
      // exit shows the shape again)
      const prev = out.get(e.shape) ?? SHOWN;
      out.set(e.shape, { ...combine(e.cls === "entr" || e.cls === "exit" ? reopened(prev) : prev, st), box });
    }
  });
  return out;
}

/** Movement vector of a direction option ("l", "ru", …): where the content travels. */
function vec(option: string | undefined, fallback: string): [number, number] {
  const o = option || fallback;
  return [o.includes("l") ? -1 : o.includes("r") ? 1 : 0, o.includes("u") ? -1 : o.includes("d") ? 1 : 0];
}

/** Opaque black and white as one pixel word (four bytes written, then read back as a word: no byte-order assumption). */
const BLACK_WORD = new Uint32Array(Uint8Array.of(0, 0, 0, 255).buffer)[0]!, WHITE_WORD = new Uint32Array(Uint8Array.of(255, 255, 255, 255).buffer)[0]!;

/** The kinds `compositeTransition` draws by position or colour; every other kind is a plain cross-fade. */
const POSITIONAL = new Set(["cut", "fade", "flash", "push", "pan", "cover", "pull", "uncover", "reveal", "wipe", "split", "circle", "diamond", "plus", "zoom", "newsflash", "wheel", "clock", "wedge", "blinds", "checker", "comb", "strips", "randomBar", "dissolve", "glitter", "shred"]);

/** True when the frame is a plain mix of the two slides: a fade that does not go through black, or a kind with no drawing of its own. */
function isMixOnly(type: string, option: string): boolean {
  return type === "fade" ? !option.includes("throughBlack") : !POSITIONAL.has(type);
}

/**
 * Transition frame at progress p (0..1) from `from` to `to` (same size). `option` is the transition's direction,
 * orientation or spokes as read from the file (`dir`, `orient`+`dir`, `spokes`, `thruBlk`). Unknown kinds fade.
 */
export function compositeTransition(type: string, from: Bitmap, to: Bitmap, p: number, option?: string): Bitmap {
  // 3-D transitions are drawn from projected layers
  const layered = composite3d(type, option ?? "", from, to, p);
  if (layered) return layered;
  // Composite two equal-size bitmaps at progress k (0 = from, 1 = to)
  const w = to.width, h = to.height;
  const out = new Uint8Array(w * h * 4);
  const k = Math.min(1, Math.max(0, p));
  const opt = option ?? "";
  // A plain cross-fade (the default, and every kind that is not drawn by position) mixes each byte of the two frames at one weight:
  // one flat loop over the bytes, the arithmetic the per-pixel mix did for each channel, without a closure per pixel
  if (isMixOnly(type, opt) && from.width === w && from.height === h && from.rgba.length >= out.length && to.rgba.length >= out.length) {
    const fa = from.rgba, ta = to.rgba;
    for (let i = 0; i < out.length; i++) out[i] = Math.round(fa[i]! * (1 - k) + ta[i]! * k);
    return { width: w, height: h, rgba: out };
  }
  // Pixels move as 32-bit words (a pixel is four bytes copied as they are, whatever the byte order); a bitmap whose bytes are not
  // word-aligned, or are fewer than its size says, is copied into a zero-padded aligned buffer first (missing bytes read as 0)
  const out32 = new Uint32Array(out.buffer);
  const words = (b: Bitmap): Uint32Array => {
    // 1. The common case: the bitmap's own bytes viewed as words, no copy
    const n = b.width * b.height;
    if (b.rgba.byteOffset % 4 === 0 && b.rgba.length >= n * 4) return new Uint32Array(b.rgba.buffer, b.rgba.byteOffset, n);
    // 2. Otherwise an aligned, zero-padded copy: bytes the bitmap does not have read as 0, as an out-of-range read always did
    const copy = new Uint8Array(n * 4);
    copy.set(b.rgba.subarray(0, n * 4));
    return new Uint32Array(copy.buffer);
  };
  const fromW = words(from), toW = from === to ? undefined : words(to);
  // Copy one pixel of a source bitmap (or black/white for fades through a colour); outside the bitmap is black
  const put = (b: Bitmap | "black" | "white", x: number, y: number, o: number): void => {
    // Fades through black or white use a constant colour instead of a bitmap
    if (b === "black") { out32[o >> 2] = BLACK_WORD; return; }
    if (b === "white") { out32[o >> 2] = WHITE_WORD; return; }
    // Outside the source bitmap (sliding transitions) shows black
    if (x < 0 || y < 0 || x >= b.width || y >= b.height) { out32[o >> 2] = BLACK_WORD; return; }
    out32[o >> 2] = (b === from ? fromW : toW ?? fromW)[y * b.width + x]!;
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
  // Offsets that depend on the progress and the size alone: worked out once, not once per pixel (the same expressions)
  const moveX = Math.round(vx * k * w), moveY = Math.round(vy * k * h);
  const coverX = Math.round(vx * (k - 1) * w), coverY = Math.round(vy * (k - 1) * h);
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
        const ox = moveX, oy = moveY;
        const fx = x - ox, fy = y - oy;
        if (fx >= 0 && fx < w && fy >= 0 && fy < h) put(from, fx, fy, o); else put(to, x - ox + vx * w, y - oy + vy * h, o);
        break;
      }
      // Cover: the new slide travels in over the old one
      case "cover": {
        const tx = x - coverX, ty = y - coverY;
        if (tx >= 0 && tx < w && ty >= 0 && ty < h) put(to, tx, ty, o); else put(from, x, y, o);
        break;
      }
      // Uncover/pull and reveal: the old slide travels away, uncovering the new one
      case "pull": case "uncover": case "reveal": {
        const fx = x - moveX, fy = y - moveY;
        if (fx >= 0 && fx < w && fy >= 0 && fy < h) put(from, fx, fy, o); else put(to, x, y, o);
        break;
      }
      // Wipe: an edge sweeps in the movement direction (diagonals sweep along both axes)
      case "wipe": {
        // The sweep direction is the movement vector worked out above (it was the same call, made again for every pixel)
        const wx = vx, wy = vy;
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

/** Deterministic 0..1 hash of a cell index (random bars and dissolve must not flicker between frames). */
function hash01(i: number, j = 0): number {
  let hv = (Math.imul(i | 0, 73856093) ^ Math.imul(j | 0, 19349663)) >>> 0;
  hv = Math.imul(hv ^ (hv >>> 13), 0x5bd1e995) >>> 0;
  return ((hv ^ (hv >>> 15)) >>> 0) / 4294967296;
}
