// Matrices and paths for the PDF interpreter. All matrices are PDF-style [a b c d e f] with x' = a·x + c·y + e,
// y' = b·x + d·y + f. A path stores move/line/cubic/close verbs over one coordinate array; the interpreter
// transforms paths into page space once, and the rasteriser flattens them under the render scale.
// Engine: $PDFCRAFT hayro-interpret interpret/path.rs (kurbo BezPath), util.rs (Affine).

import type { Polyline } from "../raster/path.js";

/** A PDF transformation matrix [a, b, c, d, e, f]. */
export type Matrix = readonly [number, number, number, number, number, number];

/** The identity matrix. */
export const IDENTITY: Matrix = [1, 0, 0, 1, 0, 0];

/** The product `m · n`: apply `m` first, then `n` (PDF's row-vector convention: p' = p · m · n). */
export function multiply(m: Matrix, n: Matrix): Matrix {
  return [
    // Row-vector convention: p·(m·n) applies m first, then n
    m[0] * n[0] + m[1] * n[2], m[0] * n[1] + m[1] * n[3],
    m[2] * n[0] + m[3] * n[2], m[2] * n[1] + m[3] * n[3],
    m[4] * n[0] + m[5] * n[2] + n[4], m[4] * n[1] + m[5] * n[3] + n[5],
  ];
}

/** Applies a matrix to a point. */
export function applyMatrix(m: Matrix, x: number, y: number): [number, number] {
  return [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
}

/** Inverse of a matrix; undefined when it is singular (zero or non-finite determinant). */
export function invertMatrix(m: Matrix): Matrix | undefined {
  // A zero or non-finite determinant has no inverse (a collapsed matrix)
  const det = m[0] * m[3] - m[1] * m[2];
  if (!Number.isFinite(det) || Math.abs(det) < 1e-12) return undefined;
  return [
    m[3] / det, -m[1] / det, -m[2] / det, m[0] / det,
    (m[2] * m[5] - m[3] * m[4]) / det, (m[1] * m[4] - m[0] * m[5]) / det,
  ];
}

/** Mean scale factor of a matrix (square root of the absolute determinant): the width a stroke gets under it. */
export function meanScale(m: Matrix): number {
  const s = Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2]));
  return Number.isFinite(s) ? s : 1;
}

/** Path verbs. */
export const MOVE = 0, LINE = 1, CURVE = 2, CLOSE = 3;

/** Largest number of verbs one path may hold (a hostile page could draw a billion segments). */
export const MAX_PATH_VERBS = 2_000_000;

/** A path: verbs plus their coordinates (MOVE and LINE take 2, CURVE 6, CLOSE 0). */
export class PdfPath {
  readonly verbs: number[] = [];
  readonly coords: number[] = [];

  /** Starts a subpath. */
  moveTo(x: number, y: number): void {
    if (this.verbs.length < MAX_PATH_VERBS) { this.verbs.push(MOVE); this.coords.push(x, y); }
  }

  /** Adds a line. */
  lineTo(x: number, y: number): void {
    if (this.verbs.length < MAX_PATH_VERBS) { this.verbs.push(LINE); this.coords.push(x, y); }
  }

  /** Adds a cubic Bézier. */
  curveTo(x1: number, y1: number, x2: number, y2: number, x3: number, y3: number): void {
    if (this.verbs.length < MAX_PATH_VERBS) { this.verbs.push(CURVE); this.coords.push(x1, y1, x2, y2, x3, y3); }
  }

  /** Closes the current subpath. */
  close(): void {
    if (this.verbs.length < MAX_PATH_VERBS) this.verbs.push(CLOSE);
  }

  /** True when the path has no verbs. */
  get empty(): boolean {
    return this.verbs.length === 0;
  }

  /** A copy with every point transformed by `m`. */
  transform(m: Matrix): PdfPath {
    const out = new PdfPath();
    out.verbs.push(...this.verbs);
    const c = this.coords;
    // Each coordinate pair is one point under the matrix
    for (let i = 0; i + 1 < c.length; i += 2) out.coords.push(m[0] * c[i]! + m[2] * c[i + 1]! + m[4], m[1] * c[i]! + m[3] * c[i + 1]! + m[5]);
    return out;
  }

  /** Axis-aligned bounds of all points (control points included): [x0, y0, x1, y1], or undefined when empty. */
  bounds(): readonly [number, number, number, number] | undefined {
    const c = this.coords;
    // An empty path has no bounds
    if (c.length < 2) return undefined;
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    // Control points bound the curve, so they bound the path
    for (let i = 0; i + 1 < c.length; i += 2) {
      const x = c[i]!, y = c[i + 1]!;
      if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y;
    }
    return Number.isFinite(x0 + y0 + x1 + y1) ? [x0, y0, x1, y1] : undefined;
  }

