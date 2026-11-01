// ODS (OpenDocument Spreadsheet) → workbook (GridCraft xlsx::read_ods): sheets, values by type, display text,
// repeated rows/columns (bounded), merges, column widths/row heights, formulas (converted to A1 syntax), hidden sheets.

import { CorruptDocumentError } from "@viewdocs/core";
import type { OpcPackage } from "../package/opc.js";
import { attr, kid, kids, textOf, type XNode } from "../package/xml.js";
import { odfLength } from "../formats/odf-units.js";
import { ymdToSerial } from "./formula/dates.js";
import { hex6 } from "../color.js";
import { BASE_STYLE, emptySheet, setCell, type CfRule, type Raw, type Rng, type WorkbookModel } from "./model.js";

/** Most repeated rows/columns materialised for a non-empty cell or row (repeats are often "to the end of the sheet"). */
const MAX_REPEAT = 10_000;

/** ODF formula "of:=SUM([.A1:.B2])" → "SUM(A1:B2)"; sheet references "[$Sheet1.A1]" → "Sheet1!A1". */
export function odfFormula(f: string): string {
  return f.replace(/^of:=|^=/, "")
    .replace(/\[\$?'?([^.\]']*)'?\.(\$?[A-Z]+\$?\d+)(?::\$?'?([^.\]']*)'?\.(\$?[A-Z]+\$?\d+))?\]/g, (_m, s1: string, a: string, _s2: string | undefined, b: string | undefined) => `${s1 ? `'${s1}'!` : ""}${a}${b ? `:${b}` : ""}`)
    .replace(/;/g, ",");
}

/** "PT12H30M15S" → fraction of a day. */
function odfTime(v: string): number {
  const m = /PT(?:(\d+)H)?(?:(\d+)M)?(?:([\d.]+)S)?/.exec(v);
  return m ? (Number(m[1] ?? 0) * 3600 + Number(m[2] ?? 0) * 60 + Number(m[3] ?? 0)) / 86400 : 0;
}

/** The look a conditional format takes from a cell style: background, text colour, bold, italic. */
type Look = NonNullable<CfRule["dxf"]>;

/** Cell-style looks by style name (table-cell-properties and text-properties). */
function cellStyleLooks(roots: readonly (XNode | undefined)[]): Map<string, Look> {
  const out = new Map<string, Look>();
  // Every style element of the given roots (styles.xml and content.xml); later roots override earlier names
  for (const root of roots) for (const s of kids(root, "style")) {
    const name = attr(s, "name");
    if (!name) continue;
    // Colours are #rrggbb; "transparent" backgrounds give no fill
    const bg = hex6(attr(kid(s, "table-cell-properties"), "background-color")?.slice(1)), tp = kid(s, "text-properties");
    const color = hex6(attr(tp, "color")?.slice(1)), weight = attr(tp, "font-weight"), style = attr(tp, "font-style");
    // Weights 600 and up count as bold
    out.set(name, { ...(bg ? { fill: bg } : {}), ...(color ? { color } : {}), ...(weight === "bold" || Number(weight) >= 600 ? { bold: true } : {}), ...(style === "italic" ? { italic: true } : {}) });
  }
  return out;
}

/** Column letters → 0-based index. */
const colIndex = (s: string): number => [...s.toUpperCase()].reduce((a, ch) => a * 26 + ch.charCodeAt(0) - 64, 0) - 1;

/** ODF range addresses ("Sheet1.A1:Sheet1.C3 Sheet1.E1", sheet names optional and quoted when needed) → ranges. */
function odsRanges(text: string): Rng[] {
  const out: Rng[] = [];
  // Each address is one or two cell references; the sheet part before the last dot is ignored
  for (const part of text.trim().split(/\s+/).slice(0, 64)) {
    const cells = part.split(":").map((x) => /\$?([A-Za-z]{1,3})\$?(\d+)$/.exec(x.slice(x.lastIndexOf(".") + 1)));
    const a = cells[0], b = cells[1] ?? cells[0];
    // A part that is not a cell reference (named ranges, whole columns) is skipped
    if (!a || !b) continue;
    const r0 = Number(a[2]) - 1, c0 = colIndex(a[1]!), r1 = Number(b[2]) - 1, c1 = colIndex(b[1]!);
    // Corners are normalised; references outside the grid are dropped
    if ([r0, c0, r1, c1].every((v) => v >= 0 && v < 1_048_576)) out.push({ r0: Math.min(r0, r1), c0: Math.min(c0, c1), r1: Math.max(r0, r1), c1: Math.max(c0, c1) });
  }
  return out;
}

