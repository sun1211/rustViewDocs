// Windows Metafile (WMF) and Enhanced Metafile (EMF) pictures → a neutral vector model of filled and stroked paths,
// RGBA bitmaps and text runs, in a picture frame with y down. Every read is bounds-checked and every count capped:
// hostile input yields a shorter picture or undefined, never an exception.
// Engine: $WORDCRAFT metafile (lib.rs build/text_item/bbox, geom.rs, canvas.rs Canvas/Mapping, emf.rs, wmf.rs, dib.rs).
// Records follow [MS-WMF] and [MS-EMF]; records outside the supported set are skipped.

import { translatePath } from "../scene/offset.js";
import type { SceneItem } from "../scene/scene.js";

/** Items kept from one file; past the cap the parse stops and keeps what it has. */
const MAX_ITEMS = 200_000;
/** Object table slots (WMF handles, EMF object indices). */
const MAX_OBJECTS = 4096;
/** Largest bitmap in pixels (about 40 megapixels). */
const MAX_PIXELS = 40_000_000;
/** DC save-stack depth. */
const MAX_STACK = 1024;
/** Points in one record or one open path bracket. */
const MAX_PATH_OPS = 2_000_000;
/** Bytes of path ops and pixels kept from one file (about 256 MB). */
const MAX_BYTES = 256 * 1024 * 1024;

/** A point. */
type P = readonly [number, number];
/** A path operation in device space. */
type Op = { readonly k: "M" | "L"; readonly p: P } | { readonly k: "C"; readonly a: P; readonly b: P; readonly c: P } | { readonly k: "Z" };
/** RGBA colour (0..255 each). */
type Color = readonly [number, number, number, number];
/** A decoded bitmap, rows top-down. */
interface Rgba { w: number; h: number; px: Uint8Array }

/** A path, bitmap or text run in picture units (0..width × 0..height, y down). */
export type MetaItem =
  | { readonly kind: "path"; readonly d: string; readonly fill?: Color; readonly stroke?: { readonly color: Color; readonly width: number }; readonly evenOdd: boolean }
  | { readonly kind: "bitmap"; readonly rect: readonly [number, number, number, number]; readonly width: number; readonly height: number; readonly rgba: Uint8Array }
  | {
      readonly kind: "text"; readonly text: string; readonly x: number; readonly y: number; readonly size: number; readonly cell: boolean;
      readonly font: string; readonly bold: boolean; readonly italic: boolean; readonly color: Color; readonly angle: number;
      readonly halign: "left" | "center" | "right"; readonly valign: "top" | "baseline" | "bottom";
    };
/** A parsed metafile: its size in its own units (points for placeable WMF and EMF frames) and its items. */
export interface MetaPicture { readonly width: number; readonly height: number; readonly items: readonly MetaItem[] }

// ---- bounds-checked little-endian reads ----------------------------------------------------------------------

/** A view over untrusted bytes; every read returns undefined past the end. */
class Bytes {
  constructor(readonly b: Uint8Array) {}
  u8(o: number): number | undefined { return o >= 0 && o < this.b.length ? this.b[o] : undefined; }
  u16(o: number): number | undefined { return o >= 0 && o + 2 <= this.b.length ? this.b[o]! | (this.b[o + 1]! << 8) : undefined; }
  i16(o: number): number | undefined { const v = this.u16(o); return v === undefined ? undefined : (v << 16) >> 16; }
  u32(o: number): number | undefined { return o >= 0 && o + 4 <= this.b.length ? (this.b[o]! | (this.b[o + 1]! << 8) | (this.b[o + 2]! << 16) | (this.b[o + 3]! << 24)) >>> 0 : undefined; }
  i32(o: number): number | undefined { const v = this.u32(o); return v === undefined ? undefined : v | 0; }
  f32(o: number): number | undefined { return o >= 0 && o + 4 <= this.b.length ? new DataView(this.b.buffer, this.b.byteOffset + o, 4).getFloat32(0, true) : undefined; }
  slice(o: number, n: number): Bytes | undefined { return o >= 0 && n >= 0 && o + n <= this.b.length ? new Bytes(this.b.subarray(o, o + n)) : undefined; }
  tail(o: number): Bytes | undefined { return o >= 0 && o <= this.b.length ? new Bytes(this.b.subarray(o)) : undefined; }
  /** n consecutive (x, y) pairs of 16- or 32-bit signed integers at o. */
  points(o: number, n: number, wide: boolean): P[] | undefined {
    // The whole array must fit before anything is read
    const sz = wide ? 8 : 4;
    if (n < 0 || o + n * sz > this.b.length) return undefined;
    const out: P[] = [];
    for (let i = 0; i < n; i++) out.push(wide ? [this.i32(o + i * 8)!, this.i32(o + i * 8 + 4)!] : [this.i16(o + i * 4)!, this.i16(o + i * 4 + 2)!]);
    return out;
  }
}

// ---- shape builders (cubic Béziers, at most 90° per piece) -------------------------------------------------------

/** A rectangle path. */
function rectOps(l: number, t: number, r: number, b: number): Op[] {
  return [{ k: "M", p: [l, t] }, { k: "L", p: [r, t] }, { k: "L", p: [r, b] }, { k: "L", p: [l, b] }, { k: "Z" }];
}

/** Cubic pieces along an ellipse from parameter a0 over a signed sweep (the current point is at a0). */
function arcOps(cx: number, cy: number, rx: number, ry: number, a0: number, sweep: number): Op[] {
  // 4/3·tan(Δ/4) control distance per piece
  const n = Math.min(8, Math.max(1, Math.ceil(Math.abs(sweep) / (Math.PI / 2))));
  const step = sweep / n, k = (4 / 3) * Math.tan(step / 4);
  const pt = (t: number): P => [cx + rx * Math.cos(t), cy + ry * Math.sin(t)];
  // One cubic per piece; control points along the tangents at both ends
  const out: Op[] = [];
  for (let i = 0; i < n; i++) {
    const t0 = a0 + step * i, t1 = t0 + step, p0 = pt(t0), p3 = pt(t1);
    out.push({ k: "C", a: [p0[0] - k * rx * Math.sin(t0), p0[1] + k * ry * Math.cos(t0)], b: [p3[0] + k * rx * Math.sin(t1), p3[1] - k * ry * Math.cos(t1)], c: p3 });
  }
  return out;
}

/** Centre and radii of a bounding box. */
const centre = (l: number, t: number, r: number, b: number): [number, number, number, number] => [(l + r) / 2, (t + b) / 2, Math.abs(r - l) / 2, Math.abs(b - t) / 2];

/** An ellipse inside a bounding box. */
function ellipseOps(l: number, t: number, r: number, b: number): Op[] {
  const [cx, cy, rx, ry] = centre(l, t, r, b);
  return [{ k: "M", p: [cx + rx, cy] }, ...arcOps(cx, cy, rx, ry, 0, 2 * Math.PI), { k: "Z" }];
}

/** A rounded rectangle; corner radii are half the corner ellipse, clamped so corners never overlap. */
function roundRectOps(l0: number, t0: number, r0: number, b0: number, ew: number, eh: number): Op[] {
  // Reversed corners describe the same rectangle
  const l = Math.min(l0, r0), r = Math.max(l0, r0), t = Math.min(t0, b0), b = Math.max(t0, b0);
  const rx = Math.min(Math.abs(ew / 2), (r - l) / 2), ry = Math.min(Math.abs(eh / 2), (b - t) / 2), H = Math.PI / 2;
  return [
    // Top edge, then each corner arc clockwise from the top-right
    { k: "M", p: [l + rx, t] }, { k: "L", p: [r - rx, t] }, ...arcOps(r - rx, t + ry, rx, ry, -H, H),
    { k: "L", p: [r, b - ry] }, ...arcOps(r - rx, b - ry, rx, ry, 0, H),
    { k: "L", p: [l + rx, b] }, ...arcOps(l + rx, b - ry, rx, ry, H, H),
    { k: "L", p: [l, t + ry] }, ...arcOps(l + rx, t + ry, rx, ry, Math.PI, H), { k: "Z" },
  ];
}

