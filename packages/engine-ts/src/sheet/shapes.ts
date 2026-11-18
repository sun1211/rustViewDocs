// Worksheet drawing shapes (xdr:sp, xdr:cxnSp, xdr:grpSp): text boxes, arrows, callouts, connectors. They are parsed into
// plain specs when the sheet loads and turned into toolkit-free drawing primitives (like charts) when the objects are asked for.

import type { DrawFont, DrawItem, Drawing } from "@viewdocs/core";
import { attr, kid, kids, numAttr, path, textOf, type XNode } from "../package/xml.js";
import { colorOf, lineOf, type Theme } from "../slides/theme.js";
import { ELLIPSE, LINES, POLY, ROUND, ellipsePath, polyPath } from "../slides/shapes.js";
import { heuristicWidth } from "../fonts/font-db.js";
import { connectorGeo, presetParts, type Adjusts } from "./geometry.js";
import { isMetafileMime, metafilePrimitives } from "./metafile-draw.js";

/** Most shapes read from one sheet; the rest are dropped (a hostile drawing could hold millions). */
export const MAX_SHAPES_PER_SHEET = 2000;
/** Deepest group nesting that is followed. */
const MAX_GROUP_DEPTH = 8;
/** Most characters of text kept per shape. */
const MAX_SHAPE_TEXT = 20_000;
/** EMU per CSS pixel. */
const EMU_PER_PX = 9525;
/** CSS pixels per typographic point. */
const PX_PER_PT = 96 / 72;
/** Margin around a shape's drawing so strokes and arrowheads on its edge are not cut off by the image bounds. */
export const SHAPE_PAD = 4;
/** Excel's default text size (11 pt) in px, used when a run gives none. */
const DEFAULT_TEXT_PX = 11 * PX_PER_PT;
/** Line height as a multiple of the font size. */
const LINE_HEIGHT = 1.2;

/** A position and size as fractions of the anchor rectangle (the whole anchor is 0,0,1,1). */
interface Box { readonly x: number; readonly y: number; readonly w: number; readonly h: number }

/** One run of same-styled text. */
export interface ShapeRun { readonly text: string; readonly font: DrawFont; readonly color: string }
/** One paragraph of runs; `size` is the line height basis for empty paragraphs. */
export interface ShapePara { readonly algn: "l" | "ctr" | "r"; readonly runs: readonly ShapeRun[]; readonly size: number; readonly lineBreaks: readonly number[] }

/** A parsed shape, still independent of the final pixel size of its anchor. */
export interface ShapeSpec {
  readonly prst: string;
  readonly box: Box;
  /** Own size in EMU, used only to size shapes rotated by an angle that is not a multiple of 90°. */
  readonly ext?: { readonly cx: number; readonly cy: number };
  readonly rot: number;
  readonly flipH: boolean;
  readonly flipV: boolean;
  /** Adjust values by name as stated in the file (corner radius, pointer position, connector bend ...). */
  readonly adjs: Adjusts;
  /** A picture drawn in the box (rotated, flipped or cropped pictures, and pictures inside groups). */
  readonly pic?: { readonly mime: string; readonly bytes: Uint8Array; readonly crop?: { readonly l: number; readonly t: number; readonly r: number; readonly b: number } };
  readonly fill?: string;
  readonly stroke?: string;
  readonly strokeWidth: number;
  readonly dash: boolean;
  readonly head: boolean;
  readonly tail: boolean;
  /** True for straight connectors and lines, drawn corner to corner. */
  readonly isLine: boolean;
  readonly paras: readonly ShapePara[];
  readonly vAnchor: "t" | "ctr" | "b";
  readonly wrap: boolean;
  /** Whether text past the bottom edge is cut off (vertOverflow="clip"). */
  readonly clip: boolean;
  readonly insets: { readonly l: number; readonly t: number; readonly r: number; readonly b: number };
}

