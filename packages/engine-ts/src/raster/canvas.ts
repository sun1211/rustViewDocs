// Software rasteriser: anti-aliased polygon fill (signed-area accumulation, as in font-rs), strokes, images and
// gradients into a straight-alpha RGBA buffer. Device space is pixels; callers clip by drawing into the canvas.

import type { Polyline } from "./path.js";
import { reduceBox, type ReducedCopies } from "./reduce.js";

/** RGBA colour with components 0..255 and alpha 0..1. */
export interface Rgba { readonly r: number; readonly g: number; readonly b: number; readonly a: number }
/** A paint function: colour at a device pixel centre. */
export type PaintFn = (x: number, y: number) => Rgba;

/** Largest accumulation buffer (pixels) one fill may use; bigger fills are clipped to the canvas anyway. */
const MAX_ACC = 64 * 1024 * 1024;

/** Parses "#rgb", "#rrggbb" or "#rrggbbaa"; invalid input becomes opaque black. */
export function parseColor(c: string, opacity = 1): Rgba {
  let h = c.startsWith("#") ? c.slice(1) : c;
  if (h.length === 3) h = h.split("").map((x) => x + x).join("");
  const v = (i: number): number => { const n = parseInt(h.slice(i, i + 2), 16); return Number.isFinite(n) ? n : 0; };
  // Alpha comes from the 8-digit form, multiplied by the caller's opacity
  const a = h.length >= 8 ? v(6) / 255 : 1;
  return { r: v(0), g: v(2), b: v(4), a: a * opacity };
}

/** RGBA pixel buffer with source-over compositing in straight alpha. */
export class Canvas {
  readonly rgba: Uint8Array;
  private acc = new Float32Array(0);

  constructor(readonly width: number, readonly height: number, background?: Rgba) {
    this.rgba = new Uint8Array(width * height * 4);
    // Paper or slide background first (opaque in practice)
    if (background) this.fillBackground(background);
  }

  /**
   * Paints the whole (still transparent) canvas with one colour. Every pixel is covered completely and starts at zero, so
   * all of them end up with the same four bytes: the first pixel goes through `blend` (the exact arithmetic of
   * `fillRectFast`) and is then replicated. A page-sized background is millions of pixels; this is ~40x faster than
   * compositing each one, and the result is identical byte for byte.
   */
  private fillBackground(background: Rgba): void {
    const d = this.rgba;
    if (d.length === 0) return;
    // 1. One pixel through the normal compositing path (a fully transparent colour leaves the canvas as it is)
    this.blend(0, background, 1);
    const r = d[0]!, g = d[1]!, b = d[2]!, a = d[3]!;
    if ((r | g | b | a) === 0) return;
    // 2. Replicate it: 32-bit words when the buffer allows (the byte order of the word is the byte order of the pixel,
    // because the word is read back from the same four bytes), else byte by byte
    if (d.byteOffset % 4 === 0 && d.length % 4 === 0) {
      const word = new Uint32Array(d.buffer, d.byteOffset, 1)[0]!;
      new Uint32Array(d.buffer, d.byteOffset, d.length / 4).fill(word);
      return;
    }
    for (let i = 4; i < d.length; i += 4) { d[i] = r; d[i + 1] = g; d[i + 2] = b; d[i + 3] = a; }
  }

  /** While set, pixels outside this device-pixel box are left alone (clipped items). */
  clipBox: { readonly x0: number; readonly y0: number; readonly x1: number; readonly y1: number } | undefined;

  /** While set, painting is multiplied by this coverage mask (clip paths and soft masks); the mask covers a device-pixel box. */
  clipMask: { readonly x0: number; readonly y0: number; readonly w: number; readonly h: number; readonly data: Uint8Array } | undefined;

  /** While set, source colours are blended with the backdrop through this separable function (inputs and output 0..1). */
  blendFn: ((backdrop: number, source: number) => number) | undefined;

