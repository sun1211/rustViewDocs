// Scene → Bitmap (ADR 0008: Word and Slides render to bitmaps in the engine). Handles scale, tiles (area),
// paper themes, per-shape animation state, text through TrueType outlines, images through the decoders.

import type { Bitmap, PaperTheme } from "@viewdocs/core";
import { Canvas, parseColor, type PaintFn, type Rgba } from "../raster/canvas.js";
import { flattenPath, type Polyline, type Transform } from "../raster/path.js";
import { decodeImage, type DecodedImage } from "../image/decode.js";
import type { FontDb } from "../fonts/font-db.js";
import type { GlyphOutline } from "../fonts/truetype.js";
import type { BoxPt, Paint, Scene, SceneItem, ShapeMask, ShapeState, Shadow } from "./scene.js";
import { PAPER_COLORS, mapColor } from "./paper.js";
import { tintItem } from "./tint.js";

/** Rendering options. */
export interface RenderOptions {
  /** Device pixels per point. */
  readonly scale: number;
  /** Area of the scene to render (tiles); default the whole scene. */
  readonly area?: { readonly x: number; readonly y: number; readonly w: number; readonly h: number };
  readonly paper?: PaperTheme;
  /** Animation state per shape id; shapes not listed are fully visible. */
  readonly state?: (shape: number) => ShapeState | undefined;
  readonly signal?: AbortSignal;
}

/** Decoded images per renderer, keyed by the byte array identity. */
export class ImageCache {
  private readonly map = new WeakMap<Uint8Array, DecodedImage>();
  private readonly failed = new WeakSet<Uint8Array>();
  /** Decodes once per byte array; undefined when not decodable. */
  get(bytes: Uint8Array): DecodedImage | undefined {
    // Failures are remembered too, so broken images are not re-decoded on every render
    if (this.failed.has(bytes)) return undefined;
    let img = this.map.get(bytes);
    if (!img) { img = decodeImage(bytes); if (img) this.map.set(bytes, img); else this.failed.add(bytes); }
    return img;
  }
}

/** Rasterises a scene. Throws the signal's reason (CancelledError mapping is done by the caller) when aborted. */
export function renderScene(scene: Scene, o: RenderOptions, fonts: FontDb, images: ImageCache): Bitmap {
  const area = o.area ?? { x: 0, y: 0, w: scene.width, h: scene.height };
  // 1. Bitmap size in device pixels (rounded up so nothing is cut)
  const w = Math.max(1, Math.ceil(area.w * o.scale)), h = Math.max(1, Math.ceil(area.h * o.scale));
  const paper = o.paper ?? "light";
  const bg = scene.background ? mapColor(scene.background, paper) : PAPER_COLORS[paper].paper;
  const canvas = new Canvas(w, h, parseColor(bg));
  // 2. Scene points → device pixels, shifted by the tile origin
  const base: Transform = { a: o.scale, b: 0, c: 0, d: o.scale, e: -area.x * o.scale, f: -area.y * o.scale };
  let n = 0;
  for (const it of scene.items) {
    // Check for cancellation every 200 items (rendering is synchronous)
    if (++n % 200 === 0 && o.signal?.aborted) throw o.signal.reason;
    const st = it.shape !== undefined ? o.state?.(it.shape) : undefined;
    if (st && (!st.visible || st.opacity <= 0)) continue;
    // 3. Per-shape animation: offset, scale and rotation about the shape box, alpha, clip, mask and colour tints
    const box = st?.box ?? itemBox(it);
    const t = st ? compose(base, shapeMatrix(st, box)) : base;
    drawItem(canvas, st?.tints?.length ? tintItem(it, st.tints) : it, t, paper, st?.opacity ?? 1, fonts, images, st && (st.clip || st.mask) ? visibility(st, box, t) : undefined);
  }
  return { width: w, height: h, rgba: canvas.rgba };
}

/** Bounding box of an item in scene points (for animation pivots and wipes). */
function itemBox(it: SceneItem): { x: number; y: number; w: number; h: number } {
  // Bounding box per primitive in local units; paths are measured from their points instead
  switch (it.type) {
    case "rect": case "image": return { x: it.x, y: it.y, w: it.w, h: it.h };
    case "line": return { x: Math.min(it.x1, it.x2), y: Math.min(it.y1, it.y2), w: Math.abs(it.x2 - it.x1), h: Math.abs(it.y2 - it.y1) };
    case "text": return { x: it.x, y: it.y - it.font.size, w: it.width, h: it.font.size * 1.2 };
    case "path": return pathBox(it.d);
  }
}

