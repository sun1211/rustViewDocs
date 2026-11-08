// Live objects evaluated when drawn: blends (steps interpolated between key objects), repeats (placed copies of source art) and
// envelope warps (paths bent by a warp style). Each expander returns ordinary nodes or matrices for the lowering step to draw.
// Engine: $VECTORCRAFT doc::blend (blend_expand, PathPair, Lerp::at_eased, lerp_appearance, blend_step_count, color_steps, spatial_steps),
// doc::pattern (repeat_transforms, reflect_about), doc::live::{envelope, warp} (surface_of, warp_point, map_nonlinear).

import { IDENTITY, applyMatrix, invertMatrix, multiply, type Matrix } from "../pdf/geometry.js";
import { mapPath, pathBounds, unionBox } from "./paths.js";
import { mixColors } from "./color.js";
import type { Rgb01, VAnchor, VBlendSpec, VItem, VNode, VPaint, VPath, VRepeat, VSpacing, VSubPath } from "./model.js";

/** Most blend steps drawn in one blend object (the reference allows 100 000; every step is an object with its own paint). */
export const MAX_BLEND_STEPS = 2_000;
/** Most repeat instances drawn from one repeat object. */
export const MAX_REPEAT_INSTANCES = 5_000;

type Box = readonly [number, number, number, number];

// ---- path interpolation ---------------------------------------------------------------------------------------

/** Splits the segment between anchors `a` and `b` at its middle: the new anchor and the two anchors with their inner handles cut. */
function splitMiddle(a: VAnchor, b: VAnchor): readonly [VAnchor, VAnchor, VAnchor] {
  // De Casteljau at t = 1/2 on the cubic (a, a.out, b.in, b)
  const mid = (p: number, q: number): number => (p + q) / 2;
  const m01x = mid(a.x, a.ox), m01y = mid(a.y, a.oy), m12x = mid(a.ox, b.ix), m12y = mid(a.oy, b.iy), m23x = mid(b.ix, b.x), m23y = mid(b.iy, b.y);
  const m012x = mid(m01x, m12x), m012y = mid(m01y, m12y), m123x = mid(m12x, m23x), m123y = mid(m12y, m23y);
  const mx = mid(m012x, m123x), my = mid(m012y, m123y);
  return [{ ...a, ox: m01x, oy: m01y }, { x: mx, y: my, ix: m012x, iy: m012y, ox: m123x, oy: m123y }, { ...b, ix: m23x, iy: m23y }];
}

/** The subpath with anchors inserted (halving the longest chord) until it has `n` anchors. */
function grow(sp: VSubPath, n: number): VSubPath {
  const anchors = sp.anchors.map((a) => ({ ...a }));
  // Insert the new anchor between the two it was split from (at the end for the closing segment)
  let guard = 0;
  while (anchors.length < n && guard++ < 20_000) {
    // A lone anchor is repeated; otherwise the longest segment (by chord) is split
    const segs = sp.closed ? anchors.length : anchors.length - 1;
    if (segs <= 0) { const last = anchors[anchors.length - 1]!; anchors.push({ ...last }); continue; }
    let best = 0, bestLen = -1;
    for (let i = 0; i < segs; i++) {
      const a = anchors[i]!, b = anchors[(i + 1) % anchors.length]!;
      const len = Math.hypot(b.x - a.x, b.y - a.y);
      if (len > bestLen) { bestLen = len; best = i; }
    }
    const j = (best + 1) % anchors.length;
    const [a2, m, b2] = splitMiddle(anchors[best]!, anchors[j]!);
    anchors[best] = a2; anchors[j] = b2;
    // The new anchor goes between them (at the end for the closing segment)
    anchors.splice(best + 1, 0, m);
  }
  return { anchors, closed: sp.closed };
}

/** Signed area of the anchor polygon (its sign tells the winding). */
function area(sp: VSubPath): number {
  let a = 0;
  for (let i = 0; i < sp.anchors.length; i++) { const p = sp.anchors[i]!, q = sp.anchors[(i + 1) % sp.anchors.length]!; a += p.x * q.y - q.x * p.y; }
  return a / 2;
}

/** The subpath walked the other way (anchors reversed, handles swapped), rotated so the first anchor stays first. */
function reverseClosed(sp: VSubPath): VSubPath {
  const r = sp.anchors.map((a) => ({ x: a.x, y: a.y, ix: a.ox, iy: a.oy, ox: a.ix, oy: a.iy })).reverse();
  // `rotate_right(1)` in the reference keeps the starting corner at the front
  const last = r.pop();
  return { anchors: last ? [last, ...r] : r, closed: sp.closed };
}

/** Anchors scaled into the unit box around their centre (for matching starts). */
function normalised(sp: VSubPath): readonly (readonly [number, number])[] {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  // Centre and scale by the larger side so paths of different sizes compare by shape
  for (const a of sp.anchors) { x0 = Math.min(x0, a.x); y0 = Math.min(y0, a.y); x1 = Math.max(x1, a.x); y1 = Math.max(y1, a.y); }
  const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2, s = Math.max(x1 - x0, y1 - y0, 1e-9);
  return sp.anchors.map((a) => [(a.x - cx) / s, (a.y - cy) / s] as const);
}

