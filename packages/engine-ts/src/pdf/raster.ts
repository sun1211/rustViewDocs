// Display list → bitmap (software, straight-alpha RGBA): fills (non-zero and even-odd), strokes with caps, joins and
// dashes, images under any affine placement, shadings, tiling patterns, clip paths (boxes for rectangles, coverage masks
// otherwise), constant alpha, separable blend modes and soft masks. One display list serves every scale and tile.
// Engine: hayro (render_into with x_offset/y_offset/width/height), vello_cpu as the reference rasteriser; here the
// engine's own `Canvas` paints (signed-area anti-aliased fills).

import type { Bitmap, PaperTheme } from "@viewdocs/core";
import { Canvas, parseColor, type PaintFn, type Rgba } from "../raster/canvas.js";
import { alphaPlane, blurPlane, blurRgba, morph } from "../raster/blur.js";
import type { Polyline } from "../raster/path.js";
import { reductionOf } from "../image/decode.js";
import type { PictureKeeper } from "../image/picture-cache.js";
import { PAPER_COLORS, mapColor } from "../scene/paper.js";
import type { BlendMode, Clip, DisplayOp, GroupFilter, MeshShading, Paint, PageDisplay, PdfImage, SoftMask, TilingPattern } from "./display.js";
import { IDENTITY, applyMatrix, invertMatrix, meanScale, multiply, type Matrix } from "./geometry.js";

/** Rendering options. */
export interface PdfRenderOptions {
  /** Device pixels per point. */
  readonly scale: number;
  /** Area of the page to render in points (a tile); default the whole page. */
  readonly area?: { readonly x: number; readonly y: number; readonly w: number; readonly h: number };
  readonly paper?: PaperTheme;
  readonly signal?: AbortSignal;
  /**
   * Reduced copies of large images, shared between renders (the page, its thumbnail and every tile of a scan reduce the same
   * picture). The caller owns it, so the entries live and die with the decoded images they belong to; without one, the cache
   * lasts for this render only.
   */
  readonly shrunk?: ReducedImages;
}

/** Reduced copies of images by integer factor: `reduce` returns the kept copy for this image and factor, or makes and keeps it. */
export interface ReducedImages { reduce(img: PdfImage, factor: number): PdfImage }

/** Reduced copies held as long as their image is (a weak key); unbounded, so for callers without a picture budget. */
export function weakReductions(): ReducedImages {
  // One map of factor → copy per image; the image is the weak key, so the copies go with it
  const byImage = new WeakMap<PdfImage, Map<number, PdfImage>>();
  return {
    reduce(img, factor) {
      // The copy for this image and factor, made on first use
      // A hit returns the copy kept before, with no work
      let byFactor = byImage.get(img);
      if (!byFactor) { byFactor = new Map(); byImage.set(img, byFactor); }
      const hit = byFactor.get(factor);
      if (hit) return hit;
      const made = shrinkImage(img, factor);
      byFactor.set(factor, made);
      return made;
    },
  };
}

/** Reduced copies kept inside the engine's picture budget: evicted ones are made again when a page needs them. */
export function pictureReductions(pictures: PictureKeeper): ReducedImages {
  // `keep` makes the copy on a miss; a reduction never fails, so the result is always there
  return { reduce: (img, factor) => pictures.keep(img, `shrink:${factor}`, () => shrinkImage(img, factor)) ?? shrinkImage(img, factor) };
}

/** A resolved clip in device pixels: a box, and a coverage mask when the clip is not a rectangle. */
interface ResolvedClip {
  readonly x0: number; readonly y0: number; readonly x1: number; readonly y1: number;
  readonly mask: { readonly x0: number; readonly y0: number; readonly w: number; readonly h: number; readonly data: Uint8Array } | undefined;
}

/** Per-render state shared by all ops (and by nested renders of soft masks and pattern cells, which get their own). */
interface Target {
  readonly canvas: Canvas;
  readonly d: Matrix;
  readonly paper: PaperTheme;
  readonly signal: AbortSignal | undefined;
  readonly clips: Map<Clip, ResolvedClip>;
  readonly masks: Map<SoftMask, Uint8Array | undefined>;
  readonly cells: Map<TilingPattern, Cell | undefined>;
  readonly shrunk: ReducedImages;
  readonly colors: Map<number, string>;
  /** How many group layers enclose this target (layers are full tiles: nesting is capped). */
  readonly depth: number;
}

/** Clips kept per render (non-rectangular clips hold a mask the size of their box). */
const MAX_CACHED_CLIPS = 24;
/** Largest pattern-cell side in pixels. */
const MAX_CELL = 2048;

/** Rasterises a page (or a tile of it). Throws the signal's reason when aborted. */
export function renderDisplay(page: PageDisplay, o: PdfRenderOptions): Bitmap {
  const area = o.area ?? { x: 0, y: 0, w: page.width, h: page.height };
  // 1. Bitmap size in device pixels (rounded up so nothing is cut)
  const w = Math.max(1, Math.ceil(area.w * o.scale)), h = Math.max(1, Math.ceil(area.h * o.scale));
  const paper = o.paper ?? "light";
  const canvas = new Canvas(w, h, parseColor(PAPER_COLORS[paper].paper));
  // 2. Page points → device pixels, shifted by the tile origin
  const d: Matrix = [o.scale, 0, 0, o.scale, -area.x * o.scale, -area.y * o.scale];
  const t = newTarget(canvas, d, paper, o.signal, o.shrunk ?? weakReductions());
  drawOps(t, page.ops);
  return { width: w, height: h, rgba: canvas.rgba };
}

/** A fresh target over a canvas; `shrunk` is the render's cache of reduced images (nested targets share it). */
function newTarget(canvas: Canvas, d: Matrix, paper: PaperTheme, signal: AbortSignal | undefined, shrunk: ReducedImages, depth = 0): Target {
  return { canvas, d, paper, signal, clips: new Map(), masks: new Map(), cells: new Map(), shrunk, colors: new Map(), depth };
}

/** Paints a list of ops onto a target. */
function drawOps(t: Target, ops: readonly DisplayOp[]): void {
  let n = 0;
  // Check for cancellation every 100 ops (rendering is synchronous)
  for (const op of ops) {
    if (++n % 100 === 0 && t.signal?.aborted) throw t.signal.reason;
    drawOp(t, op);
  }
}

