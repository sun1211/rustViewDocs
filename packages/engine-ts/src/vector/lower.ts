// Lowering: a VectorCraft artboard becomes a display list (geometry in artboard space: points, origin top-left, y down) that the
// engine's display-list rasteriser draws. Containers with opacity, blend, isolation, an opacity mask or object effects become group
// ops; clip groups become clip chains; appearance items become fill and stroke ops; gradients become shader paints; live objects
// (blend, repeat, envelope) are expanded first; symbols and images are placed under their matrices.
// Engine: $VECTORCRAFT render::renderer::{nodes, paint} (draw_arc_body, draw_layer_node_now, draw_content, draw_shape, draw_stroke),
// render::group (Composite), render::paint (set_paint); a node's compositing rules are those of `draw_layer_node_now`.

import type { FontDb } from "../fonts/font-db.js";
import type { BlendMode, DisplayOp, GroupFilter, PageDisplay, Paint, PdfImage, SoftMask } from "../pdf/display.js";
import type { PictureKeeper } from "../image/picture-cache.js";
import { PdfPath, applyMatrix, meanScale, multiply, type Matrix } from "../pdf/geometry.js";
import { decodeImage, imageSize } from "../image/decode.js";
import { effectFilters } from "./effects.js";
import { expandBlend, expandEnvelope, repeatTransforms, MAX_REPEAT_INSTANCES } from "./live.js";
import type { VArtboard, VDocument, VItem, VNode, VPath } from "./model.js";
import { pathBounds, toPdfPath, unionBox } from "./paths.js";
import { base, bytes, pageBox, paintOf, type Box, type Env, type State } from "./context.js";
import { meshTriangles } from "./mesh.js";
import { lowerText, textOutlines } from "./text.js";

/** Most display ops one artboard may produce (a hostile document could ask for millions of repeats and blend steps). */
export const MAX_OPS = 300_000;
/** Deepest symbol-in-symbol nesting drawn. */
const MAX_SYMBOL_DEPTH = 8;

/** Box of a node's geometry with its strokes' half width (cached); undefined for nodes without measurable geometry. */
function boxOf(env: Env, n: VNode): Box | undefined {
  if (env.boxes.has(n)) return env.boxes.get(n);
  // Paths and compounds measure their geometry; containers union their children; live objects measure their key art
  let b: Box | undefined;
  switch (n.kind.t) {
    case "path": b = pathBounds(n.kind.path); break;
    case "compound": case "group": case "layer": b = n.kind.children.reduce<Box | undefined>((acc, c) => unionBox(acc, c.visible ? boxOf(env, c) : undefined), undefined); break;
    default: b = n.kind.t === "image" ? imageBox(n.kind.xf, n.kind.width, n.kind.height) : undefined;
  }
  // Stroke half-widths (and a miter allowance) grow the box
  if (b && (n.kind.t === "path" || n.kind.t === "compound")) {
    const w = n.items.reduce((m, i) => Math.max(m, i.stroke && i.paint.t !== "none" ? i.stroke.width * (i.stroke.align === "center" ? 0.5 : 1) * Math.min(i.stroke.miter, 4) : 0), 0);
    b = [b[0] - w, b[1] - w, b[2] + w, b[3] + w];
  }
  env.boxes.set(n, b);
  return b;
}

/** The document-space box of an image placed by `xf` over its pixel rectangle. */
function imageBox(xf: Matrix, w: number, h: number): Box {
  const pts = [applyMatrix(xf, 0, 0), applyMatrix(xf, w, 0), applyMatrix(xf, w, h), applyMatrix(xf, 0, h)];
  return [Math.min(...pts.map((p) => p[0])), Math.min(...pts.map((p) => p[1])), Math.max(...pts.map((p) => p[0])), Math.max(...pts.map((p) => p[1]))];
}

/** True when the node's page box (grown by its effects' reach) misses the artboard: it cannot show. */
function culled(env: Env, n: VNode, s: State): boolean {
  const b = boxOf(env, n);
  // Grow by the effects' reach and compare with the artboard
  if (!b) return false;
  const reach = effectFilters(n.effects, 1).reach * meanScale(s.m);
  const p = pageBox(b, s.m);
  return p[2] + reach < 0 || p[3] + reach < 0 || p[0] - reach > env.width || p[1] - reach > env.height;
}

/** Counts an op against the page budget; false (once noted) when the budget is spent. */
function room(env: Env, n = 1): boolean {
  env.ops += n;
  // Over budget: note it once and draw no more
  if (env.ops <= MAX_OPS) return true;
  env.note("ops-capped");
  return false;
}