/** The slide-engine theme for a workbook's scheme colours (dk1, lt1, dk2, lt2, accent1-6, hlink, folHlink). */
export function themeFromColors(colors: readonly string[]): Theme {
  // Scheme slot names in the order the workbook theme lists them
  const names = ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];
  const map: Record<string, string> = {};
  names.forEach((n, i) => { map[n] = colors[i] ?? "#000000"; });
  // bg1/tx1/bg2/tx2 are the usual aliases of the light and dark slots
  return { colors: map, major: "Calibri Light", minor: "Calibri", clrMap: { bg1: "lt1", tx1: "dk1", bg2: "lt2", tx2: "dk2" } };
}

/** Counts shapes taken from one sheet against {@link MAX_SHAPES_PER_SHEET}. */
export interface ShapeBudget { left: number }

/** Reads an xfrm's rotation (degrees), flips, offset and size; every value is optional in the file. */
function readXfrm(x: XNode | undefined): { rot: number; flipH: boolean; flipV: boolean; off?: { x: number; y: number }; ext?: { cx: number; cy: number } } {
  // Offset and extent are optional children; absent ones stay absent so callers can tell
  const off = kid(x, "off"), ext = kid(x, "ext");
  // Flip flags are "1" when set
  return {
    // Rotation is in 60000ths of a degree
    rot: (numAttr(x, "rot") ?? 0) / 60000,
    flipH: attr(x, "flipH") === "1",
    flipV: attr(x, "flipV") === "1",
    ...(off ? { off: { x: numAttr(off, "x") ?? 0, y: numAttr(off, "y") ?? 0 } } : {}),
    ...(ext ? { ext: { cx: numAttr(ext, "cx") ?? 0, cy: numAttr(ext, "cy") ?? 0 } } : {}),
  };
}

/** A shape's box inside its parent: a group maps its children from its child space to its own box. */
function childBox(xf: ReturnType<typeof readXfrm>, frame: Box, space: { chOff: { x: number; y: number }; chExt: { cx: number; cy: number } } | undefined): Box {
  // Without a group around it the shape fills the anchor (the anchor already encodes its position)
  if (!space || !xf.off || !xf.ext) return frame;
  // A zero-sized child space would divide by zero; treat it as the unit
  const sx = space.chExt.cx || 1, sy = space.chExt.cy || 1;
  return {
    x: frame.x + frame.w * ((xf.off.x - space.chOff.x) / sx),
    y: frame.y + frame.h * ((xf.off.y - space.chOff.y) / sy),
    w: frame.w * (xf.ext.cx / sx),
    h: frame.h * (xf.ext.cy / sy),
  };
}

/** Text of a shape: paragraphs of styled runs plus the box settings that place them. */
function readText(tx: XNode, theme: Theme, defaultColor: string): { paras: ShapePara[]; vAnchor: "t" | "ctr" | "b"; wrap: boolean; clip: boolean; insets: ShapeSpec["insets"] } {
  const body = kid(tx, "bodyPr");
  // Insets default to 0.1" left/right and 0.05" top/bottom
  const ins = (n: string, d: number): number => (numAttr(body, n) ?? d) / EMU_PER_PX;
  const paras: ShapePara[] = [];
  let chars = 0;
  for (const p of kids(tx, "p")) {
    const runs: ShapeRun[] = [];
    // Run indexes after which a line break (a:br) forces a new line
    const lineBreaks: number[] = [];
    for (const r of kids(p)) {
      // Plain runs and fields (dates, page numbers) carry their text in a:t; a:br is a forced break
      if (r.name === "br") { lineBreaks.push(runs.length); continue; }
      if (r.name !== "r" && r.name !== "fld") continue;
      const text = textOf(kid(r, "t"));
      // Stop collecting once the per-shape text cap is reached
      if (!text || chars >= MAX_SHAPE_TEXT) continue;
      chars += text.length;
      const rPr = kid(r, "rPr");
      // Size is in hundredths of a point
      const size = numAttr(rPr, "sz") ? numAttr(rPr, "sz")! / 100 * PX_PER_PT : DEFAULT_TEXT_PX;
      const face = attr(kid(rPr, "latin"), "typeface");
      // "+mn-lt" and friends name theme fonts; those and missing faces use the workbook's default face
      const family = face && !face.startsWith("+") ? face : theme.minor;
      runs.push({ text, font: { family, size, bold: attr(rPr, "b") === "1", italic: attr(rPr, "i") === "1" }, color: colorOf(kid(rPr, "solidFill"), theme) ?? defaultColor });
    }
    const algn = attr(kid(p, "pPr"), "algn");
    const endSz = numAttr(kid(p, "endParaRPr"), "sz");
    paras.push({ algn: algn === "ctr" ? "ctr" : algn === "r" ? "r" : "l", runs, lineBreaks, size: endSz ? endSz / 100 * PX_PER_PT : DEFAULT_TEXT_PX });
  }
  const va = attr(body, "anchor");
  return {
    paras,
    vAnchor: va === "ctr" ? "ctr" : va === "b" ? "b" : "t",
    wrap: attr(body, "wrap") !== "none",
    clip: attr(body, "vertOverflow") === "clip",
    insets: { l: ins("lIns", 91440), t: ins("tIns", 45720), r: ins("rIns", 91440), b: ins("bIns", 45720) },
  };
}

