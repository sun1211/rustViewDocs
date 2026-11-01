// XLSX reader: workbook, shared strings, styles, sheets, comments, hyperlinks, conditional formatting.

import { CorruptDocumentError, MAX_COLS, MAX_ROWS, parseA1, type StyleRecord } from "@viewdocs/core";
import type { OpcPackage } from "../package/opc.js";
import { attr, kid, kids, numAttr, onOff, path, textOf, type XNode } from "../package/xml.js";
import { applyTint, hex6 } from "../color.js";
import { parseFormula, printNode, shiftNode } from "./formula/ast.js";
import { builtinFormat } from "./numfmt.js";
import { emptySheet, setCell, type Anchor, type Cell, type CfRule, type DrawingObj, type Rng, type SheetModel, type WorkbookModel } from "./model.js";
import { mimeForPart } from "../package/opc.js";

const corrupt = (reason: string): CorruptDocumentError => new CorruptDocumentError(reason);
type MRule = { -readonly [K in keyof CfRule]: CfRule[K] };

/** Legacy 64-colour palette (BIFF/xlsx indexed colours). */
export const INDEXED = ["000000","FFFFFF","FF0000","00FF00","0000FF","FFFF00","FF00FF","00FFFF","000000","FFFFFF","FF0000","00FF00","0000FF","FFFF00","FF00FF","00FFFF","800000","008000","000080","808000","800080","008080","C0C0C0","808080","9999FF","993366","FFFFCC","CCFFFF","660066","FF8080","0066CC","CCCCFF","000080","FF00FF","FFFF00","00FFFF","800080","800000","008080","0000FF","00CCFF","CCFFFF","CCFFCC","FFFF99","99CCFF","FF99CC","CC99FF","FFCC99","3366FF","33CCCC","99CC00","FFCC00","FF9900","FF6600","666699","969696","003366","339966","003300","333300","993300","993366","333399","333333"];
const DEFAULT_THEME = ["FFFFFF","000000","E7E6E6","44546A","4472C4","ED7D31","A5A5A5","FFC000","5B9BD5","70AD47","0563C1","954F72"];

