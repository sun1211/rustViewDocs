// The read model of a FigCraft document: what the viewer draws, built by total readers over the parsed `document.json`. A wrong-typed or missing field
// takes its default and never throws; only a document without the required structure is rejected (CorruptDocumentError). Positions, sizes, instance
// children and variable-resolved paints are stored in the file, so no layout or variable logic is needed here.
// Engine: $FIGCRAFT doc (Document, Node, NodeKind, Paint, Effect, StrokeProps, Corners, TextStyle, VectorNetwork), format (document.json).

import { CorruptDocumentError } from "@viewdocs/core";
import type { BlendMode } from "../pdf/display.js";
import type { Matrix, PdfPath } from "../pdf/geometry.js";
import { arr, bool, isRec, num, point, str, type Rec } from "../vector/model.js";

/** Most nodes one document may hold (the reference opens 900 000-layer files; a viewer draws a screen at a time). */
export const MAX_NODES = 200_000;
/** Deepest nesting of the node tree walked when drawing. */
export const MAX_DEPTH = 64;
/** Most vertices and segments in one vector network. */
export const MAX_NETWORK = 100_000;

/** Straight-alpha colour, components 0..1. */
export interface DColor { readonly r: number; readonly g: number; readonly b: number; readonly a: number }

/** A paint of a fill or stroke. */
export type DPaint =
  | { readonly t: "solid"; readonly color: DColor; readonly opacity: number; readonly blend: BlendMode }
  | { readonly t: "gradient"; readonly kind: "linear" | "radial" | "angular" | "diamond"; readonly stops: readonly { readonly pos: number; readonly color: DColor }[]; readonly from: readonly [number, number]; readonly to: readonly [number, number]; readonly width: readonly [number, number]; readonly opacity: number; readonly blend: BlendMode }
  | { readonly t: "image"; readonly hash: string; readonly mode: string; readonly opacity: number; readonly blend: BlendMode };

/** Stroke settings of a node. */
export interface DStroke {
  readonly weight: number;
  readonly align: "inside" | "center" | "outside";
  readonly sides: readonly [number, number, number, number] | undefined;
  readonly capStart: string;
  readonly capEnd: string;
  readonly join: "miter" | "round" | "bevel";
  readonly miter: number;
  readonly dashes: readonly number[];
}

/** An effect of a node. */
export type DEffect =
  | { readonly t: "dropShadow" | "innerShadow"; readonly color: DColor; readonly dx: number; readonly dy: number; readonly radius: number; readonly spread: number; readonly blend: BlendMode; readonly showBehind: boolean }
  | { readonly t: "layerBlur" | "backgroundBlur"; readonly radius: number }
  | { readonly t: "glass"; readonly frost: number }
  | { readonly t: "other"; readonly type: string };

/** A vector network. */
export interface DNetwork {
  readonly vertices: readonly { readonly x: number; readonly y: number }[];
  readonly segments: readonly { readonly a: number; readonly b: number; readonly ta: readonly [number, number]; readonly tb: readonly [number, number] }[];
  readonly regions: readonly { readonly loops: readonly (readonly number[])[]; readonly evenOdd: boolean }[];
}

/** An outline stored in the file, in node space: Figma files carry the resolved shape of every layer (and of every glyph), so none is rebuilt. */
export interface DPath { readonly path: PdfPath; readonly evenOdd: boolean }

/** A line of stored text for search, copy and selection: its text and its box in node space, with the left edge of each UTF-16 unit and the right edge of the last. */
export interface DStoredLine { readonly text: string; readonly x: number; readonly y: number; readonly w: number; readonly h: number; readonly edges: readonly number[] }

/** Text as the file laid it out: glyph outlines in node space, grouped by the paints they take (`undefined`: the node's own fills), and the lines. */
export interface DStoredText {
  readonly parts: readonly { readonly path: PdfPath; readonly fills: readonly DPaint[] | undefined }[];
  readonly lines: readonly DStoredLine[];
}

/** A text node's content and style. */
export interface DText {
  readonly characters: string;
  readonly family: string;
  readonly weightName: string;
  readonly size: number;
  /** Line height: a unit and a value (`percent`, `pixels`, or `auto` with value 0). */
  readonly lineHeight: { readonly unit: string; readonly value: number };
  readonly letterSpacing: { readonly unit: string; readonly value: number };
  readonly decoration: string;
  readonly textCase: string;
  readonly alignH: "left" | "center" | "right" | "justified";
  readonly alignV: "top" | "center" | "bottom";
  readonly autoResize: string;
  /** The layout the file saved with the text (Figma files); drawn as it is, with no font involved. */
  readonly stored: DStoredText | undefined;
}