/** ARC, CHORD and PIE: the arc runs counter-clockwise on screen from the start to the end point. */
function arcShape(l: number, t: number, r: number, b: number, s: P, e: P, kind: "arc" | "chord" | "pie"): Op[] {
  // Angles of the start and end points on the ellipse
  const [cx, cy, rx, ry] = centre(l, t, r, b);
  const ang = (p: P): number => Math.atan2((p[1] - cy) / Math.max(ry, Number.MIN_VALUE), (p[0] - cx) / Math.max(rx, Number.MIN_VALUE));
  const a0 = ang(s), a1 = ang(e);
  // Counter-clockwise on screen means a negative sweep from start to end (a full turn when they meet)
  let d = (((a0 - a1) % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI);
  if (d < 1e-12) d = 2 * Math.PI;
  const start: P = [cx + rx * Math.cos(a0), cy + ry * Math.sin(a0)];
  // Pies start at the centre; chords and arcs at the start point
  const ops: Op[] = kind === "pie" ? [{ k: "M", p: [cx, cy] }, { k: "L", p: start }] : [{ k: "M", p: start }];
  ops.push(...arcOps(cx, cy, rx, ry, a0, -d));
  if (kind === "chord") ops.push({ k: "Z" });
  if (kind === "pie") ops.push({ k: "L", p: [cx, cy] }, { k: "Z" });
  return ops;
}

/** Consecutive subpaths of `counts[i]` points each; counts past the point list are cut short. */
function subpaths(pts: readonly P[], counts: readonly number[], close: boolean): Op[] {
  // Walk the counts in order; each group is a move then lines
  const out: Op[] = [];
  let at = 0;
  for (const c of counts) {
    const end = Math.min(pts.length, at + c);
    if (end > at) {
      out.push({ k: "M", p: pts[at]! });
      for (let i = at + 1; i < end; i++) out.push({ k: "L", p: pts[i]! });
      if (close) out.push({ k: "Z" });
    }
    // A group past the end of the points is cut short
    at = end;
  }
  return out;
}

/** Cubic segments from groups of three points; a trailing partial group is dropped. */
function cubics(pts: readonly P[]): Op[] {
  const out: Op[] = [];
  for (let i = 0; i + 2 < pts.length; i += 3) out.push({ k: "C", a: pts[i]!, b: pts[i + 1]!, c: pts[i + 2]! });
  return out;
}

// ---- drawing state ---------------------------------------------------------------------------------------------

const MM_TEXT = 1, MM_ISOTROPIC = 7, MM_ANISOTROPIC = 8;
const PS_NULL = 5, PS_STYLE_MASK = 0x0f, BS_SOLID = 0, BS_NULL = 1, WINDING = 2, R2_NOP = 11;
const PATCOPY = 0x00f00021, BLACKNESS = 0x00000042, WHITENESS = 0x00ff0062, TA_UPDATECP = 1;
const DEFAULT_PX_PER_MM = 96 / 25.4;
/** Affine transform [m11, m12, m21, m22, dx, dy] (EMF XFORM order: x' = x·m11 + y·m21 + dx). */
type Xform = readonly [number, number, number, number, number, number];
const IDENTITY: Xform = [1, 0, 0, 1, 0, 0];

/** a then b in EMF row-vector convention (the product a × b). */
function mul(a: Xform, b: Xform): Xform {
  return [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3], a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5]];
}

/** COLORREF 0x00BBGGRR → opaque RGBA. */
const colorref = (c: number): Color => [c & 0xff, (c >>> 8) & 0xff, (c >>> 16) & 0xff, 255];

interface Pen { style: number; width: number; color: Color }
interface Brush { style: number; color: Color }
interface Font { height: number; escapement: number; weight: number; italic: boolean; face: string }
type Obj = { kind: "pen"; pen: Pen } | { kind: "brush"; brush: Brush } | { kind: "font"; font: Font } | { kind: "other" };

/** Window/viewport mapping plus the EMF world transform. */
interface Mapping { wo: P; we: P; vo: P; ve: P; mode: number; world: Xform; pxMm: P }

/** Millimetres per logical unit of the metric map modes. */
const metricMm = (mode: number): number | undefined => ({ 2: 0.1, 3: 0.01, 4: 0.254, 5: 0.0254, 6: 25.4 / 1440 } as Record<number, number>)[mode];

/** Window-to-viewport scale per axis (MM_TEXT 1; metric modes fixed with y up; isotropic one scale). */
function ratios(m: Mapping): P {
  // MM_TEXT: one logical unit per device pixel
  if (m.mode === MM_TEXT) return [1, 1];
  const mm = metricMm(m.mode);
  if (mm !== undefined) return [mm * m.pxMm[0], -mm * m.pxMm[1]];
  // Isotropic and anisotropic modes scale by the extents
  const r = (n: number, d: number): number => (d === 0 ? 1 : n / d);
  const rx = r(m.ve[0], m.we[0]), ry = r(m.ve[1], m.we[1]);
  if (m.mode === MM_ISOTROPIC) { const s = Math.min(Math.abs(rx), Math.abs(ry)); return [rx < 0 ? -s : s, ry < 0 ? -s : s]; }
  return [rx, ry];
}

/** Logical point → device point: world transform, then window to viewport. */
function device(m: Mapping, p: P): P {
  const w = m.world, x = p[0] * w[0] + p[1] * w[2] + w[4], y = p[0] * w[1] + p[1] * w[3] + w[5];
  const [sx, sy] = ratios(m);
  return [(x - m.wo[0]) * sx + m.vo[0], (y - m.wo[1]) * sy + m.vo[1]];
}

/** A device-space item before it is mapped into the picture frame. */
type Raw =
  | { kind: "path"; ops: Op[]; fill?: Color | undefined; stroke?: { color: Color; width: number } | undefined; evenOdd: boolean }
  | { kind: "bitmap"; rect: [number, number, number, number]; img: Rgba }
  | { kind: "text"; text: string; origin: P; size: number; cell: boolean; angle: number; font: string; bold: boolean; italic: boolean; color: Color; align: number };

/** The drawing state shared by the WMF and EMF readers ($WORDCRAFT metafile canvas::Canvas). */
class Canvas {
  readonly items: Raw[] = [];
  map: Mapping = { wo: [0, 0], we: [1, 1], vo: [0, 0], ve: [1, 1], mode: MM_TEXT, world: IDENTITY, pxMm: [DEFAULT_PX_PER_MM, DEFAULT_PX_PER_MM] };
  windowSet = false;
  viewportSet = false;
  full = false;
  private used = 0;
  private readonly saved: { map: Mapping; pen: Pen; brush: Brush; evenOdd: boolean; nop: boolean; font: Font | undefined; textColor: Color; textAlign: number }[] = [];
  private readonly objects: (Obj | undefined)[] = [];
  private pen: Pen = { style: 0, width: 0, color: [0, 0, 0, 255] };
  private brush: Brush = { style: BS_SOLID, color: [255, 255, 255, 255] };
  private evenOdd = true;
  private nop = false;
  private font: Font | undefined;
  private textColor: Color = [0, 0, 0, 255];
  private textAlign = 0;
  private pos: P = [0, 0];
  private inPath = false;
  private path: Op[] = [];