export function parseThemeColors(theme: XNode | undefined): string[] {
  // Theme colours in scheme order: dk1, lt1, dk2, lt2, accent1-6, hlink, folHlink
  const scheme = path(theme, "themeElements", "clrScheme");
  if (!scheme) return DEFAULT_THEME.map((c) => `#${c.toLowerCase()}`);
  const order = ["dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];
  // Each scheme slot holds either an explicit hex colour or a system colour with a last-known value
  return order.map((n, i) => {
    // The colour is the first child element of the slot; missing slots fall back to the Office defaults
    const c = kid(scheme, n);
    const el = c && kids(c)[0];
    return hex6(attr(el, "val") ?? attr(el, "lastClr")) ?? `#${DEFAULT_THEME[i === 0 ? 1 : i === 1 ? 0 : i]!.toLowerCase()}`;
  });
}

/** Excel theme index order is lt1, dk1, lt2, dk2, accents (it swaps the first two pairs relative to the scheme). */
function themeByIndex(theme: string[], i: number): string {
  // Excel theme indexes swap the first two pairs relative to the scheme order (0 = lt1, 1 = dk1, ...)
  const map = [1, 0, 3, 2, 4, 5, 6, 7, 8, 9, 10, 11];
  return theme[map[i] ?? 0] ?? "#000000";
}

function colorOf(n: XNode | undefined, theme: string[], dflt: string | undefined): string | undefined {
  if (!n) return dflt;
  // Colour sources in priority order: explicit ARGB, theme index with tint, legacy palette index
  const rgbv = attr(n, "rgb");
  if (rgbv) return hex6(rgbv.length === 8 ? rgbv.slice(2) : rgbv) ?? dflt;
  // Theme colours can be lightened/darkened with a tint (-1..1)
  const th = numAttr(n, "theme");
  if (th !== undefined) return applyTint(themeByIndex(theme, th), numAttr(n, "tint") ?? 0);
  // Indexed colours use the legacy 64-colour palette; 64/65 are system fore/background
  const ix = numAttr(n, "indexed");
  if (ix !== undefined) return ix === 64 ? "#000000" : ix === 65 ? "#ffffff" : hex6(INDEXED[ix]) ?? dflt;
  if (attr(n, "auto") === "1") return dflt;
  return dflt;
}

export interface StyleBook { records: StyleRecord[]; dxfs: NonNullable<CfRule["dxf"]>[]; formats: Map<number, string> }

export function parseStyles(x: XNode | undefined, theme: string[]): StyleBook {
  const formats = new Map<number, string>();
  // Custom number formats (ids >= 164); built-in ids come from the numfmt table
  for (const nf of kids(kid(x, "numFmts"), "numFmt")) {
    const id = numAttr(nf, "numFmtId");
    if (id !== undefined) formats.set(id, attr(nf, "formatCode") ?? "General");
  }
  // Fonts, fills and borders are shared tables referenced by index from each cell format
  const fonts = kids(kid(x, "fonts"), "font").map((f) => ({
    name: attr(kid(f, "name"), "val") ?? "Calibri",
    size: numAttr(kid(f, "sz"), "val") ?? 11,
    bold: onOff(kid(f, "b")) ?? false,
    italic: onOff(kid(f, "i")) ?? false,
    underline: kid(f, "u") ? attr(kid(f, "u"), "val") ?? "single" : "none",
    strike: onOff(kid(f, "strike")) ?? false,
    color: colorOf(kid(f, "color"), theme, "#000000")!,
  }));
  // Only solid pattern fills are drawn; "none" and gray125 (the default marker) mean no fill
  const fills = kids(kid(x, "fills"), "fill").map((f) => {
    const p = kid(f, "patternFill");
    if (!p || attr(p, "patternType") === "none" || !attr(p, "patternType")) return undefined;
    return colorOf(kid(p, "fgColor"), theme, "#d9d9d9");
  });
  // A border edge exists only if it has a style; its colour defaults to black
  const edge = (b: XNode, name: string) => {
    const e = kid(b, name);
    const style = attr(e, "style");
    return style ? { style, color: colorOf(kid(e, "color"), theme, "#000000")! } : undefined;
  };
  const borders = kids(kid(x, "borders"), "border").map((b) => {
    const out: { left?: { style: string; color: string }; right?: { style: string; color: string }; top?: { style: string; color: string }; bottom?: { style: string; color: string } } = {};
    for (const side of ["left", "right", "top", "bottom"] as const) { const e = edge(b, side); if (e) out[side] = e; }
    return out;
  });
  // cellXfs are the final cell formats: each combines a font, fill, border, number format and alignment
  const xfs = kids(kid(x, "cellXfs"), "xf");
  const records: StyleRecord[] = (xfs.length ? xfs : [{ name: "xf", attrs: {}, children: [] } as XNode]).map((xf) => {
    // Horizontal/vertical alignment, wrapping, indent and rotation
    const al = kid(xf, "alignment");
    const id = numAttr(xf, "numFmtId") ?? 0;
    return {
      font: fonts[numAttr(xf, "fontId") ?? 0] ?? { name: "Calibri", size: 11, bold: false, italic: false, underline: "none", strike: false, color: "#000000" },
      ...(fills[numAttr(xf, "fillId") ?? 0] ? { fill: fills[numAttr(xf, "fillId") ?? 0]! } : {}),
      borders: borders[numAttr(xf, "borderId") ?? 0] ?? {},
      align: {
        h: attr(al, "horizontal") ?? "general", v: attr(al, "vertical") ?? "bottom",
        wrap: attr(al, "wrapText") === "1", shrink: attr(al, "shrinkToFit") === "1",
        indent: numAttr(al, "indent") ?? 0, rotation: numAttr(al, "textRotation") ?? 0,
      },
      // Custom format first, then built-in, else General
      numFmt: formats.get(id) ?? builtinFormat(id) ?? "General",
    };
  });
  // Differential formats used by conditional formatting rules
  const dxfs = kids(kid(x, "dxfs"), "dxf").map((d): NonNullable<CfRule["dxf"]> => {
    const fill = colorOf(kid(kid(kid(d, "fill"), "patternFill"), "bgColor"), theme, undefined) ?? colorOf(kid(kid(kid(d, "fill"), "patternFill"), "fgColor"), theme, undefined);
    const color = colorOf(kid(kid(d, "font"), "color"), theme, undefined), bold = onOff(kid(kid(d, "font"), "b")), italic = onOff(kid(kid(d, "font"), "i"));
    return { ...(fill ? { fill } : {}), ...(color ? { color } : {}), ...(bold !== undefined ? { bold } : {}), ...(italic !== undefined ? { italic } : {}) };
  });
  return { records, dxfs, formats };
}

function sharedStrings(x: XNode | undefined): string[] {
  // Phonetic runs (rPh) are annotations, not part of the string.
  // Rich strings are concatenated runs; phonetic runs (rPh) are annotations and are not shown
  const textOfSi = (si: XNode): string => {
    const direct = kid(si, "t");
    if (direct) return textOf(direct);
    return kids(si, "r").map((r) => textOf(kid(r, "t"))).join("");
  };
  return kids(x, "si").map(textOfSi);
}

function parseRange(ref: string): Rng | undefined {
  // "A1:C20" -> start and end cells; a single cell is a one-cell range
  const [a, b] = ref.split(":");
  const p = parseA1(a ?? "");
  if (!p) return undefined;
  const q = b ? parseA1(b) : p;
  if (!q) return undefined;
  // Normalise so r0/c0 is always the top-left even if the range was written backwards
  return { r0: Math.min(p.row, q.row), c0: Math.min(p.col, q.col), r1: Math.max(p.row, q.row), c1: Math.max(p.col, q.col) };
}

function parseSqref(s: string | undefined): Rng[] {
  return (s ?? "").split(/\s+/).filter(Boolean).map(parseRange).filter((r): r is Rng => !!r);
}

const PX_PER_CHAR = 7;
const colPx = (w: number) => Math.round(w * PX_PER_CHAR);
const ptPx = (pt: number) => (pt * 96) / 72;

/** A cfvo threshold (type, value, and whether the comparison is ≥). */
function cfvo(c: XNode): { type: string; val?: string; gte: boolean } {
  const val = attr(c, "val");
  return { type: attr(c, "type") ?? "min", ...(val !== undefined ? { val } : {}), gte: attr(c, "gte") !== "0" };
}

function parseCf(sheet: XNode, dxfs: StyleBook["dxfs"], theme: string[]): CfRule[] {
  const rules: CfRule[] = [];
  // Each block applies its rules to a space-separated list of ranges
  for (const cf of kids(sheet, "conditionalFormatting")) {
    const ranges = parseSqref(attr(cf, "sqref"));
    for (const r of kids(cf, "cfRule")) {
      // Map each rule type to our evaluated kinds; unsupported ones are kept as "unsupported" and ignored
      const type = attr(r, "type") ?? "";
      const base: MRule = { ranges, priority: numAttr(r, "priority") ?? 1_000_000, kind: "unsupported", formulas: kids(r, "formula").map((f) => textOf(f)), showValue: true };
      const op = attr(r, "operator"), text = attr(r, "text"), dxf = dxfs[numAttr(r, "dxfId") ?? -1];
      if (op) base.operator = op;
      if (text) base.text = text;
      if (dxf) base.dxf = dxf;
      switch (type) {
        case "cellIs": base.kind = "cellIs"; break;
        case "containsText": case "notContainsText": case "beginsWith": case "endsWith":
          base.kind = "text"; base.operator = type; break;
        // 2 or 3 colour stops with value thresholds (cfvo)
        case "colorScale": {
          const cs = kid(r, "colorScale");
          base.kind = "colorScale";
          base.cfvo = kids(cs, "cfvo").map(cfvo);
          base.colors = kids(cs, "color").map((c) => colorOf(c, theme, "#ffffff")!);
          break;
        }
        // In-cell bar with a colour and optional hidden value
        case "dataBar": {
          const db = kid(r, "dataBar");
          base.kind = "dataBar";
          base.cfvo = kids(db, "cfvo").map(cfvo);
          base.barColor = colorOf(kid(db, "color"), theme, "#638ec6") ?? "#638ec6";
          base.showValue = attr(db, "showValue") !== "0";
          break;
        }
        case "top10": base.kind = "top10"; base.rank = numAttr(r, "rank") ?? 10; base.bottom = attr(r, "bottom") === "1"; base.percent = attr(r, "percent") === "1"; break;
        case "aboveAverage": base.kind = "aboveAverage"; base.below = attr(r, "aboveAverage") === "0"; break;
        case "duplicateValues": base.kind = "duplicates"; break;
        case "uniqueValues": base.kind = "uniques"; break;
        case "containsBlanks": base.kind = "blanks"; break;
        case "notContainsBlanks": base.kind = "notBlanks"; break;
        case "containsErrors": base.kind = "errors"; break;
        case "notContainsErrors": base.kind = "noErrors"; break;
        // Formula rules evaluate with the formula engine relative to each cell
        case "expression": base.kind = "expression"; break;
        // Icon sets: thresholds per icon (cfvo), optional reverse order, optional hidden value
        case "iconSet": {
          const is = kid(r, "iconSet");
          base.kind = "iconSet";
          base.iconSet = attr(is, "iconSet") ?? "3TrafficLights1";
          base.cfvo = kids(is, "cfvo").map(cfvo);
          base.reverse = attr(is, "reverse") === "1";
          base.showValue = attr(is, "showValue") !== "0";
          break;
        }
        default: break;
      }
      rules.push(base);
    }
  }
  // Lower priority number = higher precedence
  return rules.sort((a, b) => a.priority - b.priority);
}

function anchorPt(n: XNode | undefined): Anchor["from"] {
  if (!n) return undefined;
  const t = (k: string) => Number(textOf(kid(n, k)) || 0);
  return { c: t("col"), r: t("row"), co: t("colOff"), ro: t("rowOff") };
}

function parseDrawing(pkg: OpcPackage, part: string): DrawingObj[] {
  // Drawing part: a list of anchored objects (pictures, charts) positioned by cell offsets
  const x = pkg.xml(part);
  const rels = pkg.rels(part);
  const out: DrawingObj[] = [];
  // Three anchor kinds: two cells, one cell plus size, or absolute position
  for (const a of kids(x)) {
    if (!["twoCellAnchor", "oneCellAnchor", "absoluteAnchor"].includes(a.name)) continue;
    const anchor: Anchor = { from: anchorPt(kid(a, "from")), to: anchorPt(kid(a, "to")) };
    const ext = kid(a, "ext");
    if (ext) anchor.ext = { cx: numAttr(ext, "cx") ?? 0, cy: numAttr(ext, "cy") ?? 0 };
    const pos = kid(a, "pos");
    if (pos) anchor.pos = { x: numAttr(pos, "x") ?? 0, y: numAttr(pos, "y") ?? 0 };
    // Pictures are loaded from the drawing's own relationships; non-image types are skipped
    const pic = kid(a, "pic");
    if (pic) {
      const rel = rels.find((r) => r.id === attr(path(pic, "blipFill", "blip"), "embed"));
      const mime = rel && !rel.external ? mimeForPart(rel.target) : undefined;
      const bytes = mime && rel ? pkg.bytes(rel.target) : undefined;
      if (bytes && mime && bytes.length < 32 * 1024 * 1024) out.push({ kind: "image", anchor, mime, bytes });
      continue;
    }
    // Charts are referenced by relationship id to a chart part
    const chartEl = (() => { const gf = kid(a, "graphicFrame"); const g = path(gf, "graphic", "graphicData"); return kid(g, "chart"); })();
    if (chartEl) {
      const rel = rels.find((r) => r.id === (attr(chartEl, "r:id") ?? attr(chartEl, "id")));
      const cx = rel && !rel.external ? pkg.xml(rel.target) : undefined;
      if (cx) out.push({ kind: "chart", anchor, chart: cx });
    }
  }
  return out;
}

function parseSparklines(x: XNode, theme: string[]): SheetModel["sparks"] {
  const out: SheetModel["sparks"] = [];
  // Sparklines live in an extension list (x14); search it iteratively
  const stack: XNode[] = [kid(x, "extLst")].filter((n): n is XNode => !!n);
  while (stack.length) {
    const n = stack.pop()!;
    // One group = shared type and colour for several sparklines
    if (n.name === "sparklineGroup") {
      const t = attr(n, "type");
      // line (default), column or win/loss ("stacked")
      const kind = t === "column" ? "column" : t === "stacked" ? "winloss" : "line";
      const color = colorOf(kid(n, "colorSeries"), theme, "#376092")!;
      for (const sp of kids(kid(n, "sparklines"), "sparkline")) {
        const dest = parseA1(textOf(kid(sp, "sqref")).split(":")[0] ?? "");
        // Source range, possibly on another sheet: "Sheet1!A1:E1"
        const f = textOf(kid(sp, "f"));
        const bang = f.lastIndexOf("!");
        const range = parseRange(bang >= 0 ? f.slice(bang + 1) : f);
        if (dest && range) out.push({ kind, color, r: dest.row, c: dest.col, sheet: bang >= 0 ? f.slice(0, bang).replace(/^'|'$/g, "").replace(/''/g, "'") : undefined, range });
      }
    } else for (const c of n.children) if (typeof c !== "string") stack.push(c);
  }
  return out;
}

function parseSheet(name: string, x: XNode, strings: string[], book: StyleBook, theme: string[], pkg: OpcPackage, part: string, date1904: boolean): SheetModel {
  // Defaults for row height and column width
  const fmt = kid(x, "sheetFormatPr");
  const defaultRowPt = numAttr(fmt, "defaultRowHeight") ?? 15;
  // Excel rounds the base width plus 5 px of padding up to a multiple of 8 px (8 chars -> 64 px).
  const defaultColPx = numAttr(fmt, "defaultColWidth") !== undefined ? colPx(numAttr(fmt, "defaultColWidth")!) : Math.ceil(((numAttr(fmt, "baseColWidth") ?? 8) * PX_PER_CHAR + 5) / 8) * 8;
  // Sheet model being filled in; geometry is stored sparsely (only non-default rows/columns)
  const m: SheetModel = { ...emptySheet(name), defaultColW: defaultColPx, defaultRowH: ptPx(defaultRowPt), cf: parseCf(x, book.dxfs, theme) };
  // Shared formulas: the master's AST and position per shared index, so children get their own shifted text
  const shared = new Map<string, { ast: ReturnType<typeof parseFormula>; r: number; c: number }>();

  // View settings: gridlines, headings, zoom, right-to-left, frozen panes
  const view = kid(kid(x, "sheetViews"), "sheetView");
  if (view) {
    m.showGridlines = attr(view, "showGridLines") !== "0";
    m.showHeadings = attr(view, "showRowColHeaders") !== "0";
    m.rtl = attr(view, "rightToLeft") === "1";
    m.zoom = (numAttr(view, "zoomScale") ?? 100) / 100;
    const pane = kid(view, "pane");
    // Only frozen panes matter for a viewer (split panes are scroll regions)
    if (pane && attr(pane, "state") === "frozen") {
      const cols = numAttr(pane, "xSplit") ?? 0, rows = numAttr(pane, "ySplit") ?? 0;
      if (cols > 0 || rows > 0) m.freeze = { rows: Math.min(rows, MAX_ROWS), cols: Math.min(cols, MAX_COLS) };
    }
  }

  // Column definitions cover ranges (min..max) with one width
  for (const col of kids(kid(x, "cols"), "col")) {
    const min = (numAttr(col, "min") ?? 1) - 1, max = Math.min((numAttr(col, "max") ?? 1) - 1, MAX_COLS - 1);
    const w = numAttr(col, "width");
    // Ranges to the end of the sheet only set the default for untouched columns; cap what we materialise.
    // Cap materialised columns: a range like 1..16384 would otherwise create thousands of entries
    for (let c = min; c <= max && c < min + 2048; c++) {
      if (w !== undefined) m.colWidths.set(c, colPx(w));
      if (attr(col, "hidden") === "1") m.hiddenCols.add(c);
      // Outline (grouping) level and collapsed state per column
      const lvl = numAttr(col, "outlineLevel") ?? 0;
      if (lvl > 0 || attr(col, "collapsed") === "1") m.colLevels.set(c, { level: lvl, collapsed: attr(col, "collapsed") === "1" });
    }
    if (max - min >= 2048 && w !== undefined && min <= 0) m.defaultColW = colPx(w);
  }

  // Rows and cells may omit their r="" address; then they follow the previous one
  let rowCursor = -1;
  for (const row of kids(kid(x, "sheetData"), "row")) {
    // Row numbers are 1-based in the file, 0-based here
    const rn = numAttr(row, "r");
    const r = rn !== undefined ? rn - 1 : rowCursor + 1;
    rowCursor = r;
    // Out-of-grid rows are ignored (hostile or corrupt files)
    if (r < 0 || r >= MAX_ROWS) continue;
    const ht = numAttr(row, "ht");
    // Row height in points -> px; only explicit heights are stored
    if (ht !== undefined && attr(row, "customHeight") !== "0") m.rowHeights.set(r, ptPx(ht));
    if (attr(row, "hidden") === "1") m.hiddenRows.add(r);
    // Outline (grouping) level and collapsed state per row
    const rl = numAttr(row, "outlineLevel") ?? 0;
    if (rl > 0 || attr(row, "collapsed") === "1") m.rowLevels.set(r, { level: rl, collapsed: attr(row, "collapsed") === "1" });
    let colCursor = -1;
    // Each cell: address, type (t), style (s), value (v) and optional formula (f)
    for (const c of kids(row, "c")) {
      const ref = attr(c, "r");
      const pos = ref ? parseA1(ref) : undefined;
      const col = pos ? pos.col : colCursor + 1;
      colCursor = col;
      if (col < 0 || col >= MAX_COLS) continue;
      // Cell types: s shared string, str formula string, inlineStr, b bool, e error, d ISO date, n number
      const t = attr(c, "t") ?? "n";
      const vNode = kid(c, "v");
      const v = vNode ? textOf(vNode) : undefined;
      const f = kid(c, "f");
      let raw: Cell["raw"] = { t: "blank" };
      // Shared strings are looked up by index; a bad index shows an empty string
      if (t === "s" && v !== undefined) raw = { t: "s", v: strings[Number(v)] ?? "" };
      else if (t === "str" && v !== undefined) raw = { t: "s", v };
      else if (t === "inlineStr") raw = { t: "s", v: textOf(kid(c, "is")) };
      else if (t === "b" && v !== undefined) raw = { t: "b", v: v === "1" };
      else if (t === "e" && v !== undefined) raw = { t: "e", v };
      // ISO dates become Excel serial numbers so they format like other dates
      else if (t === "d" && v !== undefined) {
        const ms = Date.parse(v);
        raw = Number.isNaN(ms) ? { t: "s", v } : { t: "n", v: (ms - Date.UTC(date1904 ? 1904 : 1899, date1904 ? 0 : 11, date1904 ? 1 : 30)) / 86400000 };
      } else if (v !== undefined && v !== "") {
        const nv = Number(v);
        raw = Number.isFinite(nv) ? { t: "n", v: nv } : { t: "s", v };
      }
      const style = numAttr(c, "s") ?? 0;
      let formula = f ? textOf(f) || undefined : undefined;
      // Shared formulas: the master stores the text; children store only the index and get a shifted copy
      if (f && attr(f, "t") === "shared") {
        const si = attr(f, "si") ?? "";
        if (formula) { try { shared.set(si, { ast: parseFormula(formula), r, c: col }); } catch { /* unparsable masters keep their text only */ } }
        else { const master = shared.get(si); if (master) formula = printNode(shiftNode(master.ast, r - master.r, col - master.c)); }
      }
      // Skip cells that carry no value and no formatting (sparse storage)
      setCell(m, r, col, formula ? { raw, style, formula } : { raw, style });
    }
  }

  // Merged ranges; a cap stops hostile files with millions of merges
  for (const mc of kids(kid(x, "mergeCells"), "mergeCell")) {
    const r = parseRange(attr(mc, "ref") ?? "");
    if (r && (r.r1 > r.r0 || r.c1 > r.c0)) m.merges.push(r);
    if (m.merges.length > 100_000) break;
  }

  // Relationships supply hyperlink targets, comments and drawings for this sheet
  const rels = pkg.rels(part);
  // External links use a relationship; internal ones use a location such as Sheet2!A1
  for (const h of kids(kid(x, "hyperlinks"), "hyperlink")) {
    const p = parseA1((attr(h, "ref") ?? "").split(":")[0] ?? "");
    if (!p) continue;
    const rel = rels.find((r) => r.id === (attr(h, "r:id") ?? attr(h, "id")));
    const loc = attr(h, "location");
    const tip = attr(h, "tooltip");
    if (rel?.external) m.links.push({ r: p.row, c: p.col, target: rel.target, internal: false, ...(tip ? { tooltip: tip } : {}) });
    else if (loc) m.links.push({ r: p.row, c: p.col, target: loc, internal: true, ...(tip ? { tooltip: tip } : {}) });
  }

  // Comments (notes) are in a separate part with an author table
  const cRel = rels.find((r) => r.type === "comments");
  if (cRel) {
    const cx = pkg.xml(cRel.target);
    const authors = kids(kid(cx, "authors"), "author").map((a) => textOf(a));
    for (const cm of kids(kid(cx, "commentList"), "comment")) {
      const p = parseA1(attr(cm, "ref") ?? "");
      if (!p) continue;
      const author = authors[numAttr(cm, "authorId") ?? -1];
      m.comments.push({ r: p.row, c: p.col, ...(author ? { author } : {}), text: textOf(kid(cm, "text")) });
    }
  }

  // Drawings hold pictures and charts
  const dRel = rels.find((r) => r.type === "drawing");
  if (dRel && !dRel.external) m.drawings = parseDrawing(pkg, dRel.target);
  m.sparks = parseSparklines(x, theme);
  // Tables (ListObjects) and the sheet auto-filter are shown, not applied
  for (const tr of rels.filter((r) => r.type === "table" && !r.external)) {
    const tx = pkg.xml(tr.target);
    const range = parseRange(attr(tx, "ref") ?? "");
    const style = attr(kid(tx, "tableStyleInfo"), "name");
    if (range) m.tables.push({ name: attr(tx, "displayName") ?? attr(tx, "name") ?? "Table", range, headerRow: attr(tx, "headerRowCount") !== "0", ...(style ? { style } : {}) });
  }
  const af = parseRange(attr(kid(x, "autoFilter"), "ref") ?? "");
  if (af) m.autoFilter = af;

  for (const mg of m.merges) { m.maxRow = Math.max(m.maxRow, mg.r1); m.maxCol = Math.max(m.maxCol, mg.c1); }
  return m;
}

export function readXlsx(pkg: OpcPackage): WorkbookModel {
  const wbPart = "xl/workbook.xml";
  // 1. Workbook part lists the sheets and their relationship ids
  const wb = pkg.xml(wbPart);
  if (!wb) throw corrupt("missing xl/workbook.xml");
  const rels = pkg.rels(wbPart);
  const themeRel = rels.find((r) => r.type === "theme");
  // 2. Theme colours are needed to resolve themed font/fill colours
  const theme = parseThemeColors(themeRel ? pkg.xml(themeRel.target) : pkg.xml("xl/theme/theme1.xml"));
  const ssRel = rels.find((r) => r.type === "sharedStrings");
  // 3. Shared strings, then styles
  const strings = ssRel ? sharedStrings(pkg.xml(ssRel.target)) : [];
  const stRel = rels.find((r) => r.type === "styles");
  const book = parseStyles(stRel ? pkg.xml(stRel.target) : undefined, theme);
  const date1904 = attr(kid(wb, "workbookPr"), "date1904") === "1";
  const warnings = new Map<string, number>();
  const warn = (code: string): void => { warnings.set(code, (warnings.get(code) ?? 0) + 1); };

  const sheets: WorkbookModel["sheets"] = [];
  // 4. Parse each sheet; unreadable ones add a warning and are skipped instead of failing the whole file
  for (const s of kids(kid(wb, "sheets"), "sheet")) {
    const rel = rels.find((r) => r.id === (attr(s, "r:id") ?? attr(s, "id")));
    const name = attr(s, "name") ?? `Sheet${sheets.length + 1}`;
    const state = attr(s, "state");
    const visibility = state === "hidden" ? "hidden" : state === "veryHidden" ? "veryHidden" : "visible";
    if (!rel || rel.external) { warn("sheet-skipped"); continue; }
    const sx = pkg.xml(rel.target);
    if (!sx) { warn("sheet-skipped"); continue; }
    // Chart sheets and dialog sheets have no grid to show
    if (sx.name !== "worksheet") { warn("sheet-skipped"); continue; }
    const model = parseSheet(name, sx, strings, book, theme, pkg, rel.target, date1904);
    const tabColor = colorOf(path(sx, "sheetPr", "tabColor"), theme, undefined);
    sheets.push({ meta: { name, visibility, ...(tabColor ? { tabColor } : {}) }, model });
  }
  // A workbook without readable sheets is not usable
  if (sheets.length === 0) throw corrupt("workbook has no readable sheets");

  // Defined names (workbook- or sheet-scoped) feed formulas during recalculation
  const names = new Map<string, string>();
  for (const dn of kids(kid(wb, "definedNames"), "definedName")) {
    const nm = attr(dn, "name"), scope = numAttr(dn, "localSheetId");
    if (!nm) continue;
    const key = scope !== undefined && sheets[scope] ? `${sheets[scope]!.model.name}!${nm}` : nm;
    names.set(key.toLowerCase(), textOf(dn));
  }
  const core = pkg.xml("docProps/core.xml");
  const title = textOf(kid(core, "title")), author = textOf(kid(core, "creator"));
  return { sheets, styles: book.records, names, date1904, warnings, sourceFormat: "xlsx", ...(title ? { title } : {}), ...(author ? { author } : {}) };
}
