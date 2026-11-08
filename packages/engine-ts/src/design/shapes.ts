// Node outlines in the node's own space (the box (0, 0, width, height), y down): rounded rectangles, ellipse arcs and donuts, polygons and stars, lines,
// and vector networks (fill regions from their stored loops, strokes from chained segments). Cubic Béziers throughout.
// Engine: $FIGCRAFT geom (rounded_rect, ellipse, polygon_points, star_points), doc::geometry::shape_path, doc::vector (VectorNetwork::{fill_path, stroke_path, runs}).

import { PdfPath } from "../pdf/geometry.js";
import type { DNetwork } from "./model.js";

/** Appends the arc of an ellipse (centre, radii, start angle, signed sweep in radians) as cubics; the pen is assumed to be at the arc's start. */
function arcTo(p: PdfPath, cx: number, cy: number, rx: number, ry: number, a0: number, sweep: number): void {
  // Pieces of at most 90 degrees, each a cubic with the standard handle length
  const n = Math.max(1, Math.ceil(Math.abs(sweep) / (Math.PI / 2) - 1e-9));
  // Prepare d
  const d = sweep / n, k = (4 / 3) * Math.tan(d / 4);
  for (let i = 0; i < n; i++) {
    const a = a0 + d * i, b = a + d;
    const x0 = cx + rx * Math.cos(a), y0 = cy + ry * Math.sin(a), x3 = cx + rx * Math.cos(b), y3 = cy + ry * Math.sin(b);
    p.curveTo(x0 - k * rx * Math.sin(a), y0 + k * ry * Math.cos(a), x3 + k * rx * Math.sin(b), y3 - k * ry * Math.cos(b), x3, y3);
  }
}

/** A rectangle with per-corner radii (top-left, top-right, bottom-right, bottom-left), each limited to half the shorter side. */
export function roundedRect(w: number, h: number, radii: readonly [number, number, number, number]): PdfPath {
  const p = new PdfPath();
  // Return early for the degenerate or already-answered case
  if (!(w > 0 || h > 0)) return p;
  const max = Math.min(w, h) / 2;
  const [tl, tr, br, bl] = radii.map((r) => Math.min(max, Math.max(0, r))) as [number, number, number, number];
  if (tl + tr + br + bl <= 0) { p.moveTo(0, 0); p.lineTo(w, 0); p.lineTo(w, h); p.lineTo(0, h); p.close(); return p; }
  // Clockwise from the top edge: line, corner arc, line, corner arc, …
  p.moveTo(tl, 0);
  // Top edge and the top-right corner
  p.lineTo(w - tr, 0);
  if (tr > 0) arcTo(p, w - tr, tr, tr, tr, -Math.PI / 2, Math.PI / 2);
  // Right edge and the bottom-right corner
  p.lineTo(w, h - br);
  if (br > 0) arcTo(p, w - br, h - br, br, br, 0, Math.PI / 2);
  // Bottom edge and the bottom-left corner
  p.lineTo(bl, h);
  if (bl > 0) arcTo(p, bl, h - bl, bl, bl, Math.PI / 2, Math.PI / 2);
  p.lineTo(0, tl);
  if (tl > 0) arcTo(p, tl, tl, tl, tl, Math.PI, Math.PI / 2);
  p.close();
  return p;
}

/** An ellipse in the box; an arc (start, sweep in radians) closes to the centre, or to the inner ellipse when `inner` > 0 (a donut); a full turn with an inner ratio is a ring. */
export function ellipsePath(w: number, h: number, start: number, sweep: number, inner: number): PdfPath {
  const p = new PdfPath();
  // Prepare rx
  const rx = Math.max(0, w) / 2, ry = Math.max(0, h) / 2, cx = rx, cy = ry;
  const s = Math.max(-2 * Math.PI, Math.min(2 * Math.PI, Number.isFinite(sweep) ? sweep : 2 * Math.PI));
  const full = Math.abs(Math.abs(s) - 2 * Math.PI) < 1e-6;
  if (full) {
    // A whole turn: the outer ellipse, and the inner one the other way round for a ring
    p.moveTo(cx + rx, cy);
    arcTo(p, cx, cy, rx, ry, 0, 2 * Math.PI);
    p.close();
    if (inner > 0) { p.moveTo(cx + rx * inner, cy); arcTo(p, cx, cy, rx * inner, ry * inner, 0, -2 * Math.PI); p.close(); }
    return p;
  }
  // An arc: out along the outer edge, back along the inner edge (or to the centre)
  p.moveTo(cx + rx * Math.cos(start), cy + ry * Math.sin(start));
  arcTo(p, cx, cy, rx, ry, start, s);
  if (inner > 0) {
    const end = start + s;
    p.lineTo(cx + rx * inner * Math.cos(end), cy + ry * inner * Math.sin(end));
    arcTo(p, cx, cy, rx * inner, ry * inner, end, -s);
  } else p.lineTo(cx, cy);
  p.close();
  return p;
}

