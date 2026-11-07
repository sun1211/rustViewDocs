// Word VML drawings (w:pict, w:object): pictures, text boxes, rectangles, rounded rectangles, ovals, lines, groups,
// horizontal rules and OLE previews, for documents (and Fallbacks) written without DrawingML.
// Engine: $WORDCRAFT docx read/story/vml.rs (read_vml_all, read_vml_group, read_vml_shape, vml_float, read_object).
// Reduced: custom paths (v:path, formulas) are not drawn, only their pictures and text; flips are ignored.

import { attr, kid, kids, type XNode } from "../package/xml.js";
import { mimeForPart } from "../package/opc.js";
import { hex6 } from "../color.js";
import { metafileItems, parseMetafile } from "../image/metafile.js";
import { ellipsePath } from "../slides/shapes.js";
import type { Paint, SceneItem } from "../scene/scene.js";
import { layoutTextBox, moved } from "./layout.js";
import type { Block, DrawAt, FloatPos, Inline, Measurer, TextBody, VectorResult } from "./model.js";
import { turned, type ShapeHost } from "./shapes.js";
import { vmlPath } from "./vml-path.js";

/** Largest picture accepted (bytes), as for DrawingML pictures. */
const MAX_IMAGE_BYTES = 32 * 1024 * 1024;
/** Most shapes read from one w:pict (top level and group members together). */
const MAX_VML_SHAPES = 500;
/** Deepest nesting of v:group followed. */
const MAX_GROUP_DEPTH = 8;
/** Largest length accepted, in points (about 55 inches, like the reference's MAX_LEN_PT). */
const MAX_LEN = 4000;

/** CSS-like declarations of a VML style attribute, keys lower-cased. */
function styleMap(style: string | undefined): Map<string, string> {
  const out = new Map<string, string>();
  // "a:b;c:d" — the key ends at the first colon; values keep their case (font names)
  for (const decl of (style ?? "").split(";").slice(0, 200)) {
    const i = decl.indexOf(":");
    if (i > 0) out.set(decl.slice(0, i).trim().toLowerCase(), decl.slice(i + 1).trim());
  }
  return out;
}

/** A VML length in points ("468pt", "6.5in", "2cm", "12px", a plain number = points); negative allowed, bounded. */
function length(v: string | undefined): number | undefined {
  const m = v ? /^(-?[\d.]+)\s*(pt|in|cm|mm|px|pc|emu)?$/i.exec(v.trim()) : undefined;
  if (!m) return undefined;
  // Unit factors to points; a bare number in a shape's style is points
  const u = (m[2] ?? "pt").toLowerCase(), n = Number(m[1]);
  const k = u === "in" ? 72 : u === "cm" ? 72 / 2.54 : u === "mm" ? 72 / 25.4 : u === "px" ? 0.75 : u === "pc" ? 12 : u === "emu" ? 1 / 12700 : 1;
  return Number.isFinite(n) ? Math.min(MAX_LEN, Math.max(-MAX_LEN, n * k)) : undefined;
}

/** A plain number from a group-coordinate style value ("1200"), bounded. */
function coord(v: string | undefined): number | undefined {
  const n = v === undefined ? NaN : parseFloat(v);
  return Number.isFinite(n) ? Math.min(1e7, Math.max(-1e7, n)) : undefined;
}

/** A VML fraction: "0.5", ".5", "50%" or "32768f" (65536ths). */
function fraction(v: string | undefined): number | undefined {
  if (!v) return undefined;
  const t = v.trim();
  // 65536ths, percentages, or a plain decimal
  const n = t.endsWith("f") ? Number(t.slice(0, -1)) / 65536 : t.endsWith("%") ? Number(t.slice(0, -1)) / 100 : Number(t);
  return Number.isFinite(n) ? n : undefined;
}

/** Named colours VML documents use. */
const NAMED: Readonly<Record<string, string>> = {
  black: "#000000", white: "#ffffff", red: "#ff0000", green: "#008000", blue: "#0000ff", yellow: "#ffff00", gray: "#808080", grey: "#808080",
  silver: "#c0c0c0", maroon: "#800000", navy: "#000080", olive: "#808000", purple: "#800080", teal: "#008080", lime: "#00ff00",
  aqua: "#00ffff", fuchsia: "#ff00ff", window: "#ffffff", windowtext: "#000000",
};