  /** Keeps an item unless the item or byte budget is exhausted (then the parse stops). */
  private push(raw: Raw): void {
    // Approximate bytes held, so the budget follows paths and pixels
    const cost = raw.kind === "path" ? raw.ops.length * 48 : raw.kind === "bitmap" ? raw.img.px.length : raw.text.length * 2 + 64;
    if (this.items.length >= MAX_ITEMS || this.used + cost > MAX_BYTES) { this.full = true; return; }
    this.used += cost;
    this.items.push(raw);
  }
  setWindowOrg(p: P): void { this.map = { ...this.map, wo: p }; }
  setWindowExt(e: P): void { this.map = { ...this.map, we: e }; this.windowSet = true; }
  setViewportOrg(p: P): void { this.map = { ...this.map, vo: p }; }
  setViewportExt(e: P): void { this.map = { ...this.map, ve: e }; this.viewportSet = true; }
  setMapMode(mode: number): void { this.map = { ...this.map, mode }; }
  /** Device pixels per millimetre for the metric map modes; ignored unless both are positive. */
  setDeviceMm(px: P): void { if (px[0] > 0 && px[1] > 0 && Number.isFinite(px[0] + px[1])) this.map = { ...this.map, pxMm: px }; }
  /** Sets up the mapping the way a player does before it plays a WMF into a target (window onto a viewport). */
  playInto(window: readonly [number, number, number, number] | undefined, size: P): void {
    if (window) this.map = { ...this.map, mode: MM_ANISOTROPIC, wo: [window[0], window[1]], we: [window[2], window[3]], vo: [0, 0] };
    this.map = { ...this.map, ve: size };
  }
  setPolyfill(mode: number): void { this.evenOdd = mode !== WINDING; }
  setRop2(mode: number): void { this.nop = mode === R2_NOP; }
  /** EMF SET/MODIFYWORLDTRANSFORM: 1 identity, 2 left-multiply, 3 right-multiply, 4 set. */
  modifyWorld(x: Xform, mode: number): void {
    // Identity, left-multiply, right-multiply or replace
    if (mode === 1) this.map = { ...this.map, world: IDENTITY };
    else if (mode === 2) this.map = { ...this.map, world: mul(x, this.map.world) };
    else if (mode === 3) this.map = { ...this.map, world: mul(this.map.world, x) };
    else if (mode === 4) this.map = { ...this.map, world: x };
  }
  /** Pushes the drawing state; past the stack cap the parse stops (later restores could not match). */
  saveDc(): void {
    if (this.saved.length >= MAX_STACK) { this.full = true; return; }
    this.saved.push({ map: this.map, pen: this.pen, brush: this.brush, evenOdd: this.evenOdd, nop: this.nop, font: this.font, textColor: this.textColor, textAlign: this.textAlign });
  }
  /** Negative n pops −n levels; positive n restores absolute level n. */
  restoreDc(n: number): void {
    // Relative (negative) or absolute (positive) level
    const idx = n < 0 ? this.saved.length + n : n - 1;
    const s = this.saved[idx];
    if (idx < 0 || !s) return;
    this.saved.length = idx;
    ({ map: this.map, pen: this.pen, brush: this.brush, evenOdd: this.evenOdd, nop: this.nop, font: this.font, textColor: this.textColor, textAlign: this.textAlign } = s);
  }
  /** Stores an object in a slot (EMF index) or the lowest free slot (WMF handle table). */
  addObject(slot: number | undefined, o: Obj): void {
    // EMF slots are explicit and grow the table; WMF handles take the lowest free slot
    if (slot !== undefined) { if (slot >= 0 && slot < MAX_OBJECTS) { while (this.objects.length <= slot) this.objects.push(undefined); this.objects[slot] = o; } return; }
    const free = this.objects.indexOf(undefined);
    if (free >= 0) this.objects[free] = o;
    else if (this.objects.length < MAX_OBJECTS) this.objects.push(o);
  }
  deleteObject(i: number): void { if (i >= 0 && i < this.objects.length) this.objects[i] = undefined; }
  /** Selects an object; indices with the high bit set are stock objects. */
  select(i: number): void {
    if (i & 0x80000000) { this.selectStock(i & 0x7fffffff); return; }
    const o = this.objects[i];
    if (o?.kind === "pen") this.pen = o.pen; else if (o?.kind === "brush") this.brush = o.brush; else if (o?.kind === "font") this.font = o.font;
  }
  private selectStock(i: number): void {
    // White, light grey, grey, dark grey, black and null brushes; white, black and null pens; the stock fonts
    const gray = (v: number): Brush => ({ style: BS_SOLID, color: [v, v, v, 255] });
    if (i === 0 || i === 18) this.brush = gray(255); else if (i === 1) this.brush = gray(192); else if (i === 2) this.brush = gray(128);
    else if (i === 3) this.brush = gray(64); else if (i === 4) this.brush = gray(0); else if (i === 5) this.brush = { style: BS_NULL, color: [0, 0, 0, 255] };
    else if (i === 6) this.pen = { style: 0, width: 0, color: [255, 255, 255, 255] }; else if (i === 7 || i === 19) this.pen = { style: 0, width: 0, color: [0, 0, 0, 255] };
    else if (i === 8) this.pen = { style: PS_NULL, width: 0, color: [0, 0, 0, 255] }; else if (i >= 10 && i <= 17) this.font = undefined;
  }
  private mapOp(op: Op): Op {
    return op.k === "C" ? { k: "C", a: device(this.map, op.a), b: device(this.map, op.b), c: device(this.map, op.c) } : op.k === "Z" ? op : { k: op.k, p: device(this.map, op.p) };
  }
  private fillColor(): Color | undefined { return this.brush.style === BS_SOLID ? this.brush.color : undefined; }
  /** The pen as a stroke; a cosmetic pen (width 0) stays 0 (a hairline). */
  private strokePen(): { color: Color; width: number } | undefined {
    if ((this.pen.style & PS_STYLE_MASK) === PS_NULL) return undefined;
    const w = this.map.world, det = Math.sqrt(Math.abs(w[0] * w[3] - w[1] * w[2])), [sx, sy] = ratios(this.map);
    return { color: this.pen.color, width: this.pen.width === 0 ? 0 : Math.abs(this.pen.width) * det * (Math.abs(sx) + Math.abs(sy)) / 2 };
  }
  private pushPathOps(ops: readonly Op[]): void { for (const op of ops) { if (this.path.length >= MAX_PATH_OPS) return; this.path.push(op); } }
  /** Draws logical-space ops with the current pen/brush, or appends them to the open path bracket. */
  shape(ops: Op[], fill: boolean, stroke: boolean): void {
    // Map to device space first; inside a path bracket the ops wait for FILLPATH/STROKEPATH
    const dev = ops.map((o) => this.mapOp(o));
    if (this.inPath) { this.pushPathOps(dev); return; }
    if (this.nop) return;
    const f = fill ? this.fillColor() : undefined, s = stroke ? this.strokePen() : undefined;
    if ((!f && !s) || dev.length < 2) return;
    this.push({ kind: "path", ops: dev, fill: f, stroke: s, evenOdd: this.evenOdd });
  }
  moveTo(p: P): void { if (this.inPath) this.pushPathOps([{ k: "M", p: device(this.map, p) }]); this.pos = p; }
  lineTo(p: P): void { this.lineChain([p], false, true); }
  /** Lines from the current point through pts (POLYLINETO). */
  lineChain(pts: readonly P[], fill: boolean, stroke: boolean): void {
    // Inside an open bracket the path already ends at the current point
    const ops: Op[] = this.inPath && this.path.length ? [] : [{ k: "M", p: this.pos }];
    for (const p of pts) ops.push({ k: "L", p });
    if (pts.length) this.pos = pts[pts.length - 1]!;
    this.shape(ops, fill, stroke);
  }
  /** POLYBEZIER: its own figure from `from`; the current point is unchanged. */
  bezier(from: P, pts: readonly P[]): void { this.shape([{ k: "M", p: from }, ...cubics(pts)], false, true); }
  /** POLYBEZIERTO: cubics from the current point; the current point moves to the last point. */
  bezierTo(pts: readonly P[]): void {
    // Same continuation rule as lineChain
    const ops: Op[] = this.inPath && this.path.length ? [] : [{ k: "M", p: this.pos }];
    ops.push(...cubics(pts));
    if (pts.length) this.pos = pts[pts.length - 1]!;
    this.shape(ops, false, true);
  }
  poly(pts: readonly P[], close: boolean, fill: boolean, stroke: boolean): void {
    // A move to the first point, lines to the rest
    if (!pts.length) return;
    const ops: Op[] = [{ k: "M", p: pts[0]! }, ...pts.slice(1).map((p): Op => ({ k: "L", p }))];
    if (close) ops.push({ k: "Z" });
    this.shape(ops, fill, stroke);
  }
  beginPath(): void { this.inPath = true; this.path = []; }
  endPath(): void { this.inPath = false; }
  closeFigure(): void { if (this.inPath) this.pushPathOps([{ k: "Z" }]); }
  /** FILLPATH, STROKEPATH, STROKEANDFILLPATH: paints the bracketed path and empties it. */
  paintPath(fill: boolean, stroke: boolean): void {
    // The bracket is consumed whether or not anything is painted
    const ops = this.path;
    this.path = [];
    if (this.nop) return;
    const f = fill ? this.fillColor() : undefined, s = stroke ? this.strokePen() : undefined;
    if (ops.length < 2 || (!f && !s)) return;
    this.push({ kind: "path", ops, fill: f, stroke: s, evenOdd: this.evenOdd });
  }
  /** Fills a logical rectangle [l, t, r, b] with a colour. */
  fillRectWith(l: number, t: number, r: number, b: number, color: Color): void {
    this.push({ kind: "path", ops: rectOps(l, t, r, b).map((o) => this.mapOp(o)), fill: color, evenOdd: true });
  }
  /** Source-less raster operations: PATCOPY uses the brush, BLACKNESS/WHITENESS fill black/white. */
  static sourceless(rop: number): boolean { return rop === PATCOPY || rop === BLACKNESS || rop === WHITENESS; }
  fillRop([x, y, w, h]: readonly number[], rop: number): void {
    // Only the source-less raster operations fill; everything else needs a bitmap
    const f = this.fillColor();
    if (rop === PATCOPY && f) this.fillRectWith(x!, y!, x! + w!, y! + h!, f);
    else if (rop === BLACKNESS) this.fillRectWith(x!, y!, x! + w!, y! + h!, [0, 0, 0, 255]);
    else if (rop === WHITENESS) this.fillRectWith(x!, y!, x! + w!, y! + h!, [255, 255, 255, 255]);
  }
  setTextColor(c: Color): void { this.textColor = c; }
  setTextAlign(a: number): void { this.textAlign = a; }
  /** Text at a logical point with the selected font, colour and alignment (TA_UPDATECP uses the current point). */
  text(at0: P, text: string, dx: readonly number[]): void {
    // Nothing to draw, or text inside a path bracket (not supported as outlines)
    if (!text || this.inPath) return;
    const font = this.font ?? { height: 0, escapement: 0, weight: 400, italic: false, face: "" };
    const at = this.textAlign & TA_UPDATECP ? this.pos : at0;
    if (this.textAlign & TA_UPDATECP) this.pos = [at[0] + dx.reduce((a, b) => a + b, 0), at[1]];
    // Height 0 is the default font (16 logical units); its size is measured through the mapping
    const height = font.height === 0 ? 16 : font.height;
    const origin = device(this.map, at);
    const len = (v: P): number => { const d = device(this.map, [at[0] + v[0], at[1] + v[1]]); return Math.hypot(d[0] - origin[0], d[1] - origin[1]); };
    // The baseline direction and the font size come through the mapping (rotation and scale included)
    const base = device(this.map, [at[0] + 1, at[1]]);
    const angle = Math.atan2(base[1] - origin[1], base[0] - origin[0]) - ((font.escapement / 10) * Math.PI) / 180;
    const size = len([0, Math.abs(height)]);
    if (!Number.isFinite(origin[0] + origin[1] + size) || size <= 0) return;
    this.push({ kind: "text", text, origin, size, cell: height > 0, angle: Number.isFinite(angle) ? angle : 0, font: font.face || "Arial", bold: font.weight >= 600, italic: font.italic, color: this.textColor, align: this.textAlign });
  }
  /** A bitmap stretched into a logical rectangle [x, y, w, h]; negative extents mirror it. */
  bitmap([x, y, w, h]: readonly number[], img: Rgba): void {
    const a = device(this.map, [x!, y!]), b = device(this.map, [x! + w!, y! + h!]);
    flip(img, a[0] > b[0], a[1] > b[1]);
    this.push({ kind: "bitmap", rect: [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.abs(b[0] - a[0]), Math.abs(b[1] - a[1])], img });
  }
}