// ---- shapes ---------------------------------------------------------------------------------------------------

/** The tiling paint of a pattern: its art lowered once in pattern space, repeated over the plane under the pattern's placement. */
function patternPaint(env: Env, name: string, xf: Matrix, s: State): Paint | undefined {
  const key = `${name}|${s.m.join(",")}|${xf.join(",")}`;
  if (env.patterns.has(key)) return env.patterns.get(key);
  // 1. The pattern must exist and have a tile with extent; nesting of patterns inside patterns is cut at the symbol depth
  const pat = env.doc.patterns.get(name);
  const w = pat ? pat.x1 - pat.x0 : 0, h = pat ? pat.y1 - pat.y0 : 0;
  let paint: Paint | undefined;
  if (!pat) env.note("pattern-missing");
  else if (!(w > 0 && h > 0) || env.symbolDepth >= MAX_SYMBOL_DEPTH) env.note("pattern-tile");
  else {
    // 2. The tile's art in pattern space (identity matrix), repeated every tile width and height
    const ops: DisplayOp[] = [];
    env.symbolDepth++;
    try { lowerNodes(env, pat.art, { m: [1, 0, 0, 1, 0, 0], clip: undefined, out: ops }); } finally { env.symbolDepth--; }
    paint = { kind: "tiling", pattern: { bbox: [pat.x0, pat.y0, pat.x1, pat.y1], xstep: w, ystep: h, matrix: multiply(xf, s.m), ops, uncolored: false }, color: [0, 0, 0] };
  }
  env.patterns.set(key, paint);
  return paint;
}

/** Appends the ops of one appearance item for a path (already in page space). */
function itemOps(env: Env, item: VItem, path: PdfPath, evenOdd: boolean, closed: boolean, box: Box | undefined, s: State, outer: { readonly alpha: number; readonly blend: BlendMode }, out: DisplayOp[]): void {
  const paint = item.paint.t === "pattern" ? patternPaint(env, item.paint.name, item.paint.xf, s) : paintOf(env, item.paint, box, s);
  if (!paint) return;
  // The item's own opacity multiplies the object's; a blend mode on the item wins over the object's
  const alpha = item.opacity * outer.alpha, blend = item.blend !== "Normal" ? item.blend : outer.blend;
  if (item.kind === "fill") {
    if (room(env)) out.push({ t: "fill", path, evenOdd, paint, ...base({ ...s, out }, alpha, blend) });
    return;
  }
  const st = item.stroke!;
  if (st.width <= 0) return;
  // Width and dashes are in document units: scale them to the page
  const k = meanScale(s.m);
  const align = closed ? st.align : "center";
  const width = st.width * k * (align === "center" ? 1 : 2);
  let clip = s.clip;
  if (align === "inside") clip = { path, evenOdd, parent: s.clip };
  else if (align === "outside") {
    // The complement of the path: a huge rectangle plus the path, filled even-odd
    const outside = new PdfPath();
    outside.moveTo(-1e5, -1e5); outside.lineTo(1e5, -1e5); outside.lineTo(1e5, 1e5); outside.lineTo(-1e5, 1e5); outside.close();
    for (let i = 0, c = 0; i < path.verbs.length; i++) {
      // Copy the path's verbs after the rectangle
      const v = path.verbs[i]!;
      if (v === 0) { outside.moveTo(path.coords[c]!, path.coords[c + 1]!); c += 2; } else if (v === 1) { outside.lineTo(path.coords[c]!, path.coords[c + 1]!); c += 2; } else if (v === 2) { outside.curveTo(path.coords[c]!, path.coords[c + 1]!, path.coords[c + 2]!, path.coords[c + 3]!, path.coords[c + 4]!, path.coords[c + 5]!); c += 6; } else outside.close();
    }
    clip = { path: outside, evenOdd: true, parent: s.clip };
  }
  if (room(env)) out.push({ t: "stroke", path, width, cap: st.cap, join: st.join, miter: st.miter, dash: st.dash.map((d) => d * k), phase: st.dashOffset * k, paint, clip, alpha, blend, mask: undefined });
}

/** The group filters of a list of effects at the matrix scale; unsupported effects are noted. */
function filtersOf(env: Env, effects: readonly { readonly id: string; readonly params: Readonly<Record<string, unknown>>; readonly visible: boolean }[], s: State): readonly GroupFilter[] {
  const r = effectFilters(effects, meanScale(s.m));
  for (const id of r.skipped) env.note(`effect:${id}`);
  return r.filters;
}