/** The rotation of `b`'s anchors that best matches `a`'s (least summed squared distance of normalised anchors). */
function bestRotation(a: VSubPath, b: VSubPath): number {
  const qa = normalised(a), qb = normalised(b), m = Math.min(qa.length, qb.length);
  // Squared distance of matching anchors for a given rotation of the second path
  if (m < 2) return 0;
  const cost = (s: number): number => { let c = 0; for (let j = 0; j < m; j++) { const p = qa[j]!, q = qb[(j + s) % m]!; c += (p[0] - q[0]) ** 2 + (p[1] - q[1]) ** 2; } return c; };
  // Very long paths test every few rotations first (the reference strides by m / 512)
  const stride = Math.ceil(m / 512);
  let best = 0, bestCost = Infinity;
  for (let s = 0; s < m; s += stride) { const c = cost(s); if (c < bestCost) { bestCost = c; best = s; } }
  return best;
}

/** Two paths matched anchor to anchor, ready to interpolate. */
export interface PathPair { readonly a: readonly VSubPath[]; readonly b: readonly VSubPath[] }

/** Matches the subpaths of two paths: equal anchor counts, same winding, best-aligned start; missing subpaths collapse to a point. */
export function pathPair(a: VPath, b: VPath): PathPair {
  const n = Math.max(a.subpaths.length, b.subpaths.length);
  // Grow both to the same count of anchors, then rotate the second to the best start
  const centre = (p: VPath): readonly [number, number] => { const bb = pathBounds(p); return bb ? [(bb[0] + bb[2]) / 2, (bb[1] + bb[3]) / 2] : [0, 0]; };
  const ca = centre(a), cb = centre(b);
  const point = (like: VSubPath, c: readonly [number, number]): VSubPath => ({ anchors: Array.from({ length: Math.max(1, like.anchors.length) }, () => ({ x: c[0], y: c[1], ix: c[0], iy: c[1], ox: c[0], oy: c[1] })), closed: like.closed });
  const va: VSubPath[] = [], vb: VSubPath[] = [];
  for (let i = 0; i < n; i++) {
    // 1. Pair the subpaths by index; a missing partner is a point at the other path's centre
    const x = a.subpaths[i], y = b.subpaths[i];
    let sa = x ?? point(y!, ca), sb = y ?? point(x!, cb);
    // 2. Closed pairs walk the same way round and start at the best-matching anchor
    const closed = sa.closed && sb.closed && sa.anchors.length > 2 && sb.anchors.length > 2;
    if (closed && area(sa) * area(sb) < 0) sb = reverseClosed(sb);
    const m = Math.max(sa.anchors.length, sb.anchors.length);
    sa = grow(sa, m); sb = grow(sb, m);
    if (closed) { const r = bestRotation(sa, sb); sb = { anchors: [...sb.anchors.slice(r), ...sb.anchors.slice(0, r)], closed: sb.closed }; }
    va.push(sa); vb.push(sb);
  }
  return { a: va, b: vb };
}

/** The interpolated path at `t` (0 is `a`, 1 is `b`). */
export function lerpPair(p: PathPair, t: number): VPath {
  const l = (x: number, y: number): number => x + (y - x) * t;
  // Every anchor and both of its handles interpolate linearly; the closed flag follows the nearer key
  return {
    subpaths: p.a.map((sa, i) => {
      // Pair each anchor with its partner in the matched subpath
      const sb = p.b[i]!;
      return { closed: t < 0.5 ? sa.closed : sb.closed, anchors: sa.anchors.map((x, k) => { const y = sb.anchors[k]!; return { x: l(x.x, y.x), y: l(x.y, y.y), ix: l(x.ix, y.ix), iy: l(x.iy, y.iy), ox: l(x.ox, y.ox), oy: l(x.oy, y.oy) }; }) };
    }),
  };
}

// ---- appearance interpolation ---------------------------------------------------------------------------------

