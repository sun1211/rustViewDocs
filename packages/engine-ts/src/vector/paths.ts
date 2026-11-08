// Vector paths: anchors with handles to the engine's path type (move, line, cubic, close), bounds, and the helpers that
// lowering and live objects share (transform a VPath, merge subpaths).
// Engine: $VECTORCRAFT geom::path (SubPath::segment, PathData::to_bezpath: a segment between two anchors is a cubic from the first's
// out handle to the second's in handle; handles equal to their anchor make a line).

import { IDENTITY, PdfPath, applyMatrix, type Matrix } from "../pdf/geometry.js";
import type { VAnchor, VPath, VSubPath } from "./model.js";

/** True when a segment between anchors `a` and `b` has no handles (a straight line). */
function straight(a: VAnchor, b: VAnchor): boolean {
  return a.ox === a.x && a.oy === a.y && b.ix === b.x && b.iy === b.y;
}

/** Adds one subpath to a path, moving every point through `m`. */
function addSubPath(out: PdfPath, sp: VSubPath, m: Matrix): void {
  const n = sp.anchors.length;
  if (n === 0) return;
  const pt = (x: number, y: number): [number, number] => applyMatrix(m, x, y);
  // 1. Start at the first anchor
  const a0 = sp.anchors[0]!;
  const [sx, sy] = pt(a0.x, a0.y);
  out.moveTo(sx, sy);
  // 2. One segment per neighbouring pair; a closed subpath adds the segment back to the start
  const segs = sp.closed ? n : n - 1;
  for (let i = 0; i < segs; i++) {
    const a = sp.anchors[i]!, b = sp.anchors[(i + 1) % n]!;
    if (straight(a, b)) { const [x, y] = pt(b.x, b.y); out.lineTo(x, y); continue; }
    const [c1x, c1y] = pt(a.ox, a.oy), [c2x, c2y] = pt(b.ix, b.iy), [x, y] = pt(b.x, b.y);
    out.curveTo(c1x, c1y, c2x, c2y, x, y);
  }
  if (sp.closed) out.close();
}

/** The path under a matrix (document space to page space). */
export function toPdfPath(p: VPath, m: Matrix = IDENTITY): PdfPath {
  // Subpaths in order, one engine path
  const out = new PdfPath();
  for (const sp of p.subpaths) addSubPath(out, sp, m);
  return out;
}

/** Several paths merged into one (a compound path's members), each under its own matrix. */
export function mergePaths(parts: readonly { readonly path: VPath; readonly m: Matrix }[]): PdfPath {
  const out = new PdfPath();
  for (const p of parts) for (const sp of p.path.subpaths) addSubPath(out, sp, p.m);
  return out;
}

/** Bounds of a path (anchors and curve extremes sampled), under a matrix: [x0, y0, x1, y1], or undefined when empty. */
export function pathBounds(p: VPath, m: Matrix = IDENTITY): readonly [number, number, number, number] | undefined {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  // Curves are sampled; straight segments only add their end
  const add = (x: number, y: number): void => {
    // Grow the box by one transformed point
    const [px, py] = applyMatrix(m, x, y);
    if (px < x0) x0 = px; if (px > x1) x1 = px; if (py < y0) y0 = py; if (py > y1) y1 = py;
  };
  for (const sp of p.subpaths) {
    const n = sp.anchors.length;
    const segs = sp.closed ? n : n - 1;
    if (n > 0) add(sp.anchors[0]!.x, sp.anchors[0]!.y);
    for (let i = 0; i < segs; i++) {
      const a = sp.anchors[i]!, b = sp.anchors[(i + 1) % n]!;
      if (straight(a, b)) { add(b.x, b.y); continue; }
      // A cubic: sample 12 points along it (extremes lie between the samples within a fraction of a point for ordinary art)
      for (let k = 1; k <= 12; k++) {
        const t = k / 12, u = 1 - t;
        add(u * u * u * a.x + 3 * u * u * t * a.ox + 3 * u * t * t * b.ix + t * t * t * b.x, u * u * u * a.y + 3 * u * u * t * a.oy + 3 * u * t * t * b.iy + t * t * t * b.y);
      }
    }
  }
  return x0 <= x1 && y0 <= y1 ? [x0, y0, x1, y1] : undefined;
}

/** A path with every point (anchors and handles) moved by `f`. */
export function mapPath(p: VPath, f: (x: number, y: number) => readonly [number, number]): VPath {
  // Anchors and both handles go through the same function
  return {
    subpaths: p.subpaths.map((sp) => ({
      closed: sp.closed,
      anchors: sp.anchors.map((a) => {
        // The anchor and its two handles move together
        const [x, y] = f(a.x, a.y), [ix, iy] = f(a.ix, a.iy), [ox, oy] = f(a.ox, a.oy);
        return { x, y, ix, iy, ox, oy };
      }),
    })),
  };
}

/** A display-list path as anchors with handles (glyph outlines become paths a warp can bend). */
export function fromPdfPath(p: PdfPath): VPath {
  const subpaths: { anchors: VAnchor[]; closed: boolean }[] = [];
  // Prepare cur
  let cur: { anchors: VAnchor[]; closed: boolean } | undefined;
  // Walk the verbs: a move starts a subpath, a line adds a plain anchor, a curve sets the last anchor's outgoing handle and the new one's incoming handle
  for (let i = 0, c = 0; i < p.verbs.length; i++) {
    const v = p.verbs[i]!;
    const last = cur?.anchors[cur.anchors.length - 1];
    if (v === 0) { const x = p.coords[c]!, y = p.coords[c + 1]!; c += 2; cur = { anchors: [{ x, y, ix: x, iy: y, ox: x, oy: y }], closed: false }; subpaths.push(cur); }
    else if (v === 1 && cur && last) { const x = p.coords[c]!, y = p.coords[c + 1]!; c += 2; cur.anchors.push({ x, y, ix: x, iy: y, ox: x, oy: y }); }
    else if (v === 2 && cur && last) {
      const x = p.coords[c + 4]!, y = p.coords[c + 5]!;
      cur.anchors[cur.anchors.length - 1] = { ...last, ox: p.coords[c]!, oy: p.coords[c + 1]! };
      cur.anchors.push({ x, y, ix: p.coords[c + 2]!, iy: p.coords[c + 3]!, ox: x, oy: y });
      c += 6;
    } else if (v === 3 && cur) {
      // Closing: a final anchor on the start point is merged into the first (its incoming handle moves there)
      cur.closed = true;
      const first = cur.anchors[0]!, end = cur.anchors[cur.anchors.length - 1]!;
      if (cur.anchors.length > 1 && Math.abs(end.x - first.x) < 1e-9 && Math.abs(end.y - first.y) < 1e-9) { cur.anchors[0] = { ...first, ix: end.ix, iy: end.iy }; cur.anchors.pop(); }
    } else if (v === 0 || v === 1) c += 2; else if (v === 2) c += 6;
  }
  return { subpaths: subpaths.filter((s) => s.anchors.length > 0) };
}

/** Union of two optional boxes. */
export function unionBox(a: readonly [number, number, number, number] | undefined, b: readonly [number, number, number, number] | undefined): readonly [number, number, number, number] | undefined {
  // An absent box leaves the other unchanged
  if (!a) return b;
  if (!b) return a;
  return [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])];
}
