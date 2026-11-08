// The read model of a VectorCraft document: exactly what the viewer draws, built by total readers over parsed JSON.
// A wrong-typed or missing field takes its default (the Rust `#[serde(default)]` value) and never throws; only a document
// without the required structure is rejected (CorruptDocumentError). Colours are converted to display sRGB while reading.
// Engine: $VECTORCRAFT doc (Document, Node, NodeKind, Appearance, FillLayer, StrokeLayer, Artboard), geom::path (PathData),
// color (Color, Paint, Gradient). Defaults and spellings follow the serde attributes there.

import { CorruptDocumentError } from "@viewdocs/core";
import type { BlendMode } from "../pdf/display.js";
import type { Matrix } from "../pdf/geometry.js";
import { cmykToRgb, grayToRgb, labToRgb, type Rgb01 } from "./color.js";

/** Largest nodes one document may hold (the reference allows 4 M natively and 512 K on wasm; a viewer needs far fewer). */
export const MAX_NODES = 200_000;
/** Deepest nesting of containers. */
export const MAX_DEPTH = 64;
/** Most anchors in one document. */
export const MAX_ANCHORS = 2_000_000;
/** Most artboards. */
export const MAX_ARTBOARDS = 1_000;
/** Longest artboard side in points (the reference's own artboards stop at 16 383; this leaves room for large-format work). */
export const MAX_ARTBOARD_SIDE = 200_000;

export type { Rgb01 } from "./color.js";

/** One anchor: the point and its two handles (a handle equal to the point means "none"). */
export interface VAnchor { readonly x: number; readonly y: number; readonly ix: number; readonly iy: number; readonly ox: number; readonly oy: number }
/** A subpath. */
export interface VSubPath { readonly anchors: readonly VAnchor[]; readonly closed: boolean }
/** Bézier path data: subpaths of anchors. */
export interface VPath { readonly subpaths: readonly VSubPath[] }

/** A gradient stop (colour already in display sRGB). */
export interface VStop { readonly offset: number; readonly color: Rgb01; readonly opacity: number; readonly midpoint: number }
/** A gradient definition. */
export interface VGradient { readonly kind: "linear" | "radial" | "freeform"; readonly stops: readonly VStop[]; readonly perceptual: boolean }
/** A gradient's placement in object space. */
export interface VGeom { readonly sx: number; readonly sy: number; readonly ex: number; readonly ey: number; readonly aspect: number; readonly focal: readonly [number, number] | undefined }

/** What fills or strokes. */
export type VPaint =
  | { readonly t: "none" }
  | { readonly t: "solid"; readonly rgb: Rgb01 }
  | { readonly t: "gradient"; readonly gradient: VGradient; readonly geom: VGeom | undefined; readonly angle: number }
  | { readonly t: "pattern"; readonly name: string; readonly xf: Matrix };

/** A live effect of an appearance. */
export interface VEffect { readonly id: string; readonly params: Readonly<Record<string, unknown>>; readonly visible: boolean }

/** Stroke settings of a stroke item. */
export interface VStroke {
  readonly width: number;
  readonly cap: 0 | 1 | 2;
  readonly join: 0 | 1 | 2;
  readonly miter: number;
  readonly align: "center" | "inside" | "outside";
  readonly dash: readonly number[];
  readonly dashOffset: number;
  /** Arrowheads, a width profile or a brush are set (none is drawn: the stroke is plain). */
  readonly plain: boolean;
}

/** One fill or stroke of the appearance stack. */
export interface VItem {
  readonly kind: "fill" | "stroke";
  readonly paint: VPaint;
  readonly opacity: number;
  readonly blend: BlendMode;
  readonly visible: boolean;
  readonly effects: readonly VEffect[];
  readonly stroke: VStroke | undefined;
}

/** An opacity mask. */
export interface VMask { readonly art: VNode; readonly clip: boolean; readonly invert: boolean; readonly disabled: boolean }

/** Blend spacing: smooth colour, a step count or a distance. */
export type VSpacing = { readonly t: "smooth" } | { readonly t: "steps"; readonly n: number } | { readonly t: "distance"; readonly d: number };
/** Blend options. */
export interface VBlendSpec {
  readonly spacing: VSpacing;
  readonly alignToPath: boolean;
  readonly ease: { readonly kind: "in" | "out" | "inOut" | "outIn"; readonly ramp: number };
  readonly colorShift: number;
  readonly spine: VPath | undefined;
}