/** Comparison operators of ODF conditions → the xlsx operator names the evaluator uses. */
const OPS: Record<string, string> = { "<": "lessThan", ">": "greaterThan", "<=": "lessThanOrEqual", ">=": "greaterThanOrEqual", "=": "equal", "!=": "notEqual", "<>": "notEqual" };

/** Splits "a;b" (ODF) or "a,b" into the two arguments of a between condition. */
const twoArgs = (s: string): [string, string] => { const i = s.includes(";") ? s.indexOf(";") : s.indexOf(","); return [s.slice(0, i).trim(), s.slice(i + 1).trim()]; };

/**
 * One calcext:condition value → the rule kind and its operands. Both LibreOffice spellings are read: ">5" /
 * "between(1;5)" and the older "cell-content()>5" / "cell-content-is-between(1;5)".
 */
function odsCondition(value: string): Pick<CfRule, "kind" | "formulas"> & Partial<CfRule> {
  // The older spelling is reduced to the newer one; quoted text operands lose their quotes
  const v = value.trim().replace(/^cell-content\(\)\s*/, "").replace(/^cell-content-is-/, "");
  const unq = (s: string): string => s.trim().replace(/^"|"$/g, "").replace(/""/g, '"');
  // Comparisons and ranges of the cell value
  const op = /^(<=|>=|!=|<>|<|>|=)\s*([\s\S]+)$/.exec(v);
  if (op) return { kind: "cellIs", operator: OPS[op[1]!]!, formulas: [odfFormula(op[2]!)] };
  const between = /^(not-)?between\(([\s\S]*)\)$/.exec(v);
  if (between) { const [a, b] = twoArgs(between[2]!); return { kind: "cellIs", operator: between[1] ? "notBetween" : "between", formulas: [odfFormula(a), odfFormula(b)] }; }
  // Formulas, text rules, duplicates, averages, rankings and errors
  const fn = /^([a-z-]+)\(([\s\S]*)\)$/.exec(v);
  const name = fn ? fn[1]! : v, arg = fn ? fn[2]! : "";
  switch (name) {
    case "formula-is": case "is-true-formula": return { kind: "expression", formulas: [odfFormula(arg)] };
    case "begins-with": return { kind: "text", operator: "beginsWith", text: unq(arg), formulas: [] };
    case "ends-with": return { kind: "text", operator: "endsWith", text: unq(arg), formulas: [] };
    case "contains-text": return { kind: "text", operator: "containsText", text: unq(arg), formulas: [] };
    case "not-contains-text": return { kind: "text", operator: "notContainsText", text: unq(arg), formulas: [] };
    case "duplicate": return { kind: "duplicates", formulas: [] };
    case "unique": return { kind: "uniques", formulas: [] };
    case "above-average": case "above-equal-average": return { kind: "aboveAverage", formulas: [] };
    case "below-average": case "below-equal-average": return { kind: "aboveAverage", below: true, formulas: [] };
    case "top-elements": case "bottom-elements": case "top-percent": case "bottom-percent":
      return { kind: "top10", rank: Math.max(1, Math.min(1000, Number(arg) || 10)), bottom: name.startsWith("bottom"), percent: name.endsWith("percent"), formulas: [] };
    case "error": return { kind: "errors", formulas: [] };
    case "no-error": return { kind: "noErrors", formulas: [] };
    default: return { kind: "unsupported", formulas: [] };
  }
}

/** calcext entry type → the cfvo type names the evaluator uses. */
const cfvoType = (t: string | undefined): string => ({ minimum: "min", maximum: "max", percentile: "percentile", percent: "percent", number: "num", formula: "num", "auto-minimum": "min", "auto-maximum": "max" } as Record<string, string>)[t ?? ""] ?? "num";

/**
 * calcext:conditional-formats → rules: conditions with the cell style they apply, colour scales, data bars and icon
 * sets. Not in the reference (GridCraft does not read ODS conditional formats); written from LibreOffice's calcext.
 */