/** Bounding box of the coordinate pairs in path data (control points included; good enough for pivots). */
function pathBox(d: string): BoxPt {
  // Every number pair is a point; arcs contribute their end points
  const nums = d.match(/-?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g) ?? [];
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (let i = 0; i + 1 < nums.length && i < 20_000; i += 2) {
    const x = Number(nums[i]), y = Number(nums[i + 1]);
    if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y;
  }
  // No points: an empty box at the origin
  return Number.isFinite(x0) ? { x: x0, y: y0, w: x1 - x0, h: y1 - y0 } : { x: 0, y: 0, w: 0, h: 0 };
}

/** m1 ∘ m2: apply m2 first, then m1. */
function compose(m1: Transform, m2: Transform): Transform {
  // Standard affine product: columns of m2 mapped through m1, translations added
  return {
    a: m1.a * m2.a + m1.c * m2.b, b: m1.b * m2.a + m1.d * m2.b,
    c: m1.a * m2.c + m1.c * m2.d, d: m1.b * m2.c + m1.d * m2.d,
    e: m1.a * m2.e + m1.c * m2.f + m1.e, f: m1.b * m2.e + m1.d * m2.f + m1.f,
  };
}

/** Inverse of an affine transform (identity when singular, which only happens for zero scale). */
function invert(m: Transform): Transform {
  const det = m.a * m.d - m.b * m.c;
  if (!det) return { a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 };
  return { a: m.d / det, b: -m.b / det, c: -m.c / det, d: m.a / det, e: (m.c * m.f - m.d * m.e) / det, f: (m.b * m.e - m.a * m.f) / det };
}

/** Animation matrix in scene points: x' = c + d + R·S·(x − c), with c the box centre. */
function shapeMatrix(st: ShapeState, box: BoxPt): Transform {
  const cx = box.x + box.w / 2, cy = box.y + box.h / 2;
  // Rotation (clockwise in y-down space) times the per-axis scale
  const r = (st.rotate * Math.PI) / 180, cos = Math.cos(r), sin = Math.sin(r);
  const a = cos * st.sx, b = sin * st.sx, c = -sin * st.sy, d = cos * st.sy;
  return { a, b, c, d, e: cx + st.dx - (a * cx + c * cy), f: cy + st.dy - (b * cx + d * cy) };
}

/** Deterministic hash of a cell index to 0..1 (dissolve and random bars must not flicker between frames). */
function hash01(i: number, j = 0): number {
  let h = (Math.imul(i | 0, 73856093) ^ Math.imul(j | 0, 19349663)) >>> 0;
  h = Math.imul(h ^ (h >>> 13), 0x5bd1e995) >>> 0;
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
}

/** Whether a point in shape space (u, v ∈ 0..1 across the box) is revealed by the mask. */
function maskHas(m: ShapeMask, u: number, v: number): boolean {
  const f = Math.min(1, Math.max(0, m.frac)), dx = u - 0.5, dy = v - 0.5;
  // Distance-like shapes open from the centre (or close towards it when inward)
  const radial = (r: number): boolean => (m.inward ? r >= 1 - f : r <= f);
  switch (m.kind) {
    case "box": return radial(Math.max(Math.abs(dx), Math.abs(dy)) * 2);
    case "circle": return radial(Math.hypot(dx, dy) * Math.SQRT2);
    case "diamond": return radial(Math.abs(dx) + Math.abs(dy));
    case "plus": return radial(Math.min(Math.abs(dx), Math.abs(dy)) * 2);
    case "split": return radial((m.vertical ? Math.abs(dx) : Math.abs(dy)) * 2);
    case "wheel": case "wedge": {
      // Angle clockwise from 12 o'clock, 0..1 of a turn
      const a = (Math.atan2(dx, -dy) / (2 * Math.PI) + 1) % 1;
      if (m.kind === "wedge") return Math.min(a, 1 - a) * 2 <= f;
      const sector = 1 / Math.max(1, m.spokes ?? 1);
      return (a % sector) / sector <= f;
    }
    // Six slats; vertical slats advance across, horizontal ones downwards
    case "blinds": return ((m.vertical ? u : v) * 6) % 1 <= f;
    case "checker": {
      // 8 × 8 squares; alternate rows (or columns) start half a square later
      const along = m.vertical ? v : u, across = m.vertical ? u : v;
      const offset = (Math.floor(across * 8) % 2) * 0.5;
      return ((along * 8 + offset) % 1) <= f;
    }
    case "bars": return hash01(Math.floor((m.vertical ? u : v) * 240)) <= f;
    case "dissolve": return hash01(Math.floor(u * 48), Math.floor(v * 48)) <= f;
  }
}