/** Repeat kinds. */
export type VRepeat =
  | { readonly t: "radial"; readonly instances: number; readonly radius: number; readonly cx: number; readonly cy: number; readonly reverseOverlap: boolean; readonly start: number; readonly end: number }
  | { readonly t: "grid"; readonly h: number; readonly v: number; readonly rows: number; readonly cols: number; readonly flipRows: boolean; readonly flipCols: boolean }
  | { readonly t: "mirror"; readonly angle: number; readonly cx: number; readonly cy: number };

/** What a node is. */
export type VKind =
  | { readonly t: "layer"; readonly children: readonly VNode[]; readonly clip: boolean; readonly template: boolean }
  | { readonly t: "group"; readonly children: readonly VNode[]; readonly clip: boolean }
  | { readonly t: "path"; readonly path: VPath; readonly evenOdd: boolean; readonly clipping: boolean; readonly guide: boolean }
  | { readonly t: "compound"; readonly children: readonly VNode[]; readonly evenOdd: boolean }
  | { readonly t: "text"; readonly raw: Readonly<Record<string, unknown>> }
  | { readonly t: "image"; readonly key: string; readonly width: number; readonly height: number; readonly xf: Matrix }
  | { readonly t: "symbol"; readonly name: string; readonly xf: Matrix }
  | { readonly t: "blend"; readonly children: readonly VNode[]; readonly spec: VBlendSpec }
  | { readonly t: "envelope"; readonly content: readonly VNode[]; readonly kind: Readonly<Record<string, unknown>>; readonly frame: Matrix }
  | { readonly t: "repeat"; readonly source: readonly VNode[]; readonly repeat: VRepeat | undefined }
  | { readonly t: "mesh"; readonly mesh: VMesh }
  | { readonly t: "other"; readonly type: string; readonly children: readonly VNode[] };

/** One mesh point: position, colour, opacity and the four handles as offsets (right, left, down, up). */
export interface VMeshPoint { readonly x: number; readonly y: number; readonly color: Rgb01; readonly opacity: number; readonly h: readonly (readonly [number, number])[] }
/** A gradient mesh: `rows` × `cols` patches over a (rows + 1) × (cols + 1) grid of points, row by row. */
export interface VMesh { readonly rows: number; readonly cols: number; readonly points: readonly VMeshPoint[] }

/** Most patches per side of a mesh. */
export const MAX_MESH_SIDE = 64;

/** One object of the tree. */
export interface VNode {
  readonly id: number;
  readonly name: string | undefined;
  readonly visible: boolean;
  readonly opacity: number;
  readonly blend: BlendMode;
  readonly isolate: boolean;
  readonly items: readonly VItem[];
  readonly effects: readonly VEffect[];
  readonly mask: VMask | undefined;
  readonly kind: VKind;
}

/** An artboard (a page). */
export interface VArtboard { readonly id: number; readonly name: string; readonly x0: number; readonly y0: number; readonly x1: number; readonly y1: number; readonly color: Rgb01 | undefined }
/** A symbol: named art. */
export interface VSymbol { readonly name: string; readonly art: VNode }
/** A pattern definition: tile rectangle and art. */
export interface VPattern { readonly name: string; readonly x0: number; readonly y0: number; readonly x1: number; readonly y1: number; readonly art: readonly VNode[] }
/** An image blob (raw bytes) with its MIME type. */
export interface VImage { readonly mime: string; readonly bytes: Uint8Array | undefined }

/** A document. */
export interface VDocument {
  readonly title: string;
  readonly units: string;
  readonly colorMode: string;
  readonly generator: string;
  readonly version: number;
  readonly artboards: readonly VArtboard[];
  readonly layers: readonly VNode[];
  readonly symbols: ReadonlyMap<string, VSymbol>;
  readonly patterns: ReadonlyMap<string, VPattern>;
  readonly images: ReadonlyMap<string, VImage>;
  readonly nodeCount: number;
  /** Distinct approximations and skipped features met while reading (e.g. "blend-mode:Hue"); the handle counts them. */
  readonly notes: ReadonlySet<string>;
}

/** A plain JSON object. */
export type Rec = Readonly<Record<string, unknown>>;

