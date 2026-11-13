// Lowering: a FigCraft screen (a top-level node) becomes a display list in page space (points, origin top-left, y down) for the engine's display-list
// rasteriser. Nodes are walked with a transform stack; a node with opacity, a blend mode or effects becomes a group op; frames clip their children; masks
// mask the siblings above them; booleans combine their operands' coverage; fills, strokes and text become fill and stroke ops.
// Engine: $FIGCRAFT render::draw (draw_layer: layer, fills, inner shadows, children, strokes, layer effects, drop shadows, composite; draw_masked),
// render::paint (prepare), render::shadow, render::backdrop, render::boolean; doc::geometry::shape_path.

import { decodeImage, imageSize } from "../image/decode.js";
import type { BlendMode, Clip, DisplayOp, GroupFilter, ImageRef, PageDisplay, PdfImage, SoftMask } from "../pdf/display.js";
import type { PictureKeeper } from "../image/picture-cache.js";
import { IDENTITY, PdfPath, meanScale, multiply, type Matrix } from "../pdf/geometry.js";
import { appendPath } from "../vector/text.js";
import { base, bytes, pageBox, paintOf, type Box, type Env, type State } from "./context.js";
import { MAX_DEPTH, type DDocument, type DNode, type DPaint, type DStoredText } from "./model.js";
import { ellipsePath, linePath, networkFills, networkStroke, roundedRect, starPath } from "./shapes.js";
import { textOutline, textRuns } from "./text.js";

/** Most display ops one screen may produce. */
export const MAX_OPS = 300_000;

/** An outline of a node in node space with its fill rule. */
interface Outline { readonly path: PdfPath; readonly evenOdd: boolean }

/** The fill outlines of a shape node in node space (vector networks have one per stored region); none for nodes without a shape. */
function fillOutlines(n: DNode): readonly Outline[] {
  // Outlines stored in the file (Figma) are the shape as the editor resolved it
  if (n.fillPaths && n.fillPaths.length > 0) return n.fillPaths;
  // Boxes (with their radii), ellipses, stars and polygons have one outline each; vectors one per stored region
  switch (n.type) {
    case "rectangle": case "frame": case "component": case "componentSet": case "instance": case "section": return [{ path: roundedRect(n.width, n.height, n.radii), evenOdd: false }];
    case "ellipse": return [{ path: ellipsePath(n.width, n.height, n.arc[0], n.arc[1], n.arc[2]), evenOdd: false }];
    case "star": case "polygon": return [{ path: starPath(n.width, n.height, n.points[0], n.points[1]), evenOdd: false }];
    // A vector network fills only through its stored regions; anything else has no shape of its own
    case "vector": return n.network ? networkFills(n.network) : [];
    default: return [];
  }
}

/** The outline strokes follow: the fill outline, or for lines and vectors the open path itself. */
function strokeOutline(n: DNode): PdfPath | undefined {
  if (n.type === "line") return linePath(n.width);
  if (n.type === "vector") return n.network ? networkStroke(n.network) : undefined;
  return fillOutlines(n)[0]?.path;
}

/** True for shapes whose strokes can sit inside or outside (a closed outline). */
function closedShape(n: DNode): boolean {
  return n.type !== "line" && !(n.type === "vector" && (n.network?.regions.length ?? 0) === 0);
}

/** Box of a node's drawn content in its own space: its box and what its children cover (cached per document). */
function localBox(env: Env, n: DNode, depth: number): Box | undefined {
  let b: Box | undefined = n.type === "group" || n.type === "booleanOp" ? undefined : [0, 0, n.width, n.height];
  // Return early for the degenerate or already-answered case
  if (depth > MAX_DEPTH) return b;
  // Walk n.children in turn
  for (const id of n.children) {
    const c = env.doc.nodes.get(id);
    if (!c || !c.visible) continue;
    const cb = localBox(env, c, depth + 1);
    if (!cb) continue;
    const t = pageBox(cb, c.transform);
    b = b ? [Math.min(b[0], t[0]), Math.min(b[1], t[1]), Math.max(b[2], t[2]), Math.max(b[3], t[3])] : t;
  }
  return b;
}

