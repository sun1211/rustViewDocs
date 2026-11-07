// DOCX reader: document, styles, numbering, notes, comments, headers/footers, relationships → WordModel.
// Engine: $WORDCRAFT docx reader (docx/src/read/*), doc::resolve (style cascade), doc::numbering.

import { CorruptDocumentError, type FontFile, type OpenLimits } from "@viewdocs/core";
import { mimeForPart, type OpcPackage } from "../package/opc.js";
import { attr, kid, kids, numAttr, onOff, path, textOf, type XNode } from "../package/xml.js";
import { emuToPt, hex6, twipToPt } from "../color.js";
import { chartDrawing } from "../chart/chart.js";
import { MAX_EMBEDDED_FONT_BYTES, deobfuscateFont, fontKey } from "../fonts/embedded.js";
import { metafileItems, parseMetafile } from "../image/metafile.js";
import { offsetItem } from "../scene/offset.js";
import { diagramTree, drawDiagram } from "../slides/render.js";
import { parseTheme, type Theme } from "../slides/theme.js";
import { equationInline } from "./math.js";
import { formatNum } from "./numfmt.js";
import { isSymbolFont, mapSymbolText, symbolChar } from "./symbol-fonts.js";
import { chooseAlternate, expandAlternates, isShapeDrawing, loadShapes, type Chain, type ShapeHost } from "./shapes.js";
import { loadVml } from "./vml.js";
import { layoutTextBox, measureBlocks } from "./layout.js";
import { DEFAULT_PARA, DEFAULT_RUN, DEFAULT_SECTION, type Block, type BorderLine, type CellEdges, type CellMargins, type Frame, type FloatPos, type PageBorderEdge, type PageBorders, type Inline, type Measurer, type Para, type ParaProps, type RunStyle, type SectionProps, type TabStop, type Table, type TableCell, type VectorDraw, type Watermark, type WordModel } from "./model.js";

/** Largest picture accepted (bytes). */
const MAX_IMAGE_BYTES = 32 * 1024 * 1024;

/** One complex field being read: its instruction, whether its result has started, and what that result is. */
interface OpenField { instr: string; result: boolean; live?: "page" | "pages"; style: RunStyle; link?: string }

/** One numbering level: format, label text, start, indents, the label's run properties and what follows the label. */
interface NumLevel { fmt: string; text: string; start: number; left?: number; hanging?: number; rPr?: XNode; suffix?: "tab" | "space" | "nothing" }

interface StyleDef { readonly id: string; readonly name: string; readonly type: string; readonly basedOn?: string; readonly pPr?: XNode; readonly rPr?: XNode; readonly tblPr?: XNode; readonly isDefault: boolean; /** The w:style element (table styles: tcPr and conditional tblStylePr). */ readonly node?: XNode }

/** Mutable reader state for one document. */
class Ctx {
  readonly styles = new Map<string, StyleDef>();
  defaultPara?: StyleDef;
  docRPr: XNode | undefined;
  docPPr: XNode | undefined;
  readonly nums = new Map<string, { abstractId: string; overrides: Map<number, number> }>();
  readonly abstracts = new Map<string, Map<number, NumLevel>>();
  readonly counters = new Map<string, number[]>();
  readonly fonts = new Set<string>();
  readonly warnings = new Map<string, number>();
  footnoteNum = 0;
  endnoteNum = 0;
  readonly fnRefs = new Map<string, number>();
  readonly enRefs = new Map<string, number>();
  /** Open complex fields, innermost last (a TOC holds HYPERLINK fields that hold PAGEREF fields). */
  fields: OpenField[] = [];
  /** Comment ranges currently open (commentRangeStart … commentRangeEnd). */
  readonly openComments: number[] = [];
  readonly commentIds = new Map<string, number>();
  /** State shared by the main context and its header/footer/note sub-contexts (they inherit this object). */
  readonly shared: { watermark?: Watermark; theme?: Theme; bodyPageCount?: boolean; chains?: Map<string, Chain> } = {};
  /** Paragraph and run properties a table style gives the cell being read (lowest priority after document defaults). */
  cellPPr: readonly XNode[] = [];
  cellRPr: readonly XNode[] = [];
  /** How many text boxes deep the reader is (a text box's paragraphs can hold shapes with text boxes of their own). */
  shapeDepth = 0;
  /** A drop-cap paragraph waiting for the paragraph it introduces. */
  pendingCap: { para: Para; mode: "drop" | "margin"; lines: number; hSpace: number } | undefined;
  /** The main document part (header/footer/note contexts change `part` but keep this). */
  readonly main: string;
  constructor(readonly pkg: OpcPackage, readonly part: string, readonly limits: OpenLimits) { this.main = part; }
  /** Counts a warning code. */
  warn(code: string): void { this.warnings.set(code, (this.warnings.get(code) ?? 0) + 1); }
}

/** First descendant with a local name (iterative). */
function descendant(n: XNode | undefined, name: string): XNode | undefined {
  // Missing subtree: nothing to search
  if (!n) return undefined;
  const stack: XNode[] = [n];
  // Depth-first walk with an explicit stack so deep hostile XML cannot overflow the call stack
  while (stack.length) {
    const c = stack.pop()!;
    if (c.name === name) return c;
    for (let i = c.children.length - 1; i >= 0; i--) { const k = c.children[i]!; if (typeof k !== "string") stack.push(k); }
  }
  // Not found anywhere below the node
  return undefined;
}

/** Highlight colour names (w:highlight). */
const HIGHLIGHT: Readonly<Record<string, string>> = {
  yellow: "#ffff00", green: "#00ff00", cyan: "#00ffff", magenta: "#ff00ff", blue: "#0000ff", red: "#ff0000", darkBlue: "#000080", darkCyan: "#008080",
  darkGreen: "#008000", darkMagenta: "#800080", darkRed: "#800000", darkYellow: "#808000", darkGray: "#808080", lightGray: "#c0c0c0", black: "#000000", white: "#ffffff",
};

/** Indexes styles; the default paragraph style applies to paragraphs without pStyle. */
function loadStyles(ctx: Ctx, x: XNode | undefined): void {
  // No styles part: the built-in defaults apply
  if (!x) return;
  // Document-wide defaults sit at the bottom of the cascade
  ctx.docRPr = path(x, "docDefaults", "rPrDefault", "rPr");
  ctx.docPPr = path(x, "docDefaults", "pPrDefault", "pPr");
  // Index every style by id; remember the default paragraph style
  for (const s of kids(x, "style")) {
    const id = attr(s, "styleId");
    if (!id) continue;
    const def: StyleDef = { id, name: attr(kid(s, "name"), "val") ?? id, type: attr(s, "type") ?? "paragraph", ...(attr(kid(s, "basedOn"), "val") ? { basedOn: attr(kid(s, "basedOn"), "val")! } : {}), ...(kid(s, "pPr") ? { pPr: kid(s, "pPr")! } : {}), ...(kid(s, "rPr") ? { rPr: kid(s, "rPr")! } : {}), ...(kid(s, "tblPr") ? { tblPr: kid(s, "tblPr")! } : {}), isDefault: attr(s, "default") === "1", node: s };
    ctx.styles.set(id, def);
    if (def.isDefault && def.type === "paragraph") ctx.defaultPara = def;
  }
}

/** Style chain root-first (basedOn), with a cycle guard. */
function chain(ctx: Ctx, id: string | undefined): StyleDef[] {
  // Walk basedOn links from the style up to the root, oldest ancestor first
  const out: StyleDef[] = [];
  const seen = new Set<string>();
  // A hostile basedOn loop must not hang the reader
  while (id && !seen.has(id)) {
    seen.add(id);
    const s = ctx.styles.get(id);
    if (!s) break;
    out.unshift(s);
    id = s.basedOn;
  }
  return out;
}

type MutableRun = { -readonly [K in keyof RunStyle]: RunStyle[K] };
type MutablePara = { -readonly [K in keyof ParaProps]: ParaProps[K] };

/** Applies run properties (w:rPr) on top of `s`. */
function applyRPr(ctx: Ctx, s: MutableRun, rPr: XNode | undefined): void {
  if (!rPr) return;
  // Font: explicit name wins; theme fonts map to the Office defaults (substituted later)
  const rf = kid(rPr, "rFonts");
  if (rf) {
    const f = attr(rf, "ascii") ?? attr(rf, "hAnsi") ?? attr(rf, "eastAsia");
    if (f) s.font = f;
    // Theme fonts: the theme's heading (major) or body (minor) typeface
    else if (attr(rf, "asciiTheme") ?? attr(rf, "hAnsiTheme")) s.font = (attr(rf, "asciiTheme") ?? attr(rf, "hAnsiTheme"))!.startsWith("major") ? docTheme(ctx).major : docTheme(ctx).minor;
    // Symbol fonts are mapped to Unicode, never drawn in a stand-in, so they are not reported as missing
    if (!isSymbolFont(s.font)) ctx.fonts.add(s.font);
  }
  // Size is in half-points
  const sz = numAttr(kid(rPr, "sz"), "val");
  if (sz !== undefined && sz > 0 && sz < 4000) s.size = sz / 2;
  // Toggle properties override only when present
  const b = onOff(kid(rPr, "b")); if (b !== undefined) s.bold = b;
  const i = onOff(kid(rPr, "i")); if (i !== undefined) s.italic = i;
  const st = onOff(kid(rPr, "strike")) ?? onOff(kid(rPr, "dstrike")); if (st !== undefined) s.strike = st;
  const caps = onOff(kid(rPr, "caps")); if (caps !== undefined) s.caps = caps;
  const sc = onOff(kid(rPr, "smallCaps")); if (sc !== undefined) s.smallCaps = sc;
  // Language of the text (hyphenation patterns); bounded so a hostile value cannot grow
  const lang = attr(kid(rPr, "lang"), "val"); if (lang) s.lang = lang.slice(0, 16);
  // Character spacing (twips), horizontal scale (percent) and baseline shift (half-points), each bounded
  const sp = numAttr(kid(rPr, "spacing"), "val");
  if (sp !== undefined) { if (sp) s.spacing = Math.min(100, Math.max(-20, twipToPt(sp))); else delete s.spacing; }
  const sw = numAttr(kid(rPr, "w"), "val");
  if (sw !== undefined) { if (sw > 0 && sw !== 100) s.scale = Math.min(6, Math.max(0.01, sw / 100)); else delete s.scale; }
  const pos = numAttr(kid(rPr, "position"), "val");
  if (pos !== undefined) { if (pos) s.raise = Math.min(200, Math.max(-200, pos / 2)); else delete s.raise; }
  const u = kid(rPr, "u");
  if (u) {
    // Underline kind: Word's many values fold into the looks that differ; a colour other than "auto" is kept
    const v = attr(u, "val") ?? "single";
    s.underline = v !== "none";
    const look = v === "words" ? "words" : v === "double" || v === "wavyDouble" ? "double" : v === "thick" ? "thick" : /^dotted|^dotDash|^dotDotDash/.test(v) ? "dotted" : /^dash/.test(v) ? "dashed" : /^wav/.test(v) ? "wavy" : undefined;
    if (look) s.underlineStyle = look; else delete s.underlineStyle;
    const uc = attr(u, "color");
    if (uc && uc !== "auto" && hex6(uc)) s.underlineColor = hex6(uc)!; else delete s.underlineColor;
  }
  // "auto" colour means default ink
  const col = kid(rPr, "color"); if (col) { const v = attr(col, "val"); if (v === "auto") delete s.color; else { const c = hex6(v); if (c) s.color = c; } }
  const hl = attr(kid(rPr, "highlight"), "val"); if (hl && HIGHLIGHT[hl]) s.highlight = HIGHLIGHT[hl]!;
  const shd = hex6(attr(kid(rPr, "shd"), "fill")); if (shd) s.highlight = shd;
  const va = attr(kid(rPr, "vertAlign"), "val"); if (va === "superscript") s.vert = "sup"; else if (va === "subscript") s.vert = "sub"; else if (va === "baseline") delete s.vert;
  if (onOff(kid(rPr, "vanish"))) s.size = 0;
}