// ---- device-independent bitmaps --------------------------------------------------------------------------------

const ROP_SRCCOPY = 0x00cc0020, ROP_SRCAND = 0x008800c6, ROP_SRCPAINT = 0x00ee0086, ROP_SRCINVERT = 0x00660046;
type Blend = { kind: "rop"; rop: number } | { kind: "alpha"; constant: number; perPixel: boolean };

/** BITMAPINFOHEADER fields; undefined for compressed or unsupported DIBs. */
function dibHeader(info: Bytes): { w: number; h: number; topDown: boolean; bpp: number; masks: [number, number, number]; palOff: number; palN: number } | undefined {
  const size = info.u32(0), w = info.i32(4), h = info.i32(8), bpp = info.u16(14), comp = info.u32(16), used = info.u32(32);
  if (size === undefined || w === undefined || h === undefined || bpp === undefined || comp === undefined || used === undefined) return undefined;
  if (size < 40 || w <= 0 || h === 0 || ![1, 4, 8, 16, 24, 32].includes(bpp) || (comp !== 0 && comp !== 3)) return undefined;
  // BI_BITFIELDS masks, else 5-5-5 for 16-bit and 8-8-8 otherwise
  const masks: [number, number, number] = comp === 3 ? [info.u32(40) ?? 0, info.u32(44) ?? 0, info.u32(48) ?? 0] : bpp === 16 ? [0x7c00, 0x03e0, 0x001f] : [0xff0000, 0xff00, 0xff];
  const palN = bpp <= 8 ? (used === 0 ? 1 << bpp : Math.min(used, 1 << bpp)) : Math.min(used, 256);
  return { w, h: Math.abs(h), topDown: h < 0, bpp, masks, palOff: size + (comp === 3 && size === 40 ? 12 : 0), palN };
}

/** Byte length of a DIB's info part (header, masks, palette), so the bits follow it. */
function dibInfoLen(dib: Bytes): number | undefined {
  const h = dibHeader(dib);
  return h ? h.palOff + h.palN * 4 : undefined;
}

/** One channel of a masked pixel value scaled to 8 bits. */
function field(v: number, mask: number): number {
  // An empty mask contributes nothing; otherwise shift the field down and scale it to 0..255
  if (!mask) return 0;
  let shift = 0;
  while (!((mask >>> shift) & 1)) shift++;
  const max = mask >>> shift;
  return Math.round(((((v & mask) >>> 0) >>> shift) * 255) / max);
}

/**
 * Decodes the part of a DIB that `src` = [x, y, w, h] selects (top-down) with the part of `dst` it fills. A non-positive
 * source size means the whole bitmap; clipping shrinks and shifts the destination by the same ratio.
 */
function decodeClip(info: Bytes, bits: Bytes, keepAlpha: boolean, src: readonly number[], dst: readonly number[]): { img: Rgba; dst: [number, number, number, number] } | undefined {
  const hd = dibHeader(info);
  if (!hd || hd.w * hd.h === 0 || hd.w * hd.h > MAX_PIXELS) return undefined;
  // Rows are padded to 4 bytes; the bits must cover every row
  const stride = Math.floor((hd.w * hd.bpp + 31) / 32) * 4;
  const data = bits.slice(0, stride * hd.h), pal = info.slice(hd.palOff, hd.palN * 4);
  if (!data || !pal) return undefined;
  // Source rectangle in DIB coordinates (bottom-up images count y from the bottom)
  const [sx, sy, sw, sh] = src[2]! > 0 && src[3]! > 0 ? src.map(Math.trunc) as [number, number, number, number] : [0, 0, hd.w, hd.h];
  const top = hd.topDown ? sy : hd.h - sy - sh;
  const x0 = Math.max(0, sx), x1 = Math.min(hd.w, sx + sw), r0 = Math.max(0, top), r1 = Math.min(hd.h, top + sh);
  if (x1 <= x0 || r1 <= r0) return undefined;
  const kx = dst[2]! / sw, ky = dst[3]! / sh;
  const out: [number, number, number, number] = [dst[0]! + (x0 - sx) * kx, dst[1]! + (r0 - top) * ky, (x1 - x0) * kx, (r1 - r0) * ky];
  // Output covers only the clipped columns and rows
  const ow = x1 - x0, oh = r1 - r0, px = new Uint8Array(ow * oh * 4), d = data.b, pb = pal.b;
  const palette = (i: number, o: number): void => { px[o] = pb[i * 4 + 2] ?? 0; px[o + 1] = pb[i * 4 + 1] ?? 0; px[o + 2] = pb[i * 4] ?? 0; px[o + 3] = 255; };
  // Only the clipped rows and columns are decoded
  for (let y = r0; y < r1; y++) {
    const row = (hd.topDown ? y : hd.h - 1 - y) * stride;
    for (let x = x0; x < x1; x++) {
      const o = ((y - r0) * ow + (x - x0)) * 4;
      // Indexed depths look up the palette; 24-bit is BGR; 16/32-bit use the channel masks
      if (hd.bpp === 1) palette(((d[row + (x >> 3)] ?? 0) >> (7 - (x % 8))) & 1, o);
      else if (hd.bpp === 4) palette(x % 2 ? (d[row + (x >> 1)] ?? 0) & 15 : (d[row + (x >> 1)] ?? 0) >> 4, o);
      else if (hd.bpp === 8) palette(d[row + x] ?? 0, o);
      else if (hd.bpp === 24) { const i = row + x * 3; px[o] = d[i + 2] ?? 0; px[o + 1] = d[i + 1] ?? 0; px[o + 2] = d[i] ?? 0; px[o + 3] = 255; }
      else {
        const v = hd.bpp === 16 ? (d[row + x * 2] ?? 0) | ((d[row + x * 2 + 1] ?? 0) << 8) : ((d[row + x * 4] ?? 0) | ((d[row + x * 4 + 1] ?? 0) << 8) | ((d[row + x * 4 + 2] ?? 0) << 16) | ((d[row + x * 4 + 3] ?? 0) << 24)) >>> 0;
        px[o] = field(v, hd.masks[0]); px[o + 1] = field(v, hd.masks[1]); px[o + 2] = field(v, hd.masks[2]);
        px[o + 3] = hd.bpp === 32 && keepAlpha ? v >>> 24 : 255;
      }
    }
  }
  return { img: { w: ow, h: oh, px }, dst: out };
}

