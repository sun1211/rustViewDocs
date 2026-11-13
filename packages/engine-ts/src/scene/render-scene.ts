// Scene → Bitmap (ADR 0008: Word and Slides render to bitmaps in the engine). Handles scale, tiles (area),
// paper themes, per-shape animation state, text through TrueType outlines, images through the decoders.

import type { Bitmap, PaperTheme } from "@viewdocs/core";
import { Canvas, parseColor, type PaintFn, type Rgba } from "../raster/canvas.js";
import { flattenPath, type Polyline, type Transform } from "../raster/path.js";
import { decodeImage, reductionFor, type DecodedImage } from "../image/decode.js";
import type { JpegScale } from "../image/jpeg.js";
import { PictureCache, type PictureKeeper, type PictureLike } from "../image/picture-cache.js";
import type { ReducedCopies } from "../raster/reduce.js";
import type { FontDb } from "../fonts/font-db.js";
import type { GlyphOutline } from "../fonts/truetype.js";
import type { BoxPt, Glow, Paint, Reflection, Scene, SceneItem, ShapeMask, ShapeState, Shadow } from "./scene.js";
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

/** Decodes picture bytes, at 1/`scaleDenom` of their size when that is above 1 (JPEG only); the default is the engine's decoder, tests pass a counting one. */
export type ImageDecoder = (bytes: Uint8Array, scaleDenom?: JpegScale) => DecodedImage | undefined;

/** Byte budget of the picture cache when the host gives none (the desktop profile's `maxDecodedImageBytes`). */
export const DEFAULT_PICTURE_BYTES = 256 * 1024 * 1024;

/**
 * One document's view of the engine's picture cache: decoded images keyed by the byte array identity, inside the shared byte budget
 * (see `PictureCache`). It remembers what it kept, so closing the document gives those pictures back at once.
 */