function odsConditionalFormats(list: XNode | undefined, looks: ReadonlyMap<string, Look>): CfRule[] {
  const out: CfRule[] = [];
  // At most 1000 formats per sheet; one without a usable target range is skipped
  for (const cf of kids(list, "conditional-format").slice(0, 1000)) {
    const ranges = odsRanges(attr(cf, "target-range-address") ?? "");
    if (!ranges.length) continue;
    // Each child is one rule; earlier rules have higher priority
    for (const r of kids(cf)) {
      const base = { ranges, priority: out.length + 1, showValue: true };
      if (r.name === "condition") {
        const look = looks.get(attr(r, "apply-style-name") ?? "");
        out.push({ ...base, ...odsCondition(attr(r, "value") ?? ""), ...(look ? { dxf: look } : {}) });
      } else if (r.name === "color-scale") {
        // Two or three entries: each a value type and its colour
        const entries = kids(r, "color-scale-entry").slice(0, 3);
        out.push({ ...base, kind: "colorScale", formulas: [], colors: entries.map((e) => hex6(attr(e, "color")?.slice(1)) ?? "#ffffff"), cfvo: entries.map((e) => ({ type: cfvoType(attr(e, "type")), ...(attr(e, "value") !== undefined ? { val: attr(e, "value")! } : {}) })) });
      } else if (r.name === "data-bar") {
        // Minimum and maximum entries; the positive colour is the bar
        const entries = kids(r, "formatting-entry").slice(0, 2);
        out.push({ ...base, kind: "dataBar", formulas: [], barColor: hex6(attr(r, "positive-color")?.slice(1)) ?? "#638ec6", cfvo: entries.map((e) => ({ type: cfvoType(attr(e, "type")), ...(attr(e, "value") !== undefined ? { val: attr(e, "value")! } : {}) })) });
      } else if (r.name === "icon-set") {
        // One threshold entry per icon
        const entries = kids(r, "formatting-entry").slice(0, 5);
        out.push({ ...base, kind: "iconSet", formulas: [], iconSet: attr(r, "icon-set-type") ?? "3Arrows", cfvo: entries.map((e) => ({ type: cfvoType(attr(e, "type")), ...(attr(e, "value") !== undefined ? { val: attr(e, "value")! } : {}) })) });
      }
    }
  }
  return out;
}