/**
 * Applies a blend before drawing (no destination pixels exist, so raster operations draw as over white paper):
 * SRCAND drops white pixels, SRCPAINT/SRCINVERT drop black ones; alpha blends unpremultiply and scale alpha.
 */
function prepare(img: Rgba, blend: Blend): void {
  // Raster operations make the pixels that would leave the paper unchanged transparent
  const p = img.px;
  for (let i = 0; i < p.length; i += 4) {
    if (blend.kind === "rop") {
      if (blend.rop === ROP_SRCAND && p[i] === 255 && p[i + 1] === 255 && p[i + 2] === 255) p[i + 3] = 0;
      else if ((blend.rop === ROP_SRCPAINT || blend.rop === ROP_SRCINVERT) && !p[i] && !p[i + 1] && !p[i + 2]) p[i + 3] = 0;
      continue;
    }
    // Alpha blends: straighten premultiplied colour, then apply the constant alpha
    const a = p[i + 3]!;
    if (blend.perPixel && a > 0 && a < 255) for (let c = 0; c < 3; c++) p[i + c] = Math.min(255, Math.round((p[i + c]! * 255) / a));
    p[i + 3] = Math.floor((a * blend.constant) / 255);
  }
}

/** Mirrors a decoded image left-right and/or top-bottom. */
function flip(img: Rgba, horizontal: boolean, vertical: boolean): void {
  // Swap columns within each row
  const { w, h, px } = img, row = w * 4;
  if (horizontal) for (let y = 0; y < h; y++) for (let x = 0; x < w / 2; x++) for (let c = 0; c < 4; c++) {
    const a = y * row + x * 4 + c, b = y * row + (w - 1 - x) * 4 + c, t = px[a]!; px[a] = px[b]!; px[b] = t;
  }
  // Swap whole rows from the outside in
  if (vertical) for (let y = 0; y < Math.floor(h / 2); y++) {
    const a = px.slice(y * row, y * row + row);
    px.copyWithin(y * row, (h - 1 - y) * row, (h - y) * row);
    px.set(a, (h - 1 - y) * row);
  }
}

// ---- EMF -------------------------------------------------------------------------------------------------------

/** True for an EMF header (record type 1 with the " EMF" signature at 40). */
const isEmf = (b: Bytes): boolean => b.u32(0) === 1 && b.u32(40) === 0x464d4520;

const xy32 = (r: Bytes, o: number): P | undefined => { const x = r.i32(o), y = r.i32(o + 4); return x === undefined || y === undefined ? undefined : [x, y]; };
const rect32 = (r: Bytes, o: number): [number, number, number, number] | undefined => { const a = [r.i32(o), r.i32(o + 4), r.i32(o + 8), r.i32(o + 12)]; return a.every((v) => v !== undefined) ? a as [number, number, number, number] : undefined; };
const i32s = (r: Bytes, o: number): number => r.i32(o) ?? 0;

/** Point count at 24, points at 28 (32- or 16-bit); undefined past the budget or the record. */
function counted(r: Bytes, wide: boolean): P[] | undefined {
  const n = r.u32(24);
  return n === undefined || n > MAX_PATH_OPS ? undefined : r.points(28, n, wide);
}

/** Subpath count at 24, per-subpath counts at 32, then the points. */
function polyGroups(r: Bytes, wide: boolean): { counts: number[]; pts: P[] } | undefined {
  // The record must hold the counts before anything is allocated for them
  const n = r.u32(24);
  if (n === undefined || n > MAX_PATH_OPS || 32 + n * 4 > r.b.length) return undefined;
  const counts = Array.from({ length: n }, (_, i) => r.u32(32 + i * 4)!);
  const total = counts.reduce((a, c) => a + c, 0);
  // The total point count must also stay within the budget
  if (total > MAX_PATH_OPS) return undefined;
  const pts = r.points(32 + n * 4, total, wide);
  return pts ? { counts, pts } : undefined;
}

/** Decodes a record's bitmap (bmi and bits offset/length pairs at `at`) and draws src into dst. */
function blit(cv: Canvas, r: Bytes, dst: readonly number[], src: readonly number[], at: [number, number], blend: Blend): void {
  // bmi and bits are offset/length pairs relative to the record start
  const bo = r.u32(at[0]), bl = r.u32(at[0] + 4), po = r.u32(at[1]), pl = r.u32(at[1] + 4);
  if (bo === undefined || bl === undefined || po === undefined || !pl) return;
  const info = r.slice(bo, bl), bits = r.slice(po, pl);
  const d = info && bits ? decodeClip(info, bits, blend.kind === "alpha" && blend.perPixel, src, dst) : undefined;
  if (!d) return;
  // Decode only the requested source part, then blend and place it
  prepare(d.img, blend);
  cv.bitmap(d.dst, d.img);
}