export class ImageCache implements PictureKeeper {
  /** Decoded pictures, their reduced copies and PDF images of every document share this budget. */
  readonly pictures: PictureCache;
  /** The keys this document stored. */
  private readonly scope = new Set<string>();
  /**
   * @param decode the decoder to use (a test hook; the engine always uses the default)
   * @param pictures the shared cache (a new one with the default budget when a test gives none)
   * @param reducedDecode whether JPEGs drawn small are decoded at reduced size (the engine option; off gives the full decode every time)
   */
  constructor(private readonly decode: ImageDecoder = (bytes, d) => decodeImage(bytes, undefined, d), pictures: PictureCache = new PictureCache(DEFAULT_PICTURE_BYTES), readonly reducedDecode = true) {
    this.pictures = pictures;
  }
  /**
   * Decodes once per byte array (and reduction) while it is kept; undefined when not decodable (that is remembered, so it is not
   * retried). A reduction above 1 is a JPEG decoded at that fraction of its size; the cache key carries it, so a picture drawn at two
   * sizes keeps the copy of each.
   */
  get(bytes: Uint8Array, scaleDenom: JpegScale = 1): DecodedImage | undefined {
    // The full picture, when it has been decoded already, serves every size (that is what the painter reduces from without reduced decoding)
    if (scaleDenom > 1) { const full = this.peek<DecodedImage>(bytes, "decode"); if (full) return full; }
    return this.keep(bytes, scaleDenom === 1 ? "decode" : `decode/${scaleDenom}`, () => this.decode(bytes, scaleDenom));
  }
  /** The reduction to decode a picture at when it is drawn into a box of `w` × `h` device pixels (1 when reduced decoding is off). */
  reductionFor(bytes: Uint8Array, w: number, h: number, crop?: { readonly l: number; readonly t: number; readonly r: number; readonly b: number }): JpegScale {
    return this.reducedDecode ? reductionFor(bytes, w, h, crop) : 1;
  }
  /** The picture kept from `owner` under `tag`, if any. */
  peek<V extends PictureLike>(owner: object, tag: string): V | undefined { return this.pictures.peek<V>(owner, tag); }
  /** Keeps a picture made from `owner` in the shared cache, under this document's scope. */
  keep<V extends PictureLike>(owner: object, tag: string, make: () => V | undefined): V | undefined {
    return this.pictures.keep(owner, tag, make, this.scope);
  }
  /** Drops what this document kept (it closed); the rest of the shared cache stays. */
  release(): void { this.pictures.forget(this.scope); }
  /** The reduced copies of decoded pictures, kept inside the same budget. */
  readonly reduced: ReducedCopies = (img, bx, by, make) => this.keep(img.rgba, `reduce:${bx},${by}`, make) ?? make();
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
    // A clipped item paints only inside its box mapped to device pixels (the box of its four corners)
    if (it.clip) {
      const xs = [0, 1].flatMap((i) => [0, 1].map((j) => (it.clip!.x + i * it.clip!.w) * t.a + (it.clip!.y + j * it.clip!.h) * t.c + t.e));
      const ys = [0, 1].flatMap((i) => [0, 1].map((j) => (it.clip!.x + i * it.clip!.w) * t.b + (it.clip!.y + j * it.clip!.h) * t.d + t.f));
      canvas.clipBox = { x0: Math.floor(Math.min(...xs)), y0: Math.floor(Math.min(...ys)), x1: Math.ceil(Math.max(...xs)), y1: Math.ceil(Math.max(...ys)) };
    }
    drawWithEffects(canvas, st?.tints?.length ? tintItem(it, st.tints) : it, t, paper, st?.opacity ?? 1, fonts, images, st && (st.clip || st.mask) ? visibility(st, box, t) : undefined);
    canvas.clipBox = undefined;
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

/** Device outline of a shape item (rectangles, paths, pictures); empty for text and lines. */
function silhouette(it: SceneItem, t: Transform): Polyline[] {
  // Rectangles and pictures by their box (with rounded corners), paths by their closed subpaths
  if (it.type === "rect") return flattenPath(rectPath(it.x, it.y, it.w, it.h, it.radius), t).map((p) => ({ ...p, closed: true }));
  if (it.type === "image") return flattenPath(rectPath(it.x, it.y, it.w, it.h), t).map((p) => ({ ...p, closed: true }));
  return it.type === "path" ? flattenPath(it.d, t) : [];
}

/** The item without its effects (drawn inside an effect layer). */
function plainItem(it: SceneItem): SceneItem {
  // Copy and drop the effect fields; the rest of the item stays as it is
  const { shadow: _s, glow: _g, softEdge: _e, reflection: _r, ...rest } = it;
  return rest;
}

/**
 * Draws an item with its effects: outer shadow, glow under it, soft edges feathering it and a reflection below it.
 * Items without glow, soft edges or reflection go straight to drawItem (which draws their shadow).
 */
function drawWithEffects(c: Canvas, it: SceneItem, t: Transform, paper: PaperTheme, opacity: number, fonts: FontDb, images: ImageCache, clip?: (x: number, y: number) => boolean): void {
  if (!it.glow && !it.softEdge && !it.reflection) { drawItem(c, it, t, paper, opacity, fonts, images, clip); return; }
  const polys = silhouette(it, t), closed = polys.filter((p) => p.pts.length >= 6);
  if (!closed.length) { drawItem(c, it, t, paper, opacity, fonts, images, clip); return; }
  const filled = it.type === "image" || ((it.type === "rect" || it.type === "path") && it.fill !== undefined);
  const stroked = (it.type === "rect" || it.type === "path") && it.stroke !== undefined;
  // 1. Shadow and glow go under the item
  if (it.shadow && (filled || stroked)) drawShadow(c, closed, it.shadow, t, paper, opacity);
  if (it.glow && (filled || stroked)) drawGlow(c, filled ? closed : polys, it.glow, t, paper, opacity, filled);
  // 2. The item into a layer the size of its device box (a stroke margin added; columns limited to the canvas)
  const plain = plainItem(it), bb = bboxOf(closed);
  const pad = Math.ceil((stroked && (it.type === "rect" || it.type === "path") ? (it.strokeWidth ?? 1) * xScale(t) : 0) / 2) + 2;
  const x0 = Math.max(0, Math.floor(bb.x0) - pad), x1 = Math.min(c.width, Math.ceil(bb.x1) + pad), y0 = Math.floor(bb.y0) - pad, y1 = Math.ceil(bb.y1) + pad;
  const lw = x1 - x0, lh = y1 - y0;
  if (lw <= 0 || lh <= 0 || lw * lh > MAX_SHADOW_PIXELS) { drawItem(c, plain, t, paper, opacity, fonts, images, clip); return; }
  const layer = new Canvas(lw, lh);
  drawItem(layer, plain, compose({ a: 1, b: 0, c: 0, d: 1, e: -x0, f: -y0 }, t), paper, 1, fonts, images, clip ? (x, y) => clip(x + x0, y + y0) : undefined);
  const local = closed.map((p) => ({ ...p, pts: p.pts.map((v, i) => (i % 2 === 0 ? v - x0 : v - y0)) }));
  // 3. Soft edges fade the layer towards the outline, then the layer is composited with the item's opacity
  if (it.softEdge) feather(layer, local, it.softEdge * xScale(t));
  c.drawImage(layer, x0, y0, lw, lh, undefined, opacity);
  // 4. The reflection mirrors the layer about the shape's bottom edge
  if (it.reflection) drawReflection(c, layer, x0, y0, bb.y0, bb.y1, it.reflection, xScale(t), opacity);
}

/**
 * Glow: the silhouette (filled when the item is filled, else its outline) stroked 0.95 × radius wide and blurred
 * with σ ≈ 0.17 × radius, so it is half strength about half the radius out and gone by the radius.
 * Engine: $DECKCRAFT render::renderer cast_effects (glow), measured there on PowerPoint's export.
 */
function drawGlow(c: Canvas, polys: readonly Polyline[], g: Glow, t: Transform, paper: PaperTheme, opacity: number, filled: boolean): void {
  // Glow size in device pixels and the scratch mask around the silhouette
  const rad = g.radius * xScale(t);
  let r = Math.max(0, Math.round(0.17 * rad));
  const bb = bboxOf(polys), m = Math.ceil(rad * 0.5 + 3 * r + 2);
  const x0 = Math.max(0, Math.floor(bb.x0) - m), y0 = Math.max(0, Math.floor(bb.y0) - m);
  const x1 = Math.min(c.width, Math.ceil(bb.x1) + m), y1 = Math.min(c.height, Math.ceil(bb.y1) + m);
  const mw = x1 - x0, mh = y1 - y0;
  if (mw <= 0 || mh <= 0 || rad <= 0) return;
  if (mw * mh > MAX_SHADOW_PIXELS) r = 0;
  // Coverage: the widened outline, plus the inside for filled items
  const scratch = new Canvas(mw, mh);
  const local = polys.map((p) => ({ ...p, pts: p.pts.map((v, i) => (i % 2 === 0 ? v - x0 : v - y0)) }));
  if (filled) scratch.fillPolylines(local, () => SOLID);
  scratch.strokePolylines(local, rad * 0.95, () => SOLID);
  const a = new Float32Array(mw * mh);
  for (let i = 0; i < a.length; i++) a[i] = scratch.rgba[i * 4 + 3]!;
  blurAlpha(a, mw, mh, r);
  // The blurred coverage is painted in the glow colour (its alpha included)
  const mask = new Uint8Array(a.length);
  for (let i = 0; i < a.length; i++) mask[i] = Math.min(255, Math.round(a[i]!));
  c.drawMask(mask, mw, mh, x0, y0, parseColor(mapColor(g.color, paper), opacity));
}

/**
 * Soft edges: multiplies the layer's alpha by a ramp that is 0 on the outline and 1 at `rad` pixels inside it. The
 * ramp is the shape's coverage blurred with σ = rad / 2 and remapped from [0.5, Φ(2)] to [0, 1].
 * Engine: $DECKCRAFT render::renderer draw_feather (soft_edge); there a blurred inset layer, here a remapped blur.
 */
function feather(layer: Canvas, polys: readonly Polyline[], rad: number): void {
  // Coverage of the shape with a margin of three blur radii, so the blur's clamped edges stay empty
  const w = layer.width, h = layer.height, r = Math.max(1, Math.round(rad / 2)), m = 3 * r + 1, cw = w + 2 * m, chh = h + 2 * m;
  if (cw * chh > MAX_SHADOW_PIXELS) return;
  const cov = new Canvas(cw, chh);
  cov.fillPolylines(polys.map((p) => ({ ...p, pts: p.pts.map((v) => v + m) })), () => SOLID);
  const a = new Float32Array(cw * chh);
  for (let i = 0; i < a.length; i++) a[i] = cov.rgba[i * 4 + 3]! / 255;
  blurAlpha(a, cw, chh, r);
  // Remap: the outline (half coverage after the blur) becomes 0, two σ inside becomes 1
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const f = Math.min(1, Math.max(0, (a[(y + m) * cw + x + m]! - 0.5) / 0.477)), i = (y * w + x) * 4 + 3;
    layer.rgba[i] = Math.round(layer.rgba[i]! * f);
  }
}

