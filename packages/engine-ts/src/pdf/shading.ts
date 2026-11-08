// Shadings (ISO 32000-2 §8.7.4): function-based (1), axial (2) and radial (3) as colour lookups; free-form (4), lattice (5),
// Coons (6) and tensor-product (7) meshes tessellated into Gouraud triangles. Colours go through the shading's colour
// space (and function) at the vertices, then blend linearly in RGB. Counts are capped before allocation.
// Engine: hayro-interpret shading.rs (ShadingType::{FunctionBased, RadialAxial, TriangleMesh, CoonsPatchMesh,
// TensorProductPatchMesh}; MAX_MESH_TRIANGLES 2^20, MAX_MESH_PATCHES 2^16), gradient.rs.

import { DEVICE_GRAY, parseColorSpace, type ColorSpace, type Rgb } from "./colorspace.js";
import type { FunctionShading, MeshShading, Shading } from "./display.js";
import type { PdfDocument } from "./document.js";
import { parseFunction, type PdfFunction } from "./functions.js";
import { invertMatrix, type Matrix } from "./geometry.js";
import { PdfStream, dictOf, numberOf, type PdfDict, type PdfObj } from "./objects.js";

/** Triangles one mesh may produce (each is 15 floats). */
const MAX_TRIANGLES = 300_000;
/** Patches one mesh may hold before tessellation. */
const MAX_PATCHES = 1 << 16;
/** Colour lookup resolution for axial and radial shadings. */
const LUT = 256;

/** Reads numbers from a dictionary entry. */
function nums(doc: PdfDocument, d: PdfDict, key: string): number[] | undefined {
  // Every element must be a number
  const a = doc.array(d, key);
  if (!a) return undefined;
  const out = a.map((x) => numberOf(x));
  return out.every((x) => x !== undefined) ? (out as number[]) : undefined;
}

/** Parses a shading dictionary (or stream, for meshes). Undefined when it cannot be drawn. */
export function parseShading(doc: PdfDocument, obj: PdfObj, resources: PdfDict | undefined): Shading | undefined {
  const o = doc.resolve(obj);
  const d = dictOf(o);
  if (!d) return undefined;
  // The shading type selects the family; the colour space is read once and a Pattern space makes no sense inside a shading
  const type = doc.num(d, "ShadingType");
  const cs = parseColorSpace(doc, d.get("ColorSpace"), resources) ?? DEVICE_GRAY;
  // Shadings cannot paint with a pattern space
  if (cs.name === "Pattern") return undefined;
  const fnObj = d.get("Function");
  const fn = fnObj === undefined ? undefined : parseFunction(doc, fnObj);
  // Optional /Background and /BBox apply to pattern fills only (the sh operator ignores the background)
  const bg = nums(doc, d, "Background");
  const background: Rgb | undefined = bg && bg.length >= cs.n ? cs.toRgb(bg) : undefined;
  const bb = nums(doc, d, "BBox");
  const bbox: readonly [number, number, number, number] | undefined = bb && bb.length >= 4 ? [Math.min(bb[0]!, bb[2]!), Math.min(bb[1]!, bb[3]!), Math.max(bb[0]!, bb[2]!), Math.max(bb[1]!, bb[3]!)] : undefined;
  switch (type) {
    case 1: return functionShading(doc, d, cs, fn, bbox, background);
    case 2: case 3: return gradientShading(doc, d, type, cs, fn, bbox, background);
    case 4: case 5: case 6: case 7: return o instanceof PdfStream ? meshShading(doc, o, type, cs, fn, bbox, background) : undefined;
    default: return undefined;
  }
}

/** Colour of function output through the colour space. */
function colorOf(cs: ColorSpace, comps: readonly number[]): Rgb {
  return cs.toRgb(comps);
}