/** Paints one op with its clip, soft mask, blend mode and alpha. */
function drawOp(t: Target, op: DisplayOp): void {
  const c = t.canvas;
  // Resolve the clip chain first: an empty clip means nothing of this op can show
  const rc = resolveClip(t, op.clip);
  // A clip with an empty box clips everything away
  if (rc.x1 <= rc.x0 || rc.y1 <= rc.y0) return;
  c.clipBox = { x0: rc.x0, y0: rc.y0, x1: rc.x1, y1: rc.y1 };
  c.clipMask = rc.mask;
  if (op.mask) {
    const sm = softMaskOf(t, op.mask);
    if (!sm) { c.clipBox = undefined; c.clipMask = undefined; return; }
    c.clipMask = mergeMasks(c, rc, sm);
  }
  // Blend mode and the op's own kind of painting apply only while this op draws
  c.blendFn = blendFunction(op.blend);
  try {
    switch (op.t) {
      case "fill": drawFill(t, op); break;
      case "stroke": drawStroke(t, op); break;
      case "image": drawImage(t, op); break;
      case "shade": drawShade(t, op); break;
      case "group": drawGroup(t, op); break;
      case "boolean": drawBoolean(t, op); break;
    }
  } finally {
    // The canvas state belongs to this op only
    c.clipBox = undefined; c.clipMask = undefined; c.blendFn = undefined;
  }
}

// ---- clips and masks -------------------------------------------------------------------------------------

/** Resolves a clip chain into a device box and, for non-rectangular clips, a coverage mask (cached, bounded). */
function resolveClip(t: Target, clip: Clip | undefined): ResolvedClip {
  const full: ResolvedClip = { x0: 0, y0: 0, x1: t.canvas.width, y1: t.canvas.height, mask: undefined };
  if (!clip) return full;
  const hit = t.clips.get(clip);
  if (hit) return hit;
  const parent = resolveClip(t, clip.parent);
  const dev = clip.path.transform(t.d);
  const rect = dev.asRect();
  let out: ResolvedClip;
  if (rect) {
    // An axis-aligned rectangle is applied as a pixel box (edges snapped to the nearest pixel)
    out = { x0: Math.max(parent.x0, Math.round(rect[0])), y0: Math.max(parent.y0, Math.round(rect[1])), x1: Math.min(parent.x1, Math.round(rect[2])), y1: Math.min(parent.y1, Math.round(rect[3])), mask: parent.mask };
  } else {
    const own = t.canvas.coverageMask(dev.flatten(IDENTITY), clip.evenOdd);
    if (!own) out = { x0: 0, y0: 0, x1: 0, y1: 0, mask: undefined };
    else {
      // Intersect with the parent: multiply coverages over the common box
      const x0 = Math.max(parent.x0, own.x0), y0 = Math.max(parent.y0, own.y0), x1 = Math.min(parent.x1, own.x0 + own.w), y1 = Math.min(parent.y1, own.y0 + own.h);
      if (x1 <= x0 || y1 <= y0) out = { x0: 0, y0: 0, x1: 0, y1: 0, mask: undefined };
      else {
        const w = x1 - x0, h = y1 - y0, data = new Uint8Array(w * h);
        const pm = parent.mask;
        for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
          let v = own.data[(y + y0 - own.y0) * own.w + (x + x0 - own.x0)]!;
          // The parent's own mask (when it has one) multiplies in
          if (pm) { const px = x + x0 - pm.x0, py = y + y0 - pm.y0; v = px >= 0 && py >= 0 && px < pm.w && py < pm.h ? Math.round((v * pm.data[py * pm.w + px]!) / 255) : 0; }
          data[y * w + x] = v;
        }
        out = { x0, y0, x1, y1, mask: { x0, y0, w, h, data } };
      }
    }
  }
  // Bounded cache: forget the oldest entries (ops using one clip are usually consecutive)
  if (t.clips.size >= MAX_CACHED_CLIPS) { const first = t.clips.keys().next().value; if (first) t.clips.delete(first); }
  t.clips.set(clip, out);
  return out;
}

/** Renders a soft mask's group and converts it to per-pixel coverage over the whole canvas. */
function softMaskOf(t: Target, sm: SoftMask): Uint8Array | undefined {
  if (t.masks.has(sm)) return t.masks.get(sm);
  const w = t.canvas.width, h = t.canvas.height;
  // The group renders into its own canvas the size of the target; luminosity masks start from their backdrop colour
  const layer = new Canvas(w, h, sm.luminosity ? { r: sm.backdrop[0], g: sm.backdrop[1], b: sm.backdrop[2], a: 1 } : undefined);
  const sub = newTarget(layer, t.d, "light", t.signal, t.shrunk);
  drawOps(sub, sm.ops);
  const out = new Uint8Array(w * h);
  // Luminosity: the group composited over its backdrop, as gray; alpha: the group's own alpha
  for (let i = 0; i < w * h; i++) {
    const p = i * 4;
    const v = sm.luminosity ? Math.round(0.3 * layer.rgba[p]! + 0.59 * layer.rgba[p + 1]! + 0.11 * layer.rgba[p + 2]!) : layer.rgba[p + 3]!;
    out[i] = sm.invert ? 255 - v : v;
  }
  // Soft masks are rendered once per render and reused by every op that names them
  t.masks.set(sm, out);
  return out;
}

/** The product of a clip's mask (or box) and a full-canvas soft mask, over the clip's box. */
function mergeMasks(c: Canvas, rc: ResolvedClip, sm: Uint8Array): { x0: number; y0: number; w: number; h: number; data: Uint8Array } {
  // The merged mask covers the clip's box; each pixel multiplies the clip coverage by the soft mask
  const w = rc.x1 - rc.x0, h = rc.y1 - rc.y0;
  const data = new Uint8Array(w * h);
  // A rectangular clip has no mask of its own (the box alone limits it)
  const cm = rc.mask;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const X = rc.x0 + x, Y = rc.y0 + y;
    let v = sm[Y * c.width + X]!;
    if (cm) { const px = X - cm.x0, py = Y - cm.y0; v = px >= 0 && py >= 0 && px < cm.w && py < cm.h ? Math.round((v * cm.data[py * cm.w + px]!) / 255) : 0; }
    data[y * w + x] = v;
  }
  return { x0: rc.x0, y0: rc.y0, w, h, data };
}