/** Device-space visibility test for a shape's clip rectangle and mask (both move with the shape). */
function visibility(st: ShapeState, box: BoxPt, t: Transform): (x: number, y: number) => boolean {
  // Device pixel → scene point before the animation → fractions of the box
  // Inverse once per item; the test below runs per pixel
  const inv = invert(t);
  const w = box.w || 1, h = box.h || 1;
  return (x, y) => {
    // Device pixel → shape space before the animation moved it
    const sx = inv.a * x + inv.c * y + inv.e, sy = inv.b * x + inv.d * y + inv.f;
    const u = (sx - box.x) / w, v = (sy - box.y) / h;
    // Clip rectangle first (cheap), then the patterned mask
    if (st.clip && (u < st.clip[0] || v < st.clip[1] || u > st.clip[2] || v > st.clip[3])) return false;
    return st.mask ? maskHas(st.mask, u, v) : true;
  };
}

/** Uniform scale factor of a transform along x (stroke widths, image sizes). */
const xScale = (t: Transform): number => Math.hypot(t.a, t.b);
/** Uniform scale factor of a transform along y. */
const yScale = (t: Transform): number => Math.hypot(t.c, t.d);

/** Transparent pixel used outside clips. */
const CLEAR: Rgba = { r: 0, g: 0, b: 0, a: 0 };

/** A paint function for a colour or gradient, with paper mapping, opacity and an optional clip. */
function paintOf(p: Paint, paper: PaperTheme, opacity: number, box: { x0: number; y0: number; x1: number; y1: number }, inside?: (x: number, y: number) => boolean): PaintFn {
  // Wrap a paint in the animation's visibility test when there is one
  const clipped = (f: PaintFn): PaintFn => (inside ? (x, y) => (inside(x, y) ? f(x, y) : CLEAR) : f);
  if (typeof p === "string") { const c = parseColor(mapColor(p, paper), opacity); return clipped(() => c); }
  // Linear gradient: project the pixel onto the gradient axis through the box centre
  const stops = p.stops.map((s) => ({ pos: s.pos, c: parseColor(mapColor(s.color, paper), opacity) })).sort((a, b) => a.pos - b.pos);
  // Gradient axis through the box centre at the given angle
  const rad = (p.angle * Math.PI) / 180, cos = Math.cos(rad), sin = Math.sin(rad);
  const cx = (box.x0 + box.x1) / 2, cy = (box.y0 + box.y1) / 2;
  const half = (Math.abs((box.x1 - box.x0) * cos) + Math.abs((box.y1 - box.y0) * sin)) / 2 || 1;
  return clipped((x, y) => {
    // Project the pixel onto the axis, then interpolate between the surrounding stops
    const t = Math.min(1, Math.max(0, ((x - cx) * cos + (y - cy) * sin) / (2 * half) + 0.5));
    let i = 0;
    while (i + 1 < stops.length && stops[i + 1]!.pos < t) i++;
    const a = stops[i], b = stops[Math.min(i + 1, stops.length - 1)];
    if (!a || !b) return { r: 0, g: 0, b: 0, a: 0 };
    // Linear mix of the two stops' colours and alphas
    const f = b.pos > a.pos ? (t - a.pos) / (b.pos - a.pos) : 0;
    const k = Math.min(1, Math.max(0, f));
    const mixed: Rgba = { r: a.c.r + (b.c.r - a.c.r) * k, g: a.c.g + (b.c.g - a.c.g) * k, b: a.c.b + (b.c.b - a.c.b) * k, a: a.c.a + (b.c.a - a.c.a) * k };
    return mixed;
  });
}

/** Largest shadow mask in pixels; bigger shadows are drawn without blur (sharp) to bound memory. */
const MAX_SHADOW_PIXELS = 8_000_000;