  /**
   * Composites a straight-alpha RGBA layer (`w` × `h` pixels whose top-left corner is canvas pixel (x0, y0)) with `opacity`,
   * honouring the clip box, clip mask and blend function like any other paint. Pixels outside the canvas are skipped.
   */
  drawLayer(rgba: Uint8Array, x0: number, y0: number, w: number, h: number, opacity: number): void {
    // 1. The part of the layer inside the canvas
    const xs = Math.max(0, -x0), xe = Math.min(w, this.width - x0), ys = Math.max(0, -y0), ye = Math.min(h, this.height - y0);
    // 2. Every non-transparent pixel goes through the normal compositing path (clip, mask, blend function)
    for (let y = ys; y < ye; y++) {
      for (let x = xs; x < xe; x++) {
        const o = (y * w + x) * 4;
        const a = rgba[o + 3]!;
        if (a === 0) continue;
        this.blend(((y + y0) * this.width + x + x0) * 4, { r: rgba[o]!, g: rgba[o + 1]!, b: rgba[o + 2]!, a: (a / 255) * opacity }, 1);
      }
    }
  }

  /** Composites a colour onto one pixel with coverage `cov` (0..1). */
  private blend(i: number, c: Rgba, cov: number): void {
    // Source alpha scaled by coverage; the compositing itself is `blendRgba`, the one copy of the arithmetic
    this.blendRgba(i, c.r, c.g, c.b, c.a * cov);
  }

  /**
   * Source-over of one straight-alpha colour (components 0..255, alpha `sa` 0..1 with coverage already applied) onto pixel `i`,
   * honouring the clip box, clip mask and blend function. Every paint goes through here (colours as numbers: no object per pixel).
   */
  private blendRgba(i: number, sr0: number, sg0: number, sb0: number, sa0: number): void {
    // Nothing to do when transparent
    let sa = sa0;
    if (sa <= 0) return;
    // A clipped item paints only inside its box and mask (pixel index → column and row)
    const cb = this.clipBox, cm = this.clipMask;
    if (cb || cm) {
      const p = i >> 2, x = p % this.width, y = (p - x) / this.width;
      if (cb && (x < cb.x0 || x >= cb.x1 || y < cb.y0 || y >= cb.y1)) return;
      if (cm) {
        // The mask scales the coverage; outside its box nothing is painted
        const mx = x - cm.x0, my = y - cm.y0;
        if (mx < 0 || my < 0 || mx >= cm.w || my >= cm.h) return;
        sa *= cm.data[my * cm.w + mx]! / 255;
        if (sa <= 0) return;
      }
    }
    const d = this.rgba;
    const bf = this.blendFn;
    // A fully opaque source (alpha exactly 1) replaces the backdrop: k = da · (1 − 1) = 0 and oa = 1 + da · 0 = 1, so the general
    // formula below is Math.round(sr · 1 + d · 0) = Math.round(sr) and an alpha of Math.round(255). Same bytes, a third of the work
    // (photos, page backgrounds and solid fills hit this for nearly every pixel). A blend function needs the backdrop: general path.
    if (sa === 1 && !bf) {
      d[i] = Math.round(sr0); d[i + 1] = Math.round(sg0); d[i + 2] = Math.round(sb0); d[i + 3] = 255;
      return;
    }
    const da = d[i + 3]! / 255;
    let sr = sr0, sg = sg0, sb = sb0;
    // A blend function replaces the source colour by its mix with the backdrop (weighted by the backdrop's alpha)
    if (bf && da > 0) {
      sr = (1 - da) * sr + da * 255 * bf(d[i]! / 255, sr / 255);
      sg = (1 - da) * sg + da * 255 * bf(d[i + 1]! / 255, sg / 255);
      sb = (1 - da) * sb + da * 255 * bf(d[i + 2]! / 255, sb / 255);
    }
    const oa = sa + da * (1 - sa);
    // Straight-alpha source-over: weighted average of colours, renormalised by the output alpha
    const k = da * (1 - sa);
    // Source-over: mix colours weighted by alpha, then store the combined alpha
    d[i] = Math.round((sr * sa + d[i]! * k) / oa);
    d[i + 1] = Math.round((sg * sa + d[i + 1]! * k) / oa);
    d[i + 2] = Math.round((sb * sa + d[i + 2]! * k) / oa);
    d[i + 3] = Math.round(oa * 255);
  }