/** The separable blend function of a mode (undefined for Normal). Inputs are backdrop and source in 0..1. */
function blendFunction(mode: BlendMode): ((b: number, s: number) => number) | undefined {
  switch (mode) {
    // Separable blend functions of ISO 32000-2 §11.3.5 on 0..1 channel values: backdrop b, source s
    case "Multiply": return (b, s) => b * s;
    case "Screen": return (b, s) => b + s - b * s;
    case "Overlay": return (b, s) => hardLight(s, b);
    case "Darken": return Math.min;
    case "Lighten": return Math.max;
    case "ColorDodge": return (b, s) => (b === 0 ? 0 : s >= 1 ? 1 : Math.min(1, b / (1 - s)));
    case "ColorBurn": return (b, s) => (b >= 1 ? 1 : s <= 0 ? 0 : 1 - Math.min(1, (1 - b) / s));
    case "HardLight": return hardLight;
    case "SoftLight": return (b, s) => {
      // W3C compositing spec formula
      if (s <= 0.5) return b - (1 - 2 * s) * b * (1 - b);
      const d = b <= 0.25 ? ((16 * b - 12) * b + 4) * b : Math.sqrt(b);
      return b + (2 * s - 1) * (d - b);
    };
    // Difference and Exclusion are symmetric in backdrop and source
    case "Difference": return (b, s) => Math.abs(b - s);
    case "Exclusion": return (b, s) => b + s - 2 * b * s;
    default: return undefined;
  }
}

/** HardLight(backdrop, source): Multiply or Screen depending on the source. */
function hardLight(b: number, s: number): number {
  return s <= 0.5 ? b * 2 * s : b + (2 * s - 1) - b * (2 * s - 1);
}

// ---- colour ----------------------------------------------------------------------------------------------

/** A solid colour under the paper theme and the op's alpha. */
function solid(t: Target, rgb: readonly [number, number, number], alpha: number): Rgba {
  // Light paper leaves document colours alone; dark and sepia remap them as Word pages do
  if (t.paper === "light") return { r: rgb[0], g: rgb[1], b: rgb[2], a: alpha };
  // Mapped colours are cached by their 24-bit value
  const key = (rgb[0] << 16) | (rgb[1] << 8) | rgb[2];
  let hex = t.colors.get(key);
  if (!hex) {
    hex = mapColor("#" + key.toString(16).padStart(6, "0"), t.paper);
    t.colors.set(key, hex);
  }
  return parseColor(hex, alpha);
}

// ---- fills and strokes -----------------------------------------------------------------------------------

function drawFill(t: Target, op: Extract<DisplayOp, { t: "fill" }>): void {
  // Flatten into device pixels, then fill with a colour or the repeating pattern cell
  const polys = op.path.flatten(t.d);
  if (polys.length === 0) return;
  const paint = paintOf(t, op.paint, op.alpha);
  if (paint) t.canvas.fillPolylines(polys, paint, op.evenOdd);
}

/** The paint function of a fill or stroke paint at a constant alpha (undefined when it cannot be made: a singular placement). */
function paintOf(t: Target, p: Paint, alpha: number): PaintFn | undefined {
  // A plain colour is constant, a shader samples its function through the inverse placement, a tiling repeats its cell
  switch (p.kind) {
    case "rgb": return constPaint(solid(t, p.color, alpha));
    case "shader": return shaderPaint(t, p, alpha);
    case "tiling": return tilingPaint(t, p.pattern, alpha);
  }
}

/** A paint function whose colour comes from a shading function evaluated at the pixel in the shading's own space. */
function shaderPaint(t: Target, p: Extract<Paint, { kind: "shader" }>, alpha: number): PaintFn | undefined {
  // Device pixel centres map back into shader space through the inverse of (shader → page → device)
  const inv = invertMatrix(multiply(p.matrix, t.d));
  if (!inv) return undefined;
  const sh = p.shading, bb = sh.bbox;
  return (x, y) => {
    // Outside the shading's own box nothing is painted; a transparent sample paints nothing either
    const sx = inv[0] * x + inv[2] * y + inv[4], sy = inv[1] * x + inv[3] * y + inv[5];
    if (bb && (sx < bb[0] || sx > bb[2] || sy < bb[1] || sy > bb[3])) return { r: 0, g: 0, b: 0, a: 0 };
    const col = sh.colorAt(sx, sy);
    return col[3] === 0 ? { r: 0, g: 0, b: 0, a: 0 } : solid(t, [col[0], col[1], col[2]], alpha * col[3]);
  };
}

function constPaint(c: Rgba): PaintFn {
  return () => c;
}

function drawStroke(t: Target, op: Extract<DisplayOp, { t: "stroke" }>): void {
  const k = meanScale(t.d);
  // Device-space width; below one pixel the line is drawn one pixel wide with proportionally less ink
  // A stroke thinner than a pixel is drawn one pixel wide with less ink, so hairlines stay visible but light
  const wDev = op.width * k;
  const eff = Math.max(1, wDev);
  const thin = wDev < 1 && wDev > 0 ? wDev : 1;
  const polys = op.path.flatten(t.d);
  const dash = op.dash.map((x) => x * k);
  // The stroke becomes polygons (segment quads, joins, caps, dashes) filled with the non-zero rule
  const outline = strokeOutline(polys, eff, op.cap, op.join, op.miter, dash, op.phase * k);
  if (outline.length === 0) return;
  const paint = paintOf(t, op.paint, op.alpha * thin);
  if (paint) t.canvas.fillPolylines(outline, paint, false);
}

/** Signed area of a point list (negative = the orientation every stroke polygon uses). */
function area(pts: readonly number[]): number {
  let a = 0;
  // Shoelace formula over the closed point list
  const n = pts.length / 2;
  for (let i = 0; i < n; i++) { const j = (i + 1) % n; a += pts[i * 2]! * pts[j * 2 + 1]! - pts[j * 2]! * pts[i * 2 + 1]!; }
  return a / 2;
}

/** A polygon in the common (negative-area) orientation, so overlapping stroke pieces union under the non-zero rule. */
function oriented(pts: number[]): Polyline {
  // Positive area means the opposite winding: reverse the points so every stroke piece has the same orientation
  if (area(pts) > 0) {
    const r: number[] = [];
    for (let i = pts.length / 2 - 1; i >= 0; i--) r.push(pts[i * 2]!, pts[i * 2 + 1]!);
    return { pts: r, closed: true };
  }
  return { pts, closed: true };
}