/** Three-pass box blur of an alpha mask (≈ Gaussian), separable, radius r pixels. */
function blurAlpha(a: Float32Array, w: number, h: number, r: number): void {
  // Radius 0: nothing to blur
  if (r <= 0) return;
  const tmp = new Float32Array(Math.max(w, h));
  const d = 2 * r + 1;
  // Three passes of a box filter approximate a Gaussian of σ ≈ r
  for (let pass = 0; pass < 3; pass++) {
    // Horizontal running sums, then vertical, with clamped edges
    for (let y = 0; y < h; y++) {
      const o = y * w;
      let sum = 0;
      for (let k = -r; k <= r; k++) sum += a[o + Math.min(w - 1, Math.max(0, k))]!;
      for (let x = 0; x < w; x++) { tmp[x] = sum / d; sum += a[o + Math.min(w - 1, x + r + 1)]! - a[o + Math.max(0, x - r)]!; }
      for (let x = 0; x < w; x++) a[o + x] = tmp[x]!;
    }
    for (let x = 0; x < w; x++) {
      let sum = 0;
      for (let k = -r; k <= r; k++) sum += a[Math.min(h - 1, Math.max(0, k)) * w + x]!;
      for (let y = 0; y < h; y++) { tmp[y] = sum / d; sum += a[Math.min(h - 1, y + r + 1) * w + x]! - a[Math.max(0, y - r) * w + x]!; }
      for (let y = 0; y < h; y++) a[y * w + x] = tmp[y]!;
    }
  }
}

/**
 * Outer shadow: the shape's coverage, offset and blurred, composited in the shadow colour under the shape.
 * Engine: $DECKCRAFT render effects (outer shadow); blur via three box passes instead of a true Gaussian.
 */
function drawShadow(c: Canvas, polys: readonly Polyline[], sh: Shadow, t: Transform, paper: PaperTheme, opacity: number): void {
  if (!polys.length) return;
  // Offset and blur in device pixels; three box passes of radius r spread about 1.5·r
  const ox = t.a * sh.dx + t.c * sh.dy, oy = t.b * sh.dx + t.d * sh.dy;
  let r = Math.max(0, Math.round((sh.blur * xScale(t)) / 3));
  const bb = bboxOf(polys);
  // The mask covers the shifted shape plus the blur margin, clipped to the canvas
  const x0 = Math.max(0, Math.floor(bb.x0 + ox) - 3 * r - 1), y0 = Math.max(0, Math.floor(bb.y0 + oy) - 3 * r - 1);
  const x1 = Math.min(c.width, Math.ceil(bb.x1 + ox) + 3 * r + 1), y1 = Math.min(c.height, Math.ceil(bb.y1 + oy) + 3 * r + 1);
  const mw = x1 - x0, mh = y1 - y0;
  if (mw <= 0 || mh <= 0) return;
  if (mw * mh > MAX_SHADOW_PIXELS) r = 0;
  // Coverage of the shifted shape in a scratch canvas
  const scratch = new Canvas(mw, mh);
  scratch.fillPolylines(polys.map((p) => ({ ...p, pts: p.pts.map((v, i) => (i % 2 === 0 ? v + ox - x0 : v + oy - y0)) })), () => SOLID);
  const a = new Float32Array(mw * mh);
  for (let i = 0; i < a.length; i++) a[i] = scratch.rgba[i * 4 + 3]!;
  blurAlpha(a, mw, mh, r);
  const mask = new Uint8Array(a.length);
  for (let i = 0; i < a.length; i++) mask[i] = Math.min(255, Math.round(a[i]!));
  c.drawMask(mask, mw, mh, x0, y0, parseColor(mapColor(sh.color, paper), opacity));
}

/** Opaque white used to paint shadow coverage. */
const SOLID: Rgba = { r: 255, g: 255, b: 255, a: 1 };

/** Device bounding box of polylines. */
function bboxOf(polys: readonly Polyline[]): { x0: number; y0: number; x1: number; y1: number } {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const p of polys) for (let i = 0; i < p.pts.length; i += 2) { x0 = Math.min(x0, p.pts[i]!); x1 = Math.max(x1, p.pts[i]!); y0 = Math.min(y0, p.pts[i + 1]!); y1 = Math.max(y1, p.pts[i + 1]!); }
  return { x0, y0, x1, y1 };
}

/** Rounded-rectangle path data. */
function rectPath(x: number, y: number, w: number, h: number, r = 0): string {
  if (r <= 0) return `M${x} ${y} L${x + w} ${y} L${x + w} ${y + h} L${x} ${y + h} Z`;
  const k = Math.min(r, w / 2, h / 2);
  return `M${x + k} ${y} L${x + w - k} ${y} Q${x + w} ${y} ${x + w} ${y + k} L${x + w} ${y + h - k} Q${x + w} ${y + h} ${x + w - k} ${y + h} L${x + k} ${y + h} Q${x} ${y + h} ${x} ${y + h - k} L${x} ${y + k} Q${x} ${y} ${x + k} ${y} Z`;
}