/** One border line from a w:pBdr/w:tcBorders edge; "nil"/"none" mean no line. */
function borderLine(e: XNode | undefined): BorderLine | undefined {
  const v = attr(e, "val");
  if (!e || !v || v === "nil" || v === "none") return undefined;
  // sz is in eighths of a point; double, dashed and dotted families keep their look, the rest draw single
  const style = /^(double|triple|thinThick|thickThin)/i.test(v) ? "double" : /dash/i.test(v) ? "dashed" : /dot/i.test(v) ? "dotted" : undefined;
  return { color: hex6(attr(e, "color")) ?? "#000000", width: Math.min(12, Math.max(0.25, (numAttr(e, "sz") ?? 4) / 8)), ...(style ? { style } : {}) };
}

/** Applies paragraph properties (w:pPr) on top of `p`. */
function applyPPr(p: MutablePara, pPr: XNode | undefined): void {
  // No paragraph properties: keep what the cascade gave us
  if (!pPr) return;
  // Direction: right-to-left paragraphs (on/off property)
  const bidi = kid(pPr, "bidi");
  if (bidi) { const v = attr(bidi, "val"); p.bidi = v === undefined || v === "1" || v === "on" || v === "true"; }
  // Alignment: start/end map to left/right, both/distribute to justify
  const jc = attr(kid(pPr, "jc"), "val");
  if (jc) p.align = jc === "center" ? "center" : jc === "right" || jc === "end" ? "right" : jc === "both" || jc === "distribute" ? "justify" : "left";
  // Indents in twips; hanging is stored as a negative first-line indent
  const ind = kid(pPr, "ind");
  if (ind) {
    const l = numAttr(ind, "left") ?? numAttr(ind, "start"), r = numAttr(ind, "right") ?? numAttr(ind, "end");
    if (l !== undefined) p.left = twipToPt(l);
    if (r !== undefined) p.right = twipToPt(r);
    const fl = numAttr(ind, "firstLine"), hg = numAttr(ind, "hanging");
    if (hg !== undefined) p.firstLine = -twipToPt(hg); else if (fl !== undefined) p.firstLine = twipToPt(fl);
  }
  // Spacing: before/after in twips; line in 240ths (auto) or twips (exact/atLeast)
  const sp = kid(pPr, "spacing");
  if (sp) {
    const b = numAttr(sp, "before"), a = numAttr(sp, "after"), line = numAttr(sp, "line"), rule = attr(sp, "lineRule");
    if (b !== undefined) p.before = twipToPt(b);
    if (a !== undefined) p.after = twipToPt(a);
    // Automatic spacing (HTML-style paragraphs) is 14 pt and wins over the stated value; the reader trims it later
    const flag = (n: string): boolean | undefined => { const v = attr(sp, n); return v === undefined ? undefined : v === "1" || v === "true" || v === "on"; };
    const ba = flag("beforeAutospacing"), aa = flag("afterAutospacing");
    if (ba !== undefined) { if (ba) { p.before = 14; p.beforeAuto = true; } else delete p.beforeAuto; }
    if (aa !== undefined) { if (aa) { p.after = 14; p.afterAuto = true; } else delete p.afterAuto; }
    if (line !== undefined && line > 0) {
      delete p.lineExact; delete p.lineAtLeast;
      if (rule === "exact") p.lineExact = twipToPt(line); else if (rule === "atLeast") p.lineAtLeast = twipToPt(line); else p.lineMul = line / 240;
    }
  }
  // Simple on/off flags and paragraph shading
  const kn = onOff(kid(pPr, "keepNext")); if (kn !== undefined) p.keepNext = kn;
  const kl = onOff(kid(pPr, "keepLines")); if (kl !== undefined) p.keepLines = kl;
  const pb = onOff(kid(pPr, "pageBreakBefore")); if (pb !== undefined) p.pageBreakBefore = pb;
  const wc = onOff(kid(pPr, "widowControl")); if (wc !== undefined) p.widowControl = wc;
  const sl = onOff(kid(pPr, "suppressLineNumbers")); if (sl !== undefined) p.suppressLineNumbers = sl;
  const cs = onOff(kid(pPr, "contextualSpacing")); if (cs !== undefined) p.contextual = cs;
  const nh = onOff(kid(pPr, "suppressAutoHyphens")); if (nh !== undefined) p.noHyphens = nh;
  const sg = onOff(kid(pPr, "snapToGrid")); if (sg !== undefined) { if (sg) delete p.snapToGrid; else p.snapToGrid = false; }
  const shd = hex6(attr(kid(pPr, "shd"), "fill")); if (shd) p.shade = shd;
  // Tab stops: positions in twips with alignment and leader; "clear" removes an inherited stop
  const tabs = kid(pPr, "tabs");
  if (tabs) {
    const map = new Map<number, TabStop>(p.tabs.map((t) => [Math.round(t.pos * 20), t]));
    for (const t of kids(tabs, "tab")) {
      const pos = numAttr(t, "pos") ?? 0, val = attr(t, "val") ?? "left";
      if (val === "clear") { map.delete(pos); continue; }
      const align = val === "center" ? "center" : val === "right" || val === "end" ? "right" : val === "decimal" ? "decimal" : "left";
      const ld = attr(t, "leader") ?? "none";
      const leader = ld === "dot" ? "dot" : ld === "hyphen" ? "hyphen" : ld === "underscore" || ld === "heavy" ? "underscore" : ld === "middleDot" ? "middleDot" : "none";
      map.set(pos, { pos: twipToPt(pos), align, leader });
    }
    p.tabs = [...map.values()].sort((a, b) => a.pos - b.pos);
  }
  // Paragraph borders
  const bd = kid(pPr, "pBdr");
  if (bd) {
    const top = borderLine(kid(bd, "top")), bottom = borderLine(kid(bd, "bottom")), between = borderLine(kid(bd, "between"));
    const left = borderLine(kid(bd, "left") ?? kid(bd, "start")), right = borderLine(kid(bd, "right") ?? kid(bd, "end"));
    p.borders = { ...(top ? { top } : {}), ...(bottom ? { bottom } : {}), ...(left ? { left } : {}), ...(right ? { right } : {}), ...(between ? { between } : {}) };
  }
}

/** Reads numbering definitions. */
function loadNumbering(ctx: Ctx, x: XNode | undefined): void {
  // No numbering part: lists render without labels
  if (!x) return;
  // Abstract definitions: per-level format, label text, start value and indents
  for (const a of kids(x, "abstractNum")) {
    const id = attr(a, "abstractNumId");
    if (!id) continue;
    const lv = new Map<number, NumLevel>();
    for (const l of kids(a, "lvl")) {
      const ind = path(l, "pPr", "ind");
      const left = numAttr(ind, "left") ?? numAttr(ind, "start"), hanging = numAttr(ind, "hanging");
      // The label's own run properties (font, colour, bold) and the separator after it (tab unless stated)
      const rPr = kid(l, "rPr"), suff = attr(kid(l, "suff"), "val");
      lv.set(numAttr(l, "ilvl") ?? 0, {
        fmt: attr(kid(l, "numFmt"), "val") ?? "decimal", text: attr(kid(l, "lvlText"), "val") ?? "", start: numAttr(kid(l, "start"), "val") ?? 1,
        ...(left !== undefined ? { left: twipToPt(left) } : {}), ...(hanging !== undefined ? { hanging: twipToPt(hanging) } : {}),
        ...(rPr ? { rPr } : {}), ...(suff === "space" || suff === "nothing" ? { suffix: suff } : {}),
      });
    }
    ctx.abstracts.set(id, lv);
  }
  // Concrete numbering instances point at an abstract definition, with optional start overrides
  for (const n of kids(x, "num")) {
    const id = attr(n, "numId"), abs = attr(kid(n, "abstractNumId"), "val");
    if (!id || !abs) continue;
    const overrides = new Map<number, number>();
    for (const o of kids(n, "lvlOverride")) { const s = numAttr(kid(o, "startOverride"), "val"); if (s !== undefined) overrides.set(numAttr(o, "ilvl") ?? 0, s); }
    ctx.nums.set(id, { abstractId: abs, overrides });
  }
}

/** The character a w:sym shows: symbol fonts through their tables, other fonts by their code (private-use codes shifted). */
function symChar(k: XNode): string {
  const code = parseInt(attr(k, "char") ?? "", 16);
  if (!Number.isFinite(code) || code <= 0 || code > 0x10ffff) return "•";
  // Symbol, Wingdings 1–3 and Webdings: their Unicode equivalent (a bullet when the code has none)
  const font = attr(k, "font");
  if (isSymbolFont(font)) return symbolChar(font, code) ?? "•";
  return String.fromCodePoint(code >= 0xf020 && code <= 0xf0ff ? code - 0xf000 : code);
}

/** The document theme (colours and the major/minor fonts), read once and shared by every sub-context. */
function docTheme(ctx: Ctx): Theme {
  const rel = ctx.pkg.relsOfType(ctx.main, "theme")[0];
  return (ctx.shared.theme ??= parseTheme(rel ? ctx.pkg.xml(rel.target) : undefined, undefined));
}

/**
 * The link a HYPERLINK field (`HYPERLINK "url"`, `HYPERLINK \l "bookmark"`) or a REF/PAGEREF field with `\h` points at:
 * "#name" for bookmarks, the URL otherwise. Engine: $WORDCRAFT docx read/story/fields.rs hyperlink fields.
 */
export function fieldLink(instr: string): string | undefined {
  const hl = /^\s*HYPERLINK\b(.*)$/is.exec(instr);
  if (hl) {
    // The target is the first argument (quoted or bare); \l names a bookmark inside the target document
    const rest = hl[1] ?? "";
    const url = /^\s*"([^"]*)"/.exec(rest)?.[1] ?? /^\s*([^\s\\"]+)/.exec(rest)?.[1];
    const local = /\\l\s+"([^"]*)"/.exec(rest)?.[1] ?? /\\l\s+([^\s\\]+)/.exec(rest)?.[1];
    return url ? url : local ? `#${local}` : undefined;
  }
  // REF/PAGEREF with \h link to their bookmark (the page numbers of a table of contents)
  const ref = /^\s*(?:PAGE)?REF\s+([^\s\\]+)[^]*\\h/i.exec(instr);
  return ref ? `#${ref[1]}` : undefined;
}