/** A circle polygon (device space). */
function disc(cx: number, cy: number, r: number): Polyline {
  // More segments for bigger circles, bounded so a huge radius stays cheap
  const n = Math.max(8, Math.min(48, Math.ceil(r * 3)));
  const pts: number[] = [];
  for (let i = 0; i < n; i++) { const a = (2 * Math.PI * i) / n; pts.push(cx + r * Math.cos(a), cy + r * Math.sin(a)); }
  return oriented(pts);
}

/** Splits polylines into dashes by the pattern (lengths in device pixels) starting `phase` into it. */
function dashed(polys: readonly Polyline[], pattern: readonly number[], phase: number): Polyline[] {
  // A pattern with no length cannot dash anything, so the line stays solid
  const total = pattern.reduce((a, b) => a + b, 0);
  if (!(total > 0)) return [...polys];
  const out: Polyline[] = [];
  for (const p of polys) {
    const pts = p.closed ? [...p.pts, p.pts[0]!, p.pts[1]!] : p.pts;
    // Position inside the pattern at the start of every subpath
    // Start inside the pattern at the phase offset
    let idx = 0, left = pattern[0]!, on = true, ph = ((phase % total) + total) % total;
    while (ph > 0) { if (ph >= left) { ph -= left; idx = (idx + 1) % pattern.length; left = pattern[idx]!; on = !on; } else { left -= ph; ph = 0; } }
    let cur: number[] = on ? [pts[0]!, pts[1]!] : [];
    let guard = 0;
    for (let i = 0; i + 3 < pts.length && guard < 200_000; i += 2) {
      let x0 = pts[i]!, y0 = pts[i + 1]!;
      const x1 = pts[i + 2]!, y1 = pts[i + 3]!;
      let seg = Math.hypot(x1 - x0, y1 - y0);
      // Walk the segment, switching on/off each time the current dash or gap runs out
      while (seg > left && guard++ < 200_000) {
        const f = left / seg;
        x0 += (x1 - x0) * f; y0 += (y1 - y0) * f; seg -= left;
        if (on) { cur.push(x0, y0); out.push({ pts: cur, closed: false }); cur = []; } else cur = [x0, y0];
        on = !on; idx = (idx + 1) % pattern.length; left = pattern[idx]! || 0.01;
      }
      left -= seg;
      if (on) { if (cur.length === 0) cur.push(x0, y0); cur.push(x1, y1); }
    }
    if (on && cur.length >= 4) out.push({ pts: cur, closed: false });
  }
  return out;
}

/**
 * The outline of a stroke as polygons: a quad per segment, join pieces at interior vertices and caps at open ends.
 * Cap: 0 butt, 1 round, 2 square. Join: 0 miter (with the limit), 1 round, 2 bevel.
 */
function strokeOutline(polys: readonly Polyline[], width: number, cap: number, join: number, miterLimit: number, dash: readonly number[], phase: number): Polyline[] {
  const hw = width / 2;
  const src = dash.length > 0 ? dashed(polys, dash, phase) : polys;
  const out: Polyline[] = [];
  for (const p of src) {
    // Remove repeated points so every segment has a direction
    const pts: number[] = [];
    for (let i = 0; i + 1 < p.pts.length; i += 2) {
      const x = p.pts[i]!, y = p.pts[i + 1]!;
      if (pts.length < 2 || Math.hypot(x - pts[pts.length - 2]!, y - pts[pts.length - 1]!) > 1e-6) pts.push(x, y);
    }
    // A closed path that returns to its start repeats the first point: drop it so the join there is computed once
    if (p.closed && pts.length >= 4 && Math.hypot(pts[0]! - pts[pts.length - 2]!, pts[1]! - pts[pts.length - 1]!) < 1e-6) { pts.pop(); pts.pop(); }
    const n = pts.length / 2;
    // A single point draws a dot with round caps and nothing otherwise
    if (n < 2) { if (n === 1 && cap === 1) out.push(disc(pts[0]!, pts[1]!, hw)); else if (n === 1 && cap === 2) out.push(oriented([pts[0]! - hw, pts[1]! - hw, pts[0]! + hw, pts[1]! - hw, pts[0]! + hw, pts[1]! + hw, pts[0]! - hw, pts[1]! + hw])); continue; }
    const segs = p.closed ? n : n - 1;
    for (let s = 0; s < segs; s++) {
      const ax = pts[s * 2]!, ay = pts[s * 2 + 1]!, bx = pts[((s + 1) % n) * 2]!, by = pts[((s + 1) % n) * 2 + 1]!;
      const len = Math.hypot(bx - ax, by - ay);
      const ux = (bx - ax) / len, uy = (by - ay) / len, nx = -uy * hw, ny = ux * hw;
      // Square caps extend the first and last segments of an open path by half the width
      const ea = !p.closed && s === 0 && cap === 2 ? hw : 0, eb = !p.closed && s === segs - 1 && cap === 2 ? hw : 0;
      out.push(oriented([ax - ux * ea + nx, ay - uy * ea + ny, bx + ux * eb + nx, by + uy * eb + ny, bx + ux * eb - nx, by + uy * eb - ny, ax - ux * ea - nx, ay - uy * ea - ny]));
      // Join at the end of this segment (interior vertices; all vertices of a closed path)
      const hasNext = p.closed || s < segs - 1;
      if (hasNext && hw > 0.6) {
        const cx = pts[((s + 1) % n) * 2]!, cy = pts[((s + 1) % n) * 2 + 1]!, dx = pts[((s + 2) % n) * 2]!, dy = pts[((s + 2) % n) * 2 + 1]!;
        const l2 = Math.hypot(dx - cx, dy - cy);
        if (l2 > 1e-9) {
          const vx = (dx - cx) / l2, vy = (dy - cy) / l2;
          const cross = ux * vy - uy * vx;
          const dot = ux * vx + uy * vy;
          if (Math.abs(cross) > 1e-6 || dot < 0) {
            if (join === 1) out.push(disc(cx, cy, hw));
            else {
              // The outer side of the turn is opposite the turning direction
              const side = cross > 0 ? -1 : 1;
              const p1x = cx + side * -uy * hw, p1y = cy + side * ux * hw, p2x = cx + side * -vy * hw, p2y = cy + side * vx * hw;
              const tri = [cx, cy, p1x, p1y, p2x, p2y];
              // Miter: extend the two outer edges to their intersection when within the limit
              const sinHalf = Math.sqrt(Math.max(0, (1 - dot) / 2));
              if (join === 0 && sinHalf > 1e-6 && 1 / sinHalf <= miterLimit) {
                const mx = p1x + p2x - 2 * cx, my = p1y + p2y - 2 * cy;
                const ml = Math.hypot(mx, my);
                if (ml > 1e-9) { const tip = hw / sinHalf; tri.splice(4, 0, cx + (mx / ml) * tip, cy + (my / ml) * tip); }
              }
              out.push(oriented(tri));
            }
          }
        }
      }
    }
    // Round caps at the two ends of an open path
    if (!p.closed && cap === 1) { out.push(disc(pts[0]!, pts[1]!, hw)); out.push(disc(pts[(n - 1) * 2]!, pts[(n - 1) * 2 + 1]!, hw)); }
  }
  return out;
}