/** Draws one item. */
function drawItem(c: Canvas, it: SceneItem, t: Transform, paper: PaperTheme, opacity: number, fonts: FontDb, images: ImageCache, clip?: (x: number, y: number) => boolean): void {
  // Stroke widths scale with the transform but never vanish; dashes scale with the width
  const sw = (w: number | undefined): number => Math.max(0.5, (w ?? 1) * xScale(t));
  const dash = (on: boolean | undefined, w: number): readonly number[] | undefined => (on ? [w * 4, w * 3] : undefined);
  switch (it.type) {
    // Rectangles: optional rounded corners, fill then stroke
    case "rect": {
      const polys = flattenPath(rectPath(it.x, it.y, it.w, it.h, it.radius), t);
      if (it.shadow && (it.fill || it.stroke)) drawShadow(c, polys, it.shadow, t, paper, opacity);
      if (it.fill) c.fillPolylines(polys, paintOf(it.fill, paper, opacity, bboxOf(polys), clip));
      if (it.stroke) c.strokePolylines(polys.map((p) => ({ ...p, closed: true })), sw(it.strokeWidth), paintOf(it.stroke, paper, opacity, bboxOf(polys), clip), dash(it.dash, sw(it.strokeWidth)));
      return;
    }
    // Lines and paths: flattened in device space before filling or stroking
    case "line": {
      const polys = flattenPath(`M${it.x1} ${it.y1} L${it.x2} ${it.y2}`, t);
      c.strokePolylines(polys, sw(it.width), paintOf(it.color, paper, opacity, bboxOf(polys), clip), dash(it.dash, sw(it.width)));
      return;
    }
    case "path": {
      const polys = flattenPath(it.d, t);
      if (it.shadow && it.fill) drawShadow(c, polys.filter((p) => p.pts.length >= 6), it.shadow, t, paper, opacity);
      if (it.fill) c.fillPolylines(polys.filter((p) => p.pts.length >= 6), paintOf(it.fill, paper, opacity, bboxOf(polys), clip));
      if (it.stroke) c.strokePolylines(polys, sw(it.strokeWidth), paintOf(it.stroke, paper, opacity, bboxOf(polys), clip), dash(it.dash, sw(it.strokeWidth)));
      return;
    }
    case "image": {
      // Picture shadows follow the picture's box
      if (it.shadow) drawShadow(c, flattenPath(rectPath(it.x, it.y, it.w, it.h), t), it.shadow, t, paper, opacity);
      // Images: decoded once per byte array; undecodable ones show a grey placeholder
      const img = it.pixels ?? images.get(it.bytes);
      // Images stay axis-aligned: placed at their transformed centre with the transformed size
      const w = it.w * xScale(t), h = it.h * yScale(t);
      const cx = t.a * (it.x + it.w / 2) + t.c * (it.y + it.h / 2) + t.e, cy = t.b * (it.x + it.w / 2) + t.d * (it.y + it.h / 2) + t.f;
      const x = cx - w / 2, y = cy - h / 2;
      // Undecodable images draw a neutral placeholder box so the layout stays visible
      if (!img) { c.fillRectFast(x, y, x + w, y + h, () => parseColor("#e0e0e0", opacity)); return; }
      c.drawImage(img, x, y, w, h, it.crop, opacity);
      return;
    }
    case "text": {
      // Rotated or stretched text: fold both into the transform (about the origin, then about the start point)
      let tt = t;
      if (it.rotate) {
        const o = it.origin ?? { x: it.x, y: it.y }, r = (it.rotate * Math.PI) / 180, cos = Math.cos(r), sin = Math.sin(r);
        tt = compose(tt, { a: cos, b: sin, c: -sin, d: cos, e: o.x - (cos * o.x - sin * o.y), f: o.y - (sin * o.x + cos * o.y) });
      }
      if (it.stretch && it.stretch !== 1) tt = compose(tt, { a: it.stretch, b: 0, c: 0, d: 1, e: it.x - it.stretch * it.x, f: 0 });
      drawText(c, it, tt, paper, opacity, fonts, clip);
      return;
    }
  }
}