/** A VML colour ("#4f81bd [3204]", "#f00", "red", "windowText") as #rrggbb. */
function color(v: string | undefined): string | undefined {
  // The first token is the colour; a bracketed number after it is the scheme index Word also writes
  const t = (v ?? "").trim().split(/\s+/)[0]?.toLowerCase() ?? "";
  if (!t) return undefined;
  // Hex: #rrggbb or the short #rgb; otherwise a colour name (or bare hex)
  if (t.startsWith("#")) {
    const h = t.slice(1);
    return hex6(h.length === 3 ? [...h].map((c) => c + c).join("") : h.slice(0, 6));
  }
  return NAMED[t] ?? hex6(t);
}

/** "t"/"true"/"1" style VML booleans; `dflt` when the attribute is absent. */
function on(v: string | undefined, dflt: boolean): boolean {
  if (v === undefined) return dflt;
  const t = v.trim().toLowerCase();
  return t === "t" || t === "true" || t === "1" || t === "on";
}

/** Shape type numbers (o:spt) and element names the reader draws, as geometry. */
type Geometry = "rect" | "roundrect" | "oval" | "line" | "none";

/** The geometry of an element: by its name, else by its shapetype's o:spt (1 rect, 2 rounded, 3 oval, 20/32 line, 202 text box). */
function geometryOf(el: XNode, type: XNode | undefined): Geometry {
  if (el.name === "rect") return "rect";
  if (el.name === "roundrect") return "roundrect";
  if (el.name === "oval") return "oval";
  if (el.name === "line") return "line";
  // A v:shape: its shapetype's number, or the number in its type reference (#_x0000_t202)
  const spt = Number(attr(type, "spt") ?? attr(el, "spt") ?? /_t(\d+)$/.exec(attr(el, "type") ?? "")?.[1] ?? NaN);
  return spt === 1 || spt === 202 ? "rect" : spt === 2 ? "roundrect" : spt === 3 ? "oval" : spt === 20 || spt === 32 ? "line" : "none";
}

/** What a shape draws before its text: a fill and an outline. */
interface Paints { readonly fill?: Paint; readonly stroke?: string; readonly width: number; readonly dash: boolean }

/** Fill and outline of a shape: its own attributes, its shapetype's, then VML's defaults (white fill, black 0.75 pt line). */
function paintsOf(el: XNode, type: XNode | undefined, geom: Geometry): Paints {
  const get = (n: string): string | undefined => attr(el, n) ?? attr(type, n);
  const fillEl = kid(el, "fill") ?? kid(type, "fill"), strokeEl = kid(el, "stroke") ?? kid(type, "stroke");
  // Fill: off for lines, for filled="f" or a v:fill that is off; gradients run between the two colours
  let fill: Paint | undefined;
  if (geom !== "line" && on(get("filled"), true) && on(attr(fillEl, "on"), true)) {
    const c1 = color(attr(fillEl, "color") ?? get("fillcolor")) ?? "#ffffff";
    // Fill opacity becomes the colour's alpha byte (#rrggbbaa)
    const opacity = fraction(attr(fillEl, "opacity"));
    const alpha = opacity !== undefined && opacity < 1 ? Math.round(Math.max(0, opacity) * 255).toString(16).padStart(2, "0") : "";
    const kind = (attr(fillEl, "type") ?? "solid").toLowerCase();
    const c2 = color(attr(fillEl, "color2"));
    fill = kind.startsWith("gradient") && c2 ? { angle: (Number(attr(fillEl, "angle") ?? 0) || 0) + 90, stops: [{ pos: 0, color: c1 + alpha }, { pos: 1, color: c2 + alpha }] } : c1 + alpha;
  }
  // Outline: stroked unless turned off, default black 0.75 pt; any dash style draws dashed
  const stroked = on(get("stroked"), true) && on(attr(strokeEl, "on"), true);
  const stroke = stroked ? color(attr(strokeEl, "color") ?? get("strokecolor")) ?? "#000000" : undefined;
  const width = Math.min(100, Math.max(0, length(attr(strokeEl, "weight") ?? get("strokeweight")) ?? 0.75));
  const dash = !!attr(strokeEl, "dashstyle") && attr(strokeEl, "dashstyle") !== "solid";
  return { ...(fill ? { fill } : {}), ...(stroke ? { stroke } : {}), width, dash };
}

/** One part of a VML drawing: primitives known at read time, or a text box laid out when fonts are known. */
type Part =
  | { readonly k: "items"; readonly items: readonly SceneItem[] }
  | { readonly k: "text"; readonly box: { x: number; y: number; w: number; h: number }; readonly blocks: readonly Block[]; readonly body: TextBody; readonly turn: number };