// ---- images ----------------------------------------------------------------------------------------------

function drawImage(t: Target, op: Extract<DisplayOp, { t: "image" }>): void {
  // Unit square → page → device; image row 0 is the top (v = 1)
  const full = multiply(op.matrix, t.d);
  const inv = invertMatrix(full);
  if (!inv) return;
  // A JPEG with no mask is decoded at the reduction its device size allows (1/2, 1/4 or 1/8): the pixels the painter would average away
  // anyway are never made. Any other image comes in full. (The reduction below shrinks both axes by the smaller factor, so both are
  // judged by it.)
  const fmin = Math.min(op.image.width / Math.max(1e-6, Math.hypot(full[0], full[1])), op.image.height / Math.max(1e-6, Math.hypot(full[2], full[3])));
  const want = op.image.reducible ? reductionOf(fmin) : 1;
  const img = op.image.get(want);
  if (!img) return;
  const corners = [applyMatrix(full, 0, 0), applyMatrix(full, 1, 0), applyMatrix(full, 1, 1), applyMatrix(full, 0, 1)];
  const quad: Polyline = oriented(corners.flatMap((c) => c));
  // Pixels of the image per device pixel along each axis: above ~1.5 the image is reduced first (box filter) to avoid aliasing
  const sx = img.width / Math.max(1e-6, Math.hypot(full[0], full[1])), sy = img.height / Math.max(1e-6, Math.hypot(full[2], full[3]));
  const factor = Math.floor(Math.min(sx, sy));
  const src = factor >= 2 ? t.shrunk.reduce(img, factor) : img;
  const stencilColor = img.stencil ? solid(t, op.color, 1) : undefined;
  const sw = src.width, sh = src.height;
  // Smooth (bilinear) when /Interpolate asks for it, when shrinking, and for mild upscaling; strong upscaling (more than two
  // device pixels per image pixel) stays blocky so pixel art, barcodes and QR codes keep their edges
  const smooth = op.interpolate || Math.max(sx, sy) > 0.5;
  // The colour of a device pixel centre goes into `out` (r, g, b, alpha 0..1): no object or array per pixel
  const sd = src.rgba, stencilR = stencilColor?.r ?? 0, stencilG = stencilColor?.g ?? 0, stencilB = stencilColor?.b ?? 0, stencilA = stencilColor?.a ?? 1;
  const paint = (x: number, y: number, out: Float64Array): void => {
    // Device pixel centre → unit square → image pixel coordinates
    const u = inv[0] * x + inv[2] * y + inv[4], v = inv[1] * x + inv[3] * y + inv[5];
    const ix = u * sw, iy = (1 - v) * sh;
    // Sample (nearest keeps hard edges, bilinear mixes the four neighbours: the arithmetic of `bilinearOrNearest`)
    let r: number, g: number, b: number, pa: number;
    if (!smooth) {
      const xi = Math.min(sw - 1, Math.max(0, Math.floor(ix))), yi = Math.min(sh - 1, Math.max(0, Math.floor(iy)));
      const o = (yi * sw + xi) * 4;
      r = sd[o]!; g = sd[o + 1]!; b = sd[o + 2]!; pa = sd[o + 3]!;
    } else {
      const fx = ix - 0.5, fy = iy - 0.5;
      const x0 = Math.floor(fx), y0 = Math.floor(fy);
      const tx = fx - x0, ty = fy - y0;
      const xa = Math.min(sw - 1, Math.max(0, x0)), xb = Math.min(sw - 1, Math.max(0, x0 + 1)), ya = Math.min(sh - 1, Math.max(0, y0)), yb = Math.min(sh - 1, Math.max(0, y0 + 1));
      const o00 = (ya * sw + xa) * 4, o10 = (ya * sw + xb) * 4, o01 = (yb * sw + xa) * 4, o11 = (yb * sw + xb) * 4;
      // Mix each of the four channels over the two rows, then between them
      r = (sd[o00]! * (1 - tx) + sd[o10]! * tx) * (1 - ty) + (sd[o01]! * (1 - tx) + sd[o11]! * tx) * ty;
      g = (sd[o00 + 1]! * (1 - tx) + sd[o10 + 1]! * tx) * (1 - ty) + (sd[o01 + 1]! * (1 - tx) + sd[o11 + 1]! * tx) * ty;
      b = (sd[o00 + 2]! * (1 - tx) + sd[o10 + 2]! * tx) * (1 - ty) + (sd[o01 + 2]! * (1 - tx) + sd[o11 + 2]! * tx) * ty;
      pa = (sd[o00 + 3]! * (1 - tx) + sd[o10 + 3]! * tx) * (1 - ty) + (sd[o01 + 3]! * (1 - tx) + sd[o11 + 3]! * tx) * ty;
    }
    const a = (pa / 255) * op.alpha;
    // A stencil takes the fill colour, with the sampled coverage as alpha; any other image keeps its own colours
    if (stencilColor) { out[0] = stencilR; out[1] = stencilG; out[2] = stencilB; out[3] = a * stencilA; } else { out[0] = r; out[1] = g; out[2] = b; out[3] = a; }
  };
  t.canvas.fillPolylinesInto([quad], paint, false);
}