/** True for a JSON object (not an array, not null). */
export function isRec(v: unknown): v is Rec {
  // `Object(v) === v` is false for null and primitives (no null literal needed)
  return typeof v === "object" && Object(v) === v && !Array.isArray(v);
}

/** A finite number, else the default. */
export function num(v: unknown, d: number): number {
  return typeof v === "number" && Number.isFinite(v) ? v : d;
}

/** A string, else the default. */
export function str(v: unknown, d: string): string {
  return typeof v === "string" ? v : d;
}

/** A boolean, else the default. */
export function bool(v: unknown, d: boolean): boolean {
  return typeof v === "boolean" ? v : d;
}

/** An array, else empty. */
export function arr(v: unknown): readonly unknown[] {
  return Array.isArray(v) ? v : [];
}

/** A point written as `[x, y]` (current) or `{x, y}` (version 1 files and kurbo's own form). */
export function point(v: unknown): readonly [number, number] | undefined {
  // Both spellings of a point; anything else is not a point
  if (Array.isArray(v)) return v.length >= 2 && typeof v[0] === "number" && typeof v[1] === "number" && Number.isFinite(v[0]) && Number.isFinite(v[1]) ? [v[0], v[1]] : undefined;
  if (isRec(v) && typeof v["x"] === "number" && typeof v["y"] === "number" && Number.isFinite(v["x"]) && Number.isFinite(v["y"])) return [v["x"], v["y"]];
  return undefined;
}

/** An affine written as six numbers `[a, b, c, d, e, f]` (kurbo order, the same as the PDF matrix); identity when malformed. */
export function matrix(v: unknown): Matrix {
  // Six finite numbers or the identity
  if (Array.isArray(v) && v.length >= 6 && v.slice(0, 6).every((n) => typeof n === "number" && Number.isFinite(n))) return [v[0], v[1], v[2], v[3], v[4], v[5]] as Matrix;
  return [1, 0, 0, 1, 0, 0];
}

/** The reading state shared by every reader: the node budget and the notes. */
export interface ReadCtx { nodes: number; anchors: number; readonly notes: Set<string> }

/** Blend modes the display list draws; the others (Hue, Saturation, Color, Luminosity) become Normal with a note. */
const BLEND_NAMES: Readonly<Record<string, BlendMode>> = {
  Normal: "Normal", Multiply: "Multiply", Screen: "Screen", Overlay: "Overlay", Darken: "Darken", Lighten: "Lighten", ColorDodge: "ColorDodge",
  ColorBurn: "ColorBurn", HardLight: "HardLight", SoftLight: "SoftLight", Difference: "Difference", Exclusion: "Exclusion",
};

/** A blend mode by its serde name. */
export function readBlend(v: unknown, ctx: ReadCtx): BlendMode {
  // Unknown or non-separable modes draw as Normal and are noted once
  const name = str(v, "Normal");
  const mode = BLEND_NAMES[name];
  if (mode) return mode;
  if (name !== "Normal") ctx.notes.add(`blend-mode:${name}`);
  return "Normal";
}

/** A colour object `{model, …}` as display sRGB. */
export function readColor(v: unknown): Rgb01 {
  // The model tag picks the components; a missing component is zero, an unknown model is black
  if (!isRec(v)) return [0, 0, 0];
  // Components are clamped to the model's range when they are converted
  const c = (k: string): number => num(v[k], 0);
  switch (str(v["model"], "rgb")) {
    case "rgb": return [Math.min(1, Math.max(0, c("r"))), Math.min(1, Math.max(0, c("g"))), Math.min(1, Math.max(0, c("b")))];
    case "cmyk": return cmykToRgb(c("c"), c("m"), c("y"), c("k"));
    case "gray": return grayToRgb(c("k"));
    case "lab": return labToRgb(c("l"), c("a"), c("b"));
    default: return [0, 0, 0];
  }
}

/** The anchors of one subpath. */
function readSubPath(v: unknown, ctx: ReadCtx): VSubPath | undefined {
  // 1. A subpath is an object with an anchor list; the budget counts every anchor
  if (!isRec(v)) return undefined;
  const anchors: VAnchor[] = [];
  for (const a of arr(v["anchors"])) {
    if (ctx.anchors++ >= MAX_ANCHORS) throw new CorruptDocumentError("too many anchors");
    if (!isRec(a)) continue;
    // 2. `p` is required; a missing handle equals the point
    const p = point(a["p"]);
    if (!p) continue;
    const i = point(a["in"]) ?? p, o = point(a["out"]) ?? p;
    anchors.push({ x: p[0], y: p[1], ix: i[0], iy: i[1], ox: o[0], oy: o[1] });
  }
  return { anchors, closed: bool(v["closed"], false) };
}