/** Lowers the fills and strokes of a shape (path or compound) with the object's own composite settings. */
function lowerShape(env: Env, n: VNode, path: PdfPath, docBox: Box | undefined, evenOdd: boolean, closed: boolean, s: State): void {
  if (path.verbs.length === 0) return;
  const visible = n.items.filter((i) => i.visible && i.paint.t !== "none" && (i.kind === "fill" || (i.stroke?.width ?? 0) > 0));
  // 1. Object-level composite: a single painted item takes the object's alpha and blend directly, several composite as a group
  const filters = filtersOf(env, n.effects, s);
  const needsGroup = filters.length > 0 || n.isolate || (visible.length > 1 && (n.opacity < 1 || n.blend !== "Normal"));
  const direct = needsGroup ? { alpha: 1, blend: "Normal" as BlendMode } : { alpha: n.opacity, blend: n.blend };
  const inner: DisplayOp[] = [];
  const target = needsGroup ? inner : s.out;
  // 2. Each item in paint order; an item with its own effects composites as a group of its own
  for (const item of visible) {
    const itemFilters = filtersOf(env, item.effects, s);
    if (itemFilters.length === 0) { itemOps(env, item, path, evenOdd, closed, docBox, s, direct, target); continue; }
    const ops: DisplayOp[] = [];
    itemOps(env, item, path, evenOdd, closed, docBox, s, { alpha: 1, blend: "Normal" }, ops);
    if (ops.length > 0) target.push({ t: "group", ops, filters: itemFilters, bounds: docBox ? pageBox(docBox, s.m) : undefined, ...base(s, direct.alpha, direct.blend) });
  }
  if (!needsGroup || inner.length === 0) return;
  // 3. The group, with the object's alpha, blend and filters (an opacity mask wraps the whole shape in `lowerNode`)
  s.out.push({ t: "group", ops: inner, filters, bounds: docBox ? pageBox(docBox, s.m) : undefined, ...base(s, n.opacity, n.blend) });
}

/** The soft mask of a node's opacity mask (luminosity of the mask art; Clip decides the outside, Invert flips the value). */
function maskOf(env: Env, n: VNode, s: State): SoftMask | undefined {
  const m = n.mask;
  if (!m || m.disabled) return undefined;
  // The mask art is lowered like any art, in its own list without the object's clip
  const ops: DisplayOp[] = [];
  lowerNode(env, m.art, { m: s.m, clip: undefined, out: ops });
  return { luminosity: true, ops, backdrop: m.clip ? [0, 0, 0] : [255, 255, 255], bounds: undefined, invert: m.invert };
}

// ---- nodes ----------------------------------------------------------------------------------------------------

/** The path of a path-like node in document space: a path as is, a compound's members merged. */
function pathOfNode(n: VNode): { readonly path: VPath; readonly evenOdd: boolean } | undefined {
  if (n.kind.t === "path") return { path: n.kind.path, evenOdd: n.kind.evenOdd };
  if (n.kind.t === "compound") {
    // Every visible member path's subpaths
    const subpaths = n.kind.children.filter((c) => c.visible).flatMap((c) => (c.kind.t === "path" ? c.kind.path.subpaths : []));
    return { path: { subpaths }, evenOdd: n.kind.evenOdd };
  }
  return undefined;
}

/** True when every subpath is closed (insideoutside strokes apply to closed shapes only). */
function allClosed(p: VPath): boolean {
  return p.subpaths.length > 0 && p.subpaths.every((sp) => sp.closed);
}

/** An image placed by its matrix: the display list wants the unit square with row 0 on top, mapped to the page. */
function imageOps(env: Env, n: VNode, s: State): void {
  const k = n.kind;
  // Placed ops count against the page budget
  if (k.t !== "image") return;
  // 1. Decode lazily; a missing or undecodable image is skipped with a note
  let ref = env.images.get(k.key);
  if (!env.images.has(k.key)) {
    const blob = env.doc.images.get(k.key);
    const size = blob?.bytes ? imageSize(blob.bytes) : undefined;
    if (blob?.bytes && size) {
      // The decoded image is made once and the same object is returned every time: caches of reduced copies are keyed by it
      let image: PdfImage | undefined;
      let tried = false;
      const data = blob.bytes;
      const decode = (): PdfImage | undefined => { const decoded = decodeImage(data); return decoded ? { width: decoded.width, height: decoded.height, stencil: false, rgba: decoded.rgba } : undefined; };
      // With a budget the picture cache keeps it under the image's own bytes (shared by every artboard that shows it)
      ref = { width: size.w, height: size.h, get: () => { if (env.pictures) return env.pictures.keep(data, "vector-image", decode); if (!tried) { tried = true; image = decode(); } return image; } };
    }
    env.images.set(k.key, ref);
  }
  if (!ref) { env.note(blob(env, k.key) ? "image-undecodable" : "image-missing"); return; }
  // 2. Unit square (v = 1 on top) to pixels, then the image's own matrix, then the walk's
  const m = multiply(multiply([k.width, 0, 0, -k.height, 0, k.height], k.xf), s.m);
  if (room(env)) s.out.push({ t: "image", image: ref, matrix: m, color: [0, 0, 0], interpolate: true, ...base(s, n.opacity, n.blend) });
}