/** Interpolates two paints: solid with solid, gradient with gradient of the same stop count; otherwise the nearer one. */
function lerpPaint(a: VPaint, b: VPaint, t: number, tc: number): VPaint {
  const nearer = tc < 0.5 ? a : b;
  // Anything else is not comparable: the nearer key's paint is used
  if (a.t === "solid" && b.t === "solid") return { t: "solid", rgb: mixColors(a.rgb, b.rgb, tc, false) };
  if (a.t === "gradient" && b.t === "gradient" && a.gradient.kind === b.gradient.kind && a.gradient.stops.length === b.gradient.stops.length) {
    // Stops interpolate pairwise; the placement (when set on both) and the angle interpolate too
    const stops = a.gradient.stops.map((s, i) => { const o = b.gradient.stops[i]!; return { offset: s.offset + (o.offset - s.offset) * tc, color: mixColors(s.color, o.color, tc, false), opacity: s.opacity + (o.opacity - s.opacity) * tc, midpoint: s.midpoint + (o.midpoint - s.midpoint) * tc }; });
    const geom = a.geom && b.geom ? { sx: a.geom.sx + (b.geom.sx - a.geom.sx) * t, sy: a.geom.sy + (b.geom.sy - a.geom.sy) * t, ex: a.geom.ex + (b.geom.ex - a.geom.ex) * t, ey: a.geom.ey + (b.geom.ey - a.geom.ey) * t, aspect: a.geom.aspect + (b.geom.aspect - a.geom.aspect) * t, focal: undefined } : undefined;
    return { t: "gradient", gradient: { ...a.gradient, stops }, geom, angle: a.angle + (b.angle - a.angle) * tc };
  }
  return nearer;
}

/** Interpolates appearance stacks item by item (same kind at the same index); unmatched items come from the nearer key. */
function lerpItems(a: readonly VItem[], b: readonly VItem[], t: number, tc: number): readonly VItem[] {
  const out: VItem[] = [];
  // Items of different kinds or missing on one side come from the nearer key
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const x = a[i], y = b[i];
    if (!x || !y || x.kind !== y.kind) { const pick = tc < 0.5 ? x : y; if (pick) out.push(pick); continue; }
    const l = (p: number, q: number): number => p + (q - p) * tc;
    const stroke = x.stroke && y.stroke ? { ...(tc < 0.5 ? x.stroke : y.stroke), width: l(x.stroke.width, y.stroke.width) } : (tc < 0.5 ? x.stroke : y.stroke);
    out.push({ ...(tc < 0.5 ? x : y), paint: lerpPaint(x.paint, y.paint, t, tc), opacity: l(x.opacity, y.opacity), stroke });
  }
  // Same kind: paint, opacity and stroke width interpolate
  return out;
}

// ---- nodes: path of a key, bounds, step counts ----------------------------------------------------------------

/** The path (and fill rule) of a path or compound key; compound members are merged. */
function nodePath(n: VNode): { readonly path: VPath; readonly evenOdd: boolean } | undefined {
  if (n.kind.t === "path") return { path: n.kind.path, evenOdd: n.kind.evenOdd };
  // A compound's members are merged into one path with its rule
  if (n.kind.t === "compound") {
    // Every member path's subpaths in one path
    const subpaths: VSubPath[] = [];
    for (const c of n.kind.children) if (c.kind.t === "path") subpaths.push(...c.kind.path.subpaths);
    return { path: { subpaths }, evenOdd: n.kind.evenOdd };
  }
  return undefined;
}

/** Bounds of a node's geometry (paths, compounds, groups); undefined for anything else. */
export function nodeBox(n: VNode): Box | undefined {
  // A path measures its geometry
  switch (n.kind.t) {
    case "path": return pathBounds(n.kind.path);
    // Containers union what their children measure
    case "compound": case "group": case "layer": return n.kind.children.reduce<Box | undefined>((acc, c) => unionBox(acc, nodeBox(c)), undefined);
    default: return undefined;
  }
}

/** Largest difference between two paints' display colours (0..1), or undefined when they cannot be compared. */
function paintDifference(a: VPaint, b: VPaint): number | undefined {
  if (a.t === "none" && b.t === "none") return 0;
  // Gradients with the same number of stops compare stop by stop
  const d = (p: Rgb01, q: Rgb01): number => Math.max(Math.abs(p[0] - q[0]), Math.abs(p[1] - q[1]), Math.abs(p[2] - q[2]));
  if (a.t === "solid" && b.t === "solid") return d(a.rgb, b.rgb);
  if (a.t === "gradient" && b.t === "gradient" && a.gradient.stops.length === b.gradient.stops.length) {
    // The largest difference over the stops
    return a.gradient.stops.reduce((m, s, i) => Math.max(m, d(s.color, b.gradient.stops[i]!.color)), 0);
  }
  return undefined;
}

/** The colour distance between two key objects over their top fill and stroke (undefined when not comparable). */
function colorDistance(a: VNode, b: VNode): number | undefined {
  const top = (n: VNode, kind: "fill" | "stroke"): VPaint => [...n.items].reverse().find((i) => i.kind === kind && i.visible)?.paint ?? { t: "none" };
  const f = paintDifference(top(a, "fill"), top(b, "fill")), s = paintDifference(top(a, "stroke"), top(b, "stroke"));
  return f === undefined || s === undefined ? undefined : Math.max(f, s);
}