/** One node of the scene. */
export interface DNode {
  readonly id: number;
  readonly name: string;
  readonly type: string;
  readonly children: readonly number[];
  readonly visible: boolean;
  readonly opacity: number;
  readonly blend: BlendMode;
  readonly isMask: boolean;
  readonly clip: boolean;
  readonly transform: Matrix;
  readonly width: number;
  readonly height: number;
  readonly fills: readonly DPaint[];
  readonly strokes: readonly DPaint[];
  readonly stroke: DStroke;
  readonly effects: readonly DEffect[];
  readonly radii: readonly [number, number, number, number];
  readonly smoothing: number;
  /** Ellipse arc: start angle, sweep and inner ratio (radians, ratio 0..1). */
  readonly arc: readonly [number, number, number];
  /** Star and polygon: point count and the inner radius ratio (1 for a polygon). */
  readonly points: readonly [number, number];
  readonly network: DNetwork | undefined;
  /** Stored fill outlines (Figma files): when present they are the shape. Stored stroke outlines are filled with the stroke paints instead of stroking a path. */
  readonly fillPaths: readonly DPath[] | undefined;
  readonly strokePaths: readonly DPath[] | undefined;
  readonly op: "union" | "subtract" | "intersect" | "exclude";
  readonly text: DText | undefined;
  /** A page's canvas colour. */
  readonly background: DColor | undefined;
}

/** Where nodes come from: a table, or (Figma files) a source that makes a node when it is first asked for. */
export interface NodeSource { get(id: number): DNode | undefined }

/** A document. */
export interface DDocument {
  /** The file format the document was read from. */
  readonly source: "figcraft" | "fig";
  readonly name: string;
  readonly version: number;
  /** Ids of the document's pages (canvases), in order. */
  readonly pages: readonly number[];
  readonly nodes: NodeSource;
  /** Image bytes by hash, read when first asked (the archive's `images/<hash>` members). */
  readonly image: (hash: string) => Uint8Array | undefined;
  readonly nodeCount: number;
  /** Distinct approximations and skipped features met while reading. */
  readonly notes: ReadonlySet<string>;
}

const BLENDS: Readonly<Record<string, BlendMode>> = {
  normal: "Normal", multiply: "Multiply", screen: "Screen", overlay: "Overlay", darken: "Darken", lighten: "Lighten", colorDodge: "ColorDodge", color_dodge: "ColorDodge",
  colorBurn: "ColorBurn", color_burn: "ColorBurn", hardLight: "HardLight", hard_light: "HardLight", softLight: "SoftLight", soft_light: "SoftLight", difference: "Difference", exclusion: "Exclusion",
};

/** A blend mode name; unsupported ones (hue, saturation, colour, luminosity, pass-through) draw as Normal and are noted. */
function readBlend(v: unknown, notes: Set<string>): BlendMode {
  // Absent and "normal" are plain; the non-separable modes are noted
  const name = str(v, "normal");
  const b = BLENDS[name];
  if (b) return b;
  if (name !== "passThrough" && name !== "pass_through") notes.add(`blend-mode:${name}`);
  return "Normal";
}

/** A colour object `{r, g, b, a}` (components 0..1). */
function readColor(v: unknown): DColor {
  // Missing components: black, opaque
  const c = isRec(v) ? v : {};
  const q = (x: unknown, d: number): number => Math.min(1, Math.max(0, num(x, d)));
  return { r: q(c["r"], 0), g: q(c["g"], 0), b: q(c["b"], 0), a: q(c["a"], 1) };
}

/** A pair of numbers `[x, y]`. */
function pair(v: unknown, d: readonly [number, number]): readonly [number, number] {
  return point(v) ?? d;
}

/** One paint, or undefined when it is of a kind that does not paint (hidden paints are kept: the caller skips them). */
function readPaint(v: unknown, notes: Set<string>): DPaint | undefined {
  // The `type` tag decides; invisible paints are dropped here
  if (!isRec(v) || !bool(v["visible"], true)) return undefined;
  const opacity = Math.min(1, Math.max(0, num(v["opacity"], 1)));
  const blend = readBlend(v["blend"], notes);
  switch (str(v["type"], "")) {
    case "solid": return { t: "solid", color: readColor(v["color"]), opacity, blend };
    case "gradient": {
      // Stops with positions and colours; handles in the node's unit box
      const k = str(v["kind"], "linear");
      const kind = k === "radial" || k === "angular" || k === "diamond" ? k : "linear";
      const stops = arr(v["stops"]).slice(0, 512).filter(isRec).map((s) => ({ pos: num(s["position"], 0), color: readColor(s["color"]) }));
      return { t: "gradient", kind, stops, from: pair(v["from"], [0.5, 0]), to: pair(v["to"], [0.5, 1]), width: pair(v["width"], [0, 0]), opacity, blend };
    }
    case "image": return { t: "image", hash: str(v["image"], ""), mode: str(v["scale_mode"], "fill"), opacity, blend };
    default: notes.add(`paint:${str(v["type"], "unknown")}`); return undefined;
  }
}