/** Draws text glyph by glyph from TrueType outlines, with synthetic bold/italic, underline and strikethrough. */
function drawText(c: Canvas, it: Extract<SceneItem, { type: "text" }>, t: Transform, paper: PaperTheme, opacity: number, fonts: FontDb, clip?: (x: number, y: number) => boolean): void {
  const color = parseColor(mapColor(it.color, paper), opacity);
  const paint: PaintFn = clip ? (x, y) => (clip(x, y) ? color : CLEAR) : () => color;
  const face = fonts.resolve(it.font.family, it.font.bold, it.font.italic);
  // Anchor: middle/end shift the start by the measured width
  const width = fonts.measure(it.text, it.font);
  let x = it.anchor === "middle" ? it.x - width / 2 : it.anchor === "end" ? it.x - width : it.x;
  const startX = x;
  if (face) {
    const k = it.font.size / face.font.unitsPerEm;
    const shear = face.syntheticItalic ? 0.2 : 0;
    const polys: Polyline[] = [];
    let prev = -1;
    for (const ch of it.text) {
      const g = face.font.glyphId(ch.codePointAt(0) ?? 32);
      if (prev >= 0) x += face.font.kerning(prev, g) * k;
      // Glyph space (y up) → scene points (y down, italic shear) → device pixels (any affine, rotation included)
      const gt = compose(t, { a: k, b: 0, c: -k * shear, d: -k, e: x, f: it.y });
      const outline = face.font.outline(g);
      if (outline) polys.push(...outlinePolys(outline, gt));
      x += face.font.advance(g) * k + (face.syntheticBold ? it.font.size * 0.02 : 0);
      prev = g;
    }
    if (polys.length) {
      c.fillPolylines(polys, paint);
      // Synthetic bold: stroke the outline thinly to thicken the glyphs
      if (face.syntheticBold) c.strokePolylines(polys.map((p) => ({ ...p, closed: true })), Math.max(0.6, it.font.size * 0.035 * xScale(t)), paint);
    }
  } else {
    // No font at all: draw a light bar so text positions remain visible
    c.fillRectFast(startX * t.a + t.e, (it.y - it.font.size * 0.6) * t.d + t.f, (startX + width) * t.a + t.e, it.y * t.d + t.f, () => ({ ...color, a: color.a * 0.3 }));
  }
  // Decorations are thin rectangles under or through the run
  const thick = Math.max(1, it.font.size * 0.06 * t.d);
  if (it.underline) { const y = (it.y + it.font.size * 0.12) * t.d + t.f; c.fillRectFast(startX * t.a + t.e, y, (startX + width) * t.a + t.e, y + thick, paint); }
  if (it.strike) { const y = (it.y - it.font.size * 0.3) * t.d + t.f; c.fillRectFast(startX * t.a + t.e, y, (startX + width) * t.a + t.e, y + thick, paint); }
}

/** TrueType quadratic contours → polylines (implied on-curve points between consecutive off-curve points). */
function outlinePolys(o: GlyphOutline, t: Transform): Polyline[] {
  const out: Polyline[] = [];
  for (const ct of o.contours) {
    if (ct.length < 2) continue;
    // Start at an on-curve point (or the midpoint of the first two off-curve points)
    const startIdx = ct.findIndex((p) => p.on);
    const pts = startIdx >= 0 ? [...ct.slice(startIdx), ...ct.slice(0, startIdx)] : ct;
    const first = startIdx >= 0 ? pts[0]! : { x: (ct[0]!.x + ct[1]!.x) / 2, y: (ct[0]!.y + ct[1]!.y) / 2, on: true };
    const poly: number[] = [];
    const put = (x: number, y: number): void => { poly.push(t.a * x + t.c * y + t.e, t.b * x + t.d * y + t.f); };
    put(first.x, first.y);
    let cx = first.x, cy = first.y;
    const n = pts.length;
    for (let i = startIdx >= 0 ? 1 : 0; i <= n; i++) {
      const p = i === n ? first : pts[i % n]!;
      if (p.on) { put(p.x, p.y); cx = p.x; cy = p.y; continue; }
      // Off-curve: the end point is the next on-curve point or the implied midpoint
      const nx = i + 1 >= n ? first : pts[(i + 1) % n]!;
      const ex = nx.on ? nx.x : (p.x + nx.x) / 2, ey = nx.on ? nx.y : (p.y + nx.y) / 2;
      // Flatten the quadratic with a fixed number of steps (glyphs are small)
      for (let s = 1; s <= 4; s++) { const u = s / 4, v = 1 - u; put(v * v * cx + 2 * v * u * p.x + u * u * ex, v * v * cy + 2 * v * u * p.y + u * u * ey); }
      cx = ex; cy = ey;
      if (nx.on) i++;
    }
    out.push({ pts: poly, closed: true });
  }
  return out;
}