/** Steps between two keys by spacing (the reference's `blend_step_count`). `len` is the distance between the key centres or along the spine. */
function stepCount(a: VNode, b: VNode, spacing: VSpacing, len: number): number {
  if (spacing.t === "steps") return Math.min(1000, Math.max(1, spacing.n));
  if (spacing.t === "distance") return Math.min(1000, Math.max(0, Math.round(len / Math.max(0.01, spacing.d)) - 1));
  // Smooth colour: from the colour difference (one step per level, but never denser than the objects' spacing), else from the distance
  const ba = nodeBox(a), bb = nodeBox(b), d = colorDistance(a, b);
  const levels = (x: number): number => Math.min(254, Math.max(1, Math.ceil(255 * x - 0.5 - 1e-4)));
  if (d !== undefined && d * 255 > 1e-3) {
    if (!ba || !bb) return levels(d);
    const reach = Math.max(Math.abs((ba[0] + ba[2]) / 2 - (bb[0] + bb[2]) / 2), Math.abs((ba[1] + ba[3]) / 2 - (bb[1] + bb[3]) / 2), ba[2] - ba[0], ba[3] - ba[1], bb[2] - bb[0], bb[3] - bb[1]);
    return Math.min(levels(d), Math.min(254, Math.max(1, Math.floor(8 * reach + 0.5))));
  }
  if (!ba || !bb) return 1;
  // Same colours: from how far the boxes are apart relative to their size
  const w0 = (ba[2] - ba[0] + bb[2] - bb[0]) / 2, h0 = (ba[3] - ba[1] + bb[3] - bb[1]) / 2;
  const w = w0 > 1e-9 ? w0 : h0 > 1e-9 ? h0 : 1, h = h0 > 1e-9 ? h0 : w0 > 1e-9 ? w0 : 1;
  const q = Math.max(Math.max(Math.abs(ba[0] - bb[0]), Math.abs(ba[2] - bb[2])) / w, Math.max(Math.abs(ba[1] - bb[1]), Math.abs(ba[3] - bb[3])) / h);
  return Number.isFinite(q) ? Math.min(1000, Math.max(1, Math.floor(q + 0.5) - 1)) : 1;
}

/** The easing of positions (Blend Options ramp): a monotone curve blended with even spacing by the ramp. */
function ease(spec: VBlendSpec, u: number): number {
  const x = Math.min(1, Math.max(0, u)), r = spec.ease.ramp;
  // Blend the eased curve with even spacing by the ramp (0 is even, 1 is fully eased)
  let e: number;
  // The four distributions of the Blend panel's Type menu
  switch (spec.ease.kind) {
    case "in": e = x * x; break;
    case "out": e = x * (2 - x); break;
    case "inOut": e = x * x * (3 - 2 * x); break;
    default: e = x < 0.5 ? 2 * x * (1 - x) : 0.5 + 2 * (x - 0.5) * (x - 0.5);
  }
  return x + r * (e - x);
}

// ---- spines ---------------------------------------------------------------------------------------------------

/** A polyline with cumulative lengths, to place steps by arc length. */
interface Rail { readonly pts: readonly (readonly [number, number])[]; readonly cum: readonly number[] }

/** Flattens the first subpath of a path into a polyline rail. */
function railOf(path: VPath): Rail | undefined {
  const sp = path.subpaths[0];
  // Sample every cubic at 16 points and accumulate the lengths
  if (!sp || sp.anchors.length < 2) return undefined;
  const pts: [number, number][] = [[sp.anchors[0]!.x, sp.anchors[0]!.y]];
  const segs = sp.closed ? sp.anchors.length : sp.anchors.length - 1;
  for (let i = 0; i < segs; i++) {
    // Sample each cubic at 16 points
    const a = sp.anchors[i]!, b = sp.anchors[(i + 1) % sp.anchors.length]!;
    for (let k = 1; k <= 16; k++) {
      const t = k / 16, u = 1 - t;
      pts.push([u * u * u * a.x + 3 * u * u * t * a.ox + 3 * u * t * t * b.ix + t * t * t * b.x, u * u * u * a.y + 3 * u * u * t * a.oy + 3 * u * t * t * b.iy + t * t * t * b.y]);
    }
  }
  const cum = [0];
  for (let i = 1; i < pts.length; i++) cum.push(cum[i - 1]! + Math.hypot(pts[i]![0] - pts[i - 1]![0], pts[i]![1] - pts[i - 1]![1]));
  return { pts, cum };
}

/** The point and tangent angle at arc length `s` along a rail (clamped to its ends). */
function railAt(r: Rail, s: number): { readonly x: number; readonly y: number; readonly angle: number } {
  const total = r.cum[r.cum.length - 1]!;
  // Find the polyline piece that holds the arc length, then interpolate inside it
  const target = Math.min(total, Math.max(0, s));
  let i = 1;
  while (i < r.cum.length - 1 && r.cum[i]! < target) i++;
  const a = r.pts[i - 1]!, b = r.pts[i]!, span = Math.max(1e-9, r.cum[i]! - r.cum[i - 1]!), u = (target - r.cum[i - 1]!) / span;
  return { x: a[0] + (b[0] - a[0]) * u, y: a[1] + (b[1] - a[1]) * u, angle: Math.atan2(b[1] - a[1], b[0] - a[0]) };
}

