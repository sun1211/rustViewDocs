// XLSB (binary OOXML workbook) → workbook (GridCraft xlsx::read_xlsb): sheets, shared strings, formats, fonts,
// cell formats, cell values and cached formula results, merges, column widths, row heights, frozen panes.

import { CorruptDocumentError, type StyleRecord } from "@viewdocs/core";
import type { OpcPackage } from "../package/opc.js";
import { BASE_STYLE, emptySheet, setCell, type Raw, type SheetModel, type WorkbookModel } from "./model.js";
import { builtinFormat } from "./numfmt.js";

const ERRORS: Readonly<Record<number, string>> = { 0x00: "#NULL!", 0x07: "#DIV/0!", 0x0f: "#VALUE!", 0x17: "#REF!", 0x1d: "#NAME?", 0x24: "#NUM!", 0x2a: "#N/A" };

/** One BIFF12 record. */
interface Rec { readonly type: number; readonly d: Uint8Array }

/** Splits a BIFF12 part: variable-length record type (1-2 bytes) and size (1-4 bytes, 7 bits each). */
function records(b: Uint8Array): Rec[] {
  // BIFF12 record stream; the record count is capped against hostile input
  const out: Rec[] = [];
  let p = 0;
  while (p < b.length && out.length < 50_000_000) {
    // Record type: one or two bytes, 7 bits each
    let type = b[p++]!;
    if (type & 0x80) type = (type & 0x7f) | ((b[p++]! & 0x7f) << 7);
    // Record size: up to four bytes, 7 bits each; a truncated record ends the stream
    let size = 0;
    for (let k = 0; k < 4; k++) { const v = b[p++] ?? 0; size |= (v & 0x7f) << (7 * k); if (!(v & 0x80)) break; }
    if (p + size > b.length) break;
    out.push({ type, d: b.subarray(p, p + size) });
    p += size;
  }
  return out;
}

/** Little-endian readers over a record payload. */
const u16 = (d: Uint8Array, o: number): number => (d[o] ?? 0) | ((d[o + 1] ?? 0) << 8);
const u32 = (d: Uint8Array, o: number): number => (u16(d, o) | (u16(d, o + 2) << 16)) >>> 0;
const f64 = (d: Uint8Array, o: number): number => (o + 8 <= d.length ? new DataView(d.buffer, d.byteOffset, d.byteLength).getFloat64(o, true) : 0);
/** XLWideString: u32 character count then UTF-16LE. */
function wstr(d: Uint8Array, o: number): { s: string; o: number } {
  // Length-prefixed UTF-16LE string, clamped to the data and to 32767 chars
  const n = Math.min(u32(d, o), 32767);
  let s = "";
  for (let i = 0; i < n && o + 6 + i * 2 <= d.length; i++) s += String.fromCharCode(u16(d, o + 4 + i * 2));
  return { s, o: o + 4 + n * 2 };
}
/** RK number. */
function rk(v: number): number {
  const n = v & 2 ? v >> 2 : new DataView(new Uint32Array([0, v & 0xfffffffc]).buffer).getFloat64(0, true);
  return v & 1 ? n / 100 : n;
}