/** Reads an .ods package. */
export function readOds(pkg: OpcPackage): WorkbookModel {
  // The spreadsheet body sits under office:body
  const content = pkg.xml("content.xml");
  const ss = kid(kid(content, "body"), "spreadsheet");
  if (!content || !ss) throw new CorruptDocumentError("missing content.xml");
  // Column widths and row heights live in automatic styles
  const colW = new Map<string, number>(), rowH = new Map<string, number>(), tableHidden = new Map<string, boolean>();
  for (const st of kids(kid(content, "automatic-styles"), "style")) {
    const name = attr(st, "name") ?? "";
    const cw = odfLength(attr(kid(st, "table-column-properties"), "column-width")); if (cw) colW.set(name, (cw * 96) / 72);
    const rh = odfLength(attr(kid(st, "table-row-properties"), "row-height")); if (rh) rowH.set(name, (rh * 96) / 72);
    if (attr(kid(st, "table-properties"), "display") === "false") tableHidden.set(name, true);
  }
  // Cell styles a conditional format can apply: common styles (styles.xml) and automatic ones
  const cellLooks = cellStyleLooks([kid(pkg.xml("styles.xml"), "styles"), kid(pkg.xml("styles.xml"), "automatic-styles"), kid(content, "automatic-styles")]);
  const sheets: WorkbookModel["sheets"] = [];
  // Each table becomes a sheet: columns, then rows with repeat counts
  for (const table of kids(ss, "table")) {
    const name = attr(table, "name") ?? `Sheet${sheets.length + 1}`;
    const m = emptySheet(name);
    // Columns: widths and hidden flags with bounded repeats
    let col = 0;
    for (const c of kids(table).flatMap((x) => (x.name === "table-column" ? [x] : x.name === "table-columns" || x.name === "table-header-columns" ? kids(x, "table-column") : []))) {
      const rep = Math.min(Number(attr(c, "number-columns-repeated") ?? 1), MAX_REPEAT);
      const w = colW.get(attr(c, "style-name") ?? "");
      for (let k = 0; k < rep && col < 16_384; k++, col++) { if (w) m.colWidths.set(col, Math.round(w)); if (attr(c, "visibility") === "collapse") m.hiddenCols.add(col); }
    }
    // Rows: repeated empty rows only advance the row counter
    let row = 0;
    const rows = kids(table).flatMap((x) => (x.name === "table-row" ? [x] : x.name === "table-rows" || x.name === "table-header-rows" || x.name === "table-row-group" ? kids(x, "table-row") : []));
    for (const r of rows) {
      const rep = Number(attr(r, "number-rows-repeated") ?? 1);
      const cells = kids(r).filter((x) => x.name === "table-cell" || x.name === "covered-table-cell");
      const hasContent = cells.some((c) => attr(c, "value-type") || kids(c, "p").length);
      const times = hasContent ? Math.min(rep, MAX_REPEAT) : 1;
      for (let k = 0; k < times && row < 1_048_576; k++, row++) {
        const h = rowH.get(attr(r, "style-name") ?? "");
        if (h) m.rowHeights.set(row, h);
        if (attr(r, "visibility") === "collapse") m.hiddenRows.add(row);
        let c = 0;
        for (const cell of cells) {
          const crep = Math.min(Number(attr(cell, "number-columns-repeated") ?? 1), cell.name === "table-cell" && (attr(cell, "value-type") || kids(cell, "p").length) ? MAX_REPEAT : 1);
          const span = Number(attr(cell, "number-columns-spanned") ?? 1), rspan = Number(attr(cell, "number-rows-spanned") ?? 1);
          for (let j = 0; j < crep && c < 16_384; j++, c++) {
            if (cell.name !== "table-cell") continue;
            const vt = attr(cell, "value-type");
            const display = kids(cell, "p").map((p) => textOf(p)).join("\n");
            // Values by type: numbers, dates (ISO → serial), times (duration → fraction), booleans, strings
            let raw: Raw = { t: "blank" };
            if (vt === "float" || vt === "currency" || vt === "percentage") raw = { t: "n", v: Number(attr(cell, "value") ?? 0) };
            else if (vt === "date") { const d = /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2}):?(\d{2})?)?/.exec(attr(cell, "date-value") ?? ""); if (d) raw = { t: "n", v: ymdToSerial(+d[1]!, +d[2]!, +d[3]!, false) + (Number(d[4] ?? 0) * 3600 + Number(d[5] ?? 0) * 60 + Number(d[6] ?? 0)) / 86400 }; }
            else if (vt === "time") raw = { t: "n", v: odfTime(attr(cell, "time-value") ?? "") };
            else if (vt === "boolean") raw = { t: "b", v: attr(cell, "boolean-value") === "true" };
            else if (vt === "string" || display) raw = { t: "s", v: attr(cell, "string-value") ?? display };
            // Formulas are stored in Excel syntax for recalc
            const f = attr(cell, "formula");
            setCell(m, row, c, { raw, style: 0, ...(display && raw.t !== "s" ? { display } : {}), ...(f ? { formula: odfFormula(f) } : {}) });
            // Spanned cells become merges anchored here
            if ((span > 1 || rspan > 1) && j === 0 && k === 0) m.merges.push({ r0: row, c0: c, r1: row + rspan - 1, c1: c + span - 1 });
            // office:annotation: the cell's comment (author from dc:creator), once per stored cell
            const note = kid(cell, "annotation");
            if (note && j === 0 && k === 0 && m.comments.length < 10_000) {
              const author = textOf(kid(note, "creator")).trim();
              m.comments.push({ r: row, c, text: kids(note, "p").map((p) => textOf(p)).join("\n"), ...(author ? { author } : {}) });
            }
          }
        }
      }
      if (!hasContent) row += Math.max(0, rep - 1);
    }
    // LibreOffice conditional formats (calcext) at the end of the table
    m.cf.push(...odsConditionalFormats(kid(table, "conditional-formats"), cellLooks));
    const hidden = tableHidden.get(attr(table, "style-name") ?? "");
    sheets.push({ meta: { name, visibility: hidden ? "hidden" : "visible" }, model: m });
  }
  if (sheets.length === 0) throw new CorruptDocumentError("no tables");
  const meta = kid(pkg.xml("meta.xml"), "meta");
  const title = textOf(kid(meta, "title")), author = textOf(kid(meta, "initial-creator"));
  return { sheets, styles: [BASE_STYLE], names: new Map(), date1904: false, warnings: new Map(), sourceFormat: "ods", ...(title ? { title } : {}), ...(author ? { author } : {}) };
}

/** Reads text of a node (exported for tests). */
export function odsText(n: XNode): string { return textOf(n); }
