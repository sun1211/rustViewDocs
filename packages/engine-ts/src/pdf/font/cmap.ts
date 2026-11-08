// CMaps (ISO 32000-2 §9.7.5, Adobe TN #5014): codespace ranges, code → CID mappings and ToUnicode maps. Parses embedded
// CMap streams and ToUnicode streams; Identity-H/V are built in. The 61 predefined CJK CMaps are not shipped (data the
// project would have to review and attribute): a font naming one reports `undefined` from `predefinedCMap`.
// Engine: hayro-cmap (parse.rs, lib.rs CMap); written from the CMap specification.

import { PdfKeyword, PdfName, PdfString, type PdfObj } from "../objects.js";
import { Lexer } from "../parser.js";

/** Entries a CMap may hold (hostile streams list millions of ranges). */
const MAX_ENTRIES = 1 << 20;

/** A parsed CMap. */
export interface CMap {
  /** Writing mode: 1 = vertical. */
  readonly vertical: boolean;
  /** Reads the next character code at `i`: its value and how many bytes it used (at least 1). */
  next(bytes: Uint8Array, i: number): { readonly code: number; readonly length: number };
  /** CID for a code of the given byte length (0 when unmapped). */
  cid(code: number, length: number): number;
  /** Unicode text for a code (ToUnicode maps), or undefined. */
  unicode(code: number): string | undefined;
}

/** One codespace range or code range: `lo..hi` over codes of `len` bytes. */
interface Range { readonly lo: number; readonly hi: number; readonly len: number }
/** A CID range: codes lo..hi of `len` bytes map to `cid + (code − lo)`. */
interface CidRange extends Range { readonly cid: number }
/** A Unicode range: codes lo..hi map to `base` with its last UTF-16 unit incremented, or to listed strings. */
interface BfRange extends Range { readonly base: string; readonly list: readonly string[] | undefined }

/** The Identity CMap: two-byte codes are their own CIDs. */
export function identityCMap(vertical: boolean): CMap {
  return {
    vertical,
    // Identity CMap: every code is two bytes (or one at the very end) and is its own CID
    next: (b, i) => (i + 1 < b.length ? { code: (b[i]! << 8) | b[i + 1]!, length: 2 } : { code: b[i] ?? 0, length: 1 }),
    cid: (code) => code,
    unicode: () => undefined,
  };
}

/** The CMap behind a `/Encoding` name: Identity-H/V only; other predefined names are not carried (undefined). */
export function predefinedCMap(name: string): CMap | undefined {
  if (name === "Identity-H") return identityCMap(false);
  if (name === "Identity-V") return identityCMap(true);
  return undefined;
}

/** Big-endian value and byte length of a hex string object. */
function codeOf(o: PdfObj): { readonly v: number; readonly len: number } | undefined {
  // Codes are 1 to 4 bytes, read big-endian
  if (!(o instanceof PdfString) || o.bytes.length === 0 || o.bytes.length > 4) return undefined;
  let v = 0;
  for (const b of o.bytes) v = v * 256 + b;
  return { v, len: o.bytes.length };
}

/** A hex string of UTF-16BE units as text. */
function utf16(o: PdfObj): string | undefined {
  if (!(o instanceof PdfString)) return undefined;
  let s = "";
  for (let i = 0; i + 1 < o.bytes.length; i += 2) s += String.fromCharCode((o.bytes[i]! << 8) | o.bytes[i + 1]!);
  // A single byte is a code point of its own (some writers omit the high byte)
  if (o.bytes.length === 1) s = String.fromCharCode(o.bytes[0]!);
  return s;
}