/** An image reduced by an integer factor with a box filter (alpha-weighted so transparent pixels do not darken edges). */
export function shrinkImage(img: PdfImage, factor: number): PdfImage {
  const iw = img.width, ih = img.height;
  const w = Math.max(1, Math.floor(iw / factor)), h = Math.max(1, Math.floor(ih / factor));
  const out = new Uint8Array(w * h * 4);
  const d = img.rgba;
  // Each output pixel averages a factor×factor block
  for (let y = 0; y < h; y++) {
    // A block row is inside the image unless the image is smaller than the factor (a picture drawn below one pixel)
    const rowInside = y * factor + factor <= ih;
    for (let x = 0; x < w; x++) {
      let r = 0, g = 0, b = 0, a = 0, n = 0;
      if (rowInside && x * factor + factor <= iw) {
        // The whole block is inside: no clamping, the source offset advances by one pixel per step
        for (let j = 0; j < factor; j++) {
          let o = ((y * factor + j) * iw + x * factor) * 4;
          for (let i = 0; i < factor; i++, o += 4) { const wa = d[o + 3]!; r += d[o]! * wa; g += d[o + 1]! * wa; b += d[o + 2]! * wa; a += wa; n++; }
        }
      } else {
        // The block reaches past an edge: coordinates are clamped to the last row and column
        for (let j = 0; j < factor; j++) for (let i = 0; i < factor; i++) {
          const sx = Math.min(iw - 1, x * factor + i), sy = Math.min(ih - 1, y * factor + j);
          const o = (sy * iw + sx) * 4, wa = d[o + 3]!;
          r += d[o]! * wa; g += d[o + 1]! * wa; b += d[o + 2]! * wa; a += wa; n++;
        }
      }
      const o = (y * w + x) * 4;
      if (a > 0) { out[o] = Math.round(r / a); out[o + 1] = Math.round(g / a); out[o + 2] = Math.round(b / a); }
      out[o + 3] = Math.round(a / n);
    }
  }
  return { width: w, height: h, stencil: img.stencil, rgba: out };
}

// ---- transparency groups ---------------------------------------------------------------------------------

/** Deepest nesting of group layers; deeper groups draw their members straight onto the enclosing layer. */
const MAX_GROUP_DEPTH = 8;

/** How far (page units) the filters paint beyond the content: three sigma of the widest blur, plus any shadow offset. */
function filterReach(filters: readonly GroupFilter[]): number {
  let reach = 0;
  for (const f of filters) {
    // Blurs and glows spread three sigma; a shadow also moves by its offset
    const spread = f.kind === "shadow" || f.kind === "innerShadow" ? 3 * f.sigma + Math.max(Math.abs(f.dx), Math.abs(f.dy)) + Math.abs(f.spread ?? 0) : f.kind === "backdropBlur" ? 3 * f.sigma : 3 * f.sigma;
    if (spread > reach) reach = spread;
  }
  return reach;
}

/** A layer of straight-alpha RGBA covering a device-pixel box of the target. */
interface Layer { readonly x0: number; readonly y0: number; readonly w: number; readonly h: number; readonly rgba: Uint8Array }

/** An RGBA layer of one colour whose alpha is the given plane times `opacity`. */
function tinted(alpha: Float32Array, color: readonly [number, number, number], opacity: number): Uint8Array {
  // Every pixel carries the colour; only the alpha varies
  const out = new Uint8Array(alpha.length * 4);
  for (let i = 0; i < alpha.length; i++) {
    out[i * 4] = color[0]; out[i * 4 + 1] = color[1]; out[i * 4 + 2] = color[2];
    out[i * 4 + 3] = Math.round(Math.min(1, Math.max(0, alpha[i]! * opacity)) * 255);
  }
  return out;
}

/** The plane moved by (dx, dy) whole pixels (what moves out of the layer is lost, new pixels are transparent). */
function shifted(plane: Float32Array, w: number, h: number, dx: number, dy: number, fill = 0): Float32Array {
  // Copy each source row into its shifted place; what the shift uncovers takes the fill value
  const out = new Float32Array(plane.length).fill(fill);
  // Row by row; a row whose source falls outside the plane stays transparent
  for (let y = 0; y < h; y++) {
    const sy = y - dy;
    if (sy < 0 || sy >= h) continue;
    for (let x = 0; x < w; x++) {
      const sx = x - dx;
      if (sx >= 0 && sx < w) out[y * w + x] = plane[sy * w + sx]!;
    }
  }
  return out;
}

