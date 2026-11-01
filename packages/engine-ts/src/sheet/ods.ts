// ODS (OpenDocument Spreadsheet) → workbook (GridCraft xlsx::read_ods): sheets, values by type, display text,
// repeated rows/columns (bounded), merges, column widths/row heights, formulas (converted to A1 syntax), hidden sheets.

import { CorruptDocumentError } from "@viewdocs/core";
import type { OpcPackage } from "../package/opc.js";
import { attr, kid, kids, textOf, type XNode } from "../package/xml.js";
import { odfLength } from "../formats/odf-units.js";
import { ymdToSerial } from "./formula/dates.js";
import { BASE_STYLE, emptySheet, setCell, type Raw, type WorkbookModel } from "./model.js";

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
          }
        }
      }
      if (!hasContent) row += Math.max(0, rep - 1);
    }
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