  /**
   * Coverage (0..255) of closed polylines inside the canvas, as a mask over their clipped bounding box: used for clip
   * paths. Returns undefined when nothing is covered.
   */
  coverageMask(polys: readonly Polyline[], evenOdd: boolean): { readonly x0: number; readonly y0: number; readonly w: number; readonly h: number; readonly data: Uint8Array } | undefined {
    // 1. Bounding box clipped to the canvas
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    for (const p of polys) for (let i = 0; i < p.pts.length; i += 2) {
      const x = p.pts[i]!, y = p.pts[i + 1]!;
      if (x < minX) minX = x; if (x > maxX) maxX = x; if (y < minY) minY = y; if (y > maxY) maxY = y;
    }
    if (!(maxX > minX && maxY > minY)) return undefined;
    const bx = Math.max(0, Math.floor(minX)), by = Math.max(0, Math.floor(minY));
    const bw = Math.min(this.width, Math.ceil(maxX)) - bx, bh = Math.min(this.height, Math.ceil(maxY)) - by;
    if (bw <= 0 || bh <= 0 || (bw + 2) * bh > MAX_ACC) return undefined;
    // 2. Accumulate signed areas exactly as `fillPolylines` does
    const stride = bw + 2;
    if (this.acc.length < stride * bh) this.acc = new Float32Array(stride * bh);
    const a = this.acc;
    a.fill(0, 0, stride * bh);
    for (const p of polys) {
      const n = p.pts.length / 2;
      for (let i = 0; i < n; i++) {
        const j = (i + 1) % n;
        drawLine(a, stride, bw, bh, p.pts[i * 2]! - bx, p.pts[i * 2 + 1]! - by, p.pts[j * 2]! - bx, p.pts[j * 2 + 1]! - by);
      }
    }
    // 3. Integrate each row into 8-bit coverage
    // The mask is as large as the clipped bounding box only, not the whole canvas
    const data = new Uint8Array(bw * bh);
    for (let y = 0; y < bh; y++) {
      let s = 0;
      for (let x = 0; x < bw; x++) {
        s += a[y * stride + x]!;
        data[y * bw + x] = Math.round(255 * (evenOdd ? Math.abs(s - 2 * Math.round(s / 2)) : Math.min(1, Math.abs(s))));
      }
    }
    return { x0: bx, y0: by, w: bw, h: bh, data };
  }

  /** Fills a triangle with per-vertex colours (Gouraud shading, no edge anti-aliasing): the mesh shadings. */
  fillTriangle(x0: number, y0: number, c0: readonly number[], x1: number, y1: number, c1: readonly number[], x2: number, y2: number, c2: readonly number[], opacity: number): void {
    // Bounding box clipped to the canvas
    const minX = Math.max(0, Math.floor(Math.min(x0, x1, x2))), maxX = Math.min(this.width - 1, Math.ceil(Math.max(x0, x1, x2)));
    const minY = Math.max(0, Math.floor(Math.min(y0, y1, y2))), maxY = Math.min(this.height - 1, Math.ceil(Math.max(y0, y1, y2)));
    const det = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
    if (Math.abs(det) < 1e-9 || !Number.isFinite(det)) return;
    const eps = -0.0005;
    for (let y = minY; y <= maxY; y++) {
      for (let x = minX; x <= maxX; x++) {
        // Barycentric coordinates of the pixel centre; a small negative tolerance closes seams between neighbours
        const px = x + 0.5, py = y + 0.5;
        const l0 = ((y1 - y2) * (px - x2) + (x2 - x1) * (py - y2)) / det;
        const l1 = ((y2 - y0) * (px - x2) + (x0 - x2) * (py - y2)) / det;
        const l2 = 1 - l0 - l1;
        if (l0 < eps || l1 < eps || l2 < eps) continue;
        this.blend((y * this.width + x) * 4, { r: l0 * c0[0]! + l1 * c1[0]! + l2 * c2[0]!, g: l0 * c0[1]! + l1 * c1[1]! + l2 * c2[1]!, b: l0 * c0[2]! + l1 * c1[2]! + l2 * c2[2]!, a: opacity }, 1);
      }
    }
  }

  /** Composites a colour through an 8-bit alpha mask (mw × mh) placed at (x0, y0) in device pixels (shadows). */
  drawMask(mask: Uint8Array, mw: number, mh: number, x0: number, y0: number, c: Rgba): void {
    for (let y = 0; y < mh; y++) {
      // Rows outside the canvas are skipped; each covered pixel blends with the mask's coverage
      const py = y0 + y;
      if (py < 0 || py >= this.height) continue;
      // Columns outside the canvas are skipped; zero coverage blends nothing
      for (let x = 0; x < mw; x++) {
        const a = mask[y * mw + x]!, px = x0 + x;
        if (a && px >= 0 && px < this.width) this.blend((py * this.width + px) * 4, c, a / 255);
      }
    }
  }