/** Counts an op against the page budget; false (once noted) when the budget is spent. */
function room(env: Env, n = 1): boolean {
  env.ops += n;
  // Return early for the degenerate or already-answered case
  if (env.ops <= MAX_OPS) return true;
  env.note("ops-capped");
  return false;
}

// ---- images ---------------------------------------------------------------------------------------------------

/** The decoded image of a hash, lazily; undefined (noted) when it is missing or cannot be decoded. */
function imageRef(env: Env, hash: string): ImageRef | undefined {
  if (env.images.has(hash)) return env.images.get(hash);
  // Prepare data
  const data = env.doc.image(hash);
  const size = data ? imageSize(data) : undefined;
  let ref: ImageRef | undefined;
  // Handle the special case first
  if (data && size) {
    // The decoded image is made once and the same object is returned every time: caches of reduced copies are keyed by it
    let image: PdfImage | undefined;
    let tried = false;
    const decode = (): PdfImage | undefined => { const decoded = decodeImage(data); return decoded ? { width: decoded.width, height: decoded.height, stencil: false, rgba: decoded.rgba } : undefined; };
    // With a budget the picture cache keeps it under the image's own bytes (shared by every screen that shows it)
    ref = { width: size.w, height: size.h, get: () => { if (env.pictures) return env.pictures.keep(data, "design-image", decode); if (!tried) { tried = true; image = decode(); } return image; } };
  } else env.note(data ? "image-undecodable" : "image-missing");
  env.images.set(hash, ref);
  return ref;
}

/** An image paint over a shape: the picture placed in the node's box (fill covers, fit contains, anything else stretches), clipped to the shape. */
function imageOps(env: Env, p: Extract<DPaint, { t: "image" }>, n: DNode, outlines: readonly Outline[], s: State, out: DisplayOp[]): void {
  const ref = imageRef(env, p.hash);
  if (!ref || n.width <= 0 || n.height <= 0) return;
  // 1. Scale: cover for fill, contain for fit, the box itself otherwise; centred
  const cover = p.mode === "fill" || p.mode === "crop" || p.mode === "tile", contain = p.mode === "fit";
  if (p.mode === "tile" || p.mode === "crop") env.note(`image-mode:${p.mode}`);
  const k = cover ? Math.max(n.width / ref.width, n.height / ref.height) : contain ? Math.min(n.width / ref.width, n.height / ref.height) : 0;
  const sx = k > 0 ? ref.width * k : n.width, sy = k > 0 ? ref.height * k : n.height;
  // 2. Unit square (v = 1 on top) to the node, then to the page; clipped to the shape (one op per outline)
  const unit: Matrix = multiply([sx, 0, 0, -sy, (n.width - sx) / 2, (n.height - sy) / 2 + sy], s.m);
  for (const o of outlines) {
    if (room(env)) out.push({ t: "image", image: ref, matrix: unit, color: [0, 0, 0], interpolate: true, ...base({ ...s, clip: { path: o.path.transform(s.m), evenOdd: o.evenOdd, parent: s.clip } }, p.opacity, p.blend) });
  }
}

// ---- fills and strokes ----------------------------------------------------------------------------------------

/** Appends the fills of a node: every visible paint over every outline, in paint order. */
function fillOps(env: Env, n: DNode, paints: readonly DPaint[], outlines: readonly Outline[], s: State, out: DisplayOp[]): void {
  // Paints in list order (the first is the bottom one); images are placed, other paints become fill ops
  for (const p of paints) {
    if (p.t === "image") { imageOps(env, p, n, outlines, s, out); continue; }
    const made = paintOf(p, n.width, n.height, s.m);
    if (!made) continue;
    // One op per outline, in page space
    for (const o of outlines) if (room(env)) out.push({ t: "fill", path: o.path.transform(s.m), evenOdd: o.evenOdd, paint: made.paint, ...base(s, made.alpha, p.blend) });
  }
}

/** The cap number of the display list (butt 0, round 1, square 2) for a stroke cap name; arrows and other decorations draw as butt and are noted. */
function capOf(env: Env, name: string): 0 | 1 | 2 {
  if (name === "round") return 1;
  // Return early for the degenerate or already-answered case
  if (name === "square") return 2;
  if (name !== "none") env.note(`stroke-cap:${name}`);
  return 0;
}