// ---- blend ----------------------------------------------------------------------------------------------------

/** Notes the caller records (features approximated while expanding). */
export type Note = (what: string) => void;

/** A step node: the interpolated path with the interpolated appearance. */
function stepNode(a: VNode, b: VNode, pair: PathPair, evenOdd: boolean, t: number, tc: number): VNode {
  const path = lerpPair(pair, t);
  // The step takes the nearer key's blend mode and isolation; colours follow their own position
  const base = t < 0.5 ? a : b;
  return {
    id: 0, name: undefined, visible: true, opacity: a.opacity + (b.opacity - a.opacity) * tc, blend: base.blend, isolate: base.isolate, items: lerpItems(a.items, b.items, t, tc),
    effects: [], mask: undefined, kind: { t: "path", path, evenOdd, clipping: false, guide: false },
  };
}

/** Moves and turns a path so its box centre sits at (x, y); `turn` radians about the centre first. */
function placePath(p: VPath, x: number, y: number, turn: number): VPath {
  const bb = pathBounds(p);
  // Turn about the box centre, then put the centre on the rail point
  if (!bb) return p;
  const cx = (bb[0] + bb[2]) / 2, cy = (bb[1] + bb[3]) / 2, c = Math.cos(turn), s = Math.sin(turn);
  return mapPath(p, (px, py) => [x + (px - cx) * c - (py - cy) * s, y + (px - cx) * s + (py - cy) * c]);
}

/**
 * Expands a blend: the key objects, and between each neighbouring pair the interpolated steps. Keys that are not paths or compounds
 * are kept as keys only (noted). The total number of steps is capped.
 */
export function expandBlend(keys: readonly VNode[], spec: VBlendSpec, note: Note): readonly VNode[] {
  if (keys.length < 2) return keys;
  // 1. A spine (explicit, or the straight lines through the key centres when steps follow the path) places steps by arc length
  const centres = keys.map((k) => { const b = nodeBox(k); return b ? ([(b[0] + b[2]) / 2, (b[1] + b[3]) / 2] as const) : ([0, 0] as const); });
  const through: VPath = { subpaths: [{ closed: false, anchors: centres.map(([x, y]) => ({ x, y, ix: x, iy: y, ox: x, oy: y })) }] };
  const rail = spec.spine || spec.alignToPath ? railOf(spec.spine ?? through) : undefined;
  if (spec.spine && !rail) note("blend-spine");
  // Key positions along the rail: by their own centres' arc length when the rail runs through them, else spread evenly
  const keyAt = (i: number): number => {
    if (!rail) return 0;
    // Prepare total
    const total = rail.cum[rail.cum.length - 1]!;
    if (!spec.spine) return centres.slice(1, i + 1).reduce((s, c, k) => s + Math.hypot(c[0] - centres[k]![0], c[1] - centres[k]![1]), 0);
    return (total * i) / (keys.length - 1);
  };
  // 2. Steps per gap (wanted counts, then scaled down together to fit the cap)
  const want = keys.slice(1).map((b, i) => stepCount(keys[i]!, b, spec.spacing, rail ? keyAt(i + 1) - keyAt(i) : Math.hypot(centres[i + 1]![0] - centres[i]![0], centres[i + 1]![1] - centres[i]![1])));
  const sum = want.reduce((s, n) => s + n, 0);
  const room = Math.max(0, MAX_BLEND_STEPS - keys.length);
  const counts = sum <= room ? want : want.map((n) => Math.floor((n * room) / sum));
  if (sum > room) note("blend-steps-capped");
  // 3. Keys and steps in order
  const out: VNode[] = [];
  for (let i = 0; i < keys.length; i++) {
    out.push(keys[i]!);
    const a = keys[i]!, b = keys[i + 1];
    if (!b) break;
    const pa = nodePath(a), pb = nodePath(b);
    if (!pa || !pb) { note(`blend-key:${a.kind.t}`); continue; }
    const pair = pathPair(pa.path, pb.path);
    const n = counts[i] ?? 0;
    const turn0 = rail ? railAt(rail, keyAt(i)).angle : 0;
    for (let j = 1; j <= n; j++) {
      // Even position of the step; positions ease along a rail, colours ease by the colour shift
      const u = j / (n + 1), t = rail ? ease(spec, u) : u;
      const shift = spec.colorShift / 100, tc = shift === 0 ? u : shift > 0 ? Math.pow(u, 1 / (1 + shift * 2)) : Math.pow(u, 1 - shift * 2);
      let node = stepNode(a, b, pair, pa.evenOdd, t, tc);
      if (rail && node.kind.t === "path") {
        // Centre on the rail; "align to path" turns the step with the rail's direction
        const at = railAt(rail, keyAt(i) + (keyAt(i + 1) - keyAt(i)) * t);
        node = { ...node, kind: { ...node.kind, path: placePath(node.kind.path, at.x, at.y, spec.alignToPath ? at.angle - turn0 : 0) } };
      }
      out.push(node);
    }
  }
  return out;
}