/** Paints a transparency group: members onto a transparent layer, filters on the layer, the layer onto the target. */
function drawGroup(t: Target, op: Extract<DisplayOp, { t: "group" }>): void {
  const c = t.canvas;
  // 1. Too deep, or nothing to do: the members draw directly (their own clips still apply)
  if (t.depth >= MAX_GROUP_DEPTH) { drawOps(t, op.ops); return; }
  const k = meanScale(t.d);
  const reach = filterReach(op.filters) * k;
  // 2. The layer's box: the content bounds grown by the filters' reach (blurs read beyond the clip), within the canvas;
  // without filters the clip box is enough
  let x0 = 0, y0 = 0, x1 = c.width, y1 = c.height;
  if (op.bounds) {
    const pts = [applyMatrix(t.d, op.bounds[0], op.bounds[1]), applyMatrix(t.d, op.bounds[2], op.bounds[1]), applyMatrix(t.d, op.bounds[2], op.bounds[3]), applyMatrix(t.d, op.bounds[0], op.bounds[3])];
    x0 = Math.floor(Math.min(...pts.map((p) => p[0])) - reach) - 1; y0 = Math.floor(Math.min(...pts.map((p) => p[1])) - reach) - 1;
    x1 = Math.ceil(Math.max(...pts.map((p) => p[0])) + reach) + 1; y1 = Math.ceil(Math.max(...pts.map((p) => p[1])) + reach) + 1;
  }
  const box = c.clipBox ?? { x0: 0, y0: 0, x1: c.width, y1: c.height };
  if (op.filters.length === 0) { x0 = Math.max(x0, box.x0); y0 = Math.max(y0, box.y0); x1 = Math.min(x1, box.x1); y1 = Math.min(y1, box.y1); }
  x0 = Math.max(0, x0); y0 = Math.max(0, y0); x1 = Math.min(c.width, x1); y1 = Math.min(c.height, y1);
  const w = x1 - x0, h = y1 - y0;
  if (w <= 0 || h <= 0) return;
  // 3. The members, drawn with the page matrix shifted so the layer's corner is the origin
  const layerCanvas = new Canvas(w, h);
  const sub = newTarget(layerCanvas, [t.d[0], t.d[1], t.d[2], t.d[3], t.d[4] - x0, t.d[5] - y0], t.paper, t.signal, t.shrunk, t.depth + 1);
  drawOps(sub, op.ops);
  // 4. The filters in order: shadows paint under the content at once; blurs and glows change the content layer
  let content = layerCanvas.rgba;
  const outer = c.blendFn;
  for (const f of op.filters) {
    if (f.kind === "blur") { content = blurRgba(content, w, h, f.sigma * k); continue; }
    const alpha = alphaPlane(content, w, h);
    if (f.kind === "feather") {
      // The edge fades inward: alpha times the blurred alpha stretched from 0.5 (at the outline) to 1
      const soft = alpha.slice();
      blurPlane(soft, w, h, f.sigma * k);
      const next = content.slice();
      for (let i = 0; i < alpha.length; i++) next[i * 4 + 3] = Math.round(content[i * 4 + 3]! * Math.min(1, Math.max(0, (soft[i]! - 0.5) * 2)));
      content = next;
      continue;
    }
    if (f.kind === "shadow") {
      // The alpha moved and blurred, painted below the content in its own blend mode (the layer's alpha scales it)
      const grown = f.spread ? morph(alpha, w, h, f.spread * k) : alpha;
      const moved = shifted(grown, w, h, Math.round(f.dx * k), Math.round(f.dy * k));
      blurPlane(moved, w, h, f.sigma * k);
      // A shadow that does not show behind its node is cut away wherever the content paints anything (a translucent fill hides it too)
      if (f.knockout) for (let i = 0; i < moved.length; i++) moved[i] = moved[i]! * (1 - Math.min(1, alpha[i]! * 20));
      c.blendFn = blendFunction(f.blend);
      c.drawLayer(tinted(moved, f.color, 1), x0, y0, w, h, f.opacity * op.alpha);
      c.blendFn = outer;
      continue;
    }
    if (f.kind === "innerShadow") {
      // The outside moved by the offset, grown by the spread, blurred and kept inside the content's alpha, painted over the content
      const outside = alpha.map((a) => 1 - a);
      const grown = f.spread ? morph(outside, w, h, f.spread * k) : outside;
      const moved = shifted(grown, w, h, Math.round(f.dx * k), Math.round(f.dy * k), 1);
      blurPlane(moved, w, h, f.sigma * k);
      for (let i = 0; i < moved.length; i++) moved[i] = moved[i]! * alpha[i]!;
      const over = new Canvas(w, h);
      over.rgba.set(content);
      over.blendFn = blendFunction(f.blend);
      over.drawLayer(tinted(moved, f.color, 1), 0, 0, w, h, f.opacity);
      content = over.rgba;
      continue;
    }
    if (f.kind === "backdropBlur") {
      // What is under the shape on the target, blurred and clipped to the shape, drawn below the content
      const back = new Uint8Array(w * h * 4);
      for (let y = 0; y < h; y++) back.set(c.rgba.subarray(((y + y0) * c.width + x0) * 4, ((y + y0) * c.width + x0 + w) * 4), y * w * 4);
      const blurred = blurRgba(back, w, h, f.sigma * k);
      const cover = layerCanvas.coverageMask(f.shape.flatten(sub.d), f.evenOdd);
      const shape = new Float32Array(w * h);
      if (cover) for (let y = 0; y < cover.h; y++) for (let x = 0; x < cover.w; x++) shape[(y + cover.y0) * w + x + cover.x0] = cover.data[y * cover.w + x]! / 255;
      for (let i = 0; i < shape.length; i++) blurred[i * 4 + 3] = Math.round(blurred[i * 4 + 3]! * shape[i]!);
      c.blendFn = outer;
      c.drawLayer(blurred, x0, y0, w, h, op.alpha);
      continue;
    }
    // Inner glow: strongest at the edge (blurred outside, kept inside the content) or at the centre (blurred inside)
    const glow = f.center ? alpha.slice() : alpha.map((a) => 1 - a);
    blurPlane(glow, w, h, f.sigma * k);
    for (let i = 0; i < glow.length; i++) glow[i] = glow[i]! * alpha[i]!;
    const over = new Canvas(w, h);
    over.rgba.set(content);
    over.blendFn = blendFunction(f.blend);
    over.drawLayer(tinted(glow, f.color, 1), 0, 0, w, h, f.opacity);
    content = over.rgba;
  }
  // 5. The content layer composited with the op's alpha (blend mode, clip and mask are in force on the target)
  const layer: Layer = { x0, y0, w, h, rgba: content };
  c.drawLayer(layer.rgba, layer.x0, layer.y0, layer.w, layer.h, op.alpha);
}

/** The alpha plane (0..1) an op list draws onto a transparent layer of `w` × `h` pixels whose corner is device pixel (x0, y0) of `t`. */
function alphaOf(t: Target, ops: readonly DisplayOp[], x0: number, y0: number, w: number, h: number): { readonly plane: Float32Array; readonly rgba: Uint8Array } {
  const layer = new Canvas(w, h);
  // Prepare sub
  const sub = newTarget(layer, [t.d[0], t.d[1], t.d[2], t.d[3], t.d[4] - x0, t.d[5] - y0], t.paper, t.signal, t.shrunk, t.depth + 1);
  drawOps(sub, ops);
  return { plane: alphaPlane(layer.rgba, w, h), rgba: layer.rgba };
}