  /** Axis-aligned rectangle with fractional edges (fast path for backgrounds, cells, underlines). */
  fillRectFast(x0: number, y0: number, x1: number, y1: number, paint: PaintFn): void {
    // Clip the rectangle to the canvas
    const xa = Math.max(0, x0), xb = Math.min(this.width, x1), ya = Math.max(0, y0), yb = Math.min(this.height, y1);
    if (xb <= xa || yb <= ya) return;
    for (let y = Math.floor(ya); y < Math.ceil(yb); y++) {
      // Vertical coverage of this pixel row by the rectangle
      const cy = Math.min(yb, y + 1) - Math.max(ya, y);
      // Horizontal coverage of each pixel column, times vertical coverage
      for (let x = Math.floor(xa); x < Math.ceil(xb); x++) {
        const cx = Math.min(xb, x + 1) - Math.max(xa, x);
        this.blend((y * this.width + x) * 4, paint(x + 0.5, y + 0.5), cx * cy);
      }
    }
  }

  /**
   * Bounding box of closed polylines clipped to the canvas, and their signed-area accumulation in `this.acc` (every edge added,
   * polylines closed implicitly). The shared first half of the polygon fills; undefined when nothing can be covered.
   */
  private accumulate(polys: readonly Polyline[]): { readonly bx: number; readonly by: number; readonly bw: number; readonly bh: number; readonly stride: number } | undefined {
    // 1. Bounding box clipped to the canvas
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    for (const p of polys) for (let i = 0; i < p.pts.length; i += 2) {
      const x = p.pts[i]!, y = p.pts[i + 1]!;
      if (x < minX) minX = x; if (x > maxX) maxX = x; if (y < minY) minY = y; if (y > maxY) maxY = y;
    }
    if (!(maxX > minX && maxY > minY)) return undefined;
    const bx = Math.max(0, Math.floor(minX)), by = Math.max(0, Math.floor(minY));
    const bw = Math.min(this.width, Math.ceil(maxX)) - bx, bh = Math.min(this.height, Math.ceil(maxY)) - by;
    if (bw <= 0 || bh <= 0) return undefined;
    const stride = bw + 2;
    if (stride * bh > MAX_ACC) return undefined;
    // 2. Reuse the accumulation buffer, zeroed for this bounding box
    if (this.acc.length < stride * bh) this.acc = new Float32Array(stride * bh);
    const a = this.acc;
    a.fill(0, 0, stride * bh);
    // 3. Accumulate signed area of every edge (polylines are closed implicitly)
    for (const p of polys) {
      const n = p.pts.length / 2;
      for (let i = 0; i < n; i++) {
        const j = (i + 1) % n;
        drawLine(a, stride, bw, bh, p.pts[i * 2]! - bx, p.pts[i * 2 + 1]! - by, p.pts[j * 2]! - bx, p.pts[j * 2 + 1]! - by);
      }
    }
    return { bx, by, bw, bh, stride };
  }

  /** Fills closed polylines (non-zero-like: overlapping coverage is clamped; `evenOdd` folds it so overlaps cancel). */
  fillPolylines(polys: readonly Polyline[], paint: PaintFn, evenOdd = false): void {
    // 1. Bounding box and signed-area accumulation (shared with `fillPolylinesInto`)
    const box = this.accumulate(polys);
    if (!box) return;
    const { bx, by, bw, bh, stride } = box;
    const a = this.acc;
    // 2. Integrate each row; |sum| clamped to 1 is the pixel coverage
    for (let y = 0; y < bh; y++) {
      let s = 0;
      const row = y * stride;
      for (let x = 0; x < bw; x++) {
        s += a[row + x]!;
        // Non-zero: clamp the signed area; even-odd: fold it into a triangle wave so a double cover cancels
        const cov = evenOdd ? Math.abs(s - 2 * Math.round(s / 2)) : Math.min(1, Math.abs(s));
        if (cov > 0.002) this.blend(((y + by) * this.width + x + bx) * 4, paint(x + bx + 0.5, y + by + 0.5), cov);
      }
    }
  }