/** Number or bullet label for a list paragraph, advancing the counters. */
function numberLabel(ctx: Ctx, numId: string, ilvl: number): { label: string; left?: number; hanging?: number; level: NumLevel } | undefined {
  // numId 0 removes inherited numbering
  if (numId === "0") return undefined;
  const num = ctx.nums.get(numId);
  const levels = num ? ctx.abstracts.get(num.abstractId) : undefined;
  const lvl = levels?.get(ilvl);
  if (!num || !levels || !lvl) return undefined;
  const geo = { ...(lvl.left !== undefined ? { left: lvl.left } : {}), ...(lvl.hanging !== undefined ? { hanging: lvl.hanging } : {}), level: lvl };
  if (lvl.fmt === "bullet") {
    // Bullets in Symbol or Wingdings are mapped to the Unicode character they show; other private-use bullets and
    // Courier New's "o" get the standard bullet of their level
    const t = lvl.text, font = attr(kid(lvl.rPr, "rFonts"), "ascii") ?? attr(kid(lvl.rPr, "rFonts"), "hAnsi");
    const mapped = isSymbolFont(font) && [...t].every((c) => symbolChar(font, c.codePointAt(0) ?? 0)) ? mapSymbolText(font, t) : undefined;
    const ch = mapped ?? (t === "" || /[\uf000-\uf0ff]/.test(t) ? (ilvl % 3 === 1 ? "◦" : ilvl % 3 === 2 ? "▪" : "•") : t === "o" ? "◦" : t === "§" ? "▪" : t);
    return { label: ch, ...geo };
  }
  let c = ctx.counters.get(numId);
  if (!c) { c = []; ctx.counters.set(numId, c); }
  // Increment this level; deeper levels restart
  c[ilvl] = (c[ilvl] ?? (num.overrides.get(ilvl) ?? lvl.start) - 1) + 1;
  c.length = ilvl + 1;
  const counters = c;
  const label = lvl.text.replace(/%(\d)/g, (_m, d: string) => { const li = Number(d) - 1; const l = levels.get(li); return formatNum(counters[li] ?? l?.start ?? 1, l?.fmt ?? "decimal"); });
  return { label, ...geo };
}

/**
 * A chart (c:chart) or SmartArt (dgm:relIds) inside a w:drawing, drawn from vector primitives.
 * Charts reuse the shared chart renderer; SmartArt uses the drawing Word saves with the diagram (diagramDrawing).
 */
function loadVector(ctx: Ctx, drawing: XNode, w: number, h: number): VectorDraw | undefined {
  // Chart: the chart part of this part's relationships
  const chartRef = descendant(drawing, "chart");
  if (chartRef) {
    const rel = ctx.pkg.relById(ctx.part, attr(chartRef, "r:id") ?? attr(chartRef, "id"));
    const cx = rel && !rel.external ? ctx.pkg.xml(rel.target) : undefined;
    if (!cx) return undefined;
    return () => ({ items: chartDrawing(cx, w, h).drawing.items.map((it) => offsetItem(it, 0, 0)) });
  }
  // SmartArt: the data part names its drawing (dataModelExt relId); else this part's only diagram drawing
  const ids = descendant(drawing, "relIds");
  if (!ids) return undefined;
  const dm = ctx.pkg.relById(ctx.part, attr(ids, "r:dm") ?? attr(ids, "dm"));
  const data = dm && !dm.external ? ctx.pkg.xml(dm.target) : undefined;
  const extId = attr(descendant(data, "dataModelExt"), "relId");
  const rel = (extId ? ctx.pkg.relById(ctx.part, extId) : undefined) ?? ctx.pkg.rels(ctx.part).find((r) => r.type.endsWith("diagramDrawing") && !r.external);
  const tree = rel && !rel.external ? diagramTree(ctx.pkg, rel.target) : undefined;
  if (!rel || !tree) return undefined;
  // Colours and fonts come from the document's theme (Word maps bg1/tx1 like PowerPoint's default map)
  const themeRel = ctx.pkg.relsOfType(ctx.main, "theme")[0];
  const theme = parseTheme(themeRel ? ctx.pkg.xml(themeRel.target) : undefined, undefined);
  const part = rel.target;
  return (m) => drawDiagram(ctx.pkg, part, tree, theme, m);
}

/** What the shape reader needs from this document: package, part, theme, text box parsing and warnings. */
function shapeHost(ctx: Ctx): ShapeHost {
  return {
    pkg: ctx.pkg, part: ctx.part,
    // The theme is read once per document and shared by every drawing (header contexts inherit `shared`)
    theme: () => docTheme(ctx),
    blocks: (content) => {
      // Text boxes inside text boxes are followed to a fixed depth; deeper ones are dropped and reported
      if (ctx.shapeDepth >= 3) { ctx.warn("object-not-drawn"); return []; }
      // The paragraph holding the shape may be mid drop-cap or mid field: keep that state out of the box and restore it after
      const cap = ctx.pendingCap, fields = ctx.fields;
      ctx.pendingCap = undefined; ctx.fields = []; ctx.shapeDepth++;
      try {
        const out: Block[] = [];
        parseBlocks(ctx, content, out, 0);
        return out;
      } finally { ctx.shapeDepth--; ctx.pendingCap = cap; ctx.fields = fields; }
    },
    warn: (code) => ctx.warn(code),
    // Linked text box chains live as long as the document (shared with header and note contexts)
    chains: () => (ctx.shared.chains ??= new Map()),
  };
}

/** A picture from a w:drawing (inline or anchored). External links are never fetched. */
function loadImage(ctx: Ctx, drawing: XNode): Inline | undefined {
  // Charts and SmartArt first: they have no picture of their own
  const ext0 = descendant(drawing, "extent");
  const w0 = emuToPt(numAttr(ext0, "cx") ?? 0), h0 = emuToPt(numAttr(ext0, "cy") ?? 0);
  const anchor0 = kid(drawing, "anchor");
  // Shapes, text boxes and groups: their pictures are members of the drawing, not its payload. A line has no height.
  if (isShapeDrawing(drawing)) {
    const draw = w0 >= 0 && h0 >= 0 && (w0 > 0 || h0 > 0) && w0 < 5000 && h0 < 5000 ? loadShapes(shapeHost(ctx), drawing, w0, h0) : undefined;
    if (!draw) { ctx.warn("object-not-drawn"); return undefined; }
    // Like pictures: anchored objects are placed by position unless they wrap top-and-bottom (then they flow as a block)
    const floatS = anchor0 && !kid(anchor0, "wrapTopAndBottom") ? floatPos(anchor0) : undefined;
    return { t: "vector", w: w0, h: h0, draw, ...(floatS ? { float: floatS } : {}) };
  }
  if (w0 > 0 && h0 > 0 && w0 < 5000 && h0 < 5000) {
    const draw = loadVector(ctx, drawing, w0, h0);
    const float0 = anchor0 && !kid(anchor0, "wrapTopAndBottom") ? floatPos(anchor0) : undefined;
    if (draw) return { t: "vector", w: w0, h: h0, draw, ...(float0 ? { float: float0 } : {}) };
  }
  const blip = descendant(drawing, "blip");
  const rid = attr(blip, "embed");
  const ext = descendant(drawing, "extent");
  if (!rid || !ext) return undefined;
  const rel = ctx.pkg.relById(ctx.part, rid);
  const w = emuToPt(numAttr(ext, "cx") ?? 0), h = emuToPt(numAttr(ext, "cy") ?? 0);
  if (!rel || rel.external || w <= 0 || h <= 0) { ctx.warn("image-skipped"); return undefined; }
  const mime = mimeForPart(rel.target);
  const bytes = mime ? ctx.pkg.bytes(rel.target) : undefined;
  // Missing parts, unknown types and oversize images are skipped and reported once
  if (!mime || !bytes || bytes.length > MAX_IMAGE_BYTES || mime === "image/svg+xml") { ctx.warn("image-skipped"); return undefined; }
  // EMF/WMF pictures are drawn from their records as vector objects; unreadable ones are skipped
  if (mime === "image/x-emf" || mime === "image/x-wmf") {
    const pic = parseMetafile(bytes);
    if (!pic || !pic.items.length) { ctx.warn("image-skipped"); return undefined; }
    const anchorM = kid(drawing, "anchor"), floatM = anchorM && !kid(anchorM, "wrapTopAndBottom") ? floatPos(anchorM) : undefined;
    return { t: "vector", w, h, draw: () => ({ items: metafileItems(pic, { x: 0, y: 0, w, h }) }), ...(floatM ? { float: floatM } : {}) };
  }
  // Crop (a:srcRect) in 1/1000 of a percent
  const sr = descendant(drawing, "srcRect");
  const crop = sr ? { l: (numAttr(sr, "l") ?? 0) / 100000, t: (numAttr(sr, "t") ?? 0) / 100000, r: (numAttr(sr, "r") ?? 0) / 100000, b: (numAttr(sr, "b") ?? 0) / 100000 } : undefined;
  const anchor = kid(drawing, "anchor");
  // Floating pictures (except top-and-bottom wrapping, which behaves like a block) are placed by position
  const float = anchor && !kid(anchor, "wrapTopAndBottom") ? floatPos(anchor) : undefined;
  // Flips of the picture's own transform (a:xfrm flipH / flipV)
  const pxf = descendant(drawing, "xfrm"), fh = attr(pxf, "flipH") === "1", fv = attr(pxf, "flipV") === "1";
  return { t: "image", w, h, mime, bytes, ...(crop ? { crop } : {}), ...(float ? { float } : {}), ...(fh ? { flipH: true } : {}), ...(fv ? { flipV: true } : {}) };
}

/** Position of an anchored picture (wp:positionH / wp:positionV). */
function floatPos(anchor: XNode): FloatPos {
  // Horizontal and vertical anchors and what they are relative to
  const ph = kid(anchor, "positionH"), pv = kid(anchor, "positionV");
  const rh = attr(ph, "relativeFrom") ?? "column", rv = attr(pv, "relativeFrom") ?? "paragraph";
  const relH: FloatPos["relH"] = rh === "page" ? "page" : rh === "margin" || rh === "leftMargin" ? "margin" : rh === "character" ? "character" : rh === "paragraph" ? "paragraph" : "column";
  const relV: FloatPos["relV"] = rv === "page" ? "page" : rv === "margin" || rv === "topMargin" ? "margin" : rv === "line" ? "line" : "paragraph";
  // Absolute offsets are in EMU; named alignment overrides the offset when present
  const ah = textOf(kid(ph, "align")), av = textOf(kid(pv, "align"));
  // Square, tight and through wrapping all keep text out of the box plus its distances (EMU; Word's default 1/8")
  const wraps = !!(kid(anchor, "wrapSquare") ?? kid(anchor, "wrapTight") ?? kid(anchor, "wrapThrough"));
  const dist = (n: string, d: number): number => Math.min(144, Math.max(0, emuToPt(numAttr(anchor, n) ?? d)));
  return {
    relH, relV, x: emuToPt(Number(textOf(kid(ph, "posOffset")) || 0)), y: emuToPt(Number(textOf(kid(pv, "posOffset")) || 0)), behind: attr(anchor, "behindDoc") === "1",
    ...(wraps ? { wrap: { left: dist("distL", 114300), right: dist("distR", 114300), top: dist("distT", 0), bottom: dist("distB", 0) } } : {}),
    ...(ah === "left" || ah === "center" || ah === "right" ? { alignH: ah } : {}),
    ...(av === "top" || av === "center" || av === "bottom" ? { alignV: av } : {}),
  };
}

/** The link of the innermost open field whose result is being read, if it is a hyperlink. */
function fieldTarget(ctx: Ctx): string | undefined {
  // Innermost first: a PAGEREF \h inside a HYPERLINK keeps its own link, otherwise the HYPERLINK's applies
  for (let i = ctx.fields.length - 1; i >= 0; i--) { const f = ctx.fields[i]!; if (f.result && f.link) return f.link; }
  return undefined;
}

/** Kind of a field instruction that has a live value. */
function liveField(instr: string): "page" | "pages" | undefined {
  const w = instr.trim().split(/\s+/)[0]?.toUpperCase();
  return w === "PAGE" ? "page" : w === "NUMPAGES" || w === "SECTIONPAGES" ? "pages" : undefined;
}