/** Everything one top-level VML element draws, in its own box (x, y relative to the box's top-left). */
interface Drawing { parts: Part[]; rot: number }

/** Reading state for one w:pict: the host, the shapetypes written in it, and a shape budget. */
interface VmlCtx { readonly host: ShapeHost; readonly types: ReadonlyMap<string, XNode>; count: number }

/** The w:txbxContent of a v:textbox inside a shape. */
const storyOf = (el: XNode): XNode | undefined => kid(kid(el, "textbox"), "txbxContent");

/** Text placement of a v:textbox: inset "l,t,r,b" (bare numbers are EMU), v-text-anchor, layout-flow. */
function textBodyOf(el: XNode, style: Map<string, string>): { body: TextBody; turn: number } {
  const tb = kid(el, "textbox"), tstyle = styleMap(attr(tb, "style"));
  // Insets: Word's 0.1" / 0.05" defaults unless written (o:insetmode="auto" leaves them to Word)
  const dflt = [7.2, 3.6, 7.2, 3.6];
  const custom = (attr(tb, "insetmode") ?? "").toLowerCase() !== "auto";
  const inset = (attr(tb, "inset") ?? "").split(",").slice(0, 4).map((v, i) => {
    // An empty slot keeps Word's default; a bare number is EMU, anything else a length with a unit
    const t = v.trim();
    if (!custom || !t) return dflt[i]!;
    const pt = /^-?[\d.]+$/.test(t) ? Number(t) / 12700 : length(t);
    return pt !== undefined && Number.isFinite(pt) ? Math.min(1584, Math.max(0, pt)) : dflt[i]!;
  });
  while (inset.length < 4) inset.push(dflt[inset.length]!);
  const anchor = (tstyle.get("v-text-anchor") ?? style.get("v-text-anchor") ?? "top").toLowerCase();
  // Vertical text: layout-flow (and mso-layout-flow-alt) turn the text a quarter
  const flow = (tstyle.get("layout-flow") ?? style.get("layout-flow") ?? "").toLowerCase(), alt = (tstyle.get("mso-layout-flow-alt") ?? "").toLowerCase();
  const turn = flow.startsWith("vertical") ? (alt === "bottom-to-top" ? 270 : 90) : 0;
  // Clipped at the box unless the shape resizes to fit its text (mso-fit-shape-to-text)
  const fit = (tstyle.get("mso-fit-shape-to-text") ?? style.get("mso-fit-shape-to-text") ?? "").toLowerCase();
  return { body: { inset: { l: inset[0]!, t: inset[1]!, r: inset[2]!, b: inset[3]! }, anchor: anchor.startsWith("middle") || anchor === "center" ? "ctr" : anchor.startsWith("bottom") ? "b" : "t", wrap: true, clip: fit !== "t" && fit !== "true" }, turn };
}