/** One EMF record. */
function emfRecord(cv: Canvas, typ: number, r: Bytes): void {
  // Coordinates are 32-bit; most records carry one point or rectangle at offset 8
  const pt = (o: number): P | undefined => xy32(r, o);
  switch (typ) {
    // Mapping: window and viewport extents and origins, map mode, fill mode, mix mode
    case 9: { const p = pt(8); if (p) cv.setWindowExt(p); break; }
    case 10: { const p = pt(8); if (p) cv.setWindowOrg(p); break; }
    case 11: { const p = pt(8); if (p) cv.setViewportExt(p); break; }
    case 12: { const p = pt(8); if (p) cv.setViewportOrg(p); break; }
    case 17: cv.setMapMode(r.u32(8) ?? MM_TEXT); break;
    case 19: cv.setPolyfill(r.u32(8) ?? 1); break;
    case 20: cv.setRop2(r.u32(8) ?? 13); break;
    // Drawing state stack
    case 33: cv.saveDc(); break;
    case 34: cv.restoreDc(r.i32(8) ?? -1); break;
    case 35: case 36: {
      // SETWORLDTRANSFORM (set) and MODIFYWORLDTRANSFORM (mode at 32)
      const x = [0, 1, 2, 3, 4, 5].map((i) => r.f32(8 + i * 4));
      if (x.every((v) => v !== undefined && Number.isFinite(v))) cv.modifyWorld(x as unknown as Xform, typ === 35 ? 4 : r.u32(32) ?? 0);
      break;
    }
    // Objects: select, create pen/brush/font, delete
    case 37: cv.select(r.u32(8) ?? 0); break;
    case 38: { const slot = r.u32(8), style = r.u32(12), w = r.i32(16), c = r.u32(24); if (slot !== undefined && style !== undefined && w !== undefined && c !== undefined) cv.addObject(slot, { kind: "pen", pen: { style, width: w, color: colorref(c) } }); break; }
    case 95: {
      // EXTCREATEPEN: cosmetic pens are hairlines; a null brush draws no line
      const slot = r.u32(8), style = r.u32(28), w = r.u32(32), brush = r.u32(36), c = r.u32(40);
      if (slot !== undefined && style !== undefined && w !== undefined && c !== undefined) cv.addObject(slot, { kind: "pen", pen: { style: brush === BS_NULL ? PS_NULL : style & PS_STYLE_MASK, width: (style & 0xf0000) === 0 ? 0 : w, color: colorref(c) } });
      break;
    }
    case 39: { const slot = r.u32(8), style = r.u32(12), c = r.u32(16); if (slot !== undefined && style !== undefined && c !== undefined) cv.addObject(slot, { kind: "brush", brush: { style, color: colorref(c) } }); break; }
    case 82: {
      // EXTCREATEFONTINDIRECTW: LogFont height, escapement, weight, italic, 32 UTF-16 face units at 40
      const slot = r.u32(8), height = r.i32(12);
      if (slot === undefined || height === undefined) break;
      let face = "";
      for (let i = 0; i < 32; i++) { const u = r.u16(40 + i * 2) ?? 0; if (!u) break; face += String.fromCharCode(u); }
      cv.addObject(slot, { kind: "font", font: { height, escapement: r.i32(20) ?? 0, weight: r.i32(28) ?? 400, italic: (r.u8(32) ?? 0) !== 0, face: face.trim() } });
      break;
    }
    // Text
    case 22: cv.setTextAlign(r.u32(8) ?? 0); break;
    case 24: cv.setTextColor(colorref(r.u32(8) ?? 0)); break;
    case 84: emfText(cv, r); break;
    case 40: cv.deleteObject(r.u32(8) ?? -1); break;
    // Current point and simple shapes
    case 27: { const p = pt(8); if (p) cv.moveTo(p); break; }
    case 54: { const p = pt(8); if (p) cv.lineTo(p); break; }
    case 42: { const b = rect32(r, 8); if (b) cv.shape(ellipseOps(...b), true, true); break; }
    case 43: { const b = rect32(r, 8); if (b) cv.shape(rectOps(...b), true, true); break; }
    case 44: { const b = rect32(r, 8), cw = r.i32(24), ch = r.i32(28); if (b && cw !== undefined && ch !== undefined) cv.shape(roundRectOps(...b, cw, ch), true, true); break; }
    case 45: case 46: case 47: {
      const b = rect32(r, 8), s = pt(24), e = pt(32);
      if (b && s && e) cv.shape(arcShape(...b, s, e, typ === 45 ? "arc" : typ === 46 ? "chord" : "pie"), typ !== 45, true);
      break;
    }
    // Polylines, polygons and Béziers (16-bit variants are the higher record numbers)
    case 4: case 87: { const p = counted(r, typ === 4); if (p) cv.poly(p, false, false, true); break; }
    case 3: case 86: { const p = counted(r, typ === 3); if (p) cv.poly(p, true, true, true); break; }
    case 6: case 89: { const p = counted(r, typ === 6); if (p) cv.lineChain(p, false, true); break; }
    case 2: case 85: { const p = counted(r, typ === 2); if (p && p.length) cv.bezier(p[0]!, p.slice(1)); break; }
    case 5: case 88: { const p = counted(r, typ === 5); if (p) cv.bezierTo(p); break; }
    case 7: case 90: { const g = polyGroups(r, typ === 7); if (g) cv.shape(subpaths(g.pts, g.counts, false), false, true); break; }
    case 8: case 91: { const g = polyGroups(r, typ === 8); if (g) cv.shape(subpaths(g.pts, g.counts, true), true, true); break; }
    // Path brackets
    case 59: cv.beginPath(); break;
    case 60: cv.endPath(); break;
    case 61: cv.closeFigure(); break;
    case 62: cv.paintPath(true, false); break;
    case 63: cv.paintPath(true, true); break;
    case 64: cv.paintPath(false, true); break;
    // Bitmaps
    case 76: case 77: {
      // BITBLT/STRETCHBLT: a source-less raster operation fills the destination instead
      const dst = [i32s(r, 24), i32s(r, 28), i32s(r, 32), i32s(r, 36)], rop = r.u32(40) ?? 0;
      if (Canvas.sourceless(rop)) { cv.fillRop(dst, rop); break; }
      const src = [i32s(r, 44), i32s(r, 48), typ === 77 ? i32s(r, 100) : dst[2]!, typ === 77 ? i32s(r, 104) : dst[3]!];
      blit(cv, r, dst, src, [84, 92], { kind: "rop", rop });
      break;
    }
    case 80: {
      // SETDIBITSTODEVICE: the bits start at scan line iStartScan
      const cx = i32s(r, 40), cy = i32s(r, 44);
      if (cx > 0 && cy > 0) blit(cv, r, [i32s(r, 24), i32s(r, 28), cx, cy], [i32s(r, 32), i32s(r, 36) - (r.u32(68) ?? 0), cx, cy], [48, 56], { kind: "rop", rop: ROP_SRCCOPY });
      break;
    }
    case 81: blit(cv, r, [i32s(r, 24), i32s(r, 28), i32s(r, 72), i32s(r, 76)], [i32s(r, 32), i32s(r, 36), i32s(r, 40), i32s(r, 44)], [48, 56], { kind: "rop", rop: r.u32(68) ?? ROP_SRCCOPY }); break;
    case 114: blit(cv, r, [i32s(r, 24), i32s(r, 28), i32s(r, 32), i32s(r, 36)], [i32s(r, 44), i32s(r, 48), i32s(r, 100), i32s(r, 104)], [84, 92], { kind: "alpha", constant: r.u8(42) ?? 255, perPixel: ((r.u8(43) ?? 0) & 1) !== 0 }); break;
    default: break;
  }
}

/** EXTTEXTOUTW: reference point at 36, count at 44, string offset at 48, options at 52 (glyph-index strings skipped). */
function emfText(cv: Canvas, r: Bytes): void {
  // Reference point, character count, string offset and options of the EmrText
  const at = xy32(r, 36), n = r.u32(44), off = r.u32(48), options = r.u32(52);
  if (!at || !n || off === undefined || options === undefined || options & 0x10 || n > 65536) return;
  let text = "";
  // UTF-16 units; trailing NULs are not text
  for (let i = 0; i < n; i++) { const u = r.u16(off + i * 2); if (u === undefined) return; text += String.fromCharCode(u); }
  cv.text(at, text.replace(/\0+$/, ""), []);
}

/** Device pixels per millimetre from szlDevice (72) and szlMillimeters (80). */
function emfPxPerMm(b: Bytes): P | undefined {
  const dw = b.i32(72), dh = b.i32(76), mw = b.i32(80), mh = b.i32(84);
  return dw && dh && mw && mh && dw > 0 && dh > 0 && mw > 0 && mh > 0 ? [dw / mw, dh / mh] : undefined;
}

/** Reads an EMF: the frame from rclFrame (0.01 mm, mapped through the device size), then every record. */
function parseEmf(b: Bytes): { cv: Canvas; frame: Frame | undefined } | undefined {
  // Header size and device bounds
  const hsize = b.u32(4), bounds = rect32(b, 8);
  if (hsize === undefined || !bounds) return undefined;
  const cv = new Canvas();
  const px = emfPxPerMm(b);
  if (px) cv.setDeviceMm(px);
  // Frame: rclFrame in hundredths of a millimetre → device units, sized in points; else the device bounds
  const fr = rect32(b, 24);
  let frame: Frame | undefined;
  if (fr && px && fr[2] > fr[0] && fr[3] > fr[1]) {
    const sx = px[0] / 100, sy = px[1] / 100, k = 72 / 2540;
    frame = { rect: [fr[0] * sx, fr[1] * sy, (fr[2] - fr[0]) * sx, (fr[3] - fr[1]) * sy], size: [(fr[2] - fr[0]) * k, (fr[3] - fr[1]) * k] };
  } else if (bounds[2] > bounds[0] && bounds[3] > bounds[1]) frame = { rect: [bounds[0], bounds[1], bounds[2] - bounds[0], bounds[3] - bounds[1]] };
  // Records follow the header: type, size (multiple of 4), payload; EOF (14) ends the file
  let parsed = 0;
  for (let pos = Math.max(hsize, 88); !cv.full;) {
    // A record that lies about its size ends the parse
    const typ = b.u32(pos), size = b.u32(pos + 4);
    if (typ === undefined || size === undefined || size < 8 || size % 4) break;
    const rec = b.slice(pos, size);
    if (!rec || typ === 14) break;
    emfRecord(cv, typ, rec);
    parsed++;
    pos += size;
  }
  return parsed ? { cv, frame } : undefined;
}

// ---- WMF -------------------------------------------------------------------------------------------------------

/** True for a placeable WMF key or a standard WMF header. */
function isWmf(b: Bytes): boolean {
  if (b.u32(0) === 0x9ac6cdd7) return true;
  const t = b.u16(0), h = b.u16(2), v = b.u16(4);
  return (t === 1 || t === 2) && h === 9 && (v === 0x100 || v === 0x300);
}

const xy16 = (r: Bytes, o: number): P | undefined => { const y = r.i16(o), x = r.i16(o + 2); return x === undefined || y === undefined ? undefined : [x, y]; };
/** Rectangle stored bottom, right, top, left. */
const rect16 = (r: Bytes, o: number): [number, number, number, number] | undefined => { const b = r.i16(o), rr = r.i16(o + 2), t = r.i16(o + 4), l = r.i16(o + 6); return b === undefined || rr === undefined || t === undefined || l === undefined ? undefined : [l, t, rr, b]; };
const i16s = (r: Bytes, o: number): number => r.i16(o) ?? 0;

/** A DIB at `at` in a WMF record, stretched from src into dst. */
function wmfDib(cv: Canvas, r: Bytes, at: number, rop: number, dst: readonly number[], src: readonly number[]): void {
  // The DIB's info part (header, masks, palette) is followed by the bits
  const dib = r.tail(at), n = dib ? dibInfoLen(dib) : undefined;
  const info = dib && n !== undefined ? dib.slice(0, n) : undefined, bits = dib && n !== undefined ? dib.tail(n) : undefined;
  const d = info && bits ? decodeClip(info, bits, false, src, dst) : undefined;
  if (!d) return;
  prepare(d.img, { kind: "rop", rop });
  cv.bitmap(d.dst, d.img);
}