/** One sp or cxnSp element as a spec (undefined when it is hidden). */
function readShape(sp: XNode, box: Box, theme: Theme): ShapeSpec | undefined {
  const spPr = kid(sp, "spPr");
  const cNvPr = path(sp, "nvSpPr", "cNvPr") ?? path(sp, "nvCxnSpPr", "cNvPr");
  // Hidden shapes are not drawn
  if (attr(cNvPr, "hidden") === "1") return undefined;
  const xf = readXfrm(kid(spPr, "xfrm"));
  const prst = attr(kid(spPr, "prstGeom"), "prst") ?? (kid(spPr, "custGeom") ? "custGeom" : "rect");
  // The style block supplies fill, line and text colours the shape does not state itself
  const style = kid(sp, "style");
  const fillRef = colorOf(kid(style, "fillRef"), theme), lnRef = colorOf(kid(style, "lnRef"), theme), fontRef = colorOf(kid(style, "fontRef"), theme);
  // Fill: the first explicit fill element decides; otherwise the style's fill reference when it is used (idx > 0)
  let fill: string | undefined;
  const fillEl = kids(spPr).find((k) => ["noFill", "solidFill", "gradFill", "pattFill", "blipFill"].includes(k.name));
  if (fillEl?.name === "solidFill") fill = colorOf(fillEl, theme);
  // Gradients and patterns are flattened to their first stop colour; pictures and "no fill" leave the shape unfilled
  else if (fillEl?.name === "gradFill") fill = colorOf(kids(kid(fillEl, "gsLst"), "gs")[0], theme);
  else if (fillEl?.name === "pattFill") fill = colorOf(kid(fillEl, "fgClr"), theme);
  else if (!fillEl && (numAttr(kid(style, "fillRef"), "idx") ?? 0) > 0) fill = fillRef;
  // Line: explicit outline, else the style's line reference when it is used
  const ln = lineOf(spPr, theme, lnRef);
  const stroke = ln ? (ln.none ? undefined : ln.color ?? lnRef) : (numAttr(kid(style, "lnRef"), "idx") ?? 0) > 0 ? lnRef : undefined;
  const tx = kid(sp, "txBody");
  const text = tx ? readText(tx, theme, fontRef ?? "#000000") : undefined;
  // Adjust values: each guide is named ("adj1") with a formula "val N"
  const adjs: Record<string, number> = {};
  for (const gd of kids(kid(kid(spPr, "prstGeom"), "avLst"), "gd")) {
    const m = /val\s+(-?\d+)/.exec(attr(gd, "fmla") ?? ""), name = attr(gd, "name");
    if (m && name) adjs[name] = Number(m[1]);
  }
  return {
    prst, box, rot: xf.rot, flipH: xf.flipH, flipV: xf.flipV, adjs,
    ...(xf.ext ? { ext: xf.ext } : {}),
    ...(fill ? { fill } : {}),
    ...(stroke ? { stroke } : {}),
    // Widths are in points; default 1 pt
    strokeWidth: (ln?.width ?? 1) * PX_PER_PT,
    dash: ln?.dash ?? false, head: !!ln?.head, tail: !!ln?.tail,
    // Connectors and lines (including elbow and curved kinds) are drawn as strokes, not filled shapes
    isLine: sp.name === "cxnSp" || LINES.has(prst) || /^(bent|curved)Connector\d$/.test(prst),
    paras: text?.paras ?? [], vAnchor: text?.vAnchor ?? "t", wrap: text?.wrap ?? true, clip: text?.clip ?? true,
    insets: text?.insets ?? { l: 0, t: 0, r: 0, b: 0 },
  };
}