// ---- repeat ---------------------------------------------------------------------------------------------------

const translate = (x: number, y: number): Matrix => [1, 0, 0, 1, x, y];
const rotate = (a: number): Matrix => [Math.cos(a), Math.sin(a), -Math.sin(a), Math.cos(a), 0, 0];

/** The reflection about the line through (cx, cy) at `deg` degrees. */
function reflectAbout(cx: number, cy: number, deg: number): Matrix {
  const t = (2 * deg * Math.PI) / 180, c2 = Math.cos(t), s2 = Math.sin(t);
  // Move the centre to the origin, reflect, move back
  return multiply(multiply(translate(-cx, -cy), [c2, s2, s2, -c2, 0, 0]), translate(cx, cy));
}

/** The placement of every copy of a repeat's source (document space to document space), the reference's `repeat_transforms`. */
export function repeatTransforms(r: VRepeat, source: Box | undefined): readonly Matrix[] {
  const b: Box = source ?? [0, 0, 1, 1];
  // Mirror: the source and its reflection
  const c0x = (b[0] + b[2]) / 2, c0y = (b[1] + b[3]) / 2;
  if (r.t === "mirror") return [IDENTITY, reflectAbout(r.cx, r.cy, r.angle)];
  if (r.t === "grid") {
    // Copies on a grid of the source box plus spacing; alternate rows and columns can be flipped
    const w = Math.max(1e-3, b[2] - b[0] + r.h), h = Math.max(1e-3, b[3] - b[1] + r.v);
    const out: Matrix[] = [];
    for (let j = 0; j < r.rows; j++) for (let i = 0; i < r.cols; i++) {
      let flip: Matrix = IDENTITY;
      if (r.flipCols && i % 2 === 1) flip = multiply(flip, reflectAbout(c0x, c0y, 90));
      if (r.flipRows && j % 2 === 1) flip = multiply(flip, reflectAbout(c0x, c0y, 0));
      out.push(multiply(flip, translate(i * w, j * h)));
    }
    return out;
  }
  // Radial: the source's centre is kept `radius` from the centre (along the direction it already has), then rotated step by step
  let dx = c0x - r.cx, dy = c0y - r.cy;
  const len = Math.hypot(dx, dy);
  if (len < 1e-9) { dx = 0; dy = -1; } else { dx /= len; dy /= len; }
  // Radial: place at the radius, then rotate step by step
  const pre = translate(r.cx + dx * Math.max(0, r.radius) - c0x, r.cy + dy * Math.max(0, r.radius) - c0y);
  const sweep = r.end - r.start, full = Math.abs(Math.abs(sweep) - 360) < 1e-9;
  const step = full || r.instances === 1 ? sweep / r.instances : sweep / (r.instances - 1);
  const out: Matrix[] = [];
  for (let k = 0; k < r.instances; k++) {
    const a = ((r.start + step * k) * Math.PI) / 180;
    out.push(multiply(multiply(multiply(pre, translate(-r.cx, -r.cy)), rotate(a)), translate(r.cx, r.cy)));
  }
  return r.reverseOverlap ? out.reverse() : out;
}

// ---- envelope -------------------------------------------------------------------------------------------------

/** The warp styles of an envelope and their displacement of a point in the box [-1, 1]² (the reference's `warp_point`). */
function warpPoint(style: string, b: number, dh: number, dv: number, aspect: number, x: number, y: number): readonly [number, number] {
  const t = (y + 1) / 2, par = 1 - x * x, PI = Math.PI;
  // Each style displaces the point in the unit box
  let x2 = x, y2 = y;
  switch (style) {
    case "arc": {
      // The centre line bends into a circular arc of equal length (sweep = |b|·180°), in the box's real proportions
      if (Math.abs(b) >= 1e-6) {
        const k = Number.isFinite(aspect) && aspect > 0 ? aspect : 1, r0 = 2 / (Math.abs(b) * PI), yy = (b > 0 ? y : -y) * k, a = x / r0, r = Math.max(0, r0 - yy);
        const nx = r * Math.sin(a), ny = (r0 - r * Math.cos(a)) / k;
        x2 = nx; y2 = b > 0 ? ny : -ny;
      }
      break;
    }
    case "arcLower": y2 = y + b * par * t; break;
    case "arcUpper": y2 = y - b * par * (1 - t); break;
    case "arch": y2 = y - b * par; break;
    case "bulge": y2 = y + b * par * y; break;
    case "shellLower": x2 = x * (1 - 0.5 * b * (1 - t)); y2 = y + b * par * t; break;
    case "shellUpper": x2 = x * (1 - 0.5 * b * t); y2 = y - b * par * (1 - t); break;
    case "flag": y2 = y + 0.5 * b * Math.sin(PI * x); break;
    case "wave": x2 = x + 0.1 * b * Math.sin(PI * y); y2 = y + 0.3 * b * Math.sin(2 * PI * x) * (0.5 + 0.5 * t); break;
    case "fish": y2 = y * (1 + 0.5 * b * Math.sin(0.75 * PI * (x + 1))); break;
    case "rise": y2 = y - b * Math.pow((x + 1) / 2, 2) * 2 + b; break;
    case "fisheye": { const r2 = x * x + y * y, s = r2 < 1 ? 1 + 0.5 * b * (1 - r2) : 1; x2 = x * s; y2 = y * s; break; }
    case "inflate": x2 = x * (1 + 0.5 * b * (1 - y * y)); y2 = y * (1 + 0.5 * b * par); break;
    case "squeeze": x2 = x * (1 - 0.5 * b * (1 - y * y)); y2 = y * (1 + 0.3 * b * par); break;
    case "twist": { const r = Math.hypot(x, y), a = -b * PI * 0.5 * Math.max(0, 1 - r / Math.SQRT2); x2 = x * Math.cos(a) - y * Math.sin(a); y2 = x * Math.sin(a) + y * Math.cos(a); break; }
    default: break;
  }
  // Perspective-like distortion: horizontal narrows one side, vertical one end
  if (dh !== 0) y2 *= Math.max(0, 1 + dh * x2 * 0.5);
  // Then the optional perspective-like distortion
  if (dv !== 0) x2 *= Math.max(0, 1 + dv * y2 * 0.5);
  return [x2, y2];
}