  /**
   * `fillPolylines` for a paint that writes its colour into a scratch array (`out` = r, g, b, alpha 0..1) instead of returning an
   * object per pixel: the coverage and the compositing are exactly those of `fillPolylines` (same accumulation, same
   * `blendRgba`), only the allocation per pixel is gone. Image painting uses it (millions of pixels per page).
   */
  fillPolylinesInto(polys: readonly Polyline[], paint: (x: number, y: number, out: Float64Array) => void, evenOdd = false): void {
    // 1. The same bounding box and accumulation as every polygon fill
    const box = this.accumulate(polys);
    if (!box) return;
    const { bx, by, bw, bh, stride } = box;
    const a = this.acc, out = new Float64Array(4);
    // 2. Integrate each row exactly as `fillPolylines` does; covered pixels ask the paint for a colour and composite it
    for (let y = 0; y < bh; y++) {
      let s = 0;
      const row = y * stride;
      for (let x = 0; x < bw; x++) {
        s += a[row + x]!;
        const cov = evenOdd ? Math.abs(s - 2 * Math.round(s / 2)) : Math.min(1, Math.abs(s));
        if (cov > 0.002) {
          paint(x + bx + 0.5, y + by + 0.5, out);
          // Source alpha scaled by coverage, as `blend` does
          this.blendRgba(((y + by) * this.width + x + bx) * 4, out[0]!, out[1]!, out[2]!, out[3]! * cov);
        }
      }
    }
  }

  /** Strokes polylines as segment quads with square caps (joins are covered by the cap overlap). */
  strokePolylines(polys: readonly Polyline[], width: number, paint: PaintFn, dash?: readonly number[]): void {
    const hw = Math.max(0.5, width) / 2;
    const quads: Polyline[] = [];
    for (const p of polys) {
      const pts = p.closed ? [...p.pts, p.pts[0]!, p.pts[1]!] : p.pts;
      // Optional dash pattern splits the line into on/off pieces
      const pieces = dash ? dashPolyline(pts, dash) : [pts];
      for (const q of pieces) for (let i = 0; i + 3 < q.length; i += 2) {
        const x0 = q[i]!, y0 = q[i + 1]!, x1 = q[i + 2]!, y1 = q[i + 3]!;
        const len = Math.hypot(x1 - x0, y1 - y0);
        if (len < 1e-6) continue;
        // Unit direction and normal, extended by half the width at both ends (square caps)
        const ux = (x1 - x0) / len, uy = (y1 - y0) / len, nx = -uy * hw, ny = ux * hw;
        const ax = x0 - ux * hw, ay = y0 - uy * hw, bxx = x1 + ux * hw, byy = y1 + uy * hw;
        quads.push({ pts: [ax + nx, ay + ny, bxx + nx, byy + ny, bxx - nx, byy - ny, ax - nx, ay - ny], closed: true });
      }
    }
    // Same-direction quads overlap at joins; coverage clamping keeps them from double-darkening
    if (quads.length) this.fillPolylines(quads, paint);
  }