/** Loads a picture part by relationship id (undefined when it is missing, external or not an image). */
export type PicLoader = (rid: string | undefined) => { readonly mime: string; readonly bytes: Uint8Array } | undefined;

/** Whether a picture needs the drawing path: rotated, flipped or cropped (plain pictures take the faster image path). */
export function pictureNeedsDrawing(pic: XNode): boolean {
  const xf = readXfrm(path(pic, "spPr", "xfrm"));
  const sr = path(pic, "blipFill", "srcRect");
  // Any non-zero crop edge counts
  const cropped = ["l", "t", "r", "b"].some((k) => (numAttr(sr, k) ?? 0) !== 0);
  return xf.rot !== 0 || xf.flipH || xf.flipV || cropped;
}

/** One pic element as a spec (undefined when hidden or its image cannot be loaded). */
function readPic(pic: XNode, box: Box, theme: Theme, load: PicLoader): ShapeSpec | undefined {
  if (attr(path(pic, "nvPicPr", "cNvPr"), "hidden") === "1") return undefined;
  const spPr = kid(pic, "spPr");
  const xf = readXfrm(kid(spPr, "xfrm"));
  const img = load(attr(path(pic, "blipFill", "blip"), "embed"));
  // A picture whose part is missing, external or not an image is not drawn
  if (!img) return undefined;
  // Crop edges are in 100000ths of the picture's width/height
  const sr = path(pic, "blipFill", "srcRect");
  const edge = (k: string): number => (numAttr(sr, k) ?? 0) / 100000;
  const crop = { l: edge("l"), t: edge("t"), r: edge("r"), b: edge("b") };
  // A picture outline is drawn only when the file states one
  const ln = lineOf(spPr, theme);
  const stroke = ln && !ln.none ? ln.color : undefined;
  return {
    prst: "rect", box, rot: xf.rot, flipH: xf.flipH, flipV: xf.flipV, adjs: {},
    ...(xf.ext ? { ext: xf.ext } : {}),
    pic: { mime: img.mime, bytes: img.bytes, crop },
    ...(stroke ? { stroke } : {}),
    strokeWidth: (ln?.width ?? 1) * PX_PER_PT, dash: ln?.dash ?? false, head: false, tail: false, isLine: false,
    paras: [], vAnchor: "t", wrap: true, clip: true, insets: { l: 0, t: 0, r: 0, b: 0 },
  };
}

/** All shapes inside one drawing anchor (groups are flattened), at most the remaining budget. */
export function parseAnchoredShapes(anchor: XNode, theme: Theme, budget: ShapeBudget, load: PicLoader): ShapeSpec[] {
  const out: ShapeSpec[] = [];
  // Depth-first walk with an explicit stack so nesting depth cannot overflow the call stack
  type Item = { node: XNode; frame: Box; space?: { chOff: { x: number; y: number }; chExt: { cx: number; cy: number } }; depth: number };
  const stack: Item[] = kids(anchor).reverse().map((node) => ({ node, frame: { x: 0, y: 0, w: 1, h: 1 }, depth: 0 }));
  while (stack.length && budget.left > 0) {
    const { node, frame, space, depth } = stack.pop()!;
    if (node.name === "sp" || node.name === "cxnSp") {
      // A shape inside a group is placed by the group's child space
      const spec = readShape(node, childBox(readXfrm(path(node, "spPr", "xfrm")), frame, space), theme);
      if (spec) { out.push(spec); budget.left--; }
    } else if (node.name === "pic") {
      // Pictures take part in groups and carry their own rotation, flips and crop
      const spec = readPic(node, childBox(readXfrm(path(node, "spPr", "xfrm")), frame, space), theme, load);
      if (spec) { out.push(spec); budget.left--; }
    } else if (node.name === "grpSp" && depth < MAX_GROUP_DEPTH) {
      // A group maps its children from (chOff, chExt) onto its own box
      const gx = path(node, "grpSpPr", "xfrm");
      const own = childBox(readXfrm(gx), frame, space);
      const ch = { chOff: { x: numAttr(kid(gx, "chOff"), "x") ?? 0, y: numAttr(kid(gx, "chOff"), "y") ?? 0 }, chExt: { cx: numAttr(kid(gx, "chExt"), "cx") ?? 0, cy: numAttr(kid(gx, "chExt"), "cy") ?? 0 } };
      // Children are pushed in reverse so they come off the stack in document (z) order
      for (const c of kids(node).reverse()) stack.push({ node: c, frame: own, space: ch, depth: depth + 1 });
    }
  }
  return out;
}