/** The function an envelope of kind `warp` applies to document points, or undefined for the other kinds (mesh, top object). */
function warpMap(kind: Readonly<Record<string, unknown>>, src: Box, frame: Matrix): ((x: number, y: number) => readonly [number, number]) | undefined {
  if (kind["type"] !== "warp") return undefined;
  // Vertical warps run the same maths with the axes swapped
  const num = (v: unknown, d: number): number => (typeof v === "number" && Number.isFinite(v) ? v : d);
  const style = typeof kind["style"] === "string" ? kind["style"] : "arc";
  const b = Math.min(100, Math.max(-100, num(kind["bend"], 0))) / 100, dh = Math.min(100, Math.max(-100, num(kind["h"], 0))) / 100, dv = Math.min(100, Math.max(-100, num(kind["v"], 0))) / 100;
  const horizontal = kind["horizontal"] !== false;
  const inv = invertMatrix(frame) ?? IDENTITY;
  const w = Math.max(1e-9, src[2] - src[0]), h = Math.max(1e-9, src[3] - src[1]), cx = (src[0] + src[2]) / 2, cy = (src[1] + src[3]) / 2, hw = w / 2, hh = h / 2;
  return (px, py) => {
    // Document point into the frame, normalised to [-1, 1] over the content box, warped, and back to the document
    const [qx, qy] = applyMatrix(inv, px, py);
    const x = (2 * (qx - src[0])) / w - 1, y = (2 * (qy - src[1])) / h - 1;
    let r: readonly [number, number];
    if (horizontal) r = warpPoint(style, b, dh, dv, hh / Math.max(1e-9, hw), x, y);
    else { const [a, b2] = warpPoint(style, b, dh, dv, hw / Math.max(1e-9, hh), y, x); r = [b2, a]; }
    return applyMatrix(frame, cx + r[0] * hw, cy + r[1] * hh);
  };
}

/** A path with every segment cut into pieces and every point (and handle) mapped: the reference's `map_nonlinear`. */
function mapNonlinear(path: VPath, piece: number, f: (x: number, y: number) => readonly [number, number]): VPath {
  const subpaths: VSubPath[] = [];
  // Closed subpaths take the last piece's incoming handle on the first anchor
  for (const sp of path.subpaths) {
    const n = sp.anchors.length;
    const segs = sp.closed ? n : n - 1;
    const res: { x: number; y: number; ix: number; iy: number; ox: number; oy: number }[] = [];
    let pendingIn: readonly [number, number] | undefined;
    for (let i = 0; i < n; i++) {
      // 1. The anchor itself, with its handles mapped (the incoming handle may come from the previous segment's last piece)
      const a = sp.anchors[i]!;
      const [x, y] = f(a.x, a.y), [ox, oy] = f(a.ox, a.oy), inn = pendingIn ?? f(a.ix, a.iy);
      pendingIn = undefined;
      res.push({ x, y, ix: inn[0], iy: inn[1], ox, oy });
      if (i >= segs) continue;
      // 2. The segment to the next anchor is cut into pieces by its control polygon length (at most 64)
      const b = sp.anchors[(i + 1) % n]!;
      const poly = Math.hypot(a.ox - a.x, a.oy - a.y) + Math.hypot(b.ix - a.ox, b.iy - a.oy) + Math.hypot(b.x - b.ix, b.y - b.iy);
      const k = Math.min(64, Math.max(1, Math.ceil(poly / piece)));
      for (let j = 0; j < k; j++) {
        // 3. Sub-cubic from j/k to (j+1)/k by de Casteljau; its first handle goes to the anchor before it, its second becomes the next anchor's incoming handle
        const sub = subCubic(a, b, j / k, (j + 1) / k);
        const last = res[res.length - 1]!;
        const h1 = f(sub[1][0], sub[1][1]);
        last.ox = h1[0]; last.oy = h1[1];
        if (j + 1 < k) {
          const p3 = f(sub[3][0], sub[3][1]), h2 = f(sub[2][0], sub[2][1]);
          res.push({ x: p3[0], y: p3[1], ix: h2[0], iy: h2[1], ox: p3[0], oy: p3[1] });
        } else pendingIn = f(sub[2][0], sub[2][1]);
      }
    }
    const first = res[0];
    if (pendingIn && sp.closed && first) { first.ix = pendingIn[0]; first.iy = pendingIn[1]; }
    subpaths.push({ closed: sp.closed, anchors: res });
  }
  return { subpaths };
}