/** A list of paints. */
function readPaints(v: unknown, notes: Set<string>): readonly DPaint[] {
  // At most 64 per node; paints that cannot be read are dropped
  const out: DPaint[] = [];
  for (const p of arr(v).slice(0, 64)) { const r = readPaint(p, notes); if (r) out.push(r); }
  return out;
}

/** The stroke settings of a node. */
function readStroke(v: unknown): DStroke {
  const s = isRec(v) ? v : {};
  // Prepare sides
  const sides = arr(s["sides"]);
  // Prepare j
  const j = str(s["join"], "miter");
  return {
    weight: Math.max(0, num(s["weight"], 1)), align: str(s["align"], "inside") === "center" ? "center" : str(s["align"], "inside") === "outside" ? "outside" : "inside",
    sides: sides.length >= 4 ? [Math.max(0, num(sides[0], 0)), Math.max(0, num(sides[1], 0)), Math.max(0, num(sides[2], 0)), Math.max(0, num(sides[3], 0))] : undefined,
    capStart: str(s["cap_start"], "none"), capEnd: str(s["cap_end"], "none"), join: j === "round" ? "round" : j === "bevel" ? "bevel" : "miter",
    miter: Math.max(1, num(s["miter_limit"], 4)), dashes: arr(s["dashes"]).filter((d): d is number => typeof d === "number" && Number.isFinite(d) && d >= 0).slice(0, 12),
  };
}

/** The effects of a node. */
function readEffects(v: unknown, notes: Set<string>): readonly DEffect[] {
  const out: DEffect[] = [];
  // Walk arr(v in turn
  for (const e of arr(v).slice(0, 32)) {
    if (!isRec(e) || !bool(e["visible"], true)) continue;
    const type = str(e["type"], "");
    const off = pair(e["offset"], [0, 0]);
    if (type === "dropShadow" || type === "innerShadow") out.push({ t: type, color: readColor(e["color"]), dx: off[0], dy: off[1], radius: Math.max(0, num(e["radius"], 0)), spread: num(e["spread"], 0), blend: readBlend(e["blend"], notes), showBehind: bool(e["show_behind"], false) });
    else if (type === "layerBlur" || type === "backgroundBlur") { out.push({ t: type, radius: Math.max(0, num(e["radius"], 0)) }); if (str(e["blur_type"], "uniform") !== "uniform") notes.add("progressive-blur"); }
    else if (type === "glass") { out.push({ t: "glass", frost: Math.max(0, num(e["frost"], 0)) }); notes.add("effect:glass"); }
    else { out.push({ t: "other", type }); notes.add(`effect:${type}`); }
  }
  // The result of the steps above
  return out;
}

/** A vector network. */
function readNetwork(v: unknown): DNetwork | undefined {
  if (!isRec(v)) return undefined;
  // Vertices, segments (tangents relative to their vertices) and the stored fill regions; counts are capped
  const vertices = arr(v["vertices"]).slice(0, MAX_NETWORK).map((p) => (isRec(p) ? { x: num(p["x"], 0), y: num(p["y"], 0) } : { x: 0, y: 0 }));
  const segments = arr(v["segments"]).slice(0, MAX_NETWORK).filter(isRec).map((s) => ({ a: Math.floor(num(s["a"], 0)), b: Math.floor(num(s["b"], 0)), ta: pair(s["ta"], [0, 0]), tb: pair(s["tb"], [0, 0]) }));
  const regions = arr(v["regions"]).slice(0, MAX_NETWORK).filter(isRec).map((r) => ({ loops: arr(r["loops"]).slice(0, 1024).map((l) => arr(l).slice(0, MAX_NETWORK).map((i) => Math.floor(num(i, -1)))), evenOdd: str(r["winding"], "nonZero") === "evenOdd" }));
  return { vertices, segments, regions };
}