/** A filled-triangle arrowhead at (x1, y1) for a line running from (x0, y0). */
function arrowHead(x0: number, y0: number, x1: number, y1: number, w: number): string {
  const len = Math.hypot(x1 - x0, y1 - y0) || 1, ux = (x1 - x0) / len, uy = (y1 - y0) / len;
  // Head size scales with the line width (Office "medium" is about 3x the width), at least 5 px
  const s = Math.max(5, w * 3), bx = x1 - ux * s, by = y1 - uy * s;
  const n = (v: number): number => Math.round(v * 100) / 100;
  return `M${n(x1)} ${n(y1)} L${n(bx - uy * s * 0.5)} ${n(by + ux * s * 0.5)} L${n(bx + uy * s * 0.5)} ${n(by - ux * s * 0.5)} Z`;
}

/** A piece of one line of text: consecutive tokens of the same run are merged. */
interface Seg { run: ShapeRun; text: string; w: number }
interface Line { segs: Seg[]; w: number; size: number }

/** True for characters that may break anywhere: CJK punctuation, kana, ideographs and full-width forms. */
const isCjk = (ch: string): boolean => { const c = ch.codePointAt(0) ?? 0; return (c >= 0x3000 && c <= 0x30ff) || (c >= 0x3400 && c <= 0x9fff) || (c >= 0xff00 && c <= 0xffef); };

/** Splits text into wrap units: single CJK characters (which may break anywhere), words, and runs of whitespace. */
function tokens(text: string): string[] {
  const out: string[] = [];
  // 0 = inside a word, 1 = inside whitespace, -1 = no open token
  let open = -1;
  for (const ch of text) {
    // A CJK character is a token of its own and closes any open one
    if (isCjk(ch)) { out.push(ch); open = -1; continue; }
    const kind = ch.trim() === "" ? 1 : 0;
    // Continue the open token when it is of the same kind, else start a new one
    if (open === kind) out[out.length - 1] += ch; else { out.push(ch); open = kind; }
  }
  return out;
}

/** Lays a paragraph out into lines of at most `avail` px (a single line when wrapping is off). */
function layoutPara(p: ShapePara, avail: number, wrap: boolean): Line[] {
  const lines: Line[] = [];
  // Line size starts at 0 and grows to the largest run on it; lines with no text fall back to the paragraph size below
  let cur: Line = { segs: [], w: 0, size: 0 };
  const flush = (): void => { lines.push(cur); cur = { segs: [], w: 0, size: 0 }; };
  p.runs.forEach((run, idx) => {
    // Each explicit break recorded before this run ends the current line first
    for (const b of p.lineBreaks) if (b === idx) flush();
    for (const tok of tokens(run.text)) {
      const space = /^\s+$/.test(tok);
      const text = space ? " " : tok;
      const w = heuristicWidth(text, run.font);
      // Wrap before a token that does not fit, but never leave a line empty and never start a line with a space
      if (wrap && cur.w + w > avail && cur.segs.length) { flush(); if (space) continue; }
      const last = cur.segs[cur.segs.length - 1];
      // Merge into the previous segment when it is the same run (keeps the item count low)
      if (last && last.run === run) { last.text += text; last.w += w; } else cur.segs.push({ run, text, w });
      cur.w += w;
      cur.size = Math.max(cur.size, run.font.size);
    }
  });
  // Breaks after the last run each add an empty line
  for (const b of p.lineBreaks) if (b === p.runs.length) flush();
  lines.push(cur);
  // Empty lines take the paragraph size (its end-of-paragraph run properties)
  for (const l of lines) if (!l.size) l.size = p.size;
  return lines;
}