/** The cubic between parameters t0 and t1 of the segment (a, b), as four points (p0, p1, p2, p3). */
function subCubic(a: VAnchor, b: VAnchor, t0: number, t1: number): readonly [readonly [number, number], readonly [number, number], readonly [number, number], readonly [number, number]] {
  // Evaluate the point and the derivative-based handles of the restricted cubic
  const P = [[a.x, a.y], [a.ox, a.oy], [b.ix, b.iy], [b.x, b.y]] as const;
  const at = (t: number): readonly [number, number] => { const u = 1 - t; return [u * u * u * P[0][0] + 3 * u * u * t * P[1][0] + 3 * u * t * t * P[2][0] + t * t * t * P[3][0], u * u * u * P[0][1] + 3 * u * u * t * P[1][1] + 3 * u * t * t * P[2][1] + t * t * t * P[3][1]]; };
  const d = (t: number): readonly [number, number] => { const u = 1 - t; return [3 * (u * u * (P[1][0] - P[0][0]) + 2 * u * t * (P[2][0] - P[1][0]) + t * t * (P[3][0] - P[2][0])), 3 * (u * u * (P[1][1] - P[0][1]) + 2 * u * t * (P[2][1] - P[1][1]) + t * t * (P[3][1] - P[2][1]))]; };
  const p0 = at(t0), p3 = at(t1), d0 = d(t0), d1 = d(t1), k = (t1 - t0) / 3;
  return [p0, [p0[0] + d0[0] * k, p0[1] + d0[1] * k], [p3[0] - d1[0] * k, p3[1] - d1[1] * k], p3];
}

/**
 * Applies a warp envelope to its content: every path of the content (through groups and compounds) is bent. Envelopes of other
 * kinds (mesh, top object) leave the content as it is (noted).
 */
export function expandEnvelope(source: readonly VNode[], kind: Readonly<Record<string, unknown>>, frame: Matrix, note: Note, outline: (n: VNode) => readonly VNode[]): readonly VNode[] {
  // 0. Text in the content becomes outlines first, so its letters bend with everything else
  const flatten = (n: VNode): readonly VNode[] => (n.kind.t === "text" ? outline(n) : (n.kind.t === "group" || n.kind.t === "layer") ? [{ ...n, kind: { ...n.kind, children: n.kind.children.flatMap(flatten) } }] : [n]);
  const content = source.flatMap(flatten);
  // 1. The content's box in the envelope's frame
  const inv = invertMatrix(frame) ?? IDENTITY;
  const box = content.reduce<Box | undefined>((acc, n) => unionBox(acc, nodeBoxIn(n, inv)), undefined);
  if (!box) return content;
  const map = warpMap(kind, box, frame);
  if (!map) { note(`envelope:${String(kind["type"] ?? "unknown")}`); return content; }
  // 2. Pieces are about 1/8..1/64 of the content's diagonal (fidelity 0..100 in the reference; the default 50 gives about 1/36)
  const piece = Math.max(1e-6, Math.hypot(box[2] - box[0], box[3] - box[1])) / 36;
  const warp = (n: VNode): VNode => {
    // Paths are bent, containers recurse, everything else is kept
    switch (n.kind.t) {
      case "path": return { ...n, kind: { ...n.kind, path: mapNonlinear(n.kind.path, piece, map) } };
      case "group": case "layer": case "compound": return { ...n, kind: { ...n.kind, children: n.kind.children.map(warp) } };
      default: return n;
    }
  };
  return content.map(warp);
}

/** Bounds of a node's geometry in a frame given by the inverse matrix. */
function nodeBoxIn(n: VNode, inv: Matrix): Box | undefined {
  // The same walk as `nodeBox`, measured in the envelope's frame
  switch (n.kind.t) {
    case "path": return pathBounds(n.kind.path, inv);
    // Containers union what their children measure
    case "compound": case "group": case "layer": return n.kind.children.reduce<Box | undefined>((acc, c) => unionBox(acc, nodeBoxIn(c, inv)), undefined);
    default: return undefined;
  }
}