/** The run style with the open comment and a revision mark applied. */
function marked(ctx: Ctx, st: RunStyle, revision?: "ins" | "del"): RunStyle {
  const c = ctx.openComments[ctx.openComments.length - 1];
  return { ...st, ...(revision ? { revision } : {}), ...(c !== undefined ? { comment: c } : {}) };
}

/** Converts the children of a paragraph-level container into inlines. */
function runsOf(ctx: Ctx, n: XNode, style: RunStyle, link: string | undefined, out: Inline[], marks: string[], revision?: "ins" | "del"): void {
  for (const c of kids(n)) {
    switch (c.name) {
      case "r": {
        // A run: paragraph style + run style + direct formatting
        const st: MutableRun = { ...style };
        const rs = attr(path(c, "rPr", "rStyle"), "val");
        if (rs) for (const d of chain(ctx, rs)) applyRPr(ctx, st, d.rPr);
        applyRPr(ctx, st, kid(c, "rPr"));
        // Alternate content inside a run (a drawing and its VML fallback) is replaced by the branch we read
        for (const k of expandAlternates(kids(c))) {
          if (k.name === "fldChar") {
            // Complex field: begin → instruction → separate → result runs → end; fields nest, so they are a stack
            const ty = attr(k, "fldCharType"), top = ctx.fields[ctx.fields.length - 1];
            if (ty === "begin") { if (ctx.fields.length < 32) ctx.fields.push({ instr: "", result: false, style: st }); }
            else if (ty === "separate" && top && !top.result) {
              top.result = true;
              const live = liveField(top.instr), target = fieldLink(top.instr);
              // A page count in the body itself needs a second pagination pass (headers are drawn after it anyway)
              if (live === "pages" && ctx.part === ctx.main) ctx.shared.bodyPageCount = true;
              out.push({ t: "field-begin", instr: top.instr.trim(), ...(live ? { live } : {}), style: top.style });
              if (live) top.live = live;
              if (target) top.link = target;
            } else if (ty === "end" && top) {
              // A field without "separate" still shows its code in field-code mode
              if (!top.result) out.push({ t: "field-begin", instr: top.instr.trim(), style: top.style });
              out.push({ t: "field-end" });
              ctx.fields.pop();
            }
            continue;
          }
          // Instruction text belongs to the innermost field whose result has not started
          if (k.name === "instrText") { const top = ctx.fields[ctx.fields.length - 1]; if (top && !top.result) top.instr += textOf(k); continue; }
          // Live fields drop their stored result: the layout fills in the value
          if (ctx.fields.some((f) => f.live)) continue;
          const ms = marked(ctx, st, revision);
          // The result of a HYPERLINK (or REF \h) field is a link, unless a w:hyperlink already gives one
          const lk = link ?? fieldTarget(ctx);
          // Text set in a symbol font shows the Unicode characters its codes stand for
          const tx = k.name === "t" || k.name === "delText" ? mapSymbolText(ms.font, textOf(k)) : "";
          if (k.name === "t" || k.name === "delText") out.push(lk ? { t: "text", text: tx, style: ms, link: lk } : { t: "text", text: tx, style: ms });
          else if (k.name === "tab") out.push({ t: "tab", style: ms });
          else if (k.name === "br" || k.name === "cr") { const ty = attr(k, "type"); out.push({ t: "br", kind: ty === "page" ? "page" : ty === "column" ? "column" : "line", style: ms }); }
          else if (k.name === "noBreakHyphen") out.push({ t: "text", text: "‑", style: ms });
          // A soft hyphen is an invisible break point (U+00AD); the layout shows a hyphen only where a line breaks there
          else if (k.name === "softHyphen") out.push({ t: "text", text: "\u00ad", style: ms, ...(lk ? { link: lk } : {}) });
          else if (k.name === "sym") out.push({ t: "text", text: symChar(k), style: ms, ...(lk ? { link: lk } : {}) });
          else if (k.name === "footnoteReference" || k.name === "endnoteReference") {
            // Notes are numbered by order of reference, separately for foot- and endnotes
            const foot = k.name === "footnoteReference", id = attr(k, "id") ?? "";
            const refs = foot ? ctx.fnRefs : ctx.enRefs;
            if (!refs.has(id)) refs.set(id, foot ? ++ctx.footnoteNum : ++ctx.endnoteNum);
            out.push({ t: "noteref", num: refs.get(id)!, kind: foot ? "foot" : "end", style: { ...ms, vert: "sup" } });
          } else if (k.name === "drawing") {
            const img = loadImage(ctx, k);
            if (img) out.push(lk && (img.t === "image" || img.t === "vector") ? { ...img, link: lk } : img);
          } else if (k.name === "pict" || k.name === "object") {
            // Word's text watermark (a VML WordArt shape in a header) is drawn behind every page; the first one wins
            const wm = k.name === "pict" ? vmlWatermark(k) : undefined;
            if (wm) { if (!ctx.shared.watermark) ctx.shared.watermark = wm; continue; }
            // VML pictures, text boxes, shapes and rules; an OLE object shows its preview (VML, else a DrawingML picture)
            const vml = loadVml(shapeHost(ctx), k);
            const preview = k.name === "object" && !vml.length && kid(k, "drawing") ? loadImage(ctx, kid(k, "drawing")!) : undefined;
            const objs = preview ? [preview] : vml;
            if (!objs.length) ctx.warn("object-not-drawn");
            for (const o of objs) out.push(lk && (o.t === "image" || o.t === "vector") ? { ...o, link: lk } : o);
          }
        }
        break;
      }
      case "hyperlink": {
        // External links by relationship id, internal links by bookmark anchor
        const rel = ctx.pkg.relById(ctx.part, attr(c, "r:id") ?? attr(c, "id"));
        const target = rel?.external ? rel.target : attr(c, "anchor") ? `#${attr(c, "anchor")}` : undefined;
        runsOf(ctx, c, style, target ?? link, out, marks, revision);
        break;
      }
      case "fldSimple": {
        // Simple field: the instruction is an attribute and the children hold the result
        const instr = attr(c, "instr") ?? "";
        const live = liveField(instr);
        if (live === "pages" && ctx.part === ctx.main) ctx.shared.bodyPageCount = true;
        const st: MutableRun = { ...style };
        applyRPr(ctx, st, path(c, "r", "rPr"));
        out.push({ t: "field-begin", instr: instr.trim(), ...(live ? { live } : {}), style: st });
        // A simple HYPERLINK field links its result like a complex one
        if (!live) runsOf(ctx, c, style, link ?? fieldLink(instr), out, marks, revision);
        out.push({ t: "field-end" });
        break;
      }
      // Markup compatibility around whole runs: read the chosen branch as if it were written in place
      case "AlternateContent": { const branch = chooseAlternate(c); if (branch) runsOf(ctx, branch, style, link, out, marks, revision); break; }
      // Tracked changes keep their content, marked for the markup view
      case "ins": case "moveTo": runsOf(ctx, c, style, link, out, marks, "ins"); break;
      case "del": case "moveFrom": runsOf(ctx, c, style, link, out, marks, "del"); break;
      case "commentRangeStart": { const id = ctx.commentIds.get(attr(c, "id") ?? ""); if (id !== undefined) ctx.openComments.push(id); break; }
      case "commentRangeEnd": { const id = ctx.commentIds.get(attr(c, "id") ?? ""); const i = id === undefined ? -1 : ctx.openComments.lastIndexOf(id); if (i >= 0) ctx.openComments.splice(i, 1); break; }
      case "smartTag": case "sdt": case "sdtContent": case "customXml": runsOf(ctx, c, style, link, out, marks, revision); break;
      case "bookmarkStart": { const nm = attr(c, "name"); if (nm) marks.push(nm); break; }
      // Equations: inline (m:oMath) in the run's flow, display (m:oMathPara) one per line with its justification
      case "oMath": { const eq = equationInline(c, marked(ctx, style, revision)); if (eq) out.push(eq); break; }
      case "oMathPara": {
        const jc = attr(path(c, "oMathParaPr", "jc"), "val"), align = jc === "left" ? "left" : jc === "right" ? "right" : "center";
        kids(c, "oMath").forEach((om, i) => {
          // Empty equations are skipped; the second and later ones start a new line
          const eq = equationInline(om, marked(ctx, style, revision), align);
          if (!eq) return;
          if (i) out.push({ t: "br", kind: "line", style });
          out.push(eq);
        });
        break;
      }
      // Proofing marks, permissions and other markers carry no visible content
      default: break;
    }
  }
}

/** Section setup from w:sectPr. */
function parseSectPr(ctx: Ctx, s: XNode | undefined): SectionProps {
  // No sectPr: a fresh copy of the default page (sections are filled in later, so never share the constant)
  if (!s) return { ...DEFAULT_SECTION };
  const sz = kid(s, "pgSz"), mar = kid(s, "pgMar");
  // Sizes and margins in twips; landscape pages may store width/height unswapped
  let w = numAttr(sz, "w") !== undefined ? twipToPt(numAttr(sz, "w")!) : DEFAULT_SECTION.w;
  let h = numAttr(sz, "h") !== undefined ? twipToPt(numAttr(sz, "h")!) : DEFAULT_SECTION.h;
  if (attr(sz, "orient") === "landscape" && w < h) [w, h] = [h, w];
  const m = (k: string, d: number): number => (numAttr(mar, k) !== undefined ? Math.abs(twipToPt(numAttr(mar, k)!)) : d);
  const cols = kid(s, "cols");
  const out: { -readonly [K in keyof SectionProps]: SectionProps[K] } = {
    w, h, top: m("top", 72), bottom: m("bottom", 72), left: m("left", 72), right: m("right", 72),
    continuous: attr(kid(s, "type"), "val") === "continuous",
    columns: { count: Math.min(12, Math.max(1, numAttr(cols, "num") ?? 1)), space: twipToPt(numAttr(cols, "space") ?? 720) },
    titlePg: onOff(kid(s, "titlePg")) ?? false, headerDist: m("header", 36), footerDist: m("footer", 36),
  };
  // Impossible geometry (no content area, absurd sizes) falls back to a sane page
  if (out.w - out.left - out.right < 36 || out.h - out.top - out.bottom < 36 || out.w < 72 || out.h < 72 || out.w > 14400 || out.h > 14400) return { ...DEFAULT_SECTION, columns: out.columns };
  // Header/footer parts by variant
  const part = (tag: string, type: string): readonly Block[] | undefined => {
    // Find the header/footer reference of the requested type and resolve its part
    const ref = kids(s, tag).find((r) => (attr(r, "type") ?? "default") === type);
    const rel = ref ? ctx.pkg.relById(ctx.part, attr(ref, "r:id") ?? attr(ref, "id")) : undefined;
    const x = rel && !rel.external ? ctx.pkg.xml(rel.target) : undefined;
    if (!x || !rel) return undefined;
    // Parse with the header part as base so its own relationships (pictures) resolve
    // Its own field stack, so a field left open in a header cannot swallow the body's text
    const sub = Object.assign(Object.create(ctx) as Ctx, { part: rel.target, fields: [] });
    const blocks: Block[] = [];
    parseBlocks(sub, x, blocks, 0);
    return blocks;
  };
  const hd = part("headerReference", "default"), ft = part("footerReference", "default"), fh = part("headerReference", "first"), ff = part("footerReference", "first");
  if (hd) out.header = hd; if (ft) out.footer = ft; if (fh) out.firstHeader = fh; if (ff) out.firstFooter = ff;
  const eh = part("headerReference", "even"), ef = part("footerReference", "even");
  if (eh) out.evenHeader = eh; if (ef) out.evenFooter = ef;
  // Page numbering: a restart value for the section's first page and the number format (bounded)
  const pn = kid(s, "pgNumType"), pnStart = numAttr(pn, "start"), pnFmt = attr(pn, "fmt");
  if (pnStart !== undefined && pnStart >= 0) out.pageStart = Math.min(1_000_000, pnStart);
  if (pnFmt) out.pageFormat = pnFmt;
  // Document grid: only the line types snap lines ("default" leaves them alone); pitch in twips, bounded
  const grid = kid(s, "docGrid"), gt = attr(grid, "type"), lp = numAttr(grid, "linePitch");
  if (gt && gt !== "default" && lp && lp > 0) out.linePitch = Math.min(144, Math.max(1, twipToPt(lp)));
  const pb = pageBordersOf(kid(s, "pgBorders"));
  if (pb) out.pageBorders = pb;
  // Line numbering: w:start is the number before the first line; distance in twips (Word's automatic = 18 pt)
  const ln = kid(s, "lnNumType");
  if (ln && (numAttr(ln, "countBy") ?? 1) > 0) {
    const r = attr(ln, "restart");
    out.lineNumbers = {
      start: Math.max(0, numAttr(ln, "start") ?? 0) + 1, countBy: Math.min(100, Math.max(1, numAttr(ln, "countBy") ?? 1)),
      distance: numAttr(ln, "distance") ? Math.min(144, twipToPt(numAttr(ln, "distance")!)) : 18,
      restart: r === "continuous" ? "continuous" : r === "newSection" ? "section" : "page",
    };
  }
  return out;
}