/** Text primitives for a shape's paragraphs inside a rectangle. */
function textItems(s: ShapeSpec, r: { x: number; y: number; w: number; h: number }): DrawItem[] {
  if (!s.paras.length) return [];
  // Text area inside the insets (never narrower than a few pixels)
  const avail = Math.max(4, r.w - s.insets.l - s.insets.r);
  const lines = s.paras.flatMap((p) => layoutPara(p, avail, s.wrap).map((l) => ({ l, algn: p.algn })));
  const total = lines.reduce((t, { l }) => t + l.size * LINE_HEIGHT, 0);
  // Vertical placement: top, centred or bottom of the area inside the insets
  const room = r.h - s.insets.t - s.insets.b;
  let top = s.vAnchor === "ctr" ? s.insets.t + (room - total) / 2 : s.vAnchor === "b" ? r.h - s.insets.b - total : s.insets.t;
  const items: DrawItem[] = [];
  for (const { l, algn } of lines) {
    const lh = l.size * LINE_HEIGHT;
    // Lines that start below the bottom edge are cut off (clipped overflow); everything else is drawn
    if (!(s.clip && top >= r.h)) {
      // Horizontal start by alignment inside the insets
      let x = r.x + s.insets.l + (algn === "ctr" ? (avail - l.w) / 2 : algn === "r" ? avail - l.w : 0);
      for (const seg of l.segs) {
        // Whitespace-only pieces only advance the cursor
        if (seg.text.trim()) items.push({ type: "text", x, y: r.y + top + lh * 0.8, text: seg.text, font: seg.run.font, color: seg.run.color, width: seg.w });
        x += seg.w;
      }
    }
    top += lh;
  }
  return items;
}