/** True when the document has a blob (even undecodable) under the key. */
function blob(env: Env, key: string): boolean {
  return env.doc.images.get(key)?.bytes !== undefined;
}

/** Lowers the body of a node into `s.out`. */
function lowerBody(env: Env, n: VNode, s: State): void {
  const k = n.kind;
  // Everything else: members are lowered in their own state
  switch (k.t) {
    case "layer": case "group":
      // A clip group's first child is the clipping path; the rest draw inside it
      if (k.clip) lowerClipped(env, k.children, s);
      else lowerNodes(env, k.children, s);
      return;
    case "path": {
      const path = toPdfPath(k.path, s.m);
      lowerShape(env, n, path, pathBounds(k.path), k.evenOdd, allClosed(k.path), s);
      return;
    }
    case "compound": {
      const p = pathOfNode(n)!;
      lowerShape(env, n, toPdfPath(p.path, s.m), pathBounds(p.path), p.evenOdd, allClosed(p.path), s);
      return;
    }
    case "image": imageOps(env, n, s); return;
    case "text": lowerText(env, n, s); return;
    case "symbol": {
      // The symbol's art under the instance matrix; nesting is bounded
      const sym = env.doc.symbols.get(k.name);
      if (!sym) { env.note("symbol-missing"); return; }
      if (env.symbolDepth >= MAX_SYMBOL_DEPTH) { env.note("symbol-depth"); return; }
      env.symbolDepth++;
      try { lowerNode(env, sym.art, { ...s, m: multiply(k.xf, s.m) }); } finally { env.symbolDepth--; }
      return;
    }
    case "mesh": {
      // The patches as Gouraud triangles in document space, under the walk's matrix; the mesh's mean opacity is the op's alpha
      const t = meshTriangles(k.mesh);
      if (room(env)) s.out.push({ t: "shade", shading: { kind: "mesh", triangles: t.triangles, bbox: undefined, background: undefined }, matrix: s.m, ...base(s, t.opacity) });
      return;
    }
    case "blend": lowerNodes(env, expandBlend(k.children.filter((c) => c.visible), k.spec, env.note), s); return;
    case "envelope": lowerNodes(env, expandEnvelope(k.content, k.kind, k.frame, env.note, (t) => textOutlines(env, t)), s); return;
    case "repeat": {
      // One copy of the source per placement, each under its matrix; the number of copies is bounded for the page
      if (!k.repeat) { env.note("repeat-kind"); lowerNodes(env, k.source, s); return; }
      const src = k.source.reduce<Box | undefined>((acc, c) => unionBox(acc, boxOf(env, c)), undefined);
      const all = repeatTransforms(k.repeat, src);
      const mats = all.slice(0, Math.max(0, Math.min(all.length, MAX_REPEAT_INSTANCES - env.repeats)));
      if (mats.length < all.length) env.note("repeat-capped");
      env.repeats += mats.length;
      for (const m of mats) lowerNodes(env, k.source, { ...s, m: multiply(m, s.m) });
      return;
    }
    case "other":
      // Meshes, placed documents and intertwines: their own data is not drawn; any member art is
      env.note(`object:${k.type}`);
      lowerNodes(env, k.children, s);
  }
}