/** w:pgBorders: visible edges with their w:space (points, capped at 31 like Word) and the offset origin. */
function pageBordersOf(b: XNode | undefined): PageBorders | undefined {
  if (!b) return undefined;
  // Each visible edge keeps its line and distance; Word measures from the text unless offsetFrom="page"
  const edge = (n: string): PageBorderEdge | undefined => {
    const e = kid(b, n), line = borderLine(e);
    return line ? { line, space: Math.min(31, Math.max(0, numAttr(e, "space") ?? 24)) } : undefined;
  };
  const top = edge("top"), bottom = edge("bottom"), left = edge("left"), right = edge("right");
  // No visible edge at all: no borders
  if (!top && !bottom && !left && !right) return undefined;
  return { offsetFrom: attr(b, "offsetFrom") === "page" ? "page" : "text", ...(top ? { top } : {}), ...(bottom ? { bottom } : {}), ...(left ? { left } : {}), ...(right ? { right } : {}) };
}

/** True when a border element has at least one visible edge. */
function hasBorders(b: XNode | undefined): boolean {
  return !!b && kids(b).some((e) => !["nil", "none"].includes(attr(e, "val") ?? "none"));
}

/** Table borders: table style chain first, direct borders override. */
function tableBorders(ctx: Ctx, tblPr: XNode | undefined): boolean {
  // Borders come from the table style chain first, then direct table properties win
  let on = false;
  const styleId = attr(kid(tblPr, "tblStyle"), "val");
  if (styleId) for (const d of chain(ctx, styleId)) if (d.tblPr && kid(d.tblPr, "tblBorders")) on = hasBorders(kid(d.tblPr, "tblBorders"));
  if (kid(tblPr, "tblBorders")) on = hasBorders(kid(tblPr, "tblBorders"));
  return on;
}

/** Block-level content of a container (body, cell, header, note). Content controls are transparent. */
function parseBlocks(ctx: Ctx, parent: XNode, out: Block[], depth: number): void {
  // Paragraphs, tables (depth-limited) and transparent wrappers whose children are inlined
  for (const n of kids(parent)) {
    if (n.name === "p") {
      // A drop-cap frame paragraph becomes a floating letter at the start of the paragraph that follows it
      const cap = dropCapOf(n);
      const para = parsePara(ctx, n);
      if (cap && ctx.pendingCap === undefined) { ctx.pendingCap = { para, ...cap }; continue; }
      out.push(ctx.pendingCap ? withDropCap(ctx.pendingCap, para) : para);
      ctx.pendingCap = undefined;
    } else {
      // Anything else after a drop cap: the cap stays an ordinary paragraph
      if (ctx.pendingCap) { out.push(ctx.pendingCap.para); ctx.pendingCap = undefined; }
      if (n.name === "tbl" && depth < 8) out.push(parseTable(ctx, n, depth));
      else if (n.name === "sdt" || n.name === "sdtContent" || n.name === "ins" || n.name === "customXml") parseBlocks(ctx, n, out, depth);
      // Alternate content around blocks: read the chosen branch in place
      else if (n.name === "AlternateContent") { const branch = chooseAlternate(n); if (branch) parseBlocks(ctx, branch, out, depth); }
    }
  }
  // A drop cap at the end of a real container (body, cell, header) stays as text; wrappers pass it on
  const wrapper = ["sdt", "sdtContent", "ins", "customXml", "Choice", "Fallback"].includes(parent.name);
  if (ctx.pendingCap && !wrapper) { out.push(ctx.pendingCap.para); ctx.pendingCap = undefined; }
  // Contextual spacing needs the neighbours, so it runs once the container's paragraphs are all known
  if (!wrapper) { applyAutoSpacing(out); applyContextualSpacing(out); groupBorders(out); floatOut(out); }
}

/**
 * Automatic spacing: none before the first paragraph of a container, and none between two list items (as in an HTML
 * list). Engine: $WORDCRAFT layout::boxes paragraph_spacing (before_auto / after_auto rules).
 */
function applyAutoSpacing(blocks: Block[]): void {
  for (let i = 0; i < blocks.length; i++) {
    const cur = blocks[i]!, prev = blocks[i - 1];
    if (cur.t !== "p") continue;
    // The first paragraph's automatic space before goes; so does the gap between two listed paragraphs
    if (cur.props.beforeAuto && (i === 0 || (prev?.t === "p" && prev.props.label !== undefined && cur.props.label !== undefined))) blocks[i] = { ...cur, props: { ...cur.props, before: 0 } };
    if (prev?.t === "p" && prev.props.afterAuto && prev.props.label !== undefined && cur.props.label !== undefined) blocks[i - 1] = { ...prev, props: { ...prev.props, after: 0 } };
  }
}

/** Attribute names of a positioning element (w:tblpPr and w:framePr name the same things differently). */
interface PosNames { readonly hAnchor: string; readonly vAnchor: string; readonly x: string; readonly y: string; readonly xAlign: string; readonly yAlign: string }

/** A float position from w:tblpPr / w:framePr: anchors (page, margin, text), offsets (twips), alignment, wrap distances. */
function positioned(e: XNode, n: PosNames, d: { readonly l: string; readonly r: string; readonly t: string; readonly b: string }, wraps: boolean): FloatPos {
  const tw = (name: string): number => Math.min(14400, Math.max(-14400, numAttr(e, name) ?? 0)) / 20;
  const ha = attr(e, n.hAnchor), va = attr(e, n.vAnchor);
  // Horizontal: page, margin, or the text column; vertical: page, margin, or the paragraph that follows
  const relH: FloatPos["relH"] = ha === "page" ? "page" : ha === "margin" ? "margin" : "column";
  const relV: FloatPos["relV"] = va === "page" ? "page" : va === "margin" ? "margin" : "paragraph";
  // Named alignment wins over the offset; inside/outside are left/right on the single-sided page
  const xs = attr(e, n.xAlign), ys = attr(e, n.yAlign);
  const alignH = xs === "center" ? "center" : xs === "right" || xs === "outside" ? "right" : xs === "left" || xs === "inside" ? "left" : undefined;
  const alignV = ys === "center" ? "center" : ys === "bottom" || ys === "outside" ? "bottom" : ys === "top" || ys === "inside" ? "top" : undefined;
  const dist = (name: string): number => Math.min(144, Math.max(0, tw(name)));
  return {
    relH, relV, x: tw(n.x), y: tw(n.y), behind: false,
    ...(wraps ? { wrap: { left: dist(d.l), right: dist(d.r), top: dist(d.t), bottom: dist(d.b) } } : {}),
    ...(alignH ? { alignH } : {}), ...(alignV ? { alignV } : {}),
  };
}

/** A floating object holding Word blocks (a floating table or a text frame), sized by laying the blocks out. */
function floatingBlocks(blocks: readonly Block[], float: FloatPos, width: number | undefined, height: number | undefined, exact: boolean): Inline {
  // Without a stated width a frame shrinks to its widest line, up to a 6.5" text width
  const maxW = width ?? 468;
  const size = (m: Measurer): { w: number; h: number } => {
    const s = measureBlocks(blocks, maxW, m, width === undefined);
    return { w: s.w, h: exact && height ? height : Math.max(height ?? 0, s.h) };
  };
  return {
    t: "vector", w: maxW, h: height ?? 0, float, fit: size,
    // Drawn at its measured size with no insets; the content lays out again with the page's view and hyphenation
    draw: (m, at) => { const s = size(m); return layoutTextBox(blocks, s, { inset: { l: 0, t: 0, r: 0, b: 0 }, anchor: "t", wrap: true }, m, at); },
  };
}

/**
 * Takes floating tables and text frames out of the flow: each becomes a floating object on the next paragraph
 * (consecutive paragraphs with the same frame are one frame). Engine: $WORDCRAFT layout::float (tblpPr, framePr).
 */
function floatOut(blocks: Block[]): void {
  const out: Block[] = [];
  let pending: Inline[] = [];
  for (let i = 0; i < blocks.length; i++) {
    const b = blocks[i]!;
    if (b.t === "tbl" && b.float) {
      // A floating table: its grid width, positioned by its tblpPr
      const { float, ...table } = b;
      pending.push(floatingBlocks([table], float, table.indent + table.grid.reduce((a, g) => a + g, 0), undefined, false));
      continue;
    }
    if (b.t === "p" && b.props.frame && !b.sectionEnd) {
      // A frame: this paragraph and the following ones with the same frame properties
      const f: Frame = b.props.frame, group: Block[] = [];
      while (i < blocks.length) {
        const q = blocks[i]!;
        if (q.t !== "p" || q.props.frame?.key !== f.key || q.sectionEnd) break;
        const { frame: _f, ...props } = q.props;
        group.push({ ...q, props });
        i++;
      }
      i--;
      pending.push(floatingBlocks(group, f.float, f.w, f.h, f.exact));
      continue;
    }
    // The first ordinary paragraph after them carries the floating objects
    if (b.t === "p" && pending.length) { out.push({ ...b, inlines: [...pending, ...b.inlines] }); pending = []; continue; }
    out.push(b);
  }
  // Nothing after them in this container: an empty paragraph carries them
  if (pending.length) out.push({ t: "p", props: DEFAULT_PARA, inlines: [...pending, { t: "text", text: "", style: DEFAULT_RUN }], bookmarks: [] });
  blocks.splice(0, blocks.length, ...out);
}

/** Two border lines that look the same. */
const sameLine = (a: BorderLine | undefined, b: BorderLine | undefined): boolean => a?.color === b?.color && a?.width === b?.width && a?.style === b?.style;

/**
 * Consecutive paragraphs with the same borders and indents are one bordered box in Word: the top line only above the
 * first, the bottom only below the last, the "between" line (if any) between them. Engine: $WORDCRAFT layout::para
 * border grouping (same rule).
 */