/** One WMF record (parameters start at byte 6). */
function wmfRecord(cv: Canvas, func: number, r: Bytes): void {
  // Records: map mode and extents (Y before X), state, lines and shapes, objects, bitmaps
  switch (func) {
    case 0x0103: cv.setMapMode(r.u16(6) ?? MM_TEXT); break;
    case 0x0106: cv.setPolyfill(r.u16(6) ?? 1); break;
    case 0x0104: cv.setRop2(r.u16(6) ?? 13); break;
    case 0x020b: { const p = xy16(r, 6); if (p) cv.setWindowOrg(p); break; }
    case 0x020c: { const p = xy16(r, 6); if (p) cv.setWindowExt(p); break; }
    case 0x020d: { const p = xy16(r, 6); if (p) cv.setViewportOrg(p); break; }
    case 0x020e: { const p = xy16(r, 6); if (p) cv.setViewportExt(p); break; }
    case 0x001e: cv.saveDc(); break;
    case 0x0127: cv.restoreDc(r.i16(6) ?? -1); break;
    case 0x0214: { const p = xy16(r, 6); if (p) cv.moveTo(p); break; }
    case 0x0213: { const p = xy16(r, 6); if (p) cv.lineTo(p); break; }
    // Polyline and polygon: point count then 16-bit points
    case 0x0325: case 0x0324: { const n = r.u16(6), p = n === undefined ? undefined : r.points(8, n, false); if (p) cv.poly(p, func === 0x0324, func === 0x0324, true); break; }
    case 0x0538: {
      // POLYPOLYGON: polygon count, one point count per polygon, then all points
      const n = r.u16(6);
      if (n === undefined) break;
      const counts = Array.from({ length: n }, (_, i) => r.u16(8 + i * 2) ?? 0), total = counts.reduce((a, c) => a + c, 0);
      const pts = total <= MAX_PATH_OPS ? r.points(8 + n * 2, total, false) : undefined;
      if (pts) cv.shape(subpaths(pts, counts, true), true, true);
      break;
    }
    case 0x041b: { const b = rect16(r, 6); if (b) cv.shape(rectOps(...b), true, true); break; }
    case 0x061c: { const eh = r.i16(6), ew = r.i16(8), b = rect16(r, 10); if (b && ew !== undefined && eh !== undefined) cv.shape(roundRectOps(...b, ew, eh), true, true); break; }
    case 0x0418: { const b = rect16(r, 6); if (b) cv.shape(ellipseOps(...b), true, true); break; }
    case 0x0817: case 0x081a: case 0x0830: {
      const e = xy16(r, 6), s = xy16(r, 10), b = rect16(r, 14);
      if (b && s && e) cv.shape(arcShape(...b, s, e, func === 0x0817 ? "arc" : func === 0x081a ? "pie" : "chord"), func !== 0x0817, true);
      break;
    }
    // Pens and brushes take the lowest free handle
    case 0x02fa: { const style = r.u16(6), w = r.i16(8), c = r.u32(12); if (style !== undefined && w !== undefined && c !== undefined) cv.addObject(undefined, { kind: "pen", pen: { style, width: w, color: colorref(c) } }); break; }
    case 0x02fc: { const style = r.u16(6), c = r.u32(8); if (style !== undefined && c !== undefined) cv.addObject(undefined, { kind: "brush", brush: { style, color: colorref(c) } }); break; }
    // Fonts, palettes, pattern brushes and regions take a handle slot too
    case 0x02fb: case 0x00f7: case 0x01f9: case 0x0142: case 0x06ff: cv.addObject(undefined, { kind: "other" }); break;
    // Stock objects have the high bit of the 16-bit handle set
    case 0x012d: { const h = r.u16(6); if (h !== undefined) cv.select(h & 0x8000 ? ((h & 0x7fff) | 0x80000000) >>> 0 : h); break; }
    case 0x01f0: cv.deleteObject(r.u16(6) ?? -1); break;
    // STRETCHDIB: rop, usage, source and destination rectangles, then the DIB
    case 0x0f43: wmfDib(cv, r, 28, r.u32(6) ?? 0, [i16s(r, 26), i16s(r, 24), i16s(r, 22), i16s(r, 20)], [i16s(r, 18), i16s(r, 16), i16s(r, 14), i16s(r, 12)]); break;
    case 0x0b41: case 0x0940: {
      // DIBSTRETCHBLT / DIBBITBLT; the bitmap-less forms (or source-less rops) fill the destination
      const rop = r.u32(6) ?? 0, stretch = func === 0x0b41;
      if (r.b.length / 2 <= (func >> 8) + 3) { cv.fillRop(stretch ? [i16s(r, 26), i16s(r, 24), i16s(r, 22), i16s(r, 20)] : [i16s(r, 22), i16s(r, 20), i16s(r, 18), i16s(r, 16)], rop); break; }
      const dst = stretch ? [i16s(r, 24), i16s(r, 22), i16s(r, 20), i16s(r, 18)] : [i16s(r, 20), i16s(r, 18), i16s(r, 16), i16s(r, 14)];
      if (Canvas.sourceless(rop)) { cv.fillRop(dst, rop); break; }
      wmfDib(cv, r, stretch ? 26 : 22, rop, dst, stretch ? [i16s(r, 16), i16s(r, 14), i16s(r, 12), i16s(r, 10)] : [i16s(r, 12), i16s(r, 10), dst[2]!, dst[3]!]);
      break;
    }
    default: break;
  }
}

/** Reads a WMF (placeable or plain), playing it into its target like Word does. */
function parseWmf(b: Bytes): { cv: Canvas; frame: Frame | undefined } | undefined {
  // Placeable files start with a key and the picture bounds
  const placeable = b.u32(0) === 0x9ac6cdd7;
  let bounds: { c: [number, number, number, number]; size: P } | undefined;
  if (placeable) {
    // Placeable bounds (logical corners) and their size in points from the units per inch
    const c = [b.i16(6), b.i16(8), b.i16(10), b.i16(12)];
    if (c.some((v) => v === undefined)) return undefined;
    const [l, t, r, bb] = c as [number, number, number, number], inch = b.u16(14) || 1440;
    if (r - l > 0 && bb - t > 0) bounds = { c: [l, t, r, bb], size: [((r - l) * 72) / inch, ((bb - t) * 72) / inch] };
  }
  // The standard header follows (9 words); records start after it
  const hdr = placeable ? 22 : 0, hsize = b.u16(hdr + 2);
  if (hsize === undefined || hsize < 9) return undefined;
  const cv = new Canvas();
  if (bounds) cv.playInto([bounds.c[0], bounds.c[1], bounds.c[2] - bounds.c[0], bounds.c[3] - bounds.c[1]], bounds.size);
  let playerViewport = !!bounds, parsed = 0;
  // Records: size in words, function, parameters; function 0 ends the file
  for (let pos = hdr + hsize * 2; !cv.full;) {
    const words = b.u32(pos), func = b.u16(pos + 4);
    if (words === undefined || func === undefined || words * 2 < 6) break;
    const rec = b.slice(pos, words * 2);
    if (!rec || func === 0) break;
    wmfRecord(cv, func, rec);
    // A plain WMF plays into its first window
    if (func === 0x020c && cv.windowSet && !playerViewport && !cv.viewportSet) { cv.playInto(undefined, [Math.abs(cv.map.we[0]), Math.abs(cv.map.we[1])]); playerViewport = true; }
    parsed++;
    pos += words * 2;
  }
  if (!parsed) return undefined;
  // The frame: the target the file was played into, the bounds through the final mapping, or the window
  const usesExtents = cv.map.mode === MM_ISOTROPIC || cv.map.mode === MM_ANISOTROPIC;
  let frame: Frame | undefined;
  if (bounds && !cv.viewportSet && usesExtents) frame = { rect: [0, 0, bounds.size[0], bounds.size[1]], size: bounds.size };
  else if (bounds) {
    const a = device(cv.map, [bounds.c[0], bounds.c[1]]), c = device(cv.map, [bounds.c[2], bounds.c[3]]);
    const rect: [number, number, number, number] = [Math.min(a[0], c[0]), Math.min(a[1], c[1]), Math.abs(c[0] - a[0]), Math.abs(c[1] - a[1])];
    frame = rect[2] > 0 && rect[3] > 0 ? { rect, size: bounds.size } : undefined;
  } else if (playerViewport && !cv.viewportSet && usesExtents) frame = { rect: [0, 0, cv.map.ve[0], cv.map.ve[1]] };
  else if (cv.windowSet) {
    const a = device(cv.map, cv.map.wo), c = device(cv.map, [cv.map.wo[0] + cv.map.we[0], cv.map.wo[1] + cv.map.we[1]]);
    frame = { rect: [Math.min(a[0], c[0]), Math.min(a[1], c[1]), Math.abs(c[0] - a[0]), Math.abs(c[1] - a[1])] };
  }
  return { cv, frame };
}