/** Parses a CMap program (an embedded CMap stream or a ToUnicode stream). */
export function parseCMap(data: Uint8Array): CMap {
  const lex = new Lexer(data);
  const space: Range[] = [];
  const cids: CidRange[] = [];
  const bfRanges: BfRange[] = [];
  const bfChars = new Map<number, string>();
  let vertical = false;
  let prev: PdfObj;
  let prev2: PdfObj;
  let entries = 0;
  // Token loop: the section keywords select how the following operands are read
  for (let guard = 0; !lex.atEnd() && guard < 4 * MAX_ENTRIES; guard++) {
    const t = lex.readObject(false);
    if (t instanceof PdfKeyword) {
      switch (t.word) {
        case "begincodespacerange": readPairs(lex, "endcodespacerange", (a, b) => { const x = codeOf(a), y = codeOf(b); if (x && y && space.length < 256) space.push({ lo: x.v, hi: y.v, len: x.len }); });
          break;
        case "begincidrange": readTriples(lex, "endcidrange", (a, b, c) => { const x = codeOf(a), y = codeOf(b); if (x && y && typeof c === "number" && entries++ < MAX_ENTRIES) cids.push({ lo: x.v, hi: y.v, len: x.len, cid: c }); });
          break;
        case "begincidchar": readPairs(lex, "endcidchar", (a, b) => { const x = codeOf(a); if (x && typeof b === "number" && entries++ < MAX_ENTRIES) cids.push({ lo: x.v, hi: x.v, len: x.len, cid: b }); });
          break;
        case "beginbfchar": readPairs(lex, "endbfchar", (a, b) => { const x = codeOf(a), u = utf16(b); if (x && u !== undefined && entries++ < MAX_ENTRIES) bfChars.set(x.v, u); });
          break;
        case "beginbfrange": readTriples(lex, "endbfrange", (a, b, c) => {
          const x = codeOf(a), y = codeOf(b);
          if (!x || !y || entries++ >= MAX_ENTRIES) return;
          // The destination is one string (incremented per code) or an array with one string per code
          if (Array.isArray(c)) bfRanges.push({ lo: x.v, hi: y.v, len: x.len, base: "", list: c.map((e) => utf16(e) ?? "") });
          else { const u = utf16(c); if (u !== undefined) bfRanges.push({ lo: x.v, hi: y.v, len: x.len, base: u, list: undefined }); }
        });
          break;
        case "def":
          // "/WMode 1 def": the operand two tokens back names the key, the previous one is its value
          if (prev2 instanceof PdfName && prev2.name === "WMode" && prev === 1) vertical = true;
          break;
        default: break;
      }
    }
    prev2 = prev;
    prev = t;
  }
  // Sort for binary search: by code length, then by range start
  cids.sort((a, b) => a.len - b.len || a.lo - b.lo);
  const find = (code: number, len: number): CidRange | undefined => {
    // Binary search the last range starting at or before `code` among ranges of this length
    let lo = 0, hi = cids.length - 1, best: CidRange | undefined;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      const r = cids[mid]!;
      if (r.len < len || (r.len === len && r.lo <= code)) { if (r.len === len) best = r; lo = mid + 1; } else hi = mid - 1;
    }
    // Ranges may nest or overlap: scan back a few for one that covers the code
    if (best && code <= best.hi) return best;
    const bi = best ? cids.indexOf(best) : -1;
    for (let k = bi - 1; k >= 0 && k >= bi - 8; k--) { const r = cids[k]!; if (r.len === len && code >= r.lo && code <= r.hi) return r; }
    return undefined;
  };
  return {
    vertical,
    next(b, i) {
      // Try the shortest codespace length that matches the bytes; with no codespace, two-byte codes
      const lens = space.length > 0 ? [...new Set(space.map((r) => r.len))].sort((a, c) => a - c) : [2];
      for (const len of lens) {
        if (i + len > b.length) continue;
        let v = 0;
        for (let k = 0; k < len; k++) v = v * 256 + b[i + k]!;
        if (space.length === 0 || space.some((r) => r.len === len && v >= r.lo && v <= r.hi)) return { code: v, length: len };
      }
      // No codespace range matches: consume one byte (as Acrobat does) so the string still advances
      return { code: b[i] ?? 0, length: 1 };
    },
    cid(code, len) {
      const r = find(code, len);
      return r ? r.cid + (code - r.lo) : 0;
    },
    unicode(code) {
      const c = bfChars.get(code);
      if (c !== undefined) return c;
      for (const r of bfRanges) {
        if (code < r.lo || code > r.hi) continue;
        if (r.list) return r.list[code - r.lo];
        // Increment the last UTF-16 unit of the base string by the offset
        // A range with an empty destination maps to nothing
        if (r.base.length === 0) return undefined;
        return r.base.slice(0, -1) + String.fromCharCode(r.base.charCodeAt(r.base.length - 1) + (code - r.lo));
      }
      return undefined;
    },
  };
}

/** Reads operand pairs until `end`. */
function readPairs(lex: Lexer, end: string, f: (a: PdfObj, b: PdfObj) => void): void {
  for (let guard = 0; guard < MAX_ENTRIES * 2; guard++) {
    // Read pairs until the closing keyword; the end of the data also stops the loop
    const a = lex.readObject(false);
    if (a instanceof PdfKeyword && a.word === end) return;
    if (lex.atEnd()) return;
    f(a, lex.readObject(false));
  }
}

/** Reads operand triples until `end`. */
function readTriples(lex: Lexer, end: string, f: (a: PdfObj, b: PdfObj, c: PdfObj) => void): void {
  for (let guard = 0; guard < MAX_ENTRIES * 2; guard++) {
    // Read triples until the closing keyword; the end of the data also stops the loop
    const a = lex.readObject(false);
    if (a instanceof PdfKeyword && a.word === end) return;
    if (lex.atEnd()) return;
    f(a, lex.readObject(false), lex.readObject(false));
  }
}