/** Type 1: a two-input function over a domain mapped into shading space by /Matrix. */
function functionShading(doc: PdfDocument, d: PdfDict, cs: ColorSpace, fn: PdfFunction | undefined, bbox: FunctionShading["bbox"], background: Rgb | undefined): FunctionShading | undefined {
  if (!fn || fn.nIn !== 2) return undefined;
  const domain = nums(doc, d, "Domain") ?? [0, 1, 0, 1];
  const m = nums(doc, d, "Matrix");
  // /Matrix maps the function's domain into shading space (identity by default)
  const matrix: Matrix = m && m.length === 6 ? [m[0]!, m[1]!, m[2]!, m[3]!, m[4]!, m[5]!] : [1, 0, 0, 1, 0, 0];
  const inv = invertMatrix(matrix);
  if (!inv || domain.length < 4) return undefined;
  return {
    kind: "function", bbox, background,
    colorAt(x, y) {
      // Shading space → domain space through the inverse matrix; outside the domain nothing is painted
      const u = inv[0] * x + inv[2] * y + inv[4], v = inv[1] * x + inv[3] * y + inv[5];
      if (u < domain[0]! || u > domain[1]! || v < domain[2]! || v > domain[3]!) return [0, 0, 0, 0];
      const c = colorOf(cs, fn.eval([u, v]));
      return [c[0], c[1], c[2], 1];
    },
  };
}

/** Types 2 and 3: a one-input function sampled into a colour table along the gradient parameter. */
function gradientShading(doc: PdfDocument, d: PdfDict, type: 2 | 3, cs: ColorSpace, fn: PdfFunction | undefined, bbox: FunctionShading["bbox"], background: Rgb | undefined): FunctionShading | undefined {
  const coords = nums(doc, d, "Coords");
  if (!fn || !coords || coords.length < (type === 2 ? 4 : 6)) return undefined;
  const domain = nums(doc, d, "Domain") ?? [0, 1];
  // The parameter t runs over the domain; the function is sampled into a colour table at 256 steps
  const t0 = domain[0] ?? 0, t1 = domain[1] ?? 1;
  const extArr = doc.array(d, "Extend");
  const ext0 = extArr?.[0] === true, ext1 = extArr?.[1] === true;
  // Colour table over the parameter range
  const table: Rgb[] = [];
  for (let i = 0; i < LUT; i++) table.push(colorOf(cs, fn.eval([t0 + ((t1 - t0) * i) / (LUT - 1)])));
  const at = (s: number): readonly [number, number, number, number] => {
    const c = table[Math.max(0, Math.min(LUT - 1, Math.round(s * (LUT - 1))))]!;
    return [c[0], c[1], c[2], 1];
  };
  const none: readonly [number, number, number, number] = [0, 0, 0, 0];
  if (type === 2) {
    const [x0, y0, x1, y1] = coords as [number, number, number, number];
    const dx = x1 - x0, dy = y1 - y0, len2 = dx * dx + dy * dy;
    return {
      kind: "function", bbox, background,
      colorAt(x, y) {
        // Projection of the point onto the axis, as a fraction of its length
        // Position along the axis as a fraction of its length; outside 0..1 only /Extend paints
        const s = len2 === 0 ? 0 : ((x - x0) * dx + (y - y0) * dy) / len2;
        if (s < 0) return ext0 ? at(0) : none;
        if (s > 1) return ext1 ? at(1) : none;
        return at(s);
      },
    };
  }
  const [x0, y0, r0, x1, y1, r1] = coords as [number, number, number, number, number, number];
  const dx = x1 - x0, dy = y1 - y0, dr = r1 - r0;
  const a = dx * dx + dy * dy - dr * dr;
  return {
    kind: "function", bbox, background,
    colorAt(x, y) {
      // Find the largest s whose circle (centre c0 + s·(c1−c0), radius r0 + s·dr) passes through the point and has radius ≥ 0
      const px = x - x0, py = y - y0;
      const b = px * dx + py * dy + r0 * dr;
      const c = px * px + py * py - r0 * r0;
      let best: number | undefined;
      // A circle is acceptable when its radius is not negative and (outside 0..1) the shading extends that way
      const accept = (s: number): void => {
        if (!Number.isFinite(s) || r0 + s * dr < 0) return;
        if ((s < 0 && !ext0) || (s > 1 && !ext1)) return;
        if (best === undefined || s > best) best = s;
      };
      if (Math.abs(a) < 1e-9) { if (Math.abs(b) > 1e-12) accept(c / (2 * b)); }
      else {
        // Solve a·s² − 2b·s + c = 0 for the circle parameter; take the larger root that is acceptable
        const disc = b * b - a * c;
        if (disc >= 0) { const sq = Math.sqrt(disc); accept((b + sq) / a); accept((b - sq) / a); }
      }
      return best === undefined ? none : at(Math.max(0, Math.min(1, best)));
    },
  };
}