// ---- picture -------------------------------------------------------------------------------------------------

/** The picture frame in device units and, when the file states one, its size in picture units. */
interface Frame { rect: [number, number, number, number]; size?: P }

/** True when the bytes start like a WMF or an EMF. */
export function isMetafile(bytes: Uint8Array): boolean {
  const b = new Bytes(bytes);
  return isEmf(b) || isWmf(b);
}

/** Parses a WMF or EMF into a picture; undefined when it is not one or has no readable record. */
export function parseMetafile(bytes: Uint8Array): MetaPicture | undefined {
  const b = new Bytes(bytes);
  const r = isEmf(b) ? parseEmf(b) : isWmf(b) ? parseWmf(b) : undefined;
  return r ? build(r.cv.items, r.frame) : undefined;
}

/** Maps device-space output into the frame (or the drawing's bounding box when there is no usable frame). */
function build(raw: readonly Raw[], frame0: Frame | undefined): MetaPicture {
  // A frame only counts with a finite, positive size
  const frame = frame0 && frame0.rect.every(Number.isFinite) && frame0.rect[2] > 0 && frame0.rect[3] > 0 ? frame0 : undefined;
  let rect: [number, number, number, number], size: P;
  if (frame) { rect = frame.rect; size = frame.size ?? [frame.rect[2], frame.rect[3]]; }
  else {
    const bb = bbox(raw);
    if (!bb) return { width: 0, height: 0, items: [] };
    rect = [bb[0], bb[1], bb[2] - bb[0], bb[3] - bb[1]]; size = [rect[2], rect[3]];
  }
  // Device units → picture units
  const sx = rect[2] > 0 ? size[0] / rect[2] : 1, sy = rect[3] > 0 ? size[1] / rect[3] : 1;
  const tf = (p: P): P => [(p[0] - rect[0]) * sx, (p[1] - rect[1]) * sy];
  const diag = Math.hypot(size[0], size[1]);
  const items: MetaItem[] = [];
  // Paths, bitmaps and text runs, each through the same mapping
  for (const r of raw) {
    if (r.kind === "path") {
      // Path data in picture units; no stroke is wider than the picture's diagonal (a mapping artefact)
      const n = (v: number): string => String(Math.round(v * 1000) / 1000);
      const d = r.ops.map((o) => (o.k === "Z" ? "Z" : o.k === "C" ? `C${[o.a, o.b, o.c].map((q) => tf(q).map(n).join(" ")).join(" ")}` : `${o.k}${tf(o.p).map(n).join(" ")}`)).join(" ");
      if (r.ops.length < 2 || !Number.isFinite(d.length) || /NaN|Infinity/.test(d)) continue;
      items.push({ kind: "path", d, evenOdd: r.evenOdd, ...(r.fill ? { fill: r.fill } : {}), ...(r.stroke ? { stroke: { color: r.stroke.color, width: Math.min(diag, r.stroke.width * (sx + sy) / 2) } } : {}) });
    } else if (r.kind === "bitmap") {
      const [x, y] = tf([r.rect[0], r.rect[1]]);
      items.push({ kind: "bitmap", rect: [x, y, r.rect[2] * sx, r.rect[3] * sy], width: r.img.w, height: r.img.h, rgba: r.img.px });
    } else {
      // Text: TA_* alignment flags become horizontal and vertical alignment
      const [x, y] = tf(r.origin), size2 = r.size * Math.abs(sy);
      if (!(size2 > 0) || !Number.isFinite(x + y)) continue;
      items.push({
        kind: "text", text: r.text, x, y, size: size2, cell: r.cell, font: r.font, bold: r.bold, italic: r.italic, color: r.color, angle: r.angle,
        halign: (r.align & 6) === 2 ? "right" : (r.align & 6) === 6 ? "center" : "left", valign: (r.align & 24) === 8 ? "bottom" : (r.align & 24) === 24 ? "baseline" : "top",
      });
    }
  }
  return { width: Number.isFinite(size[0]) ? size[0] : 0, height: Number.isFinite(size[1]) ? size[1] : 0, items };
}

/** Bounding box [x0, y0, x1, y1] over the finite points of the output. */
function bbox(raw: readonly Raw[]): [number, number, number, number] | undefined {
  // Grow the box by every finite point
  let b: [number, number, number, number] | undefined;
  const grow = (p: P): void => { if (Number.isFinite(p[0] + p[1])) b = b ? [Math.min(b[0], p[0]), Math.min(b[1], p[1]), Math.max(b[2], p[0]), Math.max(b[3], p[1])] : [p[0], p[1], p[0], p[1]]; };
  for (const r of raw) {
    if (r.kind === "path") for (const o of r.ops) { if (o.k === "C") { grow(o.a); grow(o.b); grow(o.c); } else if (o.k !== "Z") grow(o.p); }
    else if (r.kind === "bitmap") { grow([r.rect[0], r.rect[1]]); grow([r.rect[0] + r.rect[2], r.rect[1] + r.rect[3]]); }
    // Bitmaps count both corners; text its reference point
    else grow(r.origin);
  }
  return b;
}

// ---- picture → scene ------------------------------------------------------------------------------------------

/** #rrggbb or #rrggbbaa for an RGBA colour. */
function hexColor(c: Color): string {
  const h = (v: number): string => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, "0");
  return `#${h(c[0])}${h(c[1])}${h(c[2])}${c[3] < 255 ? h(c[3]) : ""}`;
}

/**
 * Scene items drawing a metafile picture stretched into `box` (points). Text keeps its font, size, alignment and
 * angle (per-character advances are not used); bitmaps are drawn from their decoded pixels.
 * Engine: $WORDCRAFT metafile place.rs (placing items in the picture frame).
 */
export function metafileItems(pic: MetaPicture, box: { readonly x: number; readonly y: number; readonly w: number; readonly h: number }): SceneItem[] {
  // An empty picture draws nothing
  if (!(pic.width > 0 && pic.height > 0)) return [];
  const kx = box.w / pic.width, ky = box.h / pic.height, k = (kx + ky) / 2;
  const out: SceneItem[] = [];
  // Box scale per axis; stroke widths use the mean
  for (const it of pic.items) {
    if (it.kind === "path") {
      // Scale picture units into the box, then move to its corner; hairlines stay visible
      const d = translatePath(scaleXYPath(it.d, kx, ky), box.x, box.y);
      out.push({ type: "path", d, ...(it.fill ? { fill: hexColor(it.fill) } : {}), ...(it.stroke ? { stroke: hexColor(it.stroke.color), strokeWidth: Math.max(0.25, it.stroke.width * k) } : {}) });
    } else if (it.kind === "bitmap") {
      out.push({ type: "image", x: box.x + it.rect[0] * kx, y: box.y + it.rect[1] * ky, w: it.rect[2] * kx, h: it.rect[3] * ky, mime: "image/x-rgba", bytes: new Uint8Array(0), pixels: { width: it.width, height: it.height, rgba: it.rgba } });
    } else {
      // Cell heights include the internal leading: the em is about 80 % of the cell
      const size = (it.cell ? it.size * 0.8 : it.size) * ky;
      const x = box.x + it.x * kx, y0 = box.y + it.y * ky;
      const y = it.valign === "top" ? y0 + size * 0.9 : it.valign === "bottom" ? y0 - size * 0.2 : y0;
      const font = { family: it.font, size, bold: it.bold, italic: it.italic };
      out.push({
        type: "text", x, y, text: it.text, font, color: hexColor(it.color), width: size * 0.5 * it.text.length,
        ...(it.halign === "right" ? { anchor: "end" as const } : it.halign === "center" ? { anchor: "middle" as const } : {}),
        ...(it.angle ? { rotate: (it.angle * 180) / Math.PI, origin: { x, y: y0 } } : {}),
      });
    }
  }
  return out;
}

/** Scales path data by (kx, ky) about the origin, keeping arc flags (metafile paths have no arcs). */
function scaleXYPath(d: string, kx: number, ky: number): string {
  // Metafile path data holds only absolute M, L, C and Z, so numbers alternate x, y
  let i = 0;
  return d.replace(/-?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g, (t) => String(Math.round(Number(t) * (i++ % 2 === 0 ? kx : ky) * 1000) / 1000));
}