  /**
   * Draws an RGBA image into a device rectangle with bilinear sampling, optional source crop and opacity. `reducedCopies` keeps the
   * box-reduced copy of a picture drawn much smaller than it is (the engine passes its budgeted cache; temporary layers pass none).
   */
  drawImage(img: { readonly width: number; readonly height: number; readonly rgba: Uint8Array }, dx: number, dy: number, dw: number, dh: number, crop?: { readonly l: number; readonly t: number; readonly r: number; readonly b: number }, opacity = 1, flipH = false, flipV = false, reducedCopies?: ReducedCopies): void {
    if (dw <= 0 || dh <= 0 || img.width <= 0 || img.height <= 0) return;
    const c = crop ?? { l: 0, t: 0, r: 0, b: 0 };
    // Source window in image pixels after cropping
    let sx = c.l * img.width, sy = c.t * img.height, sw = Math.max(1e-6, (1 - c.l - c.r) * img.width), sh = Math.max(1e-6, (1 - c.t - c.b) * img.height);
    // Drawn much smaller than it is, the picture is first averaged down by whole factors (per axis): sampling a large picture at its output pixels only
    // skips most of it and shows as speckle. Bilinear then handles the remaining ratio (under two source pixels per device pixel).
    const reduced = reduceBox(img, sw / dw, sh / dh, reducedCopies);
    if (reduced !== img) {
      const kx = reduced.width / img.width, ky = reduced.height / img.height;
      sx *= kx; sw *= kx; sy *= ky; sh *= ky;
      img = reduced;
    }
    const x0 = Math.max(0, Math.floor(dx)), x1 = Math.min(this.width, Math.ceil(dx + dw)), y0 = Math.max(0, Math.floor(dy)), y1 = Math.min(this.height, Math.ceil(dy + dh));
    // 1. The sample position depends on the column alone (x) or on the row alone (y), so each is worked out once per column and
    // once per row instead of once per pixel. The expressions are the ones that were evaluated per pixel, operand for operand.
    const cols = Math.max(0, x1 - x0), rows = Math.max(0, y1 - y0);
    if (cols === 0 || rows === 0) return;
    const iw = img.width, ih = img.height;
    const colA = new Int32Array(cols), colB = new Int32Array(cols), colF = new Float64Array(cols);
    for (let x = x0; x < x1; x++) {
      // Map the destination pixel centre back into the source window (mirrored when flipped)
      const fu = (x + 0.5 - dx) / dw;
      const u = sx + (flipH ? 1 - fu : fu) * sw - 0.5;
      // Neighbours from the unclamped cell, then clamped: before the first pixel both neighbours are the first pixel
      const f = Math.floor(u);
      colA[x - x0] = Math.min(iw - 1, Math.max(0, f)); colB[x - x0] = Math.min(iw - 1, Math.max(0, f + 1));
      // A weight that is not a number (a hostile crop) skips the pixel below, as the alpha of NaN always did
      colF[x - x0] = Math.min(1, Math.max(0, u - f));
    }
    const rowA = new Int32Array(rows), rowB = new Int32Array(rows), rowF = new Float64Array(rows);
    for (let y = y0; y < y1; y++) {
      const fv = (y + 0.5 - dy) / dh;
      const v = sy + (flipV ? 1 - fv : fv) * sh - 0.5;
      const f = Math.floor(v);
      rowA[y - y0] = Math.min(ih - 1, Math.max(0, f)); rowB[y - y0] = Math.min(ih - 1, Math.max(0, f + 1));
      rowF[y - y0] = Math.min(1, Math.max(0, v - f));
    }
    // 2. Bilinear mix of the four neighbours, written out in the same order as the closure version: horizontally on both rows,
    // then vertically. Colours stay numbers; the compositing is the canvas's own (`blendRgba`), so clips and blend modes still apply.
    const d = img.rgba, width = this.width, out = this.rgba;
    // With nothing clipping or blending, a fully opaque sample is stored directly: exactly what `blendRgba` does for alpha 1
    // (see there), without a call and without the clip checks per pixel
    const plain = opacity === 1 && !this.clipBox && !this.clipMask && !this.blendFn;
    for (let y = y0; y < y1; y++) {
      const fy = rowF[y - y0]!, rowTop = rowA[y - y0]! * iw, rowBot = rowB[y - y0]! * iw, ify = 1 - fy;
      // A row with no valid weight paints nothing
      if (fy !== fy) continue;
      for (let x = x0; x < x1; x++) {
        const fx = colF[x - x0]!;
        if (fx !== fx) continue;
        const xa = colA[x - x0]!, xb = colB[x - x0]!, ifx = 1 - fx;
        const o00 = (rowTop + xa) * 4, o10 = (rowTop + xb) * 4, o01 = (rowBot + xa) * 4, o11 = (rowBot + xb) * 4;
        // Alpha first: a fully transparent sample paints nothing and costs nothing more
        const a = ((d[o00 + 3]! * ifx + d[o10 + 3]! * fx) * ify + (d[o01 + 3]! * ifx + d[o11 + 3]! * fx) * fy) / 255;
        if (!(a > 0)) continue;
        const r = (d[o00]! * ifx + d[o10]! * fx) * ify + (d[o01]! * ifx + d[o11]! * fx) * fy;
        const g = (d[o00 + 1]! * ifx + d[o10 + 1]! * fx) * ify + (d[o01 + 1]! * ifx + d[o11 + 1]! * fx) * fy;
        const b = (d[o00 + 2]! * ifx + d[o10 + 2]! * fx) * ify + (d[o01 + 2]! * ifx + d[o11 + 2]! * fx) * fy;
        const i = (y * width + x) * 4;
        // Opaque sample on a plain canvas: replace the pixel (alpha exactly 1 means opacity-scaled alpha is exactly 1 too)
        if (plain && a === 1) { out[i] = Math.round(r); out[i + 1] = Math.round(g); out[i + 2] = Math.round(b); out[i + 3] = 255; continue; }
        this.blendRgba(i, r, g, b, a * opacity);
      }
    }
  }
}

