// Legacy Excel 97-2003 (.xls, BIFF8) → workbook (GridCraft xlsx::read_xls). Reads sheets, shared strings (with
// CONTINUE records), fonts, formats, cell formats, numbers/RK/strings/booleans/errors, cached formula results,
// merges, column widths, row heights, hidden rows/columns/sheets, frozen panes, gridlines and the 1904 date mode.
// Formula text (parsed token streams) is not reconstructed; cached values are shown. Encrypted .xls is refused.

import { CorruptDocumentError, NeedsPasswordError, UnsupportedFormatError, type StyleRecord } from "@viewdocs/core";
import { decryptRanges, openRc4 } from "../crypto/rc4.js";
import { decodeCp1252 } from "../formats/decode-text.js";
import type { CompoundFile } from "../package/cfb.js";
import { BASE_STYLE, emptySheet, setCell, type Raw, type SheetModel, type WorkbookModel } from "./model.js";
import { builtinFormat } from "./numfmt.js";
import { INDEXED } from "./xlsx.js";

/** BIFF error codes. */
const ERRORS: Readonly<Record<number, string>> = { 0x00: "#NULL!", 0x07: "#DIV/0!", 0x0f: "#VALUE!", 0x17: "#REF!", 0x1d: "#NAME?", 0x24: "#NUM!", 0x2a: "#N/A" };

/** Little-endian reader over a byte array. */
class R {
  constructor(readonly b: Uint8Array) {}
  u8(o: number): number { return this.b[o] ?? 0; }
  u16(o: number): number { return this.u8(o) | (this.u8(o + 1) << 8); }
  u32(o: number): number { return (this.u16(o) | (this.u16(o + 2) << 16)) >>> 0; }
  f64(o: number): number { const v = new DataView(this.b.buffer, this.b.byteOffset, this.b.byteLength); return o + 8 <= this.b.length ? v.getFloat64(o, true) : 0; }
}

/** RK number: integer or IEEE high 30 bits, optionally divided by 100. */
function rk(v: number): number {
  const n = v & 2 ? (v >> 2) : new DataView(new Uint32Array([0, v & 0xfffffffc]).buffer).getFloat64(0, true);
  return v & 1 ? n / 100 : n;
}

/** A record: type and payload (CONTINUE payloads are kept separately for SST). */
interface Rec { readonly type: number; readonly data: Uint8Array; readonly offset: number }

/** Splits a BIFF stream into records. */
function records(b: Uint8Array, start = 0): Rec[] {
  // BIFF records: u16 type, u16 length, payload; the count is capped
  const out: Rec[] = [];
  for (let p = start; p + 4 <= b.length && out.length < 10_000_000;) {
    const type = (b[p] ?? 0) | ((b[p + 1] ?? 0) << 8), len = (b[p + 2] ?? 0) | ((b[p + 3] ?? 0) << 8);
    out.push({ type, data: b.subarray(p + 4, Math.min(b.length, p + 4 + len)), offset: p });
    // Records are kept with their offset so BOUNDSHEET positions can be matched
    p += 4 + len;
  }
  return out;
}

/** Records stored unencrypted in an encrypted BIFF8 stream ([MS-XLS] 2.2.10): BOF, FILEPASS, INTERFACEHDR, USREXCL, FILELOCK, RRDINFO, RRDHEAD. */
const PLAIN_RECORDS = new Set([0x0809, 0x002f, 0x00e1, 0x0194, 0x0195, 0x0196, 0x0138]);

/**
 * Decrypts a password-protected BIFF8 Workbook stream (RC4 or RC4 CryptoAPI in FILEPASS). Record headers stay plain;
 * record data after FILEPASS is decrypted with a keystream positioned by stream offset and re-keyed every 1024 bytes;
 * BOUNDSHEET keeps its 4-byte stream position plain. XOR obfuscation (FILEPASS type 0) is not supported.
 * Engine: not in $GRIDCRAFT (it reports encrypted .xls); written from [MS-XLS] 2.2.10 and [MS-OFFCRYPTO] 2.3.6-2.3.7.
 */
function decryptBiff(raw: Uint8Array, password: string | undefined): { stream: Uint8Array; encrypted: boolean } {
  // FILEPASS can only appear in the globals substream, before its EOF
  const recs = records(raw);
  let fp: Rec | undefined;
  for (const r of recs) { if (r.type === 0x000a) break; if (r.type === 0x002f) { fp = r; break; } }
  if (!fp) return { stream: raw, encrypted: false };
  if (password === undefined) throw new NeedsPasswordError();
  // wEncryptionType 0 = XOR obfuscation, 1 = RC4 (the header with its version follows)
  const kind = (fp.data[0] ?? 0) | ((fp.data[1] ?? 0) << 8);
  if (kind !== 1) throw new UnsupportedFormatError("xls-xor-obfuscation", true);
  const cipher = openRc4(fp.data, 2, password);
  // Encrypted ranges: the data of every later record except the plain ones
  const ranges: [number, number][] = [];
  for (const r of recs) {
    if (r.offset <= fp.offset || PLAIN_RECORDS.has(r.type)) continue;
    const start = r.offset + 4 + (r.type === 0x0085 ? 4 : 0);
    ranges.push([start, r.offset + 4 + r.data.length]);
  }
  const stream = Uint8Array.from(raw);
  decryptRanges(stream, cipher, 1024, ranges);
  return { stream, encrypted: true };
}

