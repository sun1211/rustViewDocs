// Gradient meshes: each patch is a Coons patch whose edges are the cubic curves between neighbouring points (their handles), coloured by
// bilinear interpolation of the four corner colours; it is cut into small quads and drawn as Gouraud triangles. Opacity is averaged per mesh.
// Engine: $VECTORCRAFT doc::live::mesh (GradientMesh::{edge_u, edge_v, eval, color_at, quads}).

import type { VMesh } from "./model.js";

/** Quads per patch side (the reference uses up to 64 by zoom; 10 keeps the surface smooth at viewing sizes). */
const SUBDIVISION = 10;

/** A cubic Bézier point at t. */
function cubic(p0: number, p1: number, p2: number, p3: number, t: number): number {
  const u = 1 - t;
  return u * u * u * p0 + 3 * u * u * t * p1 + 3 * u * t * t * p2 + t * t * t * p3;
}

/**
 * Triangles of the mesh: 15 floats each (x, y, r, g, b for three vertices; colours 0..255), two per quad, plus the mean opacity.
 * Handles are ordered right, left, down, up; the first and last points of an edge supply the control points.
 */
export function meshTriangles(m: VMesh): { readonly triangles: Float32Array; readonly opacity: number } {
  const stride = m.cols + 1;
  // Prepare at
  const at = (r: number, c: number): VMesh["points"][number] => m.points[r * stride + c]!;
  // The edge between horizontal neighbours (a to its right neighbour b) and vertical neighbours, evaluated at t
  const edgeU = (r: number, c: number, t: number): readonly [number, number] => {
    const a = at(r, c), b = at(r, c + 1);
    return [cubic(a.x, a.x + a.h[0]![0], b.x + b.h[1]![0], b.x, t), cubic(a.y, a.y + a.h[0]![1], b.y + b.h[1]![1], b.y, t)];
  };
  const edgeV = (r: number, c: number, t: number): readonly [number, number] => {
    const a = at(r, c), b = at(r + 1, c);
    return [cubic(a.x, a.x + a.h[2]![0], b.x + b.h[3]![0], b.x, t), cubic(a.y, a.y + a.h[2]![1], b.y + b.h[3]![1], b.y, t)];
  };
  const n = SUBDIVISION;
  const out: number[] = [];
  let opacity = 0;
  for (let r = 0; r < m.rows; r++) {
    for (let c = 0; c < m.cols; c++) {
      // 1. The four corners of the patch and the grid of tessellation points (position by the Coons formula, colour bilinear)
      const q = [at(r, c), at(r, c + 1), at(r + 1, c), at(r + 1, c + 1)] as const;
      const vertex = (i: number, j: number): readonly number[] => {
        // Parameters along the patch, then the four edges' points at them
        const u = i / n, v = j / n;
        // Prepare t
        const t = edgeU(r, c, u), b = edgeU(r + 1, c, u), l = edgeV(r, c, v), rr = edgeV(r, c + 1, v);
        const x = (1 - v) * t[0] + v * b[0] + (1 - u) * l[0] + u * rr[0] - ((1 - u) * (1 - v) * q[0].x + u * (1 - v) * q[1].x + (1 - u) * v * q[2].x + u * v * q[3].x);
        const y = (1 - v) * t[1] + v * b[1] + (1 - u) * l[1] + u * rr[1] - ((1 - u) * (1 - v) * q[0].y + u * (1 - v) * q[1].y + (1 - u) * v * q[2].y + u * v * q[3].y);
        const w = [(1 - u) * (1 - v), u * (1 - v), (1 - u) * v, u * v];
        const ch = (k: 0 | 1 | 2): number => 255 * (q[0].color[k] * w[0]! + q[1].color[k] * w[1]! + q[2].color[k] * w[2]! + q[3].color[k] * w[3]!);
        return [x, y, ch(0), ch(1), ch(2)];
      };
      // 2. Two triangles per quad
      for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) {
        const a = vertex(i, j), b = vertex(i + 1, j), d = vertex(i + 1, j + 1), e = vertex(i, j + 1);
        out.push(...a, ...b, ...d, ...a, ...d, ...e);
      }
      opacity += (q[0].opacity + q[1].opacity + q[2].opacity + q[3].opacity) / 4;
    }
  }
  return { triangles: Float32Array.from(out), opacity: opacity / Math.max(1, m.rows * m.cols) };
}
