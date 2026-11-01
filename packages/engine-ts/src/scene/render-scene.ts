// Scene → Bitmap (ADR 0008: Word and Slides render to bitmaps in the engine). Handles scale, tiles (area),
// paper themes, per-shape animation state, text through TrueType outlines, images through the decoders.

import type { Bitmap, PaperTheme } from "@viewdocs/core";
import { Canvas, parseColor, type PaintFn, type Rgba } from "../raster/canvas.js";
import { flattenPath, type Polyline, type Transform } from "../raster/path.js";
import { decodeImage, type DecodedImage } from "../image/decode.js";
import type { FontDb } from "../fonts/font-db.js";
import type { GlyphOutline } from "../fonts/truetype.js";
import type { Paint, Scene, SceneItem, ShapeState } from "./scene.js";
import { PAPER_COLORS, mapColor } from "./paper.js";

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
    // 3. Per-shape animation: translate/scale about the item, multiply alpha, clip for wipes
    const t = st ? shapeTransform(base, st, itemBox(it)) : base;
    drawItem(canvas, it, t, paper, st?.opacity ?? 1, fonts, images, st?.reveal ? clipFor(st.reveal, itemBox(it), t) : undefined);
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
    case "path": return { x: 0, y: 0, w: 0, h: 0 };
  }
}

/** Composes the animation offset and scale (about the item's centre) with the base transform. */
function shapeTransform(base: Transform, st: ShapeState, box: { x: number; y: number; w: number; h: number }): Transform {
  const cx = box.x + box.w / 2, cy = box.y + box.h / 2;
  // x' = base(scale·(x − c) + c + d)
  const s = st.scale;
  return { a: base.a * s, b: 0, c: 0, d: base.d * s, e: base.a * (cx - s * cx + st.dx) + base.e, f: base.d * (cy - s * cy + st.dy) + base.f };
}

/** Device-space clip rectangle for a wipe reveal. */
function clipFor(rv: NonNullable<ShapeState["reveal"]>, box: { x: number; y: number; w: number; h: number }, t: Transform): { x0: number; y0: number; x1: number; y1: number } {
  // The box in device pixels; the reveal clips everything past the revealed fraction
  const x0 = box.x * t.a + t.e, y0 = box.y * t.d + t.f, x1 = (box.x + box.w) * t.a + t.e, y1 = (box.y + box.h) * t.d + t.f;
  const f = Math.min(1, Math.max(0, rv.frac));
  // Half-planes are open on three sides
  switch (rv.from) {
    case "left": return { x0: -1e9, y0: -1e9, x1: x0 + (x1 - x0) * f, y1: 1e9 };
    case "right": return { x0: x1 - (x1 - x0) * f, y0: -1e9, x1: 1e9, y1: 1e9 };
    case "top": return { x0: -1e9, y0: -1e9, x1: 1e9, y1: y0 + (y1 - y0) * f };
    case "bottom": return { x0: -1e9, y0: y1 - (y1 - y0) * f, x1: 1e9, y1: 1e9 };
  }
}

/** A paint function for a colour or gradient, with paper mapping, opacity and an optional clip. */
function paintOf(p: Paint, paper: PaperTheme, opacity: number, box: { x0: number; y0: number; x1: number; y1: number }, clip?: { x0: number; y0: number; x1: number; y1: number }): PaintFn {
  // Wrap a paint in the reveal clip when there is one
  const clipped = (f: PaintFn): PaintFn => (clip ? (x, y) => (x < clip.x0 || x > clip.x1 || y < clip.y0 || y > clip.y1 ? { r: 0, g: 0, b: 0, a: 0 } : f(x, y)) : f);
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
function drawItem(c: Canvas, it: SceneItem, t: Transform, paper: PaperTheme, opacity: number, fonts: FontDb, images: ImageCache, clip?: { x0: number; y0: number; x1: number; y1: number }): void {
  // Stroke widths scale with the transform but never vanish; dashes scale with the width
  const sw = (w: number | undefined): number => Math.max(0.5, (w ?? 1) * t.a);
  const dash = (on: boolean | undefined, w: number): readonly number[] | undefined => (on ? [w * 4, w * 3] : undefined);
  switch (it.type) {
    // Rectangles: optional rounded corners, fill then stroke
    case "rect": {
      const polys = flattenPath(rectPath(it.x, it.y, it.w, it.h, it.radius), t);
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
      if (it.fill) c.fillPolylines(polys.filter((p) => p.pts.length >= 6), paintOf(it.fill, paper, opacity, bboxOf(polys), clip));
      if (it.stroke) c.strokePolylines(polys, sw(it.strokeWidth), paintOf(it.stroke, paper, opacity, bboxOf(polys), clip), dash(it.dash, sw(it.strokeWidth)));
      return;
    }
    case "image": {
      // Images: decoded once per byte array; undecodable ones show a grey placeholder
      const img = images.get(it.bytes);
      const x = it.x * t.a + t.e, y = it.y * t.d + t.f;
      // Undecodable images draw a neutral placeholder box so the layout stays visible
      if (!img) { c.fillRectFast(x, y, x + it.w * t.a, y + it.h * t.d, () => parseColor("#e0e0e0", opacity)); return; }
      c.drawImage(img, x, y, it.w * t.a, it.h * t.d, it.crop, opacity);
      return;
    }
    case "text":
      drawText(c, it, t, paper, opacity, fonts, clip);
      return;
  }
}

/** Draws text glyph by glyph from TrueType outlines, with synthetic bold/italic, underline and strikethrough. */
function drawText(c: Canvas, it: Extract<SceneItem, { type: "text" }>, t: Transform, paper: PaperTheme, opacity: number, fonts: FontDb, clip?: { x0: number; y0: number; x1: number; y1: number }): void {
  const color = parseColor(mapColor(it.color, paper), opacity);
  const paint: PaintFn = clip ? (x, y) => (x < clip.x0 || x > clip.x1 || y < clip.y0 || y > clip.y1 ? { r: 0, g: 0, b: 0, a: 0 } : color) : () => color;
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
      // Glyph space (y up) → scene points (y down) → device pixels
      const gt: Transform = { a: t.a * k, b: 0, c: -t.a * k * shear, d: -t.d * k, e: t.a * x + t.e, f: t.d * it.y + t.f };
      const outline = face.font.outline(g);
      if (outline) polys.push(...outlinePolys(outline, gt));
      x += face.font.advance(g) * k + (face.syntheticBold ? it.font.size * 0.02 : 0);
      prev = g;
    }
    if (polys.length) {
      c.fillPolylines(polys, paint);
      // Synthetic bold: stroke the outline thinly to thicken the glyphs
      if (face.syntheticBold) c.strokePolylines(polys.map((p) => ({ ...p, closed: true })), Math.max(0.6, it.font.size * 0.035 * t.a), paint);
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