/** Path data `{subpaths: […]}`. */
export function readPath(v: unknown, ctx: ReadCtx): VPath {
  // A path with no usable subpaths is empty (and draws nothing)
  if (!isRec(v)) return { subpaths: [] };
  // Subpaths without anchors are dropped
  const subpaths: VSubPath[] = [];
  for (const s of arr(v["subpaths"])) {
    const sp = readSubPath(s, ctx);
    if (sp && sp.anchors.length > 0) subpaths.push(sp);
  }
  return { subpaths };
}

/** A gradient definition. */
function readGradient(v: unknown): VGradient {
  // Stops with their own colour, opacity and midpoint; offsets are kept as written (sampling sorts them)
  const g = isRec(v) ? v : {};
  // Kind and mixing method come from their serde spellings
  const kind = str(g["kind"], "Linear").toLowerCase();
  const stops: VStop[] = [];
  for (const s of arr(g["stops"]).slice(0, 4096)) {
    if (!isRec(s)) continue;
    stops.push({ offset: num(s["offset"], 0), color: readColor(s["color"]), opacity: Math.min(1, Math.max(0, num(s["opacity"], 1))), midpoint: Math.min(0.99, Math.max(0.01, num(s["midpoint"], 0.5))) });
  }
  return { kind: kind === "radial" ? "radial" : kind === "freeform" ? "freeform" : "linear", stops, perceptual: str(g["method"], "Classic").toLowerCase() === "perceptual" };
}

/** A paint `{type, …}`. */
export function readPaint(v: unknown, ctx: ReadCtx): VPaint {
  // 1. The `type` tag decides; anything unknown paints nothing
  if (!isRec(v)) return { t: "none" };
  switch (str(v["type"], "none")) {
    case "solid": return { t: "solid", rgb: readColor(v["color"]) };
    case "gradient": {
      // 2. A gradient with its optional placement; a freeform gradient is drawn along its stops (noted)
      const gradient = readGradient(v["gradient"]);
      if (gradient.kind === "freeform") ctx.notes.add("freeform-gradient");
      const g = isRec(v["geom"]) ? v["geom"] : undefined;
      const s = g ? point(g["start"]) : undefined, e = g ? point(g["end"]) : undefined;
      const geom: VGeom | undefined = g && s && e ? { sx: s[0], sy: s[1], ex: e[0], ey: e[1], aspect: Math.max(1e-3, num(g["aspect"], 1)), focal: point(g["focal"]) } : undefined;
      return { t: "gradient", gradient, geom, angle: num(v["angle"], 0) };
    }
    case "pattern": return { t: "pattern", name: str(v["pattern"], ""), xf: matrix(v["xf"]) };
    default: return { t: "none" };
  }
}

/** The effects list of an appearance or item. */
function readEffects(v: unknown): readonly VEffect[] {
  // Each effect is `{id, params, visible}`; the params stay a plain object for the effect code to read
  const out: VEffect[] = [];
  for (const e of arr(v).slice(0, 64)) {
    if (!isRec(e) || typeof e["id"] !== "string") continue;
    out.push({ id: e["id"], params: isRec(e["params"]) ? e["params"] : {}, visible: bool(e["visible"], true) });
  }
  return out;
}

/** The enum spelled by name (`Butt`, `Round`, …) as an index into `names`, or 0. */
function enumIndex(v: unknown, names: readonly string[]): 0 | 1 | 2 {
  // Unknown spellings take the first (default) variant
  const i = names.indexOf(str(v, names[0] ?? ""));
  return (i === 1 ? 1 : i === 2 ? 2 : 0);
}