/** A path made of the rectangles of a box's side strokes (`[top, right, bottom, left]`), inside the box. */
function sideRects(w: number, h: number, sides: readonly [number, number, number, number]): PdfPath {
  const p = new PdfPath();
  // Prepare the values used below
  const [t, r, b, l] = sides;
  const rect = (x0: number, y0: number, x1: number, y1: number): void => { p.moveTo(x0, y0); p.lineTo(x1, y0); p.lineTo(x1, y1); p.lineTo(x0, y1); p.close(); };
  if (t > 0) rect(0, 0, w, t);
  // Handle the special case first
  if (b > 0) rect(0, h - b, w, h);
  if (l > 0) rect(0, t, l, h - b);
  if (r > 0) rect(w - r, t, w, h - b);
  return p;
}

/** Appends the strokes of a node whose file stores the stroke outline (alignment, caps, joins and dashes are already in it): the outline filled with each stroke paint. */
function storedStrokeOps(env: Env, n: DNode, s: State, out: DisplayOp[]): void {
  // Each visible stroke paint over every stored outline
  for (const p of n.strokes) {
    const made = paintOf(p, n.width, n.height, s.m);
    if (!made) continue;
    for (const o of n.strokePaths ?? []) if (room(env)) out.push({ t: "fill", path: o.path.transform(s.m), evenOdd: o.evenOdd, paint: made.paint, ...base(s, made.alpha, p.blend) });
  }
}

/** Appends the strokes of a node: each visible stroke paint along the outline, aligned inside, centred or outside; per-side weights on boxes. */
function strokeOps(env: Env, n: DNode, s: State, out: DisplayOp[]): void {
  // A stored stroke outline is filled, not stroked
  if (n.strokePaths && n.strokes.length > 0) { storedStrokeOps(env, n, s, out); return; }
  const st = n.stroke;
  if (n.strokes.length === 0 || (st.weight <= 0 && !st.sides)) return;
  const k = meanScale(s.m);
  for (const p of n.strokes) {
    const made = paintOf(p, n.width, n.height, s.m);
    if (!made) continue;
    // 1. Per-side weights on a box: four filled rectangles
    if (st.sides && ["rectangle", "frame", "component", "instance", "section"].includes(n.type)) {
      if (room(env)) out.push({ t: "fill", path: sideRects(n.width, n.height, st.sides).transform(s.m), evenOdd: false, paint: made.paint, ...base(s, made.alpha, p.blend) });
      continue;
    }
    const path = strokeOutline(n);
    if (!path || path.verbs.length === 0) continue;
    // 2. Inside and outside strokes use twice the weight, clipped to the inside or the outside of the outline
    const closed = closedShape(n), page = path.transform(s.m);
    const align = closed ? st.align : "center";
    let clip: Clip | undefined = s.clip;
    if (align === "inside") clip = { path: page, evenOdd: fillOutlines(n)[0]?.evenOdd ?? false, parent: s.clip };
    else if (align === "outside") {
      const outside = new PdfPath();
      outside.moveTo(-1e5, -1e5); outside.lineTo(1e5, -1e5); outside.lineTo(1e5, 1e5); outside.lineTo(-1e5, 1e5); outside.close();
      // The outline itself, so the even-odd rule leaves only what lies outside it
      appendPath(outside, page, IDENTITY);
      clip = { path: outside, evenOdd: true, parent: s.clip };
    }
    if (room(env)) out.push({ t: "stroke", path: page, width: st.weight * k * (align === "center" ? 1 : 2), cap: capOf(env, st.capStart), join: st.join === "round" ? 1 : st.join === "bevel" ? 2 : 0, miter: st.miter, dash: st.dashes.map((d) => d * k), phase: 0, paint: made.paint, clip, alpha: made.alpha, blend: p.blend, mask: undefined });
  }
}

// ---- effects --------------------------------------------------------------------------------------------------