/** MSB-first bit reader over decoded mesh data. */
class MeshBits {
  pos = 0;
  constructor(readonly d: Uint8Array) {}
  get done(): boolean { return this.pos >= this.d.length * 8; }
  /** Reads `n` bits (up to 32) as an unsigned number. */
  read(n: number): number {
    let v = 0;
    for (let i = 0; i < n; i++) {
      // Bits past the end of the data read as zero (a truncated mesh simply stops)
      const p = this.pos++;
      v = v * 2 + (p < this.d.length * 8 ? (this.d[p >> 3]! >> (7 - (p & 7))) & 1 : 0);
    }
    return v;
  }
  align(): void { this.pos = (this.pos + 7) & ~7; }
}

/** A mesh vertex: position and RGB. */
interface Vertex { readonly x: number; readonly y: number; readonly c: Rgb }

/** Types 4–7: reads the bit stream and tessellates into triangles. */
function meshShading(doc: PdfDocument, s: PdfStream, type: 4 | 5 | 6 | 7, cs: ColorSpace, fn: PdfFunction | undefined, bbox: MeshShading["bbox"], background: Rgb | undefined): MeshShading | undefined {
  const d = s.dict;
  const bpCoord = Math.trunc(doc.num(d, "BitsPerCoordinate") ?? 0), bpComp = Math.trunc(doc.num(d, "BitsPerComponent") ?? 0), bpFlag = Math.trunc(doc.num(d, "BitsPerFlag") ?? 0);
  const decode = nums(doc, d, "Decode");
  const nComp = fn ? 1 : cs.n;
  // Parameters are validated before any data is read
  if (bpCoord < 1 || bpCoord > 32 || bpComp < 1 || bpComp > 16 || !decode || decode.length < 4 + 2 * nComp) return undefined;
  if (type !== 5 && ![2, 4, 8].includes(bpFlag)) return undefined;
  const data = doc.bytes(s);
  const bits = new MeshBits(data);
  // Largest raw values for the coordinate and component bit widths
  const maxC = bpCoord === 32 ? 4294967295 : 2 ** bpCoord - 1, maxK = 2 ** bpComp - 1;
  const point = (): { x: number; y: number } => ({
    x: decode[0]! + (bits.read(bpCoord) / maxC) * (decode[1]! - decode[0]!),
    y: decode[2]! + (bits.read(bpCoord) / maxC) * (decode[3]! - decode[2]!),
  });
  const color = (): Rgb => {
    const comps: number[] = [];
    for (let i = 0; i < nComp; i++) comps.push(decode[4 + i * 2]! + (bits.read(bpComp) / maxK) * (decode[5 + i * 2]! - decode[4 + i * 2]!));
    return colorOf(cs, fn ? fn.eval(comps) : comps);
  };
  const tris: number[] = [];
  const tri = (a: Vertex, b: Vertex, c: Vertex): void => {
    if (tris.length / 15 >= MAX_TRIANGLES) return;
    tris.push(a.x, a.y, a.c[0], a.c[1], a.c[2], b.x, b.y, b.c[0], b.c[1], b.c[2], c.x, c.y, c.c[0], c.c[1], c.c[2]);
  };
  // Type 4: flag 0 starts a triangle (three vertices), flags 1 and 2 extend the previous one by one vertex
  if (type === 4) {
    // Free-form triangles: flag 0 starts a triangle (three vertices), 1 and 2 extend the previous one by one vertex
    let a: Vertex | undefined, b: Vertex | undefined, c: Vertex | undefined;
    const vertex = (): { flag: number; v: Vertex } => { const flag = bits.read(bpFlag); const p = point(); const col = color(); bits.align(); return { flag, v: { x: p.x, y: p.y, c: col } }; };
    for (let guard = 0; !bits.done && guard < MAX_TRIANGLES * 3; guard++) {
      const { flag, v } = vertex();
      if (flag === 0 || !a || !b || !c) { const v2 = vertex().v, v3 = vertex().v; a = v; b = v2; c = v3; }
      else if (flag === 1) { a = b; b = c; c = v; }
      else { b = c; c = v; }
      tri(a, b, c);
    }
  // Type 5: rows of VerticesPerRow vertices; each cell of two rows is two triangles
  } else if (type === 5) {
    // Lattice: rows of `VerticesPerRow` vertices; each cell of two adjacent rows becomes two triangles
    const per = Math.trunc(doc.num(d, "VerticesPerRow") ?? 0);
    if (per < 2 || per > 4096) return undefined;
    let prev: Vertex[] | undefined;
    for (let guard = 0; !bits.done && guard < MAX_TRIANGLES; guard++) {
      const row: Vertex[] = [];
      for (let i = 0; i < per && !bits.done; i++) { const p = point(); const c = color(); bits.align(); row.push({ x: p.x, y: p.y, c }); }
      if (row.length < per) break;
      if (prev) for (let i = 0; i + 1 < per; i++) { tri(prev[i]!, prev[i + 1]!, row[i]!); tri(prev[i + 1]!, row[i + 1]!, row[i]!); }
      prev = row;
    }
  } else {
    // Patches (Coons 12 points, tensor 16): edge flags 1–3 reuse an edge and two colours of the previous patch
    let prevPts: { x: number; y: number }[] | undefined;
    let prevCols: Rgb[] | undefined;
    for (let n = 0; !bits.done && n < MAX_PATCHES; n++) {
      const flag = bits.read(bpFlag);
      // Type 6 patches have 12 control points, type 7 have 16
      const total = type === 6 ? 12 : 16;
      let pts: { x: number; y: number }[];
      let cols: Rgb[];
      if (flag === 0 || !prevPts || !prevCols) {
        pts = []; for (let i = 0; i < total; i++) pts.push(point());
        cols = []; for (let i = 0; i < 4; i++) cols.push(color());
      } else {
        // Shared edge of the previous patch becomes points 1–4 and colours 1–2 of this one
        const p = prevPts, c = prevCols;
        // Edge flags 1 to 3 reuse one edge (four points) and two corner colours of the previous patch
        const edge = flag === 1 ? [p[3], p[4], p[5], p[6]] : flag === 2 ? [p[6], p[7], p[8], p[9]] : [p[9], p[10], p[11], p[0]];
        const ec = flag === 1 ? [c[1], c[2]] : flag === 2 ? [c[2], c[3]] : [c[3], c[0]];
        pts = edge.map((e) => e!);
        for (let i = 4; i < total; i++) pts.push(point());
        cols = [ec[0]!, ec[1]!, color(), color()];
      }
      bits.align();
      prevPts = pts; prevCols = cols;
      // Each patch is tessellated into a grid of triangles
      tessellate(pts, cols, type === 7, tri);
    }
  }
  return { kind: "mesh", triangles: Float32Array.from(tris), bbox, background };
}