/** One appearance item. */
function readItem(v: unknown, ctx: ReadCtx): VItem | undefined {
  // 1. Items are tagged `fill` or `stroke`
  if (!isRec(v)) return undefined;
  // The base fields are shared by fills and strokes
  const kind: "fill" | "stroke" | undefined = v["kind"] === "stroke" ? "stroke" : v["kind"] === "fill" ? "fill" : undefined;
  if (!kind) return undefined;
  const base = { kind, paint: readPaint(v["paint"], ctx), opacity: Math.min(1, Math.max(0, num(v["opacity"], 1))), blend: readBlend(v["blend"], ctx), visible: bool(v["visible"], true), effects: readEffects(v["effects"]) };
  if (kind === "fill") return { ...base, stroke: undefined };
  // 2. A stroke adds its geometry settings; arrowheads, profiles and brushes are noted (drawn as a plain stroke)
  const dash = isRec(v["dash"]) ? arr(v["dash"]["pattern"]).filter((d): d is number => typeof d === "number" && Number.isFinite(d)).slice(0, 12) : [];
  const valid = dash.length > 0 && dash.every((d) => d >= 0) && dash.some((d) => d > 0);
  const plain = v["start_arrow"] === undefined && v["end_arrow"] === undefined && v["profile"] === undefined && v["brush"] === undefined;
  if (!plain) ctx.notes.add("stroke-decoration");
  const align = str(v["align"], "Center");
  const stroke: VStroke = {
    width: Math.max(0, num(v["width"], 1)), cap: enumIndex(v["cap"], ["Butt", "Round", "Square"]), join: enumIndex(v["join"], ["Miter", "Round", "Bevel"]),
    miter: Math.max(1, num(v["miter_limit"], 10)), align: align === "Inside" ? "inside" : align === "Outside" ? "outside" : "center",
    dash: valid ? dash : [], dashOffset: isRec(v["dash"]) ? num(v["dash"]["offset"], 0) : 0, plain,
  };
  return { ...base, stroke };
}

/** The appearance stack and object effects of a node. */
function readAppearance(v: unknown, ctx: ReadCtx): { readonly items: readonly VItem[]; readonly effects: readonly VEffect[] } {
  // Items in paint order (bottom first), at most 64 per object
  if (!isRec(v)) return { items: [], effects: [] };
  // Object-level effects sit beside the items
  const items: VItem[] = [];
  for (const i of arr(v["items"]).slice(0, 64)) {
    const item = readItem(i, ctx);
    if (item) items.push(item);
  }
  return { items, effects: readEffects(v["effects"]) };
}

/** Reads a list of nodes with the budget and depth guards. */
function readNodes(v: unknown, ctx: ReadCtx, depth: number): readonly VNode[] {
  // Each child that reads as a node is kept; unreadable ones are dropped
  const out: VNode[] = [];
  for (const c of arr(v)) {
    const n = readNode(c, ctx, depth);
    if (n) out.push(n);
  }
  return out;
}

/** The blend options of a blend object. */
function readBlendSpec(v: unknown, ctx: ReadCtx): VBlendSpec {
  // Spacing is externally tagged (`{steps: n}`, `{distance: d}` or the string "smoothColor"); the spine is optional path data
  const s = isRec(v) ? v : {};
  // Easing, colour shift and the optional spine
  const sp = s["spacing"];
  let spacing: VSpacing = { t: "smooth" };
  if (isRec(sp)) {
    if (typeof sp["steps"] === "number") spacing = { t: "steps", n: Math.max(1, Math.floor(num(sp["steps"], 1))) };
    else if (typeof sp["distance"] === "number") spacing = { t: "distance", d: Math.max(0.01, num(sp["distance"], 1)) };
  }
  const ease = isRec(s["ease"]) ? s["ease"] : {};
  const kind = str(ease["kind"], "in");
  return {
    spacing, alignToPath: s["orientation"] === "alignToPath",
    ease: { kind: kind === "out" ? "out" : kind === "inOut" ? "inOut" : kind === "outIn" ? "outIn" : "in", ramp: Math.min(1, Math.max(0, num(ease["ramp"], 0))) },
    colorShift: Math.min(100, Math.max(-100, num(s["colorShift"], 0))), spine: isRec(s["spine"]) ? readPath(s["spine"], ctx) : undefined,
  };
}