/** XLUnicodeString-style string at `o` with a `cch` already read; returns text and the new offset. */
function readChars(r: R, o: number, cch: number): { s: string; o: number } {
  const flags = r.u8(o);
  o++;
  // Rich text runs and phonetic data are skipped by the callers that know their sizes
  if (flags & 1) { let s = ""; for (let i = 0; i < cch && o + 1 < r.b.length; i++, o += 2) s += String.fromCharCode(r.u16(o)); return { s, o }; }
  const s = decodeCp1252(r.b.subarray(o, o + cch));
  return { s, o: o + cch };
}

/** Shared string table: strings may cross CONTINUE boundaries, where the 16-bit flag byte is repeated. */
function readSst(sst: Rec, conts: readonly Rec[]): string[] {
  // The string table spans the SST record and any CONTINUE records that follow
  const parts = [sst.data, ...conts.map((c) => c.data)];
  let pi = 0, o = 8;
  const r = (): R => new R(parts[pi] ?? new Uint8Array(0));
  const count = new R(sst.data).u32(4);
  const out: string[] = [];
  // Move to the next CONTINUE part when the current one is exhausted
  const need = (n: number): void => { if (o + n > (parts[pi]?.length ?? 0) && pi + 1 < parts.length) { pi++; o = 0; } };
  // Each string: char count, flags (wide, rich, extended), characters, then rich/ext data to skip
  for (let k = 0; k < count && k < 5_000_000 && pi < parts.length; k++) {
    need(3);
    const cch = r().u16(o); o += 2;
    let flags = r().u8(o); o++;
    const rich = flags & 8 ? r().u16(o) : 0; if (flags & 8) o += 2;
    const ext = flags & 4 ? r().u32(o) : 0; if (flags & 4) o += 4;
    let s = "";
    while (s.length < cch && pi < parts.length) {
      // At a CONTINUE boundary the next chunk starts with a fresh flags byte (compressed or not)
      if (o >= (parts[pi]?.length ?? 0)) { pi++; o = 0; if (pi >= parts.length) break; flags = r().u8(o); o++; }
      const wide = flags & 1;
      const avail = Math.floor(((parts[pi]?.length ?? 0) - o) / (wide ? 2 : 1));
      const n = Math.min(cch - s.length, avail);
      if (n <= 0) { pi++; o = 0; if (pi < parts.length) { flags = r().u8(o); o++; } continue; }
      if (wide) for (let i = 0; i < n; i++, o += 2) s += String.fromCharCode(r().u16(o));
      else { s += decodeCp1252((parts[pi] ?? new Uint8Array(0)).subarray(o, o + n)); o += n; }
    }
    // Skip formatting runs (4 bytes each) and extended (phonetic) data, possibly across CONTINUEs
    let skip = rich * 4 + ext;
    while (skip > 0 && pi < parts.length) { const avail = (parts[pi]?.length ?? 0) - o; const n = Math.min(skip, avail); o += n; skip -= n; if (skip > 0) { pi++; o = 0; } }
    out.push(s);
  }
  return out;
}