/** Tessellates one Coons or tensor patch into a grid of triangles. */
function tessellate(pts: readonly { x: number; y: number }[], cols: readonly Rgb[], tensor: boolean, tri: (a: Vertex, b: Vertex, c: Vertex) => void): void {
  // Control net P[row][col] from the stream order p11 p12 p13 p14 p24 p34 p44 p43 p42 p41 p31 p21 [p22 p23 p33 p32]
  const g = (i: number): { x: number; y: number } => pts[i]!;
  // The 4×4 control net in row/column order
  const P: { x: number; y: number }[][] = [
    [g(0), g(1), g(2), g(3)],
    [g(11), g(0), g(0), g(4)],
    [g(10), g(0), g(0), g(5)],
    [g(9), g(8), g(7), g(6)],
  ];
  if (tensor) { P[1]![1] = g(12); P[1]![2] = g(13); P[2]![2] = g(14); P[2]![1] = g(15); }
  else {
    // Coons: the four interior control points follow from the boundary (ISO 32000-2 §8.7.4.5.8)
    const f = (c: (k: "x" | "y") => number): { x: number; y: number } => ({ x: c("x"), y: c("y") });
    const p11 = P[0]![0]!, p12 = P[0]![1]!, p13 = P[0]![2]!, p14 = P[0]![3]!, p24 = P[1]![3]!, p34 = P[2]![3]!, p44 = P[3]![3]!, p43 = P[3]![2]!, p42 = P[3]![1]!, p41 = P[3]![0]!, p31 = P[2]![0]!, p21 = P[1]![0]!;
    P[1]![1] = f((k) => (-4 * p11[k] + 6 * (p12[k] + p21[k]) - 2 * (p14[k] + p41[k]) + 3 * (p42[k] + p24[k]) - p44[k]) / 9);
    P[1]![2] = f((k) => (-4 * p14[k] + 6 * (p13[k] + p24[k]) - 2 * (p11[k] + p44[k]) + 3 * (p43[k] + p21[k]) - p41[k]) / 9);
    P[2]![1] = f((k) => (-4 * p41[k] + 6 * (p42[k] + p31[k]) - 2 * (p44[k] + p11[k]) + 3 * (p12[k] + p34[k]) - p14[k]) / 9);
    P[2]![2] = f((k) => (-4 * p44[k] + 6 * (p43[k] + p34[k]) - 2 * (p41[k] + p14[k]) + 3 * (p13[k] + p31[k]) - p11[k]) / 9);
  }
  // An 8×8 grid of quads per patch is enough at screen resolution
  const N = 8;
  const bern = (t: number): number[] => { const u = 1 - t; return [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t]; };
  const grid: Vertex[][] = [];
  // Evaluate the surface on an (N+1)² grid; colours blend bilinearly between the four corner colours
  for (let i = 0; i <= N; i++) {
    const row: Vertex[] = [];
    const bu = bern(i / N);
    for (let j = 0; j <= N; j++) {
      const bv = bern(j / N);
      let x = 0, y = 0;
      for (let a = 0; a < 4; a++) for (let b = 0; b < 4; b++) { const w = bu[a]! * bv[b]!; x += w * P[a]![b]!.x; y += w * P[a]![b]!.y; }
      const u = i / N, v = j / N;
      const mix = (k: 0 | 1 | 2): number => (1 - u) * (1 - v) * cols[0]![k] + (1 - u) * v * cols[1]![k] + u * v * cols[2]![k] + u * (1 - v) * cols[3]![k];
      row.push({ x, y, c: [mix(0), mix(1), mix(2)] });
    }
    grid.push(row);
  }
  // Two triangles per grid cell
  for (let i = 0; i < N; i++) for (let j = 0; j < N; j++) {
    tri(grid[i]![j]!, grid[i]![j + 1]!, grid[i + 1]![j]!);
    tri(grid[i]![j + 1]!, grid[i + 1]![j + 1]!, grid[i + 1]![j]!);
  }
}