/** A regular polygon (`count` points, the first at the top) or, with an inner ratio below 1, a star with `count` points. */
export function starPath(w: number, h: number, count: number, ratio: number): PdfPath {
  const p = new PdfPath();
  // Prepare n
  const n = Math.min(120, Math.max(3, count)), rx = w / 2, ry = h / 2;
  const star = ratio < 1;
  for (let i = 0; i < (star ? n * 2 : n); i++) {
    // Polygon vertices every 2π/n; star vertices every π/n, odd ones pulled in
    const t = -Math.PI / 2 + (star ? Math.PI : 2 * Math.PI) * i / n, f = star && i % 2 === 1 ? ratio : 1;
    const x = rx + rx * f * Math.cos(t), y = ry + ry * f * Math.sin(t);
    if (i === 0) p.moveTo(x, y); else p.lineTo(x, y);
  }
  p.close();
  return p;
}

/** A horizontal line along the top edge of its box. */
export function linePath(w: number): PdfPath {
  const p = new PdfPath();
  p.moveTo(0, 0); p.lineTo(w, 0);
  return p;
}

/** Appends the segment between vertices (from `a` to `b`, forward or reversed) as a line or a cubic from its tangents. */
function segment(p: PdfPath, net: DNetwork, i: number, forward: boolean): void {
  const s = net.segments[i]!, va = net.vertices[s.a], vb = net.vertices[s.b];
  if (!va || !vb) return;
  const flat = s.ta[0] === 0 && s.ta[1] === 0 && s.tb[0] === 0 && s.tb[1] === 0;
  if (flat) { const t = forward ? vb : va; p.lineTo(t.x, t.y); return; }
  // The first handle leaves `a` by `ta`, the second leaves `b` by `tb`; a reversed walk swaps them
  if (forward) p.curveTo(va.x + s.ta[0], va.y + s.ta[1], vb.x + s.tb[0], vb.y + s.tb[1], vb.x, vb.y);
  else p.curveTo(vb.x + s.tb[0], vb.y + s.tb[1], va.x + s.ta[0], va.y + s.ta[1], va.x, va.y);
}

/** The fill of each stored region: its loops of segments as closed subpaths, with the region's winding rule. */
export function networkFills(net: DNetwork): readonly { readonly path: PdfPath; readonly evenOdd: boolean }[] {
  const out: { path: PdfPath; evenOdd: boolean }[] = [];
  // Walk net.regions in turn
  for (const region of net.regions) {
    const p = new PdfPath();
    for (const loop of region.loops) {
      const segs = loop.filter((i) => net.segments[i] !== undefined);
      const first = net.segments[segs[0] ?? -1];
      if (!first) continue;
      // The loop starts at the end of the first segment that the second one does not touch (so the walk follows the loop's order)
      const second = net.segments[segs[1] ?? -1];
      let cur = second && (first.a === second.a || first.a === second.b) ? first.b : first.a;
      const start = net.vertices[cur];
      if (!start) continue;
      p.moveTo(start.x, start.y);
      for (const i of segs) {
        const s = net.segments[i]!;
        if (s.a === cur) { segment(p, net, i, true); cur = s.b; } else { segment(p, net, i, false); cur = s.a; }
      }
      p.close();
    }
    if (p.verbs.length > 0) out.push({ path: p, evenOdd: region.evenOdd });
  }
  // The result of the steps above
  return out;
}

/** The strokes of a network: segments chained into runs through vertices of degree two (open runs first, then closed loops). */
export function networkStroke(net: DNetwork): PdfPath {
  const p = new PdfPath();
  // Prepare n
  const n = net.segments.length, used = new Array<boolean>(n).fill(false);
  // Which segments touch each vertex
  const at = new Map<number, number[]>();
  net.segments.forEach((s, i) => { for (const v of [s.a, s.b]) { const l = at.get(v) ?? []; l.push(i); at.set(v, l); } });
  /** Walks a run from vertex `from` along segment `first`, through degree-two vertices; returns true when it came back to its start. */
  const run = (from: number, first: number): boolean => {
    const v0 = net.vertices[from];
    // Return early for the degenerate or already-answered case
    if (!v0) return false;
    p.moveTo(v0.x, v0.y);
    let cur = from, i = first, closed = false;
    // Walk the items in turn
    for (let guard = 0; guard <= n; guard++) {
      used[i] = true;
      const s = net.segments[i]!, forward = s.a === cur;
      segment(p, net, i, forward);
      cur = forward ? s.b : s.a;
      const next = (at.get(cur) ?? []).filter((j) => !used[j]);
      if (next.length !== 1 || (at.get(cur) ?? []).length !== 2) { closed = cur === from && (at.get(cur) ?? []).length === 2; break; }
      i = next[0]!;
    }
    if (closed) p.close();
    return closed;
  };
  // Open runs start at vertices whose degree is not two; what remains are closed loops
  for (let i = 0; i < n; i++) {
    const s = net.segments[i]!;
    if (used[i]) continue;
    for (const v of [s.a, s.b]) if ((at.get(v) ?? []).length !== 2 && !used[i]) run(v, i);
  }
  for (let i = 0; i < n; i++) if (!used[i]) run(net.segments[i]!.a, i);
  return p;
}