/** Reads a .xls compound file. */
export function readXls(cf: CompoundFile, password?: string): WorkbookModel {
  const raw = cf.stream("Workbook") ?? cf.stream("Book");
  if (!raw) throw new CorruptDocumentError("Workbook stream");
  // A FILEPASS record in the globals means the rest of the stream is encrypted: decrypt before parsing
  const { stream, encrypted } = decryptBiff(raw, password);
  const recs = records(stream);
  const first = recs[0];
  // BIFF8 BOF with version 0x0600; older BIFF versions are not supported
  if (!first || first.type !== 0x0809 || new R(first.data).u16(0) !== 0x0600) throw new UnsupportedFormatError("xls-biff5", true);
  const fonts: StyleRecord["font"][] = [];
  const formats = new Map<number, string>();
  const styles: StyleRecord[] = [];
  const palette = INDEXED.map((h) => `#${h.toLowerCase()}`);
  const sheetsMeta: { name: string; pos: number; visibility: "visible" | "hidden" | "veryHidden" }[] = [];
  let strings: string[] = [];
  let date1904 = false;
  // 1. Workbook globals until the first EOF
  for (let i = 1; i < recs.length; i++) {
    const rec = recs[i]!, r = new R(rec.data);
    if (rec.type === 0x000a) break;
    switch (rec.type) {
      case 0x002f: break; // FILEPASS: already handled by decryptBiff
      case 0x0022: date1904 = r.u16(0) === 1; break;
      case 0x0031: {
        // FONT: height (twips), italic/strike flags, colour index, weight, underline, name
        const name = readChars(r, 15, r.u8(14)).s;
        const icv = r.u16(4);
        fonts.push({ name, size: r.u16(0) / 20, italic: (r.u16(2) & 2) !== 0, strike: (r.u16(2) & 8) !== 0, bold: r.u16(6) >= 700, underline: r.u8(10) ? "single" : "none", color: icv === 0x7fff || icv >= 64 ? "#000000" : palette[icv] ?? "#000000" });
        // Font index 4 does not exist in BIFF: insert a placeholder so indexes line up
        if (fonts.length === 4) fonts.push(fonts[0]!);
        break;
      }
      case 0x041e: formats.set(r.u16(0), readChars(r, 4, r.u16(2)).s); break;
      case 0x0092: { const n = r.u16(0); for (let k = 0; k < n && k < 56; k++) palette[8 + k] = `#${[0, 1, 2].map((j) => r.u8(2 + k * 4 + j).toString(16).padStart(2, "0")).join("")}`; break; }
      case 0x00e0: {
        // XF: font, number format, alignment, fill pattern + colour
        const font = fonts[r.u16(0)] ?? BASE_STYLE.font, ifmt = r.u16(2), al = r.u8(6);
        const fls = (r.u32(14) >>> 26) & 0x3f, icvFore = r.u16(18) & 0x7f;
        const halign = ["general", "left", "center", "right", "fill", "justify", "centerContinuous", "distributed"][al & 7] ?? "general";
        const fill = fls && icvFore < 64 ? palette[icvFore] : undefined;
        styles.push({ font, borders: {}, align: { h: halign, v: ["top", "center", "bottom", "justify"][(al >> 4) & 7] ?? "bottom", wrap: (al & 8) !== 0, shrink: false, indent: 0, rotation: r.u8(7) }, numFmt: formats.get(ifmt) ?? builtinFormat(ifmt) ?? "General", ...(fill ? { fill } : {}) });
        break;
      }
      case 0x0085: {
        // BOUNDSHEET8: stream position, visibility, type (0 = worksheet), name
        if (r.u8(5) !== 0) break;
        const vis = r.u8(4) & 3;
        sheetsMeta.push({ pos: r.u32(0), visibility: vis === 1 ? "hidden" : vis === 2 ? "veryHidden" : "visible", name: readChars(r, 7, r.u8(6)).s });
        break;
      }
      case 0x00fc: {
        // SST and its CONTINUE records
        const conts: Rec[] = [];
        for (let j = i + 1; j < recs.length && recs[j]!.type === 0x003c; j++) conts.push(recs[j]!);
        strings = readSst(rec, conts);
        break;
      }
    }
  }
  // 2. Each worksheet substream from its BOF position
  const sheets: WorkbookModel["sheets"] = sheetsMeta.map((meta) => ({ meta: { name: meta.name, visibility: meta.visibility }, model: readSheet(stream, meta.pos, meta.name, strings) }));
  if (sheets.length === 0) throw new CorruptDocumentError("no worksheets");
  return { sheets, styles: styles.length ? styles : [BASE_STYLE], names: new Map(), date1904, warnings: new Map(), sourceFormat: "xls", ...(encrypted ? { encrypted } : {}) };
}