/** Splits a polyline into dashes (pattern of on/off lengths in device px). */
function dashPolyline(pts: readonly number[], pattern: readonly number[]): number[][] {
  // Walk the polyline, splitting segments where the dash pattern switches on or off
  const out: number[][] = [];
  let pi = 0, left = pattern[0] ?? 1, on = true, cur: number[] = [pts[0] ?? 0, pts[1] ?? 0];
  for (let i = 0; i + 3 < pts.length; i += 2) {
    let x0 = pts[i]!, y0 = pts[i + 1]!;
    const x1 = pts[i + 2]!, y1 = pts[i + 3]!;
    let seg = Math.hypot(x1 - x0, y1 - y0);
    // Walk the segment, toggling on/off whenever the current dash length runs out
    while (seg > left) {
      const f = left / seg;
      x0 += (x1 - x0) * f; y0 += (y1 - y0) * f; seg -= left;
      // Close the current dash when switching off
      if (on) { cur.push(x0, y0); out.push(cur); }
      cur = [x0, y0];
      on = !on; pi = (pi + 1) % pattern.length; left = pattern[pi] ?? 1;
    }
    left -= seg;
    if (on) cur.push(x1, y1); else cur = [x1, y1];
  }
  // A trailing dash is kept when long enough to draw
  if (on && cur.length >= 4) out.push(cur);
  return out;
}

/** Accumulates the signed area of one edge into `a` (font-rs `draw_line`). Coordinates are buffer-local. */
function drawLine(a: Float32Array, stride: number, w: number, h: number, x0: number, y0: number, x1: number, y1: number): void {
  // Horizontal edges add no coverage
  if (y0 === y1) return;
  // Direction: downward edges add coverage, upward edges subtract
  let dir = 1;
  if (y0 > y1) { dir = -1; [x0, x1] = [x1, x0]; [y0, y1] = [y1, y0]; }
  // Horizontal clamping keeps all area inside the row (left of the box integrates into column 0)
  // Clamp x to the canvas; a winding sign records the edge direction
  x0 = Math.min(w, Math.max(0, x0)); x1 = Math.min(w, Math.max(0, x1));
  const dxdy = (x1 - x0) / (y1 - y0);
  let x = x0;
  const ystart = Math.max(0, Math.floor(y0));
  if (y0 < 0) x -= y0 * dxdy;
  // Accumulate signed area per scanline (font-rs style)
  for (let y = ystart; y < Math.min(h, Math.ceil(y1)); y++) {
    const line = y * stride;
    const dy = Math.min(y + 1, y1) - Math.max(y, y0);
    const xnext = x + dxdy * dy;
    const d = dy * dir;
    const xa = Math.min(x, xnext), xb = Math.max(x, xnext);
    const xaf = Math.floor(xa), xai = xaf | 0, xbc = Math.ceil(xb), xbi = xbc | 0;
    if (xbi <= xai + 1) {
      // The edge stays within one pixel column on this row
      const xmf = 0.5 * (x + xnext) - xaf;
      a[line + xai] = a[line + xai]! + d - d * xmf;
      a[line + xai + 1] = a[line + xai + 1]! + d * xmf;
    } else {
      // The edge crosses several columns: triangle at the start, constant run, triangle at the end
      const s = 1 / (xb - xa);
      const xa0 = xa - xaf;
      const a0 = 0.5 * s * (1 - xa0) * (1 - xa0);
      const xb1 = xb - xbc + 1;
      const am = 0.5 * s * xb1 * xb1;
      a[line + xai] = a[line + xai]! + d * a0;
      if (xbi === xai + 2) a[line + xai + 1] = a[line + xai + 1]! + d * (1 - a0 - am);
      else {
        const a1 = s * (1.5 - xa0);
        a[line + xai + 1] = a[line + xai + 1]! + d * (a1 - a0);
        for (let xi = xai + 2; xi < xbi - 1; xi++) a[line + xi] = a[line + xi]! + d * s;
        const a2 = a1 + (xbi - xai - 3) * s;
        a[line + xbi - 1] = a[line + xbi - 1]! + d * (1 - a2 - am);
      }
      a[line + xbi] = a[line + xbi]! + d * am;
    }
    x = xnext;
  }
}