/** Lowers a clip group: the first child's outline clips the rest. */
function lowerClipped(env: Env, children: readonly VNode[], s: State): void {
  const [first, ...rest] = children;
  if (!first) return;
  // 1. The clipping region (a path or compound; type and others are not supported as clips)
  const p = pathOfNode(first);
  if (!p) { env.note(`clip-source:${first.kind.t}`); return; }
  const region = toPdfPath(p.path, s.m);
  if (region.verbs.length === 0) return;
  const inner: State = { ...s, clip: { path: region, evenOdd: p.evenOdd, parent: s.clip } };
  // 2. The clipping path's own fill is drawn inside the clip, its stroke on top outside it
  const own = first.items.filter((i) => i.visible);
  const box = pathBounds(p.path);
  const closed = allClosed(p.path);
  for (const item of own.filter((i) => i.kind === "fill")) itemOps(env, item, region, p.evenOdd, closed, box, inner, { alpha: 1, blend: "Normal" }, s.out);
  lowerNodes(env, rest, inner);
  for (const item of own.filter((i) => i.kind === "stroke")) itemOps(env, item, region, p.evenOdd, closed, box, s, { alpha: 1, blend: "Normal" }, s.out);
}

/** Lowers a list of nodes in order. */
export function lowerNodes(env: Env, nodes: readonly VNode[], s: State): void {
  for (const n of nodes) lowerNode(env, n, s);
}

/** Lowers one node, wrapping it in a group when its opacity, blend, isolation, mask or effects need one. */
export function lowerNode(env: Env, n: VNode, s: State): void {
  // 1. Skipped objects: hidden, template layers, guides, and anything outside the artboard
  if (!n.visible || env.ops > MAX_OPS) return;
  if ((n.kind.t === "layer" && n.kind.template) || (n.kind.t === "path" && n.kind.guide)) return;
  if (culled(env, n, s)) return;
  // 2. Shapes handle their own composite (a single item takes the alpha directly); everything else groups here
  if (n.kind.t === "path" || n.kind.t === "compound") { lowerBodyMasked(env, n, s); return; }
  const filters = filtersOf(env, n.effects, s);
  const mask = maskOf(env, n, s);
  const needs = n.opacity < 1 || n.blend !== "Normal" || n.isolate || filters.length > 0 || mask !== undefined;
  if (!needs) { lowerBody(env, n, s); return; }
  // 3. Members go into a layer that is composited with the object's alpha, blend, filters and mask
  const inner: State = { m: s.m, clip: undefined, out: [] };
  lowerBody(env, n, inner);
  if (inner.out.length === 0) return;
  const b = boxOf(env, n);
  s.out.push({ t: "group", ops: inner.out, filters, bounds: b ? pageBox(b, s.m) : undefined, ...base(s, n.opacity, n.blend, mask) });
}

/** A shape with an opacity mask: the shape's ops (with their own composite) go into a masked group. */
function lowerBodyMasked(env: Env, n: VNode, s: State): void {
  const mask = maskOf(env, n, s);
  // The shape's own composite (alpha, blend, effects) happens inside; the mask wraps all of it
  if (!mask) { lowerBody(env, n, s); return; }
  // Members go into a layer of their own, composited under the mask
  const inner: State = { m: s.m, clip: undefined, out: [] };
  lowerBody(env, n, inner);
  if (inner.out.length === 0) return;
  const b = boxOf(env, n);
  s.out.push({ t: "group", ops: inner.out, filters: [], bounds: b ? pageBox(b, s.m) : undefined, ...base(s, 1, "Normal", mask) });
}

/** Lowers one artboard to a page display. The artboard's colour (when set) is painted first; geometry is moved so the artboard's corner is the origin. */
export function lowerArtboard(env: Env, board: VArtboard): PageDisplay {
  const width = board.x1 - board.x0, height = board.y1 - board.y0;
  // The page display carries the artboard's size and the ops in page space
  const s: State = { m: [1, 0, 0, 1, -board.x0, -board.y0], clip: undefined, out: [] };
  // 1. The artboard fill, then every layer in order
  if (board.color) {
    const r = new PdfPath();
    r.moveTo(0, 0); r.lineTo(width, 0); r.lineTo(width, height); r.lineTo(0, height); r.close();
    s.out.push({ t: "fill", path: r, evenOdd: false, paint: { kind: "rgb", color: bytes(board.color) }, ...base(s) });
  }
  lowerNodes(env, env.doc.layers, s);
  return { width, height, ops: s.out };
}

/** A fresh lowering environment for one artboard. */
export function newEnv(doc: VDocument, board: VArtboard, fonts: FontDb, note: (what: string) => void, pictures?: PictureKeeper): Env {
  return { doc, note, fonts, ops: 0, repeats: 0, symbolDepth: 0, boxes: new WeakMap(), images: new Map(), pictures, patterns: new Map(), width: board.x1 - board.x0, height: board.y1 - board.y0 };
}