/** Paints a boolean operation: operand alphas combined, the content drawn through the result. */
function drawBoolean(t: Target, op: Extract<DisplayOp, { t: "boolean" }>): void {
  const c = t.canvas;
  // 1. Too deep: draw the content as it is (the operands are not combined)
  if (t.depth >= MAX_GROUP_DEPTH) { drawOps(t, op.content); return; }
  // 2. The region: the bounds in device pixels within the canvas
  let x0 = 0, y0 = 0, x1 = c.width, y1 = c.height;
  if (op.bounds) {
    const pts = [applyMatrix(t.d, op.bounds[0], op.bounds[1]), applyMatrix(t.d, op.bounds[2], op.bounds[1]), applyMatrix(t.d, op.bounds[2], op.bounds[3]), applyMatrix(t.d, op.bounds[0], op.bounds[3])];
    x0 = Math.max(0, Math.floor(Math.min(...pts.map((p) => p[0]))) - 1); y0 = Math.max(0, Math.floor(Math.min(...pts.map((p) => p[1]))) - 1);
    x1 = Math.min(c.width, Math.ceil(Math.max(...pts.map((p) => p[0]))) + 1); y1 = Math.min(c.height, Math.ceil(Math.max(...pts.map((p) => p[1]))) + 1);
  }
  const w = x1 - x0, h = y1 - y0;
  if (w <= 0 || h <= 0 || op.operands.length === 0) return;
  // 3. Combine the operands' alpha: union, first minus the rest, intersection, odd coverage
  const first = alphaOf(t, op.operands[0]!, x0, y0, w, h).plane;
  const result = first.slice();
  for (let k = 1; k < op.operands.length; k++) {
    const b = alphaOf(t, op.operands[k]!, x0, y0, w, h).plane;
    for (let i = 0; i < result.length; i++) {
      const a = result[i]!, v = b[i]!;
      result[i] = op.op === "union" ? a + v - a * v : op.op === "subtract" ? a * (1 - v) : op.op === "intersect" ? a * v : a + v - 2 * a * v;
    }
  }
  // 4. The content through the combined alpha, composited with the op's alpha, clip and blend
  const content = alphaOf(t, op.content, x0, y0, w, h).rgba;
  for (let i = 0; i < result.length; i++) content[i * 4 + 3] = Math.round(content[i * 4 + 3]! * Math.min(1, Math.max(0, result[i]!)));
  c.drawLayer(content, x0, y0, w, h, op.alpha);
}

// ---- shadings and patterns -------------------------------------------------------------------------------

function drawShade(t: Target, op: Extract<DisplayOp, { t: "shade" }>): void {
  const full = multiply(op.matrix, t.d);
  const sh = op.shading;
  const c = t.canvas;
  if (sh.kind === "mesh") { drawMesh(t, sh, full, op.alpha); return; }
  // Device pixels map back into shading space through the inverse matrix
  const inv = invertMatrix(full);
  if (!inv) return;
  // A shading fills the whole clip box; the clip mask and box limit what actually shows
  const box = c.clipBox!;
  const bb = sh.bbox;
  const paint: PaintFn = (x, y) => {
    // Device pixel → shading space; outside the shading's bounding box nothing is painted
    const sx = inv[0] * x + inv[2] * y + inv[4], sy = inv[1] * x + inv[3] * y + inv[5];
    if (bb && (sx < bb[0] || sx > bb[2] || sy < bb[1] || sy > bb[3])) return { r: 0, g: 0, b: 0, a: 0 };
    const col = sh.colorAt(sx, sy);
    if (col[3] === 0 && sh.background) return solid(t, sh.background, op.alpha);
    return col[3] === 0 ? { r: 0, g: 0, b: 0, a: 0 } : solid(t, [col[0], col[1], col[2]], op.alpha * col[3]);
  };
  c.fillRectFast(box.x0, box.y0, box.x1, box.y1, paint);
}

function drawMesh(t: Target, sh: MeshShading, full: Matrix, alpha: number): void {
  const tr = sh.triangles;
  // Per-triangle scratch for the three vertex colours
  const tmp: number[][] = [[0, 0, 0], [0, 0, 0], [0, 0, 0]];
  // Each triangle: transform the vertices to device space and fill with interpolated colours (mapped for the paper theme)
  for (let i = 0; i + 14 < tr.length; i += 15) {
    const v: [number, number][] = [];
    for (let k = 0; k < 3; k++) {
      const o = i + k * 5;
      v.push(applyMatrix(full, tr[o]!, tr[o + 1]!));
      const rgb = solid(t, [Math.round(tr[o + 2]!), Math.round(tr[o + 3]!), Math.round(tr[o + 4]!)], 1);
      tmp[k] = [rgb.r, rgb.g, rgb.b];
    }
    t.canvas.fillTriangle(v[0]![0], v[0]![1], tmp[0]!, v[1]![0], v[1]![1], tmp[1]!, v[2]![0], v[2]![1], tmp[2]!, alpha);
  }
}

/** A rendered pattern cell and the mapping into it. */
interface Cell { readonly canvas: Canvas; readonly sxk: number; readonly syk: number }

/** A paint function repeating a tiling pattern's cell over the plane. */
function tilingPaint(t: Target, p: TilingPattern, alpha: number): PaintFn | undefined {
  // Pattern space to device pixels; the cell is rendered once per render and then sampled for every pixel
  const full = multiply(p.matrix, t.d);
  const inv = invertMatrix(full);
  if (!inv) return undefined;
  let cell = t.cells.get(p);
  if (!t.cells.has(p)) {
    // Render one cell at about the device resolution: pattern space → cell pixels
    const s = meanScale(full);
    const cw = Math.max(1, Math.min(MAX_CELL, Math.ceil(p.xstep * s))), ch = Math.max(1, Math.min(MAX_CELL, Math.ceil(p.ystep * s)));
    const canvas = new Canvas(cw, ch);
    const sxk = cw / p.xstep, syk = ch / p.ystep;
    const m: Matrix = [sxk, 0, 0, syk, -p.bbox[0] * sxk, -p.bbox[1] * syk];
    const sub = newTarget(canvas, m, "light", t.signal, t.shrunk);
    try { drawOps(sub, p.ops); cell = { canvas, sxk, syk }; } catch (e) { if (t.signal?.aborted) throw e; cell = undefined; }
    t.cells.set(p, cell);
  }
  if (!cell) return undefined;
  const cv = cell.canvas;
  return (x, y) => {
    // Device pixel → pattern space → position inside the repeating cell
    const px = inv[0] * x + inv[2] * y + inv[4], py = inv[1] * x + inv[3] * y + inv[5];
    const u = (((px - p.bbox[0]) % p.xstep) + p.xstep) % p.xstep, v = (((py - p.bbox[1]) % p.ystep) + p.ystep) % p.ystep;
    const cx = Math.min(cv.width - 1, Math.floor(u * cell!.sxk)), cy = Math.min(cv.height - 1, Math.floor(v * cell!.syk));
    const o = (cy * cv.width + cx) * 4;
    return { r: cv.rgba[o]!, g: cv.rgba[o + 1]!, b: cv.rgba[o + 2]!, a: (cv.rgba[o + 3]! / 255) * alpha };
  };
}