/** The repeat kind of a repeat object (internally tagged by `type`: `radial`, `grid`, `mirror`; fields in camelCase). */
function readRepeat(v: unknown): VRepeat | undefined {
  // The `type` tag picks the variant; its fields sit beside it
  if (!isRec(v)) return undefined;
  // Unknown variants are not repeats
  const c = point(v["center"]) ?? [0, 0];
  switch (str(v["type"], "")) {
    case "radial": return { t: "radial", instances: Math.min(1000, Math.max(1, Math.floor(num(v["instances"], 1)))), radius: num(v["radius"], 0), cx: c[0], cy: c[1], reverseOverlap: bool(v["reverseOverlap"], false), start: num(v["startAngle"], 0), end: num(v["endAngle"], 360) };
    case "grid": return { t: "grid", h: num(v["hSpacing"], 0), v: num(v["vSpacing"], 0), rows: Math.min(200, Math.max(1, Math.floor(num(v["rows"], 3)))), cols: Math.min(200, Math.max(1, Math.floor(num(v["cols"], 3)))), flipRows: bool(v["flipRows"], false), flipCols: bool(v["flipCols"], false) };
    case "mirror": return { t: "mirror", angle: num(v["angle"], 0), cx: c[0], cy: c[1] };
    default: return undefined;
  }
}

/** A gradient mesh node; a mesh whose point count does not match its size draws nothing (and is noted). */
function readMesh(v: Rec, ctx: ReadCtx): VKind {
  const rows = Math.floor(num(v["rows"], 0)), cols = Math.floor(num(v["cols"], 0));
  const list = arr(v["points"]);
  // 1. The grid must be consistent: (rows + 1) × (cols + 1) points, at most 64 patches on a side
  if (rows < 1 || cols < 1 || rows > MAX_MESH_SIDE || cols > MAX_MESH_SIDE || list.length !== (rows + 1) * (cols + 1)) { ctx.notes.add("mesh-invalid"); return { t: "other", type: "mesh", children: [] }; }
  // 2. Each point: position, colour, opacity and four handle offsets (right, left, down, up)
  const points: VMeshPoint[] = list.map((p) => {
    const q = isRec(p) ? p : {};
    // Prepare pos
    const pos = point(q["p"]) ?? [0, 0];
    const hs = arr(q["handles"]);
    return { x: pos[0], y: pos[1], color: readColor(q["color"]), opacity: Math.min(1, Math.max(0, num(q["opacity"], 1))), h: [0, 1, 2, 3].map((i) => point(hs[i]) ?? ([0, 0] as const)) };
  });
  return { t: "mesh", mesh: { rows, cols, points } };
}

/** The kind of a node (`type` tag and fields). */
function readKind(v: unknown, ctx: ReadCtx, depth: number): VKind | undefined {
  // 1. `type` names the kind; the fields are read per kind
  if (!isRec(v)) return undefined;
  // Each kind reads its own fields; children are read with the depth guard
  const type = str(v["type"], "");
  const rule = v["rule"] === "EvenOdd";
  switch (type) {
    case "layer": return { t: "layer", children: readNodes(v["children"], ctx, depth + 1), clip: bool(v["clip"], false), template: bool(v["template"], false) };
    case "group": return { t: "group", children: readNodes(v["children"], ctx, depth + 1), clip: bool(v["clip"], false) };
    case "path": return { t: "path", path: readPath(v["path"], ctx), evenOdd: rule, clipping: bool(v["clipping"], false), guide: bool(v["guide"], false) };
    case "compound": return { t: "compound", children: readNodes(v["children"], ctx, depth + 1), evenOdd: rule };
    case "text": return { t: "text", raw: v };
    case "image": return { t: "image", key: str(v["key"], ""), width: Math.max(1, num(v["width"], 1)), height: Math.max(1, num(v["height"], 1)), xf: matrix(v["xf"]) };
    case "symbolinstance": return { t: "symbol", name: str(v["symbol"], ""), xf: matrix(v["xf"]) };
    case "blend": return { t: "blend", children: readNodes(v["children"], ctx, depth + 1), spec: readBlendSpec(v["spec"], ctx) };
    case "envelope": return { t: "envelope", content: readNodes(v["content"], ctx, depth + 1), kind: isRec(v["kind"]) ? v["kind"] : {}, frame: matrix(v["frame"]) };
    case "repeat": return { t: "repeat", source: readNodes(v["source"], ctx, depth + 1), repeat: readRepeat(v["kind"]) };
    case "mesh": return readMesh(v, ctx);
    // 2. Meshes, placed documents and intertwines carry other data; their node lists (if any) are kept so the art still shows
    default: return { t: "other", type, children: readNodes(v["children"], ctx, depth + 1) };
  }
}