/**
 * Reflection: the layer flipped about the shape's bottom edge (`top`..`bottom` device rows), `dist` below it and
 * scaled by `scale`, its opacity fading from startA to endA over endPos of the shape's height, then blurred.
 * Engine: $DECKCRAFT render::renderer cast_effects (reflection). Deliberate difference: the end alpha and the
 * vertical scale are used and the reference's fixed 60 % opacity is not.
 */
function drawReflection(c: Canvas, layer: Canvas, x0: number, y0: number, top: number, bottom: number, rf: Reflection, k: number, opacity: number): void {
  const w = layer.width, h = layer.height, shapeH = Math.max(1, bottom - top);
  // Blur radius (σ ≈ half the blur distance, as in the reference) and a margin of three radii for its spread
  const r = Math.min(64, Math.round(rf.blur * k * 0.5)), m = r > 0 ? 3 * r + 1 : 0, bw = w + 2 * m, bh = h + 2 * m;
  if (bw * bh > MAX_SHADOW_PIXELS) return;
  // Flipped rows, premultiplied so the blur does not darken the edges, with the fade per row
  const n4 = bw * bh, ch = [new Float32Array(n4), new Float32Array(n4), new Float32Array(n4), new Float32Array(n4)] as const;
  for (let j = 0; j < h; j++) {
    // Row j of the reflection is source row h-1-j; its distance from the bottom edge sets the fade
    const src = h - 1 - j, v = Math.max(0, (bottom - (y0 + src + 0.5)) / shapeH);
    const fade = v <= rf.endPos ? rf.startA + (rf.endA - rf.startA) * (v / rf.endPos) : 0;
    for (let x = 0; x < w; x++) {
      const si = (src * w + x) * 4, di = (j + m) * bw + x + m, al = (layer.rgba[si + 3]! / 255) * fade;
      ch[0][di] = layer.rgba[si]! * al; ch[1][di] = layer.rgba[si + 1]! * al; ch[2][di] = layer.rgba[si + 2]! * al; ch[3][di] = al * 255;
    }
  }
  // Blur all four channels alike
  if (r > 0) for (const a of ch) blurAlpha(a, bw, bh, r);
  // Back to straight alpha
  const rgba = new Uint8Array(n4 * 4);
  for (let i = 0; i < n4; i++) {
    const al = ch[3][i]!, n = al > 0 ? 255 / al : 0;
    rgba[i * 4] = Math.round(ch[0][i]! * n); rgba[i * 4 + 1] = Math.round(ch[1][i]! * n); rgba[i * 4 + 2] = Math.round(ch[2][i]! * n); rgba[i * 4 + 3] = Math.round(al);
  }
  // Placement: a source row y lands at bottom + dist + (bottom − y) × scale; the margin extends it on every side
  const dist = rf.dist * k, topY = bottom + dist + (bottom - (y0 + h)) * rf.scale;
  c.drawImage({ width: bw, height: bh, rgba }, x0 - m, topY - m * rf.scale, bw, bh * rf.scale, undefined, opacity);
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

/** True for a transform that only scales and moves (no rotation, skew or mirroring): boxes stay axis-aligned there, so their edges can sit on whole pixels. */
function isUpright(t: Transform): boolean {
  return Math.abs(t.b) < 1e-9 && Math.abs(t.c) < 1e-9 && t.a > 0 && t.d > 0;
}

/**
 * The device-pixel outline of a plain box with its edges moved to whole pixels, so a fill has hard edges and neighbouring boxes that share an edge share the
 * same pixels (no soft borders, no faint seams between shaded cells). A box that would vanish keeps one pixel, as a rule or a thin shading band should.
 */
function snappedBox(x: number, y: number, w: number, h: number, t: Transform): Polyline {
  // Both corners are rounded (not the size), so the same edge rounds the same way from either neighbour
  const x0 = Math.round(t.a * x + t.e), y0 = Math.round(t.d * y + t.f);
  let x1 = Math.round(t.a * (x + w) + t.e), y1 = Math.round(t.d * (y + h) + t.f);
  if (x1 === x0 && w > 0) x1 = x0 + 1;
  if (y1 === y0 && h > 0) y1 = y0 + 1;
  return { pts: [x0, y0, x1, y0, x1, y1, x0, y1], closed: true };
}

/** A horizontal or vertical line moved sideways so its near edge falls on a whole pixel (`width` is its device width); other lines are returned as they are. */
function snappedRule(polys: readonly Polyline[], width: number): readonly Polyline[] {
  const p = polys[0];
  if (polys.length !== 1 || !p || p.pts.length !== 4) return polys;
  const [x1, y1, x2, y2] = p.pts as [number, number, number, number];
  // Horizontal: move y so (y - width / 2) is a whole number; vertical: the same for x
  if (Math.abs(y1 - y2) < 1e-9) { const y = Math.round(y1 - width / 2) + width / 2; return [{ pts: [x1, y, x2, y], closed: false }]; }
  if (Math.abs(x1 - x2) < 1e-9) { const x = Math.round(x1 - width / 2) + width / 2; return [{ pts: [x, y1, x, y2], closed: false }]; }
  return polys;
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
      // A plain filled box (square corners, no stroke or shadow) is filled on whole pixels; anything else keeps its exact edges
      const crisp = !it.radius && !it.stroke && !it.shadow && isUpright(t);
      if (it.fill) c.fillPolylines(crisp ? [snappedBox(it.x, it.y, it.w, it.h, t)] : polys, paintOf(it.fill, paper, opacity, bboxOf(polys), clip));
      if (it.stroke) c.strokePolylines(polys.map((p) => ({ ...p, closed: true })), sw(it.strokeWidth), paintOf(it.stroke, paper, opacity, bboxOf(polys), clip), dash(it.dash, sw(it.strokeWidth)));
      return;
    }
    // Lines and paths: flattened in device space before filling or stroking
    case "line": {
      const polys = flattenPath(`M${it.x1} ${it.y1} L${it.x2} ${it.y2}`, t);
      // A horizontal or vertical rule is moved across its direction so one edge of it lies on a pixel boundary: a 1 px rule is then one crisp row or column
      c.strokePolylines(isUpright(t) ? snappedRule(polys, sw(it.width)) : polys, sw(it.width), paintOf(it.color, paper, opacity, bboxOf(polys), clip), dash(it.dash, sw(it.width)));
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
      // Images stay axis-aligned: placed at their transformed centre with the transformed size
      const w = it.w * xScale(t), h = it.h * yScale(t);
      // Images: decoded once per byte array (a JPEG drawn small is decoded at reduced size); undecodable ones show a grey placeholder
      const img = it.pixels ?? images.get(it.bytes, images.reductionFor(it.bytes, w, h, it.crop));
      const cx = t.a * (it.x + it.w / 2) + t.c * (it.y + it.h / 2) + t.e, cy = t.b * (it.x + it.w / 2) + t.d * (it.y + it.h / 2) + t.f;
      const x = cx - w / 2, y = cy - h / 2;
      // Undecodable images draw a neutral placeholder box so the layout stays visible
      if (!img) { c.fillRectFast(x, y, x + w, y + h, () => parseColor("#e0e0e0", opacity)); return; }
      // A picture's own opacity (washout) multiplies the shape's animation opacity
      c.drawImage(img, x, y, w, h, it.crop, opacity * Math.min(1, Math.max(0, it.alpha ?? 1)), it.flipH === true, it.flipV === true, images.reduced);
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
  // Anchor: middle/end shift the start by the measured width (character spacing included)
  const track = it.tracking ?? 0;
  const width = fonts.measure(it.text, it.font) + (track ? track * it.text.length : 0);
  let x = it.anchor === "middle" ? it.x - width / 2 : it.anchor === "end" ? it.x - width : it.x;
  const startX = x;
  // The baseline moves onto a whole device pixel (upright, unrotated text only): flat letter bottoms and the x-height line then fall on pixel rows instead
  // of being smeared over two. Light vertical hinting: the ink stays exactly the same, only less of it is mid-grey; horizontal positions are untouched.
  const upright = Math.abs(t.b) < 1e-9 && Math.abs(t.c) < 1e-9 && t.d > 0;
  const baseY = upright ? it.y + (Math.round(it.y * t.d + t.f) - (it.y * t.d + t.f)) / t.d : it.y;
  const inked: number[] = [];
  if (face) {
    const k = it.font.size / face.font.unitsPerEm;
    const shear = face.syntheticItalic ? 0.2 : 0;
    const polys: Polyline[] = [];
    let prev = -1;
    for (const ch of it.text) {
      const cp = ch.codePointAt(0) ?? 32;
      // Where each non-space character starts and ends, for words-only underlines
      const x0 = x;
      let g = face.font.glyphId(cp), font = face.font, kk = k;
      // A character the face lacks is drawn from the face that has it (or a lookalike), as `measure` counted it
      const fb = g === 0 ? fonts.glyphFallback(cp, face.font, it.font.bold, it.font.italic) : undefined;
      if (fb) { font = fb.font; g = fb.glyph; kk = it.font.size / fb.font.unitsPerEm; }
      if (prev >= 0 && !fb) x += face.font.kerning(prev, g) * k;
      // Glyph space (y up) → scene points (y down, italic shear) → device pixels (any affine, rotation included)
      const gt = compose(t, { a: kk, b: 0, c: -kk * shear, d: -kk, e: x, f: baseY });
      const outline = font.outline(g);
      if (outline) polys.push(...outlinePolys(outline, gt));
      x += font.advance(g) * kk + (face.syntheticBold ? it.font.size * 0.02 : 0) + track;
      prev = fb ? -1 : g;
      if (!/\s/.test(ch)) inked.push(x0, x);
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
  // Underline and strikethrough follow a horizontally scaled run (w:w) to its drawn end
  const decoW = width * (it.stretch ?? 1);
  if (it.underline) drawUnderline(c, it, t, startX, decoW, thick, inked, it.underlineColor ? solidPaint(parseColor(mapColor(it.underlineColor, paper), opacity), clip) : paint);
  if (it.strike) { const y = (it.y - it.font.size * 0.3) * t.d + t.f; c.fillRectFast(startX * t.a + t.e, y, (startX + decoW) * t.a + t.e, y + thick, paint); }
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

/** A paint function for one colour, honouring a clip mask when there is one. */
function solidPaint(color: ReturnType<typeof parseColor>, clip?: (x: number, y: number) => boolean): PaintFn {
  return clip ? (x, y) => (clip(x, y) ? color : CLEAR) : () => color;
}

/**
 * Draws an underline below a text item in its style: single and words-only bars (words skips the spaces), a thicker
 * bar, two thin bars, dots, dashes or a wave. Positions are scene points mapped through `t` (no rotation).
 */
function drawUnderline(c: Canvas, it: Extract<SceneItem, { type: "text" }>, t: Transform, startX: number, width: number, thick: number, inked: readonly number[], paint: PaintFn): void {
  const y = (it.y + it.font.size * 0.12) * t.d + t.f;
  const X = (v: number): number => v * t.a + t.e;
  const style = it.underlineStyle ?? "single";
  // Horizontal spans to underline: the whole run, or each run of non-space characters
  const spans: [number, number][] = [];
  if (style === "words" && inked.length) for (let i = 0; i < inked.length; i += 2) {
    const a = inked[i]!, b = inked[i + 1]!, last = spans[spans.length - 1];
    if (last && Math.abs(last[1] - a) < 0.01) last[1] = b; else spans.push([a, b]);
  } else spans.push([startX, startX + width]);
  for (const [a, b] of spans) {
    const xa = X(a), xb = X(b);
    // Bars: single (and words), thick at twice the weight, double as two thinner bars a bar apart
    if (style === "single" || style === "words") c.fillRectFast(xa, y, xb, y + thick, paint);
    else if (style === "thick") c.fillRectFast(xa, y, xb, y + thick * 2, paint);
    else if (style === "double") { const h = Math.max(1, thick * 0.7); c.fillRectFast(xa, y, xb, y + h, paint); c.fillRectFast(xa, y + h * 2.2, xb, y + h * 3.2, paint); }
    // Dots and dashes: a stroked line with a dash pattern in device pixels
    else if (style === "dotted" || style === "dashed") c.strokePolylines([{ pts: [xa, y + thick / 2, xb, y + thick / 2], closed: false }], thick, paint, style === "dotted" ? [thick, thick * 1.5] : [thick * 4, thick * 2]);
    else {
      // Wave: a zigzag a little taller than the bar, one period every four bar widths
      const pts: number[] = [], period = Math.max(3, thick * 4), amp = Math.max(1, thick);
      for (let x = xa, k = 0; x <= xb + 0.01 && k < 20000; x += period / 2, k++) pts.push(Math.min(x, xb), y + (k % 2 ? amp : 0));
      if (pts.length >= 4) c.strokePolylines([{ pts, closed: false }], thick, paint);
    }
  }
}