function groupBorders(blocks: Block[]): void {
  // Same group: identical edges and between line, and the same indents (the box spans the same width)
  const same = (a: Block | undefined, b: Block | undefined): boolean => {
    if (a?.t !== "p" || b?.t !== "p") return false;
    const x = a.props.borders, y = b.props.borders;
    return !!x && !!y && sameLine(x.top, y.top) && sameLine(x.bottom, y.bottom) && sameLine(x.left, y.left) && sameLine(x.right, y.right) && sameLine(x.between, y.between) && a.props.left === b.props.left && a.props.right === b.props.right;
  };
  // Decide membership on the original borders first, then rewrite (rewriting changes what `same` would see)
  const withPrev = blocks.map((b, i) => same(blocks[i - 1], b)), withNext = blocks.map((b, i) => same(b, blocks[i + 1]));
  for (let i = 0; i < blocks.length; i++) {
    const cur = blocks[i]!;
    if (cur.t !== "p" || !cur.props.borders || (!withPrev[i] && !withNext[i])) continue;
    // Inside a group: the top becomes the between line (or nothing) and the bottom goes, except at the ends
    const { top, bottom, between, ...sides } = cur.props.borders;
    const t = withPrev[i] ? between : top, b = withNext[i] ? undefined : bottom;
    const borders = { ...sides, ...(t ? { top: t } : {}), ...(b ? { bottom: b } : {}), ...(between ? { between } : {}) };
    blocks[i] = { ...cur, props: { ...cur.props, borders, borderGroup: { first: !withPrev[i], last: !withNext[i] } } };
  }
}

/**
 * w:contextualSpacing: a paragraph that has it adds no space above (below) when the paragraph before (after) it is of the
 * same style, which is how list items sit snugly. Engine: $WORDCRAFT layout::boxes paragraph_spacing and layout::flow
 * merge_gap (same per-side rule). Differs: applied here, on neighbours in one container, not while paginating.
 */
function applyContextualSpacing(blocks: Block[]): void {
  for (let i = 0; i < blocks.length; i++) {
    const cur = blocks[i]!, next = blocks[i + 1];
    // Only adjacent paragraphs of one known style qualify; tables and unstyled paragraphs break the run
    if (cur.t !== "p" || next?.t !== "p" || cur.props.style === undefined || cur.props.style !== next.props.style) continue;
    // Each paragraph drops its own spacing toward the neighbour when it carries the flag
    if (cur.props.contextual && cur.props.after !== 0) blocks[i] = { ...cur, props: { ...cur.props, after: 0 } };
    if (next.props.contextual && next.props.before !== 0) blocks[i + 1] = { ...next, props: { ...next.props, before: 0 } };
  }
}

/** One property of a CSS-like VML style string ("a:b;c:d"), case-insensitive key. */
function vmlStyle(style: string, key: string): string | undefined {
  // Declarations separated by ";", key and value by the first ":"
  for (const decl of style.split(";")) {
    const i = decl.indexOf(":");
    if (i > 0 && decl.slice(0, i).trim().toLowerCase() === key) return decl.slice(i + 1).trim();
  }
  return undefined;
}

/** A VML length ("468pt", "6.5in", "2cm", plain number = points) in points. */
function vmlLength(v: string | undefined): number | undefined {
  // A number with an optional unit; anything else (percentages, "auto") is not a length
  const m = v ? /^(-?[\d.]+)\s*(pt|in|cm|mm|px)?$/.exec(v) : undefined;
  if (!m) return undefined;
  const n = Number(m[1]), k = m[2] === "in" ? 72 : m[2] === "cm" ? 72 / 2.54 : m[2] === "mm" ? 72 / 25.4 : m[2] === "px" ? 0.75 : 1;
  return Number.isFinite(n) && n > 0 ? Math.min(4000, n * k) : undefined;
}

/**
 * Word's text watermark: a VML shape whose v:textpath draws its string, recognised by Word's shape id
 * (PowerPlusWaterMarkObject…) or by absolute placement centred both ways. Font from the textpath style, colour from
 * fillcolor, semitransparent when v:fill has an opacity below 1, diagonal when the shape is rotated.
 * Engine: $WORDCRAFT docx read/story/vml.rs vml_watermark, render draw_watermark.
 */