/** The group filters of a node's effects under matrix `m`, in the order they apply: inner shadows, layer blur, drop shadows, background blur. */
function filtersOf(env: Env, n: DNode, m: Matrix, shape: Outline | undefined): readonly GroupFilter[] {
  const k = meanScale(m);
  // Prepare inner
  const inner: GroupFilter[] = [], layer: GroupFilter[] = [], drop: GroupFilter[] = [], back: GroupFilter[] = [];
  // Walk n.effects in turn
  for (const e of n.effects) {
    if (e.t === "innerShadow") inner.push({ kind: "innerShadow", dx: e.dx * k, dy: e.dy * k, sigma: (e.radius / 2) * k, spread: e.spread * k, color: bytes(e.color), opacity: e.color.a, blend: e.blend });
    else if (e.t === "layerBlur") layer.push({ kind: "blur", sigma: (e.radius / 2) * k });
    else if (e.t === "dropShadow") drop.push({ kind: "shadow", dx: e.dx * k, dy: e.dy * k, sigma: (e.radius / 2) * k, color: bytes(e.color), opacity: e.color.a, blend: e.blend, spread: e.spread * k, knockout: !e.showBehind });
    else if ((e.t === "backgroundBlur" || e.t === "glass") && shape) back.push({ kind: "backdropBlur", sigma: ((e.t === "glass" ? e.frost : e.radius) / 2) * k, shape: shape.path.transform(m), evenOdd: shape.evenOdd });
  }
  return [...inner, ...layer, ...drop, ...back];
}

// ---- booleans and masks ---------------------------------------------------------------------------------------

/** Black fills of a node's silhouette (its shape, or its children's for groups and booleans) in `out`, for coverage planes. */
function silhouette(env: Env, n: DNode, s: State, out: DisplayOp[], depth: number, seen: Set<number>): void {
  if (!n.visible || seen.has(n.id) || depth > MAX_DEPTH || env.ops > MAX_OPS) return;
  // Prepare m
  const m = multiply(n.transform, s.m);
  const here: State = { ...s, m, out };
  // A nested boolean makes its combined shape (black); a group is the union of its members
  if (n.type === "booleanOp" && !(n.fillPaths && n.fillPaths.length > 0)) { booleanOp(env, n, here, out, depth, new Set([...seen, n.id]), true); return; }
  if (n.type === "group") { for (const id of n.children) { const c = env.doc.nodes.get(id); if (c) silhouette(env, c, here, out, depth + 1, new Set([...seen, n.id])); } return; }
  const paint = { kind: "rgb", color: [0, 0, 0] } as const;
  for (const o of fillOutlines(n)) if (room(env)) out.push({ t: "fill", path: o.path.transform(m), evenOdd: o.evenOdd, paint, ...base(s) });
}

/** A boolean node: operands' coverage combined, the node's fills drawn through it. `black` draws the result as black (for an enclosing boolean). */
function booleanOp(env: Env, n: DNode, s: State, out: DisplayOp[], depth: number, seen: Set<number>, black: boolean): void {
  // 1. Operands: the children, each as black silhouette ops under the boolean's own matrix
  const operands: DisplayOp[][] = [];
  // Walk n.children in turn
  for (const id of n.children) {
    const c = env.doc.nodes.get(id);
    if (!c || !c.visible) continue;
    const ops: DisplayOp[] = [];
    silhouette(env, c, { m: s.m, clip: undefined, out: ops }, ops, depth + 1, seen);
    if (ops.length > 0) operands.push(ops);
  }
  if (operands.length === 0) return;
  // 2. Content: the node's fills over its box (or black for a nested boolean)
  const content: DisplayOp[] = [];
  const whole = new PdfPath();
  const lb = localBox(env, n, depth) ?? [0, 0, n.width, n.height];
  whole.moveTo(lb[0], lb[1]); whole.lineTo(lb[2], lb[1]); whole.lineTo(lb[2], lb[3]); whole.lineTo(lb[0], lb[3]); whole.close();
  if (black) content.push({ t: "fill", path: whole.transform(s.m), evenOdd: false, paint: { kind: "rgb", color: [0, 0, 0] }, ...base({ ...s, clip: undefined }) });
  else for (const p of n.fills) {
    const made = p.t === "image" ? undefined : paintOf(p, lb[2] - lb[0], lb[3] - lb[1], s.m);
    if (made) content.push({ t: "fill", path: whole.transform(s.m), evenOdd: false, paint: made.paint, ...base({ ...s, clip: undefined }, made.alpha, p.blend) });
  }
  if (content.length === 0) return;
  if (room(env)) out.push({ t: "boolean", op: n.op, operands, content, bounds: pageBox(lb, s.m), ...base(s) });
}