/** One node, or undefined when it is not a node. */
export function readNode(v: unknown, ctx: ReadCtx, depth: number): VNode | undefined {
  // 1. Guards first: the object budget and the nesting depth
  if (!isRec(v)) return undefined;
  if (depth > MAX_DEPTH) throw new CorruptDocumentError("nesting too deep");
  if (++ctx.nodes > MAX_NODES) throw new CorruptDocumentError("too many objects");
  // 2. The kind is required; the rest has defaults
  const kind = readKind(v["kind"], ctx, depth);
  if (!kind) return undefined;
  const ap = readAppearance(v["appearance"], ctx);
  const m = v["mask"];
  const mask = isRec(m) && isRec(m["art"]) ? readNode(m["art"], ctx, depth + 1) : undefined;
  return {
    id: Math.floor(num(v["id"], 0)), name: typeof v["name"] === "string" ? v["name"] : undefined, visible: bool(v["visible"], true),
    opacity: Math.min(1, Math.max(0, num(v["opacity"], 1))), blend: readBlend(v["blend"], ctx), isolate: bool(v["isolate"], false),
    items: ap.items, effects: ap.effects, mask: mask && isRec(m) ? { art: mask, clip: bool(m["clip"], true), invert: bool(m["invert"], false), disabled: bool(m["disabled"], false) } : undefined, kind,
  };
}

/** The artboards of a document. */
function readArtboards(v: unknown): readonly VArtboard[] {
  // Each artboard needs a rectangle with positive extent; the first few thousand are enough for any document
  const out: VArtboard[] = [];
  // Normalise a reversed rectangle and skip empty or absurdly large ones
  for (const a of arr(v).slice(0, MAX_ARTBOARDS)) {
    if (!isRec(a) || !isRec(a["rect"])) continue;
    const r = a["rect"];
    const x0 = num(r["x0"], 0), y0 = num(r["y0"], 0), x1 = num(r["x1"], 0), y1 = num(r["y1"], 0);
    const lo = (p: number, q: number): number => Math.min(p, q);
    const w = Math.abs(x1 - x0), h = Math.abs(y1 - y0);
    if (!(w > 0 && h > 0 && w <= MAX_ARTBOARD_SIDE && h <= MAX_ARTBOARD_SIDE)) continue;
    out.push({ id: Math.floor(num(a["id"], out.length + 1)), name: str(a["name"], `Artboard ${out.length + 1}`), x0: lo(x0, x1), y0: lo(y0, y1), x1: Math.max(x0, x1), y1: Math.max(y0, y1), color: a["color"] === undefined ? undefined : readColor(a["color"]) });
  }
  return out;
}

/** Builds the document model from the parsed JSON header object (`format`, `version`, `document`, `images`). */
export function readDocument(root: Rec, images: ReadonlyMap<string, VImage>): VDocument {
  // 1. The document object is required
  const d = root["document"];
  if (!isRec(d)) throw new CorruptDocumentError("no document");
  const ctx: ReadCtx = { nodes: 0, anchors: 0, notes: new Set() };
  // 2. Layers are the top-level nodes
  const layers = readNodes(d["layers"], ctx, 0);
  const artboards = readArtboards(d["artboards"]);
  // 3. Symbols and patterns, by name
  const symbols = new Map<string, VSymbol>();
  for (const s of arr(d["symbols"]).slice(0, 10_000)) {
    if (!isRec(s) || typeof s["name"] !== "string") continue;
    const art = readNode(s["art"], ctx, 1);
    if (art) symbols.set(s["name"], { name: s["name"], art });
  }
  const patterns = new Map<string, VPattern>();
  for (const p of arr(d["patterns"]).slice(0, 10_000)) {
    if (!isRec(p) || typeof p["name"] !== "string" || !isRec(p["tile"])) continue;
    const t = p["tile"];
    patterns.set(p["name"], { name: p["name"], x0: num(t["x0"], 0), y0: num(t["y0"], 0), x1: num(t["x1"], 0), y1: num(t["y1"], 0), art: readNodes(p["art"], ctx, 1) });
  }
  return {
    title: str(d["title"], ""), units: str(d["units"], "Points"), colorMode: str(d["color_mode"], "Rgb"), generator: str(root["generator"], ""), version: num(root["version"], 0),
    artboards, layers, symbols, patterns, images, nodeCount: ctx.nodes, notes: ctx.notes,
  };
}