/** Reads an .xlsb package. */
export function readXlsb(pkg: OpcPackage): WorkbookModel {
  const wbBin = pkg.bytes("xl/workbook.bin");
  if (!wbBin) throw new CorruptDocumentError("missing xl/workbook.bin");
  const rels = pkg.rels("xl/workbook.bin");
  // 1. Workbook: sheet list (BrtBundleSh) and the 1904 flag (BrtWbProp)
  const sheetsMeta: { name: string; part?: string | undefined; visibility: "visible" | "hidden" | "veryHidden" }[] = [];
  let date1904 = false;
  // Workbook records: 1904 date flag and the sheet list (state, relationship id, name)
  for (const r of records(wbBin)) {
    if (r.type === 0x99) date1904 = (u32(r.d, 0) & 1) !== 0;
    if (r.type === 0x9c) {
      const state = u32(r.d, 0);
      const rid = wstr(r.d, 8), name = wstr(r.d, rid.o);
      sheetsMeta.push({ name: name.s, part: rels.find((x) => x.id === rid.s && !x.external)?.target, visibility: state === 1 ? "hidden" : state === 2 ? "veryHidden" : "visible" });
    }
  }
  // 2. Shared strings (BrtSSTItem: flags byte then the string)
  const strings: string[] = [];
  const sst = pkg.bytes(rels.find((r) => r.type === "sharedStrings")?.target ?? "xl/sharedStrings.bin");
  if (sst) for (const r of records(sst)) if (r.type === 0x13) strings.push(wstr(r.d, 1).s);
  // 3. Styles: formats, fonts and the cell XFs section
  const styles = readStyles(pkg.bytes(rels.find((r) => r.type === "styles")?.target ?? "xl/styles.bin"));
  const sheets: WorkbookModel["sheets"] = [];
  for (const meta of sheetsMeta) {
    const bin = meta.part ? pkg.bytes(meta.part) : undefined;
    if (!bin) continue;
    const model = readSheet(bin, meta.name, strings);
    // Comments live in their own part, linked from the sheet
    const cp = meta.part ? pkg.rels(meta.part).find((r) => r.type === "comments" && !r.external) : undefined;
    const cbin = cp ? pkg.bytes(cp.target) : undefined;
    if (cbin) model.comments.push(...readComments(cbin));
    sheets.push({ meta: { name: meta.name, visibility: meta.visibility }, model });
  }
  if (sheets.length === 0) throw new CorruptDocumentError("no worksheets");
  return { sheets, styles, names: new Map(), date1904, warnings: new Map(), sourceFormat: "xlsb" };
}

/** styles.bin → style records. */
function readStyles(bin: Uint8Array | undefined): StyleRecord[] {
  if (!bin) return [BASE_STYLE];
  const formats = new Map<number, string>();
  const fonts: StyleRecord["font"][] = [];
  const out: StyleRecord[] = [];
  let inCellXfs = false;
  // Number formats, fonts, then the cell XF list between its begin/end records
  for (const r of records(bin)) {
    if (r.type === 0x2c) formats.set(u16(r.d, 0), wstr(r.d, 2).s);
    else if (r.type === 0x2b) {
      // BrtFont: height (twips), flags, weight, underline, colour (BrtColor), name
      const grbit = u16(r.d, 2);
      const rgb = r.d[12] === 2 ? `#${[r.d[16], r.d[17], r.d[18]].map((v) => (v ?? 0).toString(16).padStart(2, "0")).join("")}` : "#000000";
      fonts.push({ name: wstr(r.d, 21).s || "Calibri", size: u16(r.d, 0) / 20, bold: u16(r.d, 4) >= 700, italic: (grbit & 2) !== 0, strike: (grbit & 8) !== 0, underline: r.d[8] ? "single" : "none", color: rgb });
    } else if (r.type === 0x269) inCellXfs = true;
    else if (r.type === 0x26a) inCellXfs = false;
    else if (r.type === 0x2f && inCellXfs) {
      // BrtXF: parent, number format, font, fill, border … then alignment
      const ifmt = u16(r.d, 2), ifnt = u16(r.d, 4);
      out.push({ font: fonts[ifnt] ?? BASE_STYLE.font, borders: {}, align: BASE_STYLE.align, numFmt: formats.get(ifmt) ?? builtinFormat(ifmt) ?? "General" });
    }
  }
  return out.length ? out : [BASE_STYLE];
}

/** A worksheet .bin part. */
/**
 * A comments part (BIFF12): authors (BrtCommentAuthor), then per comment its author index and cell
 * (BrtBeginComment), its text (BrtCommentText, a RichStr) and BrtEndComment. Not in the reference; [MS-XLSB] 2.4.
 */