  /**
   * When the path is one axis-aligned rectangle (a `re` operator, or four lines forming one) returns it as
   * [x0, y0, x1, y1]. Such clips are applied as a box instead of a mask.
   */
  asRect(): readonly [number, number, number, number] | undefined {
    const v = this.verbs, c = this.coords;
    // Accept M L L L (L) Z with 4 or 5 points
    const nLines = v.filter((x) => x === LINE).length;
    if (v[0] !== MOVE || v.filter((x) => x === MOVE).length !== 1 || v.includes(CURVE) || (nLines !== 3 && nLines !== 4)) return undefined;
    const n = c.length / 2;
    const xs: number[] = [], ys: number[] = [];
    for (let i = 0; i < n; i++) { xs.push(c[i * 2]!); ys.push(c[i * 2 + 1]!); }
    // Closing point repeated: drop it
    if (n === 5 && xs[4] === xs[0] && ys[4] === ys[0]) { xs.pop(); ys.pop(); }
    if (xs.length !== 4) return undefined;
    // Each edge must be horizontal or vertical, alternating
    const eps = 1e-6;
    // Each edge is horizontal or vertical (within a tiny tolerance), or the shape is not a rectangle
    const hv = (i: number): "h" | "v" | undefined => {
      const j = (i + 1) % 4;
      // An edge is horizontal when its end points share y, vertical when they share x
      if (Math.abs(ys[i]! - ys[j]!) < eps) return "h";
      if (Math.abs(xs[i]! - xs[j]!) < eps) return "v";
      return undefined;
    };
    const k = [hv(0), hv(1), hv(2), hv(3)];
    if (k[0] === undefined || k[0] === k[1] || k[1] === k[2] || k[2] === k[3]) return undefined;
    return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
  }

  /**
   * Flattens to polylines in device space: `m` maps this path's space to device pixels; curves are subdivided
   * adaptively by their device-space length. Open subpaths are returned with `closed: false` (fills close them implicitly).
   */
  flatten(m: Matrix): Polyline[] {
    const out: Polyline[] = [];
    let cur: number[] = [];
    let cx = 0, cy = 0, sx = 0, sy = 0;
    const c = this.coords;
    let ci = 0;
    // A polyline needs at least two points to draw anything
    const flush = (closed: boolean): void => {
      // A polyline needs at least two points to draw anything
      if (cur.length >= 4 || (closed && cur.length >= 2)) out.push({ pts: cur, closed });
      cur = [];
    };
    // Walk the verbs; every point goes through the matrix as it is emitted
    for (const verb of this.verbs) {
      switch (verb) {
        case MOVE: {
          flush(false);
          const [x, y] = applyMatrix(m, c[ci]!, c[ci + 1]!);
          ci += 2;
          cx = x; cy = y; sx = x; sy = y;
          cur.push(x, y);
          break;
        }
        case LINE: {
          const [x, y] = applyMatrix(m, c[ci]!, c[ci + 1]!);
          ci += 2;
          // A segment after a close starts a new subpath at the current point
          if (cur.length === 0) cur.push(cx, cy);
          cur.push(x, y);
          cx = x; cy = y;
          break;
        }
        case CURVE: {
          const [x1, y1] = applyMatrix(m, c[ci]!, c[ci + 1]!);
          const [x2, y2] = applyMatrix(m, c[ci + 2]!, c[ci + 3]!);
          const [x3, y3] = applyMatrix(m, c[ci + 4]!, c[ci + 5]!);
          ci += 6;
          if (cur.length === 0) cur.push(cx, cy);
          // About one segment per 3 device pixels of control-polygon length, bounded so a hostile curve stays cheap
          // About one segment per 3 device pixels of control-polygon length, bounded so a hostile curve stays cheap
          const len = Math.hypot(x1 - cx, y1 - cy) + Math.hypot(x2 - x1, y2 - y1) + Math.hypot(x3 - x2, y3 - y2);
          const n = Math.max(2, Math.min(48, Math.ceil(len / 3)));
          for (let k = 1; k <= n; k++) {
            const s = k / n, u = 1 - s;
            cur.push(
              u * u * u * cx + 3 * u * u * s * x1 + 3 * u * s * s * x2 + s * s * s * x3,
              u * u * u * cy + 3 * u * u * s * y1 + 3 * u * s * s * y2 + s * s * s * y3,
            );
          }
          cx = x3; cy = y3;
          break;
        }
        default: {
          // CLOSE: the subpath ends and the current point returns to its start
          flush(true);
          cx = sx; cy = sy;
        }
      }
    }
    flush(false);
    return out;
  }
}