/** Drawing primitives for one shape; `w`/`h` are the anchor's size in px and coordinates are offset by SHAPE_PAD. */
function shapeItems(s: ShapeSpec, w: number, h: number): DrawItem[] {
  // Visual rectangle: the shape's box inside the anchor, offset by the margin
  const vis = { x: SHAPE_PAD + s.box.x * w, y: SHAPE_PAD + s.box.y * h, w: s.box.w * w, h: s.box.h * h };
  const items: DrawItem[] = [];
  // Quarter turns swap width and height: the anchor holds the rotated outline, the geometry is the unrotated one
  const quarter = s.rot % 90 === 0 && Math.round(s.rot / 90) % 2 !== 0;
  let inner = vis;
  const cx = vis.x + vis.w / 2, cy = vis.y + vis.h / 2;
  if (quarter) inner = { x: cx - vis.h / 2, y: cy - vis.w / 2, w: vis.h, h: vis.w };
  // Other angles: size from the shape's own extent (capped by its anchor) because the anchor is the larger bounding box
  else if (s.rot && s.ext) {
    const iw = Math.min(vis.w, s.ext.cx / EMU_PER_PX), ih = Math.min(vis.h, s.ext.cy / EMU_PER_PX);
    inner = { x: cx - iw / 2, y: cy - ih / 2, w: iw, h: ih };
  }
  // Everything is drawn unrotated inside `inner`; the transform flips and rotates it about the shared centre
  const at = s.rot || s.flipH || s.flipV ? { xf: { rot: s.rot, cx, cy, ...(s.flipH ? { flipH: true } : {}), ...(s.flipV ? { flipV: true } : {}) } } : {};
  const stroke = s.stroke ? { stroke: s.stroke, strokeWidth: s.strokeWidth, ...(s.dash ? { dash: true } : {}) } : {};
  const paint = { ...(s.fill ? { fill: s.fill } : {}), ...stroke };
  // Pictures: the image in the box (cropped when asked) and an outline when the file states one
  if (s.pic && isMetafileMime(s.pic.mime)) {
    // Metafile pictures become vector items in the box (their rotation and crop are not applied)
    items.push(...(metafilePrimitives(s.pic.bytes, inner) ?? []));
    return items;
  }
  if (s.pic) {
    items.push({ type: "image", x: inner.x, y: inner.y, w: inner.w, h: inner.h, mime: s.pic.mime, bytes: s.pic.bytes, ...(s.pic.crop ? { crop: s.pic.crop } : {}), ...at });
    if (s.stroke) items.push({ type: "rect", x: inner.x, y: inner.y, w: inner.w, h: inner.h, ...stroke, ...at });
    return items;
  }
  if (s.isLine) {
    const color = s.stroke ?? "#000000";
    const conn = connectorGeo(s.prst, inner, s.adjs);
    // Ends of the stroke for the arrowheads: the connector's own tangents, or the two corners of a straight line
    let ends = { p0: [inner.x, inner.y] as [number, number], p1: [inner.x + inner.w, inner.y + inner.h] as [number, number], pn1: [inner.x, inner.y] as [number, number], pn: [inner.x + inner.w, inner.y + inner.h] as [number, number] };
    if (conn) {
      // Elbow and curved connectors are paths in the unrotated box
      items.push({ type: "path", d: conn.d, stroke: color, strokeWidth: s.strokeWidth, ...(s.dash ? { dash: true } : {}), ...at });
      ends = conn;
    } else if (at.xf) {
      // A rotated or flipped straight line is its diagonal, transformed
      items.push({ type: "path", d: `M${inner.x} ${inner.y} L${inner.x + inner.w} ${inner.y + inner.h}`, stroke: color, strokeWidth: s.strokeWidth, ...(s.dash ? { dash: true } : {}), ...at });
    } else {
      // An untransformed straight line runs corner to corner of the anchor
      items.push({ type: "line", x1: vis.x, y1: vis.y, x2: vis.x + vis.w, y2: vis.y + vis.h, color, width: s.strokeWidth, ...(s.dash ? { dash: true } : {}) });
    }
    // tailEnd decorates the end of the line, headEnd its start
    if (s.tail) items.push({ type: "path", d: arrowHead(ends.pn1[0], ends.pn1[1], ends.pn[0], ends.pn[1], s.strokeWidth), fill: color, ...at });
    if (s.head) items.push({ type: "path", d: arrowHead(ends.p1[0], ends.p1[1], ends.p0[0], ends.p0[1], s.strokeWidth), fill: color, ...at });
    return items;
  }
  // Fill or outline needed to draw any geometry at all
  if (s.fill || s.stroke) {
    const parts = presetParts(s.prst, inner, s.adjs);
    const poly = POLY[s.prst];
    if (parts) {
      // Presets with adjust values give several paths, each filled, stroked or both
      for (const p of parts) {
        const pp = { ...(p.fill && s.fill ? { fill: s.fill } : {}), ...(p.stroke ? stroke : {}) };
        if (Object.keys(pp).length) items.push({ type: "path", d: p.d, ...pp, ...at });
      }
    } else if (ELLIPSE.has(s.prst)) {
      // Ellipse-like presets
      items.push({ type: "path", d: ellipsePath(inner.x, inner.y, inner.w, inner.h), ...paint, ...at });
    } else if (poly) {
      // Known polygons scale their unit outline into the box
      items.push({ type: "path", d: polyPath(poly, inner.x, inner.y, inner.w, inner.h, 0, false, false), ...paint, ...at });
    } else {
      // Plain or rounded rectangle (radius from the first adjust value, 16.667% by default; unknown presets and freeforms show their bounding box)
      const radius = ROUND.has(s.prst) ? Math.min(inner.w, inner.h) * (s.prst === "flowChartTerminator" ? 0.5 : Math.min(0.5, (s.adjs.adj ?? 16667) / 100000)) : 0;
      items.push({ type: "rect", x: inner.x, y: inner.y, w: inner.w, h: inner.h, ...paint, ...(radius ? { radius } : {}), ...at });
    }
  }
  // Text sits on top, laid out in the visual box (the engine's text primitives cannot be rotated)
  items.push(...textItems(s, vis));
  return items;
}

/** The shapes of one anchor as a drawing of the anchor's size plus a margin on every side. */
export function shapesDrawing(shapes: readonly ShapeSpec[], w: number, h: number): Drawing {
  return { width: w + SHAPE_PAD * 2, height: h + SHAPE_PAD * 2, items: shapes.flatMap((s) => shapeItems(s, w, h)) };
}