/** One worksheet substream. */
function readSheet(stream: Uint8Array, pos: number, name: string, strings: readonly string[]): SheetModel {
  const m = emptySheet(name);
  let frozen = false;
  const put = (row: number, col: number, xf: number, raw: Raw): void => { if (row < 1_048_576 && col < 16_384) setCell(m, row, col, { raw, style: xf }); };
  const recs = records(stream, pos);
  // Comment text by drawing-object id (OBJ → TXO → CONTINUE), joined to NOTE records by that id
  const noteText = new Map<number, string>();
  let objId = -1;
  // Cell records up to the sheet's EOF
  for (let i = 1; i < recs.length; i++) {
    const rec = recs[i]!, r = new R(rec.data);
    if (rec.type === 0x000a) break;
    switch (rec.type) {
      case 0x00fd: put(r.u16(0), r.u16(2), r.u16(4), { t: "s", v: strings[r.u32(6)] ?? "" }); break;
      case 0x0204: put(r.u16(0), r.u16(2), r.u16(4), { t: "s", v: readChars(r, 8, r.u16(6)).s }); break;
      case 0x0203: put(r.u16(0), r.u16(2), r.u16(4), { t: "n", v: r.f64(6) }); break;
      case 0x027e: put(r.u16(0), r.u16(2), r.u16(4), { t: "n", v: rk(r.u32(6)) }); break;
      case 0x00bd: {
        // MULRK: several RK cells in one row
        const row = r.u16(0), c0 = r.u16(2), n = (rec.data.length - 6) / 6;
        for (let k = 0; k < n; k++) put(row, c0 + k, r.u16(4 + k * 6), { t: "n", v: rk(r.u32(6 + k * 6)) });
        break;
      }
      case 0x0205: put(r.u16(0), r.u16(2), r.u16(4), r.u8(7) ? { t: "e", v: ERRORS[r.u8(6)] ?? "#N/A" } : { t: "b", v: r.u8(6) !== 0 }); break;
      case 0x0201: put(r.u16(0), r.u16(2), r.u16(4), { t: "blank" }); break;
      case 0x0006: {
        // FORMULA: cached result is a number, or a marker for string (next STRING record), boolean, error, empty
        const row = r.u16(0), col = r.u16(2), xf = r.u16(4);
        if (r.u16(12) !== 0xffff) { put(row, col, xf, { t: "n", v: r.f64(6) }); break; }
        const kind = r.u8(6);
        if (kind === 0) { const next = recs[i + 1]; if (next?.type === 0x0207) { const nr = new R(next.data); put(row, col, xf, { t: "s", v: readChars(nr, 2, nr.u16(0)).s }); } }
        else if (kind === 1) put(row, col, xf, { t: "b", v: r.u8(8) !== 0 });
        else if (kind === 2) put(row, col, xf, { t: "e", v: ERRORS[r.u8(8)] ?? "#N/A" });
        break;
      }
      case 0x00e5: {
        // MERGEDCELLS: count then Ref8 ranges
        const n = r.u16(0);
        for (let k = 0; k < n && m.merges.length < 100_000; k++) { const o = 2 + k * 8; m.merges.push({ r0: r.u16(o), r1: r.u16(o + 2), c0: r.u16(o + 4), c1: r.u16(o + 6) }); }
        break;
      }
      case 0x007d: {
        // COLINFO: width in 1/256 of a character, hidden flag
        const c0 = r.u16(0), c1 = Math.min(r.u16(2), c0 + 2048, 16_383), w = Math.round((r.u16(4) / 256) * 7);
        for (let c = c0; c <= c1; c++) { m.colWidths.set(c, w); if (r.u16(8) & 1) m.hiddenCols.add(c); }
        break;
      }
      case 0x0208: {
        // ROW: height in twips (bit 15 = default height), hidden and custom-height flags
        const row = r.u16(0), h = r.u16(6), flags = r.u32(12);
        if (!(h & 0x8000) && flags & 0x40) m.rowHeights.set(row, ((h & 0x7fff) / 20) * (96 / 72));
        if (flags & 0x20) m.hiddenRows.add(row);
        break;
      }
      case 0x023e: { const f = r.u16(0); m.showGridlines = (f & 2) !== 0; frozen = (f & 8) !== 0; m.rtl = (f & 0x40) !== 0; break; }
      case 0x0041: if (frozen && (r.u16(0) || r.u16(2))) m.freeze = { cols: r.u16(0), rows: r.u16(2) }; break;
      // OBJ: the common-object subrecord (ftCmo, 0x15) names the object id that a later TXO and NOTE refer to
      case 0x005d: if (r.u16(0) === 0x15) objId = r.u16(6); break;
      case 0x01b6: {
        // TXO: the text (cchText at 10) is in the next CONTINUE record: a high-byte flag, then the characters
        const cch = Math.min(r.u16(10), 32_767), next = recs[i + 1];
        if (objId >= 0 && cch && next?.type === 0x003c && noteText.size < 10_000) noteText.set(objId, readChars(new R(next.data), 0, cch).s);
        break;
      }
      case 0x001c: {
        // NOTE: row, column, flags, object id, then the author as an XLUnicodeString
        const row = r.u16(0), col = r.u16(2), id = r.u16(6), text = noteText.get(id);
        const author = readChars(r, 10, Math.min(r.u16(8), 255)).s.replace(/\0+$/, "").trim();
        if (text !== undefined && m.comments.length < 10_000) m.comments.push({ r: row, c: col, text, ...(author ? { author } : {}) });
        break;
      }
    }
  }
  for (const mg of m.merges) { m.maxRow = Math.max(m.maxRow, mg.r1); m.maxCol = Math.max(m.maxCol, mg.c1); }
  return m;
}