// ---- nodes ----------------------------------------------------------------------------------------------------

/** Lowers the children of `n` in order; a mask child masks the siblings above it. */
function lowerChildren(env: Env, n: DNode, s: State, depth: number, seen: Set<number>): void {
  const kids = n.children.map((id) => env.doc.nodes.get(id)).filter((c): c is DNode => c !== undefined);
  // Walk the items in turn
  for (let i = 0; i < kids.length; i++) {
    const c = kids[i]!;
    if (!c.isMask) { lowerNode(env, c, s, depth + 1, seen); continue; }
    // A mask node: everything above it in this parent is drawn through its alpha
    const maskOps: DisplayOp[] = [];
    if (c.visible) lowerMaskShape(env, c, { m: s.m, clip: undefined, out: maskOps }, maskOps, depth + 1, seen);
    const inner: State = { m: s.m, clip: undefined, out: [] };
    for (const rest of kids.slice(i + 1)) lowerNode(env, rest, inner, depth + 1, seen);
    if (inner.out.length > 0) {
      const mask: SoftMask = { luminosity: false, ops: maskOps, backdrop: [0, 0, 0], bounds: undefined };
      s.out.push({ t: "group", ops: inner.out, filters: [], bounds: undefined, ...base(s, 1, "Normal", mask) });
    }
    return;
  }
}

/** A mask's shape as black fills (its fills' alpha does not matter: the shape is the mask). */
function lowerMaskShape(env: Env, n: DNode, s: State, out: DisplayOp[], depth: number, seen: Set<number>): void {
  silhouette(env, n, s, out, depth, seen);
}

/** Text as the file laid it out: each part's glyph outlines filled with its paints (the node's own fills unless the part has its own), then the lines as text runs. */
function storedText(env: Env, n: DNode, t: DStoredText, s: State): void {
  // 1. Runs for search and copy (only for placements without rotation or mirroring)
  if (Math.abs(s.m[1]) <= 1e-6 && Math.abs(s.m[2]) <= 1e-6 && s.m[0] > 0 && s.m[3] > 0) {
    for (const l of t.lines) {
      const edges = l.edges.map((x) => x * s.m[0] + s.m[4]);
      const x0 = edges[0] ?? l.x * s.m[0] + s.m[4], x1 = edges[edges.length - 1] ?? x0;
      env.runs.push({ rect: { x: x0, y: l.y * s.m[3] + s.m[5], w: x1 - x0, h: l.h * s.m[3] }, text: l.text, edgesPt: edges });
    }
  }
  // 2. Outlines: every part under the node's matrix, one fill op per paint
  for (const part of t.parts) {
    const page = part.path.transform(s.m);
    if (page.verbs.length === 0) continue;
    for (const p of part.fills ?? n.fills) {
      const made = p.t === "image" ? undefined : paintOf(p, n.width, n.height, s.m);
      if (made && room(env)) s.out.push({ t: "fill", path: page, evenOdd: false, paint: made.paint, ...base(s, made.alpha, p.blend) });
    }
  }
}

/** The body of a node: shape fills, children (clipped for frames that clip), strokes; text and booleans have their own. */
function lowerBody(env: Env, n: DNode, s: State, depth: number, seen: Set<number>): void {
  if (n.type === "group") { lowerChildren(env, n, s, depth, seen); return; }
  // Return early for the degenerate or already-answered case
  const stored = n.fillPaths !== undefined && n.fillPaths.length > 0;
  if (n.type === "booleanOp" && !stored) { booleanOp(env, n, s, s.out, depth, seen, false); return; }
  if (n.type === "text" && n.text?.stored) { storedText(env, n, n.text.stored, s); return; }
  if (n.type === "text" && n.text) {
    // Glyph outlines as one path per fill paint, then the strokes along them
    const t = textOutline(env.fonts, n.text, n.width, n.height);
    env.runs.push(...textRuns(env.fonts, n.text, n.width, n.height, s.m));
    const page = t.path.transform(s.m);
    if (page.verbs.length === 0) return;
    for (const p of n.fills) {
      const made = p.t === "image" ? undefined : paintOf(p, n.width, n.height, s.m);
      if (made && room(env)) s.out.push({ t: "fill", path: page, evenOdd: false, paint: made.paint, ...base(s, made.alpha, p.blend) });
    }
    return;
  }
  const outlines = fillOutlines(n);
  fillOps(env, n, n.fills, outlines, s, s.out);
  // Children draw over the fills; a clipping frame cuts them to its shape (the operands of a stored boolean are inside its shape already)
  if (n.children.length > 0 && !(n.type === "booleanOp" && stored)) {
    const first = outlines[0];
    const inner: State = n.clip && first ? { ...s, clip: { path: first.path.transform(s.m), evenOdd: first.evenOdd, parent: s.clip } } : s;
    lowerChildren(env, n, inner, depth, seen);
  }
  strokeOps(env, n, s, s.out);
}