/** The primitives and text of one shape drawn in the box (x, y, w, h) of its parent's space. */
function shapeParts(c: VmlCtx, el: XNode, box: { x: number; y: number; w: number; h: number }): Part[] {
  const typeId = (attr(el, "type") ?? "").replace(/^#/, "");
  const type = c.types.get(typeId);
  const geom = geometryOf(el, type);
  // Flips from the style ("flip:x", "flip:y", "flip:x y")
  const flip = (styleMap(attr(el, "style")).get("flip") ?? "").toLowerCase();
  const flipX = /x/.test(flip), flipY = /y/.test(flip);
  const parts: Part[] = [];
  // 1. A picture fills the box (crop fractions per edge; Word's washout shows as a faint picture)
  const img = kid(el, "imagedata");
  if (img) {
    const rel = c.host.pkg.relById(c.host.part, attr(img, "r:id") ?? attr(img, "id") ?? attr(img, "r:pict") ?? attr(img, "pict"));
    const mime = rel && !rel.external ? mimeForPart(rel.target) : undefined;
    const bytes = mime && rel ? c.host.pkg.bytes(rel.target) : undefined;
    if (!bytes || !mime || bytes.length > MAX_IMAGE_BYTES || mime === "image/svg+xml") c.host.warn("image-skipped");
    else if (mime === "image/x-emf" || mime === "image/x-wmf") {
      // OLE previews (equations, embedded sheets) are usually metafiles: drawn from their records
      const pic = parseMetafile(bytes);
      if (pic && pic.items.length) parts.push({ k: "items", items: metafileItems(pic, box) });
      else c.host.warn("image-skipped");
    } else {
      const cr = (n: string): number => Math.min(0.99, Math.max(0, fraction(attr(img, n)) ?? 0));
      const crop = { l: cr("cropleft"), t: cr("croptop"), r: cr("cropright"), b: cr("cropbottom") };
      const washout = attr(img, "gain") !== undefined || attr(img, "blacklevel") !== undefined;
      parts.push({ k: "items", items: [{ type: "image", ...box, mime, bytes, ...(crop.l || crop.t || crop.r || crop.b ? { crop } : {}), ...(washout ? { alpha: 0.3 } : {}), ...(flipX ? { flipH: true } : {}), ...(flipY ? { flipV: true } : {}) }] });
    }
  }
  // 2. Geometry with its fill and outline (pictures keep only an outline that is asked for explicitly)
  const p = paintsOf(el, type, geom);
  const stroke = img && attr(el, "stroked") === undefined ? undefined : p.stroke;
  const fill = img ? undefined : p.fill;
  const paint = { ...(fill ? { fill } : {}), ...(stroke ? { stroke, strokeWidth: p.width, ...(p.dash ? { dash: true } : {}) } : {}) };
  // A path of its own or from its shapetype (any preset or freeform) wins over the named geometry
  // (v:rect, v:roundrect, v:oval and v:line have their own geometry; a v:shape is drawn from its path)
  const custom = el.name === "shape" ? vmlPath(el, type, box, flipX, flipY) : undefined;
  if (custom) {
    // Each subpath is filled and stroked unless the path switched that off (nf / ns)
    const fillOn = img ? undefined : p.fill;
    parts.push({ k: "items", items: custom.flatMap((sg): SceneItem[] => (sg.fill && fillOn) || (sg.stroke && stroke) ? [{ type: "path", d: sg.d, ...(sg.fill && fillOn ? { fill: fillOn } : {}), ...(sg.stroke && stroke ? { stroke, strokeWidth: p.width, ...(p.dash ? { dash: true } : {}) } : {}) }] : []) });
  } else if (geom === "line" && stroke) parts.push({ k: "items", items: [{ type: "line", x1: flipX ? box.x + box.w : box.x, y1: flipY ? box.y + box.h : box.y, x2: flipX ? box.x : box.x + box.w, y2: flipY ? box.y : box.y + box.h, color: stroke, width: p.width, ...(p.dash ? { dash: true } : {}) }] });
  else if (geom === "oval" && (fill || stroke)) parts.push({ k: "items", items: [{ type: "path", d: ellipsePath(box.x, box.y, box.w, box.h), ...paint }] });
  else if ((geom === "rect" || geom === "roundrect") && (fill || stroke)) {
    // Rounded rectangles: arcsize is the corner radius as a fraction of half the shorter side (default 0.2)
    const arc = geom === "roundrect" ? Math.min(0.5, Math.max(0, fraction(attr(el, "arcsize")) ?? 0.2)) : 0;
    parts.push({ k: "items", items: [{ type: "rect", ...box, ...paint, ...(arc ? { radius: (Math.min(box.w, box.h) / 2) * arc * 2 } : {}) }] });
  }
  // 3. Text: the box's story, parsed now with the document's styles; laid out when the fonts are known
  const story = storyOf(el);
  if (story) {
    const { body, turn } = textBodyOf(el, styleMap(attr(el, "style")));
    parts.push({ k: "text", box, blocks: c.host.blocks(story), body, turn });
  }
  return parts;
}

/** A group's members drawn into its box: their styles are in the group's coordinate space (coordsize, coordorigin). */
function groupParts(c: VmlCtx, grp: XNode, box: { x: number; y: number; w: number; h: number }, depth: number): Part[] {
  if (depth > MAX_GROUP_DEPTH) { c.host.warn("object-not-drawn"); return []; }
  // The group's own space: coordsize (default the box in points) starting at coordorigin
  const pair = (n: string, d: [number, number]): [number, number] => { const v = (attr(grp, n) ?? "").split(",").map((t) => coord(t)); return [v[0] ?? d[0], v[1] ?? d[1]]; };
  const [cw, ch] = pair("coordsize", [box.w || 1, box.h || 1]), [ox, oy] = pair("coordorigin", [0, 0]);
  const sx = cw > 0 ? box.w / cw : 1, sy = ch > 0 ? box.h / ch : 1;
  const parts: Part[] = [];
  for (const m of kids(grp)) {
    if (m.name === "shapetype" || !["shape", "rect", "roundrect", "oval", "line", "group", "image"].includes(m.name)) continue;
    if (++c.count > MAX_VML_SHAPES) { c.host.warn("object-not-drawn"); break; }
    // A member's left/top/width/height are group coordinates; map them into the group's box
    const st = styleMap(attr(m, "style"));
    const mbox = { x: box.x + ((coord(st.get("left")) ?? 0) - ox) * sx, y: box.y + ((coord(st.get("top")) ?? 0) - oy) * sy, w: (coord(st.get("width")) ?? 0) * sx, h: (coord(st.get("height")) ?? 0) * sy };
    if (m.name === "line") Object.assign(mbox, lineBox(m, sx, sy, box.x - ox * sx, box.y - oy * sy));
    parts.push(...(m.name === "group" ? groupParts(c, m, mbox, depth + 1) : shapeParts(c, m, mbox)));
  }
  return parts;
}

/** The box of a v:line from its from/to points ("x,y" lengths), scaled and offset into its parent's space. */
function lineBox(el: XNode, sx: number, sy: number, ox: number, oy: number): { x: number; y: number; w: number; h: number } {
  const pt = (n: string): [number, number] => { const [a, b] = (attr(el, n) ?? "0,0").split(","); return [length(a) ?? coord(a) ?? 0, length(b) ?? coord(b) ?? 0]; };
  // The line runs from corner to corner of this box (drawn from (x, y) to (x + w, y + h))
  const [x0, y0] = pt("from"), [x1, y1] = pt("to");
  return { x: ox + x0 * sx, y: oy + y0 * sy, w: (x1 - x0) * sx, h: (y1 - y0) * sy };
}

/** Where a top-level VML element sits: inline (no float), or floating by its style (position:absolute). */
function placement(el: XNode, st: Map<string, string>): FloatPos | undefined {
  // Only absolute positioning floats; top-and-bottom wrapping flows like a block, as for DrawingML
  if ((st.get("position") ?? "").toLowerCase() !== "absolute") return undefined;
  const wrap = attr(kid(el, "wrap"), "type")?.toLowerCase();
  if (wrap === "topandbottom" || wrap === "top-and-bottom") return undefined;
  // What the offsets are measured from: page, margin, column ("text") or paragraph, line, character
  const rh = (st.get("mso-position-horizontal-relative") ?? "text").toLowerCase(), rv = (st.get("mso-position-vertical-relative") ?? "text").toLowerCase();
  const relH: FloatPos["relH"] = rh === "page" ? "page" : rh.includes("margin") ? "margin" : rh === "char" ? "character" : "column";
  const relV: FloatPos["relV"] = rv === "page" ? "page" : rv.includes("margin") ? "margin" : rv === "line" ? "line" : "paragraph";
  const ah = (st.get("mso-position-horizontal") ?? "").toLowerCase(), av = (st.get("mso-position-vertical") ?? "").toLowerCase();
  // Square, tight and through wrapping keep text out of the box plus its wrap distances
  const dist = (k: string): number => Math.min(144, Math.max(0, length(st.get(k)) ?? 0));
  const wraps = wrap === "square" || wrap === "tight" || wrap === "through";
  return {
    relH, relV, x: (length(st.get("left")) ?? 0) + (length(st.get("margin-left")) ?? 0), y: (length(st.get("top")) ?? 0) + (length(st.get("margin-top")) ?? 0),
    behind: Number(st.get("z-index") ?? 0) < 0,
    ...(wraps ? { wrap: { left: dist("mso-wrap-distance-left"), right: dist("mso-wrap-distance-right"), top: dist("mso-wrap-distance-top"), bottom: dist("mso-wrap-distance-bottom") } } : {}),
    ...(ah === "left" || ah === "center" || ah === "right" ? { alignH: ah } : ah === "inside" ? { alignH: "left" as const } : ah === "outside" ? { alignH: "right" as const } : {}),
    ...(av === "top" || av === "center" || av === "bottom" ? { alignV: av } : {}),
  };
}

/** Draws a VML drawing at the origin: its parts, text boxes laid out with the document's layout, turned as a whole. */
function drawParts(d: Drawing, w: number, h: number, m: Measurer, at: DrawAt | undefined): VectorResult {
  const items: SceneItem[] = [], runs: NonNullable<VectorResult["runs"]>[number][] = [], links: NonNullable<VectorResult["links"]>[number][] = [];
  for (const p of d.parts) {
    if (p.k === "items") { items.push(...p.items); continue; }
    // A text box: laid out in its box (sideways boxes swap width and height and turn about the centre)
    const sw = p.turn ? p.box.h : p.box.w, sh = p.turn ? p.box.w : p.box.h;
    const cx = p.box.x + p.box.w / 2, cy = p.box.y + p.box.h / 2;
    let r = moved(layoutTextBox(p.blocks, { w: sw, h: sh }, p.body, m, at), cx - sw / 2, cy - sh / 2);
    if (p.turn) r = turned(r, p.turn, cx, cy);
    items.push(...r.items); runs.push(...(r.runs ?? [])); links.push(...(r.links ?? []));
  }
  const out: VectorResult = { items, runs, links };
  // The element's own rotation turns everything about the centre of its box
  return d.rot ? turned(out, d.rot, w / 2, h / 2) : out;
}

/** A horizontal rule (o:hr): width as a share of the text width, its height and colour, its alignment. */
function ruleOf(el: XNode, st: Map<string, string>): Inline | undefined {
  if (!on(attr(el, "hr"), false)) return undefined;
  // o:hrpct is in tenths of a percent (0 = full width); o:hrnoshade draws the fill colour, else Word's grey line
  const pct = Number(attr(el, "hrpct") ?? 1000);
  const h = Math.min(100, Math.max(0.5, length(st.get("height")) ?? 1.5));
  const align = (attr(el, "hralign") ?? "center").toLowerCase();
  const colour = on(attr(el, "hrnoshade"), false) ? color(attr(el, "fillcolor")) ?? "#a0a0a0" : "#a0a0a0";
  return { t: "rule", pct: Number.isFinite(pct) && pct > 0 ? Math.min(1, pct / 1000) : 1, h, color: colour, align: align === "left" || align === "right" ? align : "center" };
}

/**
 * The objects of a w:pict or w:object: one inline per top-level VML element (pictures, text boxes, shapes, groups,
 * horizontal rules), floating when absolutely positioned. Watermarks are read elsewhere; v:shapetype only supplies
 * defaults. Nothing is fetched: linked pictures are skipped.
 */
export function loadVml(host: ShapeHost, container: XNode): Inline[] {
  // Shapetypes written anywhere in the container, by id (shapes refer to them as "#id")
  const types = new Map<string, XNode>();
  for (const t of kids(container)) if (t.name === "shapetype" && attr(t, "id")) types.set(attr(t, "id")!, t);
  const c: VmlCtx = { host, types, count: 0 };
  const out: Inline[] = [];
  for (const el of kids(container)) {
    if (!["shape", "rect", "roundrect", "oval", "line", "group", "image"].includes(el.name)) continue;
    if (++c.count > MAX_VML_SHAPES) { host.warn("object-not-drawn"); break; }
    const st = styleMap(attr(el, "style"));
    if ((st.get("visibility") ?? "").toLowerCase() === "hidden") continue;
    // Horizontal rules stretch to the text width, so they are their own kind of inline
    const rule = ruleOf(el, st);
    if (rule) { out.push(rule); continue; }
    // The element's box in points; a line's comes from its end points
    let w = Math.max(0, length(st.get("width")) ?? 0), h = Math.max(0, length(st.get("height")) ?? 0);
    const float = placement(el, st);
    let parts: Part[];
    if (el.name === "line") {
      const lb = lineBox(el, 1, 1, 0, 0);
      w = Math.abs(lb.w); h = Math.abs(lb.h);
      // Drawn within its own box from the start corner to the end corner
      const sx = lb.w < 0 ? w : 0, sy = lb.h < 0 ? h : 0;
      parts = shapeParts(c, el, { x: sx, y: sy, w: lb.w, h: lb.h });
      if (float) Object.assign(float, { x: float.x + Math.min(lb.x, lb.x + lb.w), y: float.y + Math.min(lb.y, lb.y + lb.h) });
    } else parts = el.name === "group" ? groupParts(c, el, { x: 0, y: 0, w, h }, 1) : shapeParts(c, el, { x: 0, y: 0, w, h });
    if (!parts.length || (w <= 0 && h <= 0)) continue;
    // Rotation in degrees ("90", or "5898240fd" in 65536ths)
    const r = st.get("rotation") ?? "0", rot = r.endsWith("fd") ? Number(r.slice(0, -2)) / 65536 : Number(r);
    const d: Drawing = { parts, rot: Number.isFinite(rot) ? ((rot % 360) + 360) % 360 : 0 };
    out.push({ t: "vector", w, h, draw: (m, at) => drawParts(d, w, h, m, at), ...(float ? { float } : {}) });
  }
  return out;
}