function vmlWatermark(pict: XNode): Watermark | undefined {
  const shape = kids(pict).find((s) => s.name === "shape");
  const tp = kid(shape, "textpath");
  if (!shape || !tp || ["f", "false", "0"].includes(attr(tp, "on") ?? "")) return undefined;
  const style = attr(shape, "style") ?? "";
  // Only Word's watermark shape, or text placed absolutely and centred both ways (not header WordArt logos)
  const centred = (k: string): boolean => (vmlStyle(style, k) ?? "").toLowerCase() === "center";
  const word = (attr(shape, "id") ?? "").startsWith("PowerPlusWaterMarkObject");
  const placed = (vmlStyle(style, "position") ?? "").toLowerCase() === "absolute" && centred("mso-position-horizontal") && centred("mso-position-vertical");
  const text = (attr(tp, "string") ?? "").slice(0, 200);
  if ((!word && !placed) || !text.trim()) return undefined;
  const font = (vmlStyle(attr(tp, "style") ?? "", "font-family") ?? "").replace(/^["']|["']$/g, "").slice(0, 100) || "Calibri";
  // Colour: a hex value or a named colour (Word's default is silver)
  const fc = (attr(shape, "fillcolor") ?? "silver").trim().toLowerCase();
  const named: Record<string, string> = { silver: "#c0c0c0", gray: "#808080", grey: "#808080", black: "#000000", red: "#ff0000", blue: "#0000ff", white: "#ffffff" };
  const color = hex6(fc.replace(/^#/, "").slice(0, 6)) ?? named[fc.split(" ")[0] ?? ""] ?? "#c0c0c0";
  // Opacity: VML fractions ("0.5", ".5", "32768f" in 65536ths)
  const op = attr(kid(shape, "fill"), "opacity");
  const opacity = op ? (op.endsWith("f") ? Number(op.slice(0, -1)) / 65536 : Number(op)) : 1;
  const rotation = Number((vmlStyle(style, "rotation") ?? "0").replace(/fd$/, ""));
  const w = vmlLength(vmlStyle(style, "width")), h = vmlLength(vmlStyle(style, "height"));
  return { text, font, color, diagonal: Number.isFinite(rotation) && rotation !== 0, opacity: Number.isFinite(opacity) && opacity < 1 ? 0.35 : 0.8, ...(w && h ? { size: [w, h] as const } : {}) };
}

/** A drop cap's frame properties (w:framePr dropCap, lines, hSpace in twips), if the paragraph is one. */
function dropCapOf(p: XNode): { mode: "drop" | "margin"; lines: number; hSpace: number } | undefined {
  const fp = kid(kid(p, "pPr"), "framePr");
  // Only "drop" and "margin" frames are drop caps; other frames are ordinary text frames
  const mode = attr(fp, "dropCap");
  if (mode !== "drop" && mode !== "margin") return undefined;
  return { mode, lines: Math.min(10, Math.max(1, numAttr(fp, "lines") ?? 3)), hSpace: twipToPt(Math.min(14400, Math.max(0, numAttr(fp, "hSpace") ?? 0))) };
}

/**
 * Attaches a drop cap to the paragraph it introduces: the letter is a floating vector object, `lines` lines tall,
 * that text wraps around ("drop") or that hangs in the margin ("margin"). Engine: $WORDCRAFT layout ParaLayout.drop_cap.
 */
function withDropCap(cap: { para: Para; mode: "drop" | "margin"; lines: number; hSpace: number }, next: Para): Para {
  // The letter and its run style; the following paragraph's first run sets the line height it spans
  const letter = cap.para.inlines.map((i) => (i.t === "text" ? i.text : "")).join("").trim();
  const st = cap.para.inlines.find((i): i is Extract<Inline, { t: "text" }> => i.t === "text")?.style ?? DEFAULT_RUN;
  const body = next.inlines.find((i): i is Extract<Inline, { t: "text" }> => i.t === "text")?.style ?? DEFAULT_RUN;
  if (!letter) return next;
  const font = { family: st.font, size: st.size, bold: st.bold, italic: st.italic };
  const bodyFont = { family: body.font, size: body.size, bold: false, italic: false };
  const gap = Math.max(cap.mode === "drop" ? 2 : 0, cap.hSpace);
  // Line height and baseline of the n-th body line, from the body font's metrics
  const metrics = (m: Measurer): { lh: number; base: number } => {
    const v = m.vertical(bodyFont), lh = (v.ascent + v.descent + v.lineGap) * next.props.lineMul;
    return { lh, base: (cap.lines - 1) * lh + v.lineGap / 2 + v.ascent };
  };
  const inline: Inline = {
    t: "vector", w: font.size * letter.length, h: font.size * 1.2,
    // Letter width plus the gap; height of the lines it drops through; margin caps hang left of the text
    fit: (m) => { const w = m.measure(letter, font) + gap; return { w, h: metrics(m).lh * cap.lines, ...(cap.mode === "margin" ? { dx: -w } : {}) }; },
    draw: (m) => ({ items: [{ type: "text", x: 0, y: metrics(m).base, text: letter, font, color: st.color ?? "#000000", width: m.measure(letter, font) }] }),
    float: { relH: "column", relV: "paragraph", x: 0, y: 0, behind: false, ...(cap.mode === "drop" ? { wrap: { left: 0, right: 0, top: 0, bottom: 0 } } : {}) },
  };
  return { ...next, inlines: [inline, ...next.inlines] };
}

/** A paragraph: properties (defaults < style chain < direct), heading level, list label, inlines. */
function parsePara(ctx: Ctx, p: XNode): Para {
  const pPr = kid(p, "pPr");
  const props: MutablePara = { ...DEFAULT_PARA };
  const rs: MutableRun = { ...DEFAULT_RUN };
  // 1. Document defaults, then what the table style gives this cell (whole table, then its conditional parts)
  applyPPr(props, ctx.docPPr);
  applyRPr(ctx, rs, ctx.docRPr);
  for (const x of ctx.cellPPr) applyPPr(props, x);
  for (const x of ctx.cellRPr) applyRPr(ctx, rs, x);
  // 2. Style chain (also collects numbering defined by a style)
  const styleId = attr(kid(pPr, "pStyle"), "val") ?? ctx.defaultPara?.id;
  const styleChain = chain(ctx, styleId);
  let numFromStyle: XNode | undefined;
  for (const d of styleChain) { applyPPr(props, d.pPr); applyRPr(ctx, rs, d.rPr); const nm = kid(d.pPr, "numPr"); if (nm) numFromStyle = nm; }
  // 3. Direct formatting; the paragraph mark's run properties set the size of empty paragraphs
  applyPPr(props, pPr);
  const markRs: MutableRun = { ...rs };
  applyRPr(ctx, markRs, kid(pPr, "rPr"));

  // The style id lets contextual spacing recognise neighbours of the same style
  if (styleId) props.style = styleId;
  // A text frame (w:framePr that is not a drop cap) positions the paragraph like an anchored object
  const fp = kid(pPr, "framePr");
  if (fp && !attr(fp, "dropCap") && attr(fp, "wrap") !== "notBeside") {
    const wrapNone = attr(fp, "wrap") === "none";
    const float = positioned(fp, { hAnchor: "hAnchor", vAnchor: "vAnchor", x: "x", y: "y", xAlign: "xAlign", yAlign: "yAlign" }, { l: "hSpace", r: "hSpace", t: "vSpace", b: "vSpace" }, !wrapNone);
    const fw = numAttr(fp, "w"), fh = numAttr(fp, "h");
    props.frame = {
      key: Object.entries(fp.attrs).map(([k, v]) => `${k}=${v}`).sort().join(";"), float,
      ...(fw && fw > 0 ? { w: Math.min(1584, twipToPt(fw)) } : {}), ...(fh && fh > 0 ? { h: Math.min(1584, twipToPt(fh)) } : {}), exact: attr(fp, "hRule") === "exact",
    };
  }
  // Headings by style name ("heading 1"), Title, or outline level
  const name = (styleChain[styleChain.length - 1]?.name ?? "").toLowerCase();
  const hm = /^heading\s*(\d)$/.exec(name);
  const ol = numAttr(path(pPr, "outlineLvl"), "val") ?? numAttr(path(styleChain[styleChain.length - 1]?.pPr, "outlineLvl"), "val");
  if (hm) props.heading = Number(hm[1]); else if (name === "title") props.heading = 1; else if (ol !== undefined && ol < 9) props.heading = ol + 1;

  // List label and list indents (only when the paragraph has no indent of its own)
  const numPr = kid(pPr, "numPr") ?? numFromStyle;
  let pendingLabel: NumLevel | undefined;
  if (numPr) {
    const nl = numberLabel(ctx, attr(kid(numPr, "numId"), "val") ?? "0", numAttr(kid(numPr, "ilvl"), "val") ?? 0);
    if (nl) {
      props.label = nl.label;
      if (nl.level.suffix) props.labelSuffix = nl.level.suffix;
      pendingLabel = nl.level;
      if (nl.left !== undefined && numAttr(path(pPr, "ind"), "left") === undefined) props.left = nl.left;
      if (nl.hanging !== undefined && numAttr(path(pPr, "ind"), "hanging") === undefined) props.firstLine = -nl.hanging;
    }
  }

  // The label is formatted like the paragraph mark plus the level's own run properties; symbol fonts were mapped
  // to Unicode already, so the label keeps the text font instead of asking for Symbol or Wingdings
  if (pendingLabel?.rPr) {
    const ls: MutableRun = { ...markRs };
    const before = new Set(ctx.fonts);
    applyRPr(ctx, ls, pendingLabel.rPr);
    // A swapped-out bullet font is not used for drawing, so it must not be reported as substituted either
    if (isSymbolFont(ls.font) || ls.font === "Courier New") { if (!before.has(ls.font)) ctx.fonts.delete(ls.font); ls.font = markRs.font; }
    props.labelStyle = { ...ls, underline: false, strike: false };
  }
  const inlines: Inline[] = [];
  const bookmarks: string[] = [];
  runsOf(ctx, p, rs, undefined, inlines, bookmarks);
  // Empty paragraphs keep their height from the paragraph mark's font size
  // Floating objects do not flow with the text, so a paragraph holding only them is as tall as its mark
  const flows = inlines.some((i) => !((i.t === "image" || i.t === "vector") && i.float));
  if (!flows) inlines.push({ t: "text", text: "", style: markRs });
  const para: { -readonly [K in keyof Para]: Para[K] } = { t: "p", props, inlines, bookmarks };
  // A paragraph carrying sectPr ends a section
  const sect = kid(pPr, "sectPr");
  if (sect) para.sectionEnd = parseSectPr(ctx, sect);
  return para;
}

/** Which conditional parts of the table style a table uses (w:tblLook: attributes, or the older hex mask). */
interface TableLook { readonly firstRow: boolean; readonly lastRow: boolean; readonly firstCol: boolean; readonly lastCol: boolean; readonly hBand: boolean; readonly vBand: boolean }

/** Reads w:tblLook; without one, Word's default for new tables (header row, first column, banded rows). */
function tableLook(look: XNode | undefined): TableLook {
  if (!look) return { firstRow: true, lastRow: false, firstCol: true, lastCol: false, hBand: true, vBand: false };
  // Word 2010+ writes attributes; Word 2007 a hex mask (0x20 first row … 0x400 no vertical bands)
  const mask = parseInt(attr(look, "val") ?? "", 16);
  const bit = (name: string, b: number): boolean => { const a = attr(look, name); return a !== undefined ? a === "1" || a === "true" || a === "on" : Number.isFinite(mask) && (mask & b) !== 0; };
  return { firstRow: bit("firstRow", 0x20), lastRow: bit("lastRow", 0x40), firstCol: bit("firstColumn", 0x80), lastCol: bit("lastColumn", 0x100), hBand: !bit("noHBand", 0x200), vBand: !bit("noVBand", 0x400) };
}

/** An edge of a border set: `set` when the edge is stated at all ("nil" states that there is no line). */
function edgeOf(set: XNode | undefined, ...names: string[]): { set: boolean; line?: BorderLine } {
  // The first of the alternative names that is present (left/start, right/end) decides
  for (const n of names) {
    const e = kid(set, n);
    if (!e) continue;
    // Stated: a real line, or "nil"/"none" meaning the inherited line is removed
    const line = borderLine(e);
    return line ? { set: true, line } : { set: true };
  }
  return { set: false };
}

/** Cell margins from a w:tblCellMar / w:tcMar (twips) over `base`. */
function marginsOf(m: XNode | undefined, base: CellMargins): CellMargins {
  if (!m) return base;
  // Only dxa (twips) widths are absolute; other types keep the inherited value
  const side = (v: number, ...names: string[]): number => {
    for (const n of names) { const e = kid(m, n); const w = numAttr(e, "w"); if (e && w !== undefined && (attr(e, "type") ?? "dxa") === "dxa") return Math.min(144, Math.max(0, twipToPt(w))); }
    return v;
  };
  return { l: side(base.l, "left", "start"), t: side(base.t, "top"), r: side(base.r, "right", "end"), b: side(base.b, "bottom") };
}

/**
 * A table: grid, rows, and per cell the shading, borders, margins, vertical alignment and text formatting resolved
 * from the table style (whole table < bands < first/last column < first/last row < corner cells) and direct
 * formatting. Engine: $WORDCRAFT doc::table_style (conditional formatting) and layout::table (borders, margins).
 */
function parseTable(ctx: Ctx, t: XNode, depth: number): Table {
  const tblPr = kid(t, "tblPr");
  const grid = kids(kid(t, "tblGrid"), "gridCol").map((g) => twipToPt(numAttr(g, "w") ?? 0));
  const borders = tableBorders(ctx, tblPr);
  // 1. The table style chain (root first) and the table-level properties it and the table state, lowest first
  const styleChain = chain(ctx, attr(kid(tblPr, "tblStyle"), "val"));
  const tblPrs = [...styleChain.map((d) => d.tblPr), tblPr].filter((x): x is XNode => !!x);
  const tableEdge = (...names: string[]): BorderLine | undefined => {
    // The last source that states the edge wins (a "nil" there means no line)
    let line: BorderLine | undefined;
    for (const x of tblPrs) { const e = edgeOf(kid(x, "tblBorders"), ...names); if (e.set) line = e.line; }
    return line;
  };
  const edges = { top: tableEdge("top"), bottom: tableEdge("bottom"), left: tableEdge("left", "start"), right: tableEdge("right", "end"), insideH: tableEdge("insideH"), insideV: tableEdge("insideV") };
  let margins: CellMargins = { l: 5.4, t: 0, r: 5.4, b: 0 };
  for (const x of tblPrs) margins = marginsOf(kid(x, "tblCellMar"), margins);
  const look = tableLook(kid(tblPr, "tblLook"));
  const bandSize = (name: string): number => { let v = 1; for (const x of tblPrs) v = numAttr(kid(x, name), "val") ?? v; return Math.min(64, Math.max(1, v)); };
  const rowBand = bandSize("tblStyleRowBandSize"), colBand = bandSize("tblStyleColBandSize");
  // 2. Conditional parts by type, every level of the chain in order
  const conds = new Map<string, XNode[]>();
  for (const d of styleChain) for (const c of kids(d.node, "tblStylePr")) { const ty = attr(c, "type") ?? ""; conds.set(ty, [...(conds.get(ty) ?? []), c]); }
  const baseTcPr = styleChain.map((d) => kid(d.node, "tcPr")).filter((x): x is XNode => !!x);
  const trs = kids(t, "tr").slice(0, 10000);
  const rows = trs.map((tr, ri) => {
    // Grid column of each cell, counted through the spans of the cells before it
    const trPr = kid(tr, "trPr");
    const tcs = kids(tr, "tc");
    let col = 0;
    const cells = tcs.map((tc, ci): TableCell => {
      // Where the cell sits: its first grid column, whether it ends its row, whether its row ends the table
      const pr = kid(tc, "tcPr");
      const span = Math.min(64, Math.max(1, numAttr(kid(pr, "gridSpan"), "val") ?? 1));
      const startCol = col;
      col += span;
      const lastCell = ci === tcs.length - 1, lastRow = ri === trs.length - 1;
      // 3. The conditional types this cell belongs to, in Word's order of precedence (later wins)
      const types: string[] = ["wholeTable"];
      const bodyRow = ri - (look.firstRow ? 1 : 0);
      if (look.vBand && !(look.firstCol && startCol === 0) && !(look.lastCol && lastCell)) types.push(Math.floor((startCol - (look.firstCol ? 1 : 0)) / colBand) % 2 === 0 ? "band1Vert" : "band2Vert");
      if (look.hBand && bodyRow >= 0 && !(look.lastRow && lastRow)) types.push(Math.floor(bodyRow / rowBand) % 2 === 0 ? "band1Horz" : "band2Horz");
      if (look.firstCol && startCol === 0) types.push("firstCol");
      if (look.lastCol && lastCell) types.push("lastCol");
      if (look.firstRow && ri === 0) types.push("firstRow");
      if (look.lastRow && lastRow) types.push("lastRow");
      if (look.firstRow && ri === 0 && look.firstCol && startCol === 0) types.push("nwCell");
      if (look.firstRow && ri === 0 && look.lastCol && lastCell) types.push("neCell");
      if (look.lastRow && lastRow && look.firstCol && startCol === 0) types.push("swCell");
      if (look.lastRow && lastRow && look.lastCol && lastCell) types.push("seCell");
      const condNodes = types.flatMap((ty) => conds.get(ty) ?? []);
      // 4. Cell properties lowest first: the style's tcPr, its conditional tcPr, then the cell's own
      const tcPrs = [...baseTcPr, ...condNodes.map((c) => kid(c, "tcPr")).filter((x): x is XNode => !!x), ...(pr ? [pr] : [])];
      let shade: string | undefined;
      let vAlign: "center" | "bottom" | undefined;
      let cm = margins;
      // Outer edges come from the table's outer borders, inner ones from its inside lines
      const e = { top: ri === 0 ? edges.top : edges.insideH, bottom: lastRow ? edges.bottom : edges.insideH, left: startCol === 0 ? edges.left : edges.insideV, right: lastCell ? edges.right : edges.insideV };
      for (const x of tcPrs) {
        const sh = kid(x, "shd");
        if (sh) { const f = attr(sh, "fill"); shade = f && f !== "auto" ? hex6(f) : undefined; }
        const va = attr(kid(x, "vAlign"), "val");
        if (va) vAlign = va === "center" ? "center" : va === "bottom" ? "bottom" : undefined;
        cm = marginsOf(kid(x, "tcMar"), cm);
        // Cell borders: each stated edge replaces the inherited one; inside lines apply to inner edges only
        const tb = kid(x, "tcBorders");
        if (!tb) continue;
        const ih = edgeOf(tb, "insideH"), iv = edgeOf(tb, "insideV");
        if (ih.set) { if (ri > 0) e.top = ih.line; if (!lastRow) e.bottom = ih.line; }
        if (iv.set) { if (startCol > 0) e.left = iv.line; if (!lastCell) e.right = iv.line; }
        const st = edgeOf(tb, "top"), sb = edgeOf(tb, "bottom"), sl = edgeOf(tb, "left", "start"), sr = edgeOf(tb, "right", "end");
        if (st.set) e.top = st.line; if (sb.set) e.bottom = sb.line; if (sl.set) e.left = sl.line; if (sr.set) e.right = sr.line;
      }
      // 5. Text in the cell: the style's paragraph and run properties, then the conditional ones, under its own styles
      const outerP = ctx.cellPPr, outerR = ctx.cellRPr;
      ctx.cellPPr = [...styleChain.map((d) => d.pPr), ...condNodes.map((c) => kid(c, "pPr"))].filter((x): x is XNode => !!x);
      ctx.cellRPr = [...styleChain.map((d) => d.rPr), ...condNodes.map((c) => kid(c, "rPr"))].filter((x): x is XNode => !!x);
      const blocks: Block[] = [];
      try { parseBlocks(ctx, tc, blocks, depth + 1); } finally { ctx.cellPPr = outerP; ctx.cellRPr = outerR; }
      const vm = kid(pr, "vMerge");
      const cellEdges = Object.fromEntries(Object.entries(e).filter(([, v]) => v !== undefined)) as CellEdges;
      return {
        span, ...(vm ? { vmerge: attr(vm, "val") === "restart" ? "restart" as const : "cont" as const } : {}), ...(shade ? { shade } : {}), blocks,
        borders: borders || hasBorders(kid(pr, "tcBorders")), edges: cellEdges, margins: cm, ...(vAlign ? { vAlign } : {}),
      };
    });
    // Row height (twips) and rule: "exact" fixes it, otherwise it is a minimum
    const ht = numAttr(kid(trPr, "trHeight"), "val");
    const exact = attr(kid(trPr, "trHeight"), "hRule") === "exact";
    return { cells, header: onOff(kid(trPr, "tblHeader")) ?? false, cantSplit: onOff(kid(trPr, "cantSplit")) ?? false, ...(ht ? { height: Math.min(1584, twipToPt(ht)) } : {}), ...(ht && exact ? { exact: true } : {}) };
  });
  // Missing grid: equal columns derived from the widest row
  if (grid.length === 0) {
    const n = Math.max(1, ...rows.map((r) => r.cells.reduce((a, c) => a + c.span, 0)));
    for (let i = 0; i < n; i++) grid.push(72);
  }
  // Table alignment within the text width (direct, else the style's)
  let jc: string | undefined;
  for (const x of tblPrs) jc = attr(kid(x, "jc"), "val") ?? jc;
  const align = jc === "center" ? "center" : jc === "right" || jc === "end" ? "right" : undefined;
  // A floating table (w:tblpPr) is positioned like an anchored object and text wraps around it
  const tp = kid(tblPr, "tblpPr");
  const float = tp ? positioned(tp, { hAnchor: "horzAnchor", vAnchor: "vertAnchor", x: "tblpX", y: "tblpY", xAlign: "tblpXSpec", yAlign: "tblpYSpec" }, { l: "leftFromText", r: "rightFromText", t: "topFromText", b: "bottomFromText" }, true) : undefined;
  return { t: "tbl", grid, rows, borders, indent: twipToPt(numAttr(kid(tblPr, "tblInd"), "w") ?? 0), ...(align ? { align } : {}), ...(float ? { float } : {}) };
}

/** Notes part (footnotes/endnotes): bodies keyed by display number, each prefixed with its number. */
function readNotes(ctx: Ctx, partName: string | undefined, tag: string, refs: ReadonlyMap<string, number>): Map<number, readonly Block[]> {
  // Parse the notes part (if any) against its own relationships
  const out = new Map<number, readonly Block[]>();
  const x = partName ? ctx.pkg.xml(partName) : undefined;
  if (!x || !partName) return out;
  // Its own field stack, so a field left open in a note cannot swallow the body's text
  const sub = Object.assign(Object.create(ctx) as Ctx, { part: partName, fields: [] });
  // Every referenced note becomes blocks with its number prefixed to the first paragraph
  for (const fn of kids(x, tag)) {
    const num = refs.get(attr(fn, "id") ?? "");
    // Separator notes (ids -1/0) are never referenced and are skipped
    if (num === undefined) continue;
    const fb: Block[] = [];
    parseBlocks(sub, fn, fb, 0);
    const first = fb.findIndex((b) => b.t === "p");
    const p = fb[first];
    if (p && p.t === "p") fb[first] = { ...p, inlines: [{ t: "text", text: `${num} `, style: { ...DEFAULT_RUN, size: 9, vert: "sup" } }, ...p.inlines] };
    out.set(num, fb);
  }
  return out;
}

/** Reads a .docx package into the Word model. */
/** The four embed slots of a font in the font table and the style each one holds. */
const EMBEDS: readonly [string, FontFile["style"]][] = [["embedRegular", "regular"], ["embedBold", "bold"], ["embedItalic", "italic"], ["embedBoldItalic", "bold-italic"]];

/**
 * Fonts embedded through the font table (w:font/w:embed*): each part de-obfuscated with its w:fontKey.
 * At most 64 faces and the package part limit in total. Engine: $WORDCRAFT docx::fonts::fonts_within.
 */
function readEmbeddedFonts(pkg: OpcPackage, root: string, limits: OpenLimits): FontFile[] {
  // The font table part hangs off the main document; its own relationships name the font parts
  const tablePart = pkg.relsOfType(root, "fontTable")[0]?.target;
  const table = tablePart ? pkg.xml(tablePart) : undefined;
  if (!table || !tablePart) return [];
  const out: FontFile[] = [];
  let budget = limits.maxPartBytes;
  // One face per (font, slot); relationships of the font table part point at the .odttf parts
  for (const f of kids(table, "font")) {
    const family = attr(f, "name");
    if (!family) continue;
    for (const [slot, style] of EMBEDS) {
      const e = kid(f, slot);
      const rel = e ? pkg.relById(tablePart, attr(e, "r:id") ?? attr(e, "id")) : undefined;
      if (!e || !rel || rel.external || out.length >= 64) continue;
      const bytes = pkg.bytes(rel.target);
      if (!bytes || bytes.length > MAX_EMBEDDED_FONT_BYTES || bytes.length > budget) continue;
      // A missing key means the part is stored plain; a malformed key makes the face unusable
      const keyText = attr(e, "fontKey");
      const key = keyText ? fontKey(keyText) : undefined;
      if (keyText && !key) continue;
      budget -= bytes.length;
      out.push({ id: `embedded:${rel.target}:${style}`, family, style, bytes: key ? deobfuscateFont(bytes, key) : bytes });
    }
  }
  return out;
}

export function readDocx(pkg: OpcPackage, limits: OpenLimits): WordModel {
  // 1. Main part from the package relationships (a bad target falls back to the conventional path)
  const declared = pkg.relsOfType("", "officeDocument")[0]?.target;
  const root = declared && pkg.has(declared) ? declared : "word/document.xml";
  const doc = pkg.xml(root);
  const body = kid(doc, "body");
  if (!doc || !body) throw new CorruptDocumentError("missing word/document.xml");
  const ctx = new Ctx(pkg, root, limits);
  const rel = (t: string): string | undefined => pkg.relsOfType(root, t)[0]?.target;
  // 2. Styles, numbering and comment ids before any paragraph
  loadStyles(ctx, pkg.xml(rel("styles") ?? "word/styles.xml"));
  loadNumbering(ctx, pkg.xml(rel("numbering") ?? "word/numbering.xml"));
  const comments = new Map<number, { author?: string; text: string }>();
  const cx = pkg.xml(rel("comments") ?? "word/comments.xml");
  for (const c of kids(cx, "comment")) {
    const id = comments.size + 1;
    ctx.commentIds.set(attr(c, "id") ?? "", id);
    const author = attr(c, "author");
    comments.set(id, { ...(author ? { author } : {}), text: kids(c, "p").map((p) => textOf(p)).join("\n") });
  }
  // 3. Body blocks
  const blocks: Block[] = [];
  parseBlocks(ctx, body, blocks, 0);
  const finalSection = parseSectPr(ctx, kid(body, "sectPr"));
  // 4. Sections without their own header/footer inherit the previous section's
  let prev: SectionProps | undefined;
  for (const sec of [...blocks.flatMap((b) => (b.t === "p" && b.sectionEnd ? [b.sectionEnd] : [])), finalSection]) {
    if (prev) {
      const s = sec as { -readonly [K in keyof SectionProps]: SectionProps[K] };
      if (!s.header && prev.header) s.header = prev.header;
      if (!s.footer && prev.footer) s.footer = prev.footer;
      if (!s.firstHeader && prev.firstHeader) s.firstHeader = prev.firstHeader;
      if (!s.firstFooter && prev.firstFooter) s.firstFooter = prev.firstFooter;
      if (!s.evenHeader && prev.evenHeader) s.evenHeader = prev.evenHeader;
      if (!s.evenFooter && prev.evenFooter) s.evenFooter = prev.evenFooter;
    }
    prev = sec;
  }
  // 5. Notes and metadata
  const footnotes = readNotes(ctx, rel("footnotes") ?? (pkg.has("word/footnotes.xml") ? "word/footnotes.xml" : undefined), "footnote", ctx.fnRefs);
  const endnotes = readNotes(ctx, rel("endnotes") ?? (pkg.has("word/endnotes.xml") ? "word/endnotes.xml" : undefined), "endnote", ctx.enRefs);
  const core = pkg.xml("docProps/core.xml");
  const title = textOf(kid(core, "title")), author = textOf(kid(core, "creator"));
  const embeddedFonts = readEmbeddedFonts(pkg, root, limits);
  const watermark = ctx.shared.watermark;
  // Settings: different odd and even pages; the document's page colour ("auto" = none)
  const settings = pkg.xml(rel("settings") ?? "word/settings.xml");
  const evenAndOdd = onOff(kid(settings, "evenAndOddHeaders")) === true;
  // Automatic hyphenation: zone in twips (Word's default 0.25"), capitals, consecutive-hyphen limit (0 = no limit)
  const hyphenation = onOff(kid(settings, "autoHyphenation")) ? {
    auto: true, zone: Math.min(1584, Math.max(0, twipToPt(numAttr(kid(settings, "hyphenationZone"), "val") ?? 360))),
    caps: !onOff(kid(settings, "doNotHyphenateCaps")), limit: Math.min(100, Math.max(0, numAttr(kid(settings, "consecutiveHyphenLimit"), "val") ?? 0)),
  } : undefined;
  const bg = attr(kid(doc, "background"), "color"), background = bg && bg !== "auto" ? hex6(bg) : undefined;
  return {
    ...(evenAndOdd ? { evenAndOdd } : {}), ...(background ? { background } : {}), ...(hyphenation ? { hyphenation } : {}), ...(ctx.shared.bodyPageCount ? { bodyPageCount: true } : {}), blocks, finalSection, footnotes, endnotes, comments, warnings: ctx.warnings, fonts: ctx.fonts, sourceFormat: "docx", ...(title ? { title } : {}), ...(author ? { author } : {}), ...(embeddedFonts.length ? { embeddedFonts } : {}), ...(watermark ? { watermark } : {}) };
}