/** Lowers one node (and its subtree) into `s.out`. */
export function lowerNode(env: Env, n: DNode, s: State, depth: number, seen: Set<number>): void {
  // 1. Skipped: hidden, export slices, pages, fully transparent, a node already on the path (a cycle), too deep, over budget
  if (!n.visible || n.type === "slice" || n.type === "page" || n.opacity <= 0 || seen.has(n.id) || depth > MAX_DEPTH || env.ops > MAX_OPS) return;
  const path = new Set(seen).add(n.id);
  const m = multiply(n.transform, s.m);
  const shape = fillOutlines(n)[0];
  const filters = filtersOf(env, n, m, shape);
  // 2. Plain nodes draw straight into the list; opacity, a blend mode or effects make an isolated group
  if (n.opacity >= 1 && n.blend === "Normal" && filters.length === 0) { lowerBody(env, n, { m, clip: s.clip, out: s.out }, depth, path); return; }
  const inner: State = { m, clip: undefined, out: [] };
  lowerBody(env, n, inner, depth, path);
  if (inner.out.length === 0) return;
  const lb = localBox(env, n, depth);
  s.out.push({ t: "group", ops: inner.out, filters, bounds: lb ? pageBox(lb, m) : undefined, ...base(s, n.opacity, n.blend) });
}

/** The screens of a document: the top-level nodes of every page that draw something (not slices, not hidden, not empty). */
export function screensOf(doc: DDocument): readonly { readonly page: DNode; readonly node: DNode }[] {
  const out: { page: DNode; node: DNode }[] = [];
  // Walk doc.pages in turn
  for (const id of doc.pages) {
    const page = doc.nodes.get(id);
    if (!page) continue;
    for (const cid of page.children) {
      const c = doc.nodes.get(cid);
      if (c && c.visible && c.type !== "slice" && c.type !== "page" && c.width > 0 && c.height > 0 && c.width <= 200_000 && c.height <= 200_000) out.push({ page, node: c });
    }
  }
  // The result of the steps above
  return out;
}

/** The box of a screen on its canvas: the node's box under its own transform. */
export function screenBox(n: DNode): Box {
  return pageBox([0, 0, n.width, n.height], n.transform);
}

/** A fresh lowering environment for one screen. */
export function newEnv(doc: DDocument, fonts: Env["fonts"], note: (what: string) => void, width: number, height: number, pictures?: PictureKeeper): Env {
  return { doc, fonts, note, ops: 0, images: new Map(), pictures, runs: [], width, height };
}

/** Lowers a screen: the page's canvas colour, then the node under a matrix that puts its box's corner at the origin. */
export function lowerScreen(env: Env, page: DNode, node: DNode): PageDisplay {
  const b = screenBox(node);
  // Prepare s
  const s: State = { m: [1, 0, 0, 1, -b[0], -b[1]], clip: undefined, out: [] };
  // The canvas colour first (frames with rounded corners show it), then the screen itself
  if (page.background && page.background.a > 0) {
    const r = new PdfPath();
    r.moveTo(0, 0); r.lineTo(b[2] - b[0], 0); r.lineTo(b[2] - b[0], b[3] - b[1]); r.lineTo(0, b[3] - b[1]); r.close();
    s.out.push({ t: "fill", path: r, evenOdd: false, paint: { kind: "rgb", color: bytes(page.background) }, ...base(s, page.background.a) });
  }
  lowerNode(env, node, s, 0, new Set());
  return { width: b[2] - b[0], height: b[3] - b[1], ops: s.out };
}

export type { BlendMode };