/** The text content and style of a text node. */
function readText(n: Rec): DText {
  const st = isRec(n["style"]) ? n["style"] : {};
  // Prepare unit
  const unit = (v: unknown, d: string): { readonly unit: string; readonly value: number } => (isRec(v) ? { unit: str(v["unit"], d), value: num(v["value"], 0) } : { unit: d, value: 0 });
  // Prepare h
  const h = str(n["align_h"], "left").toLowerCase(), vv = str(n["align_v"], "top").toLowerCase();
  return {
    characters: str(n["characters"], "").slice(0, 100_000), family: str(st["font_family"], "Inter"), weightName: str(st["font_style"], "Regular"),
    size: Math.min(1000, Math.max(0.1, num(st["font_size"], 14))), lineHeight: unit(st["line_height"], "auto"), letterSpacing: unit(st["letter_spacing"], "percent"),
    decoration: str(st["decoration"], "none"), textCase: str(st["case"], "original"), alignH: h === "center" ? "center" : h === "right" ? "right" : h.startsWith("just") ? "justified" : "left",
    alignV: vv === "center" || vv === "middle" ? "center" : vv === "bottom" ? "bottom" : "top", autoResize: str(n["auto_resize"], "none"), stored: undefined,
  };
}

/** One node, or undefined when the entry is not a node. */
function readNode(key: string, v: unknown, notes: Set<string>): DNode | undefined {
  if (!isRec(v)) return undefined;
  // Prepare id
  const id = Math.floor(num(v["id"], Number(key)));
  if (!Number.isFinite(id)) return undefined;
  const tf = arr(v["transform"]);
  // Prepare transform
  const transform: Matrix = tf.length >= 6 && tf.slice(0, 6).every((x) => typeof x === "number" && Number.isFinite(x)) ? (tf.slice(0, 6) as unknown as Matrix) : [1, 0, 0, 1, 0, 0];
  const c = isRec(v["corners"]) ? v["corners"] : {};
  const r = arr(c["radii"]);
  const rad = (i: number): number => Math.max(0, num(r[i], 0));
  // Prepare type
  const type = str(v["type"], "");
  const bg = isRec(v["background"]) ? readColor(v["background"]) : undefined;
  const op = str(v["op"], "union");
  return {
    id, name: str(v["name"], ""), type, children: arr(v["children"]).map((x) => Math.floor(num(x, -1))).filter((x) => x >= 0).slice(0, 100_000), visible: bool(v["visible"], true),
    opacity: Math.min(1, Math.max(0, num(v["opacity"], 1))), blend: readBlend(v["blend"], notes), isMask: bool(v["is_mask"], false), clip: bool(v["clip"], false), transform,
    width: Math.max(0, Math.min(1e6, num(v["width"], 0))), height: Math.max(0, Math.min(1e6, num(v["height"], 0))), fills: readPaints(v["fills"], notes), strokes: readPaints(v["strokes"], notes),
    stroke: readStroke(v["stroke"]), effects: readEffects(v["effects"], notes), radii: [rad(0), rad(1), rad(2), rad(3)], smoothing: num(c["smoothing"], 0),
    arc: [num(v["start"], 0), num(v["sweep"], Math.PI * 2), Math.min(1, Math.max(0, num(v["inner"], 0)))], points: [Math.min(120, Math.max(3, Math.floor(num(v["count"], 5)))), type === "star" ? Math.min(1, Math.max(0.001, num(v["inner_ratio"], 0.5))) : 1],
    network: type === "vector" ? readNetwork(v["network"]) : undefined, fillPaths: undefined, strokePaths: undefined, op: op === "subtract" || op === "intersect" || op === "exclude" ? op : "union", text: type === "text" ? readText(v) : undefined, background: bg,
  };
}

/** Builds the document from the parsed `document.json` object; `image` reads an image member by hash. */
export function readDocument(root: Rec, image: (hash: string) => Uint8Array | undefined): DDocument {
  // 1. The node table is required
  const table = root["nodes"];
  if (!isRec(table)) throw new CorruptDocumentError("no nodes");
  const keys = Object.keys(table);
  if (keys.length > MAX_NODES) throw new CorruptDocumentError("too many nodes");
  const notes = new Set<string>();
  const nodes = new Map<number, DNode>();
  for (const k of keys) { const n = readNode(k, table[k], notes); if (n) nodes.set(n.id, n); }
  // 2. The pages (canvases): the listed ids that are page nodes
  const pages = arr(root["pages"]).map((x) => Math.floor(num(x, -1))).filter((id) => nodes.get(id)?.type === "page").slice(0, 10_000);
  return { source: "figcraft", name: str(root["name"], ""), version: num(root["version"], 0), pages, nodes, image, nodeCount: nodes.size, notes };
}