function readComments(bin: Uint8Array): { r: number; c: number; author?: string; text: string }[] {
  const authors: string[] = [], out: { r: number; c: number; author?: string; text: string }[] = [];
  let cur: { r: number; c: number; author: number; text: string } | undefined;
  for (const r of records(bin)) {
    if (r.type === 0x0278 && authors.length < 10_000) authors.push(wstr(r.d, 0).s);
    // Begin: author index, then the cell range (first row and first column are the anchor)
    else if (r.type === 0x027b) cur = { author: u32(r.d, 0), r: u32(r.d, 4), c: u32(r.d, 12), text: "" };
    // Text: a flags byte, then the wide string
    else if (r.type === 0x027d && cur) cur.text = wstr(r.d, 1).s;
    else if (r.type === 0x027c && cur && out.length < 10_000) {
      const author = authors[cur.author];
      if (cur.r < 1_048_576 && cur.c < 16_384) out.push({ r: cur.r, c: cur.c, text: cur.text, ...(author ? { author } : {}) });
      cur = undefined;
    }
  }
  return out;
}

function readSheet(bin: Uint8Array, name: string, strings: readonly string[]): SheetModel {
  const m = emptySheet(name);
  let row = 0;
  // Row header records set the current row; cell records carry column and style
  for (const r of records(bin)) {
    const d = r.d;
    // Cell records start with column (u32) and style (24 bits)
    const col = u32(d, 0), style = u32(d, 4) & 0xffffff;
    const put = (raw: Raw): void => { if (row < 1_048_576 && col < 16_384) setCell(m, row, col, { raw, style }); };
    switch (r.type) {
      case 0x00: {
        // BrtRowHdr: row index, height in twips, hidden flag
        row = u32(d, 0);
        const h = u16(d, 8), flags = u16(d, 11);
        if (flags & 0x2000) m.rowHeights.set(row, (h / 20) * (96 / 72));
        if (flags & 0x1000) m.hiddenRows.add(row);
        break;
      }
      case 0x01: put({ t: "blank" }); break;
      case 0x02: put({ t: "n", v: rk(u32(d, 8)) }); break;
      case 0x03: case 0x0b: put({ t: "e", v: ERRORS[d[8] ?? 0x2a] ?? "#N/A" }); break;
      case 0x04: case 0x0a: put({ t: "b", v: d[8] !== 0 }); break;
      case 0x05: case 0x09: put({ t: "n", v: f64(d, 8) }); break;
      case 0x06: case 0x08: put({ t: "s", v: wstr(d, 8).s }); break;
      case 0x07: put({ t: "s", v: strings[u32(d, 8)] ?? "" }); break;
      case 0x3c: {
        // BrtColInfo: column range, width in 1/256 of a character, hidden flag
        const c0 = u32(d, 0), c1 = Math.min(u32(d, 4), c0 + 2048, 16_383), w = Math.round((u32(d, 8) / 256) * 7);
        for (let c = c0; c <= c1; c++) { m.colWidths.set(c, w); if (u16(d, 16) & 1) m.hiddenCols.add(c); }
        break;
      }
      case 0xb0: if (m.merges.length < 100_000) m.merges.push({ r0: u32(d, 0), r1: u32(d, 4), c0: u32(d, 8), c1: u32(d, 12) }); break;
      case 0x97: {
        // BrtPane: split position; frozen when flag bit 0 is set
        const xs = f64(d, 0), ys = f64(d, 8);
        if ((d[28] ?? 0) & 1 && (xs > 0 || ys > 0)) m.freeze = { cols: Math.round(xs), rows: Math.round(ys) };
        break;
      }
    }
  }
  for (const mg of m.merges) { m.maxRow = Math.max(m.maxRow, mg.r1); m.maxCol = Math.max(m.maxCol, mg.c1); }
  return m;
}
