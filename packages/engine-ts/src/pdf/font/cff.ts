// Compact Font Format reader (Adobe TN #5176) with a Type 2 charstring interpreter: glyph outlines, names, charset,
// built-in encoding and CID-keyed fonts. Used for PDF fonts embedded as Type1C, CIDFontType0C and OpenType/CFF.
// Every index, offset and count is bounds-checked; charstring execution is bounded in operations and subroutine depth.
// Engine: hayro-interpret font/{blob,outline}.rs (skrifa's CFF reader); written from the CFF and Type 2 specifications.

import { PdfPath } from "../geometry.js";
import { CFF_STANDARD_STRINGS, STANDARD_ENCODING } from "./encodings.js";

/** Thrown for structurally invalid fonts; callers skip the font. */
export class CffFormatError extends Error {}

/** A parsed CFF font. Glyph outlines are in font units (y up); `fontMatrix` scales them to em fractions. */
export interface CffFont {
  readonly numGlyphs: number;
  /** CID-keyed (the charset holds CIDs) rather than name-keyed. */
  readonly isCid: boolean;
  /** FontMatrix (default [0.001 0 0 0.001 0 0]). */
  readonly fontMatrix: readonly number[];
  /** Glyph name of a name-keyed font. */
  glyphName(gid: number): string | undefined;
  /** Glyph id for a glyph name. */
  gidByName(name: string): number | undefined;
  /** Glyph id for a CID of a CID-keyed font. */
  gidByCid(cid: number): number | undefined;
  /** Glyph id the font's own encoding assigns to a character code (0 when none). */
  encodingGid(code: number): number;
  /** The outline of a glyph, or undefined when it is empty or damaged. */
  outline(gid: number): PdfPath | undefined;
  /** Advance width in font units from the charstring (nominal + delta, or the default). */
  width(gid: number): number | undefined;
}

/** Operations one charstring may execute (hostile fonts loop through subroutines). */
const MAX_OPS = 200_000;
/** Subroutine nesting depth (the spec says 10). */
const MAX_SUBR_DEPTH = 10;

/** A bounded byte reader. */
class Reader {
  constructor(readonly b: Uint8Array) {}
  u8(o: number): number { if (o < 0 || o >= this.b.length) throw new CffFormatError("offset"); return this.b[o]!; }
  u16(o: number): number { return (this.u8(o) << 8) | this.u8(o + 1); }
  uN(o: number, n: number): number { let v = 0; for (let i = 0; i < n; i++) v = v * 256 + this.u8(o + i); return v; }
}

/** An INDEX: its entries as sub-arrays and the offset just past it. */
interface Index { readonly items: readonly Uint8Array[]; readonly end: number }

/** Reads an INDEX at `at`. */
function readIndex(r: Reader, at: number): Index {
  const count = r.u16(at);
  if (count === 0) return { items: [], end: at + 2 };
  const offSize = r.u8(at + 2);
  if (offSize < 1 || offSize > 4) throw new CffFormatError("offSize");
  // The offsets array has count+1 entries; data starts after it, and offsets are 1-based from just before the data
  const base = at + 3 + (count + 1) * offSize - 1;
  const items: Uint8Array[] = [];
  let prev = r.uN(at + 3, offSize);
  for (let i = 1; i <= count; i++) {
    const off = r.uN(at + 3 + i * offSize, offSize);
    // Offsets must not go backwards or point outside the font
    if (off < prev || base + off > r.b.length) throw new CffFormatError("index offsets");
    items.push(r.b.subarray(base + prev, base + off));
    prev = off;
  }
  return { items, end: base + prev };
}

/** Parses a DICT into operator → operands (two-byte operators are keyed 1200 + second byte). */
function parseDict(d: Uint8Array): Map<number, number[]> {
  const out = new Map<number, number[]>();
  let ops: number[] = [];
  // Operands accumulate until an operator (0..21) consumes them
  for (let i = 0; i < d.length; ) {
    const b = d[i++]!;
    if (b <= 21) {
      let key = b;
      // Two-byte operators (12 x) are keyed 1200 + x
      if (b === 12) key = 1200 + (d[i++] ?? 0);
      out.set(key, ops);
      ops = [];
    // Operand encodings: 28 is a 16-bit integer, 29 a 32-bit integer, 30 a packed-nibble real, 32 to 254 small integers
    } else if (b === 28) { ops.push(((d[i]! << 8) | d[i + 1]!) << 16 >> 16); i += 2; }
    else if (b === 29) { ops.push(((d[i]! << 24) | (d[i + 1]! << 16) | (d[i + 2]! << 8) | d[i + 3]!) | 0); i += 4; }
    else if (b === 30) {
      // Real number: packed nibbles until 0xF
      let s = "";
      for (let done = false; !done && i < d.length; ) {
        const v = d[i++]!;
        // A real number is a string of nibbles ending at 0xF
        for (const nib of [v >> 4, v & 15]) {
          if (nib === 15) { done = true; break; }
          s += nib <= 9 ? String(nib) : nib === 10 ? "." : nib === 11 ? "E" : nib === 12 ? "E-" : nib === 14 ? "-" : "";
        }
      }
      const n = parseFloat(s);
      ops.push(Number.isFinite(n) ? n : 0);
    } else if (b >= 32 && b <= 246) ops.push(b - 139);
    else if (b >= 247 && b <= 250) ops.push((b - 247) * 256 + (d[i++] ?? 0) + 108);
    else if (b >= 251 && b <= 254) ops.push(-(b - 251) * 256 - (d[i++] ?? 0) - 108);
    // Other bytes (22..27, 31, 255) are reserved: skipped
    if (ops.length > 64) ops = ops.slice(-64);
  }
  return out;
}

/** Subroutine bias by count (Type 2 charstring spec, section 4.7). */
const bias = (n: number): number => (n < 1240 ? 107 : n < 33900 ? 1131 : 32768);

/** A private dictionary's subroutines and width defaults. */
interface PrivateData { readonly subrs: readonly Uint8Array[]; readonly defaultWidth: number; readonly nominalWidth: number }

/** Reads a Private DICT (size, offset) and its local subroutines. */
function readPrivate(r: Reader, size: number, offset: number): PrivateData {
  // A missing or out-of-range private dictionary means no local subroutines and zero widths
  if (!(size > 0) || offset < 0 || offset + size > r.b.length) return { subrs: [], defaultWidth: 0, nominalWidth: 0 };
  const d = parseDict(r.b.subarray(offset, offset + size));
  const subrOff = d.get(19)?.[0];
  let subrs: readonly Uint8Array[] = [];
  // Local subroutines are an INDEX at an offset relative to the Private DICT
  if (subrOff !== undefined) { try { subrs = readIndex(r, offset + subrOff).items; } catch { subrs = []; } }
  return { subrs, defaultWidth: d.get(20)?.[0] ?? 0, nominalWidth: d.get(21)?.[0] ?? 0 };
}

/** Parses a CFF font program. */
export function parseCff(bytes: Uint8Array): CffFont {
  const r = new Reader(bytes);
  // 1. Header, then Name, Top DICT, String and Global Subr INDEXes
  if (bytes.length < 4 || r.u8(0) !== 1) throw new CffFormatError("header");
  const hdrSize = r.u8(2);
  const names = readIndex(r, hdrSize);
  const tops = readIndex(r, names.end);
  const strings = readIndex(r, tops.end);
  const gsubrs = readIndex(r, strings.end);
  const topData = tops.items[0];
  if (!topData) throw new CffFormatError("no top dict");
  const top = parseDict(topData);
  // 2. Glyphs: the CharStrings INDEX
  const csOff = top.get(17)?.[0];
  if (csOff === undefined) throw new CffFormatError("no charstrings");
  const charstrings = readIndex(r, csOff).items;
  const numGlyphs = charstrings.length;
  if (numGlyphs === 0 || numGlyphs > 65535) throw new CffFormatError("glyph count");
  const isCid = top.has(1230);
  const matrix = top.get(1207);
  const fontMatrix = matrix && matrix.length === 6 ? matrix : [0.001, 0, 0, 0.001, 0, 0];
  // 3. Charset: glyph → SID (or CID); predefined sets 0..2 are treated as ISOAdobe (Expert sets are not carried)
  const charsetOff = top.get(15)?.[0] ?? 0;
  const charset = new Int32Array(numGlyphs);
  if (charsetOff > 2) {
    let p = charsetOff;
    const fmt = r.u8(p++);
    let g = 1;
    if (fmt === 0) { while (g < numGlyphs) { charset[g++] = r.u16(p); p += 2; } }
    else if (fmt === 1 || fmt === 2) {
      // Ranges of consecutive ids: (first, nLeft) with a byte or a short count
      while (g < numGlyphs) {
        const first = r.u16(p); p += 2;
        const left = fmt === 1 ? r.u8(p++) : (p += 2, r.u16(p - 2));
        for (let k = 0; k <= left && g < numGlyphs; k++) charset[g++] = first + k;
      }
    } else throw new CffFormatError("charset format");
  } else {
    // ISOAdobe: glyph i has SID i (for the first 228 glyphs)
    for (let g = 1; g < numGlyphs; g++) charset[g] = g;
  }
  const sidName = (sid: number): string | undefined => {
    if (sid < CFF_STANDARD_STRINGS.length) return CFF_STANDARD_STRINGS[sid];
    const s = strings.items[sid - 391];
    return s ? String.fromCharCode(...s.subarray(0, 128)) : undefined;
  };
  // 4. Private dictionaries: one for name-keyed fonts, one per FD for CID-keyed fonts
  let privs: PrivateData[];
  let fdSelect: Uint8Array | undefined;
  if (isCid) {
    const fdaOff = top.get(1236)?.[0];
    if (fdaOff === undefined) throw new CffFormatError("no FDArray");
    privs = readIndex(r, fdaOff).items.map((fd) => { const d = parseDict(fd); const p = d.get(18); return readPrivate(r, p?.[0] ?? 0, p?.[1] ?? 0); });
    const fdsOff = top.get(1237)?.[0];
    fdSelect = new Uint8Array(numGlyphs);
    if (fdsOff !== undefined) readFdSelect(r, fdsOff, fdSelect);
  } else {
    const p = top.get(18);
    privs = [readPrivate(r, p?.[0] ?? 0, p?.[1] ?? 0)];
  }
  if (privs.length === 0) privs = [{ subrs: [], defaultWidth: 0, nominalWidth: 0 }];
  // 5. Built-in encoding (name-keyed fonts): code → glyph
  const encoding = new Int32Array(256);
  const encOff = top.get(16)?.[0] ?? 0;
  if (!isCid) readEncoding(r, encOff, numGlyphs, charset, sidName, encoding);
  // 6. Lazy lookups and outline cache
  let nameMap: Map<string, number> | undefined;
  let cidMap: Map<number, number> | undefined;
  const cache = new Map<number, { path: PdfPath | undefined; width: number | undefined }>();
  const run = (gid: number): { path: PdfPath | undefined; width: number | undefined } => {
    const hit = cache.get(gid);
    if (hit) return hit;
    // The private data for this glyph: its FD for CID-keyed fonts
    const priv = privs[fdSelect ? Math.min(fdSelect[gid] ?? 0, privs.length - 1) : 0]!;
    const res = interpretCharstring(gid, charstrings, priv, gsubrs.items, (code) => {
      // `seac`-style endchar names its base and accent by StandardEncoding code
      const key = STANDARD_ENCODING[code];
      if (key === undefined) return undefined;
      nameMap ??= buildNameMap(numGlyphs, charset, sidName);
      return nameMap.get(key);
    });
    cache.set(gid, res);
    return res;
  };
  return {
    numGlyphs, isCid, fontMatrix,
    glyphName: (gid) => (isCid || gid < 0 || gid >= numGlyphs ? undefined : gid === 0 ? ".notdef" : sidName(charset[gid]!)),
    gidByName(name) { nameMap ??= buildNameMap(numGlyphs, charset, sidName); return nameMap.get(name); },
    gidByCid(cid) {
      // CID-keyed: the charset maps glyph → CID; build the inverse once
      if (!isCid) return cid < numGlyphs ? cid : undefined;
      if (!cidMap) { cidMap = new Map(); for (let g = 0; g < numGlyphs; g++) if (!cidMap.has(charset[g]!)) cidMap.set(charset[g]!, g); }
      return cidMap.get(cid);
    },
    encodingGid: (code) => (code >= 0 && code < 256 ? encoding[code]! : 0),
    outline: (gid) => (gid >= 0 && gid < numGlyphs ? run(gid).path : undefined),
    width(gid) {
      if (gid < 0 || gid >= numGlyphs) return undefined;
      const priv = privs[fdSelect ? Math.min(fdSelect[gid] ?? 0, privs.length - 1) : 0]!;
      const w = run(gid).width;
      // A charstring width is stored relative to the private dictionary's nominal width; no width means the default
      return w === undefined ? priv.defaultWidth : priv.nominalWidth + w;
    },
  };
}

/** Maps glyph names to glyph ids (the first glyph with a name wins). */
function buildNameMap(numGlyphs: number, charset: Int32Array, sidName: (sid: number) => string | undefined): Map<string, number> {
  const m = new Map<string, number>();
  m.set(".notdef", 0);
  // Glyph 0 is .notdef; the rest are named by the charset's SIDs
  for (let g = 1; g < numGlyphs; g++) { const n = sidName(charset[g]!); if (n !== undefined && !m.has(n)) m.set(n, g); }
  return m;
}

/** Reads an FDSelect (formats 0 and 3) into `out` (one FD index per glyph). */
function readFdSelect(r: Reader, at: number, out: Uint8Array): void {
  const fmt = r.u8(at);
  // Format 0: one FD index per glyph
  if (fmt === 0) { for (let g = 0; g < out.length; g++) out[g] = r.u8(at + 1 + g); return; }
  if (fmt !== 3) throw new CffFormatError("FDSelect format");
  // Format 3: ranges (first glyph, fd) closed by a sentinel glyph count
  const n = r.u16(at + 1);
  let p = at + 3;
  for (let i = 0; i < n; i++) {
    const first = r.u16(p), fd = r.u8(p + 2), next = r.u16(p + 3);
    for (let g = first; g < next && g < out.length; g++) out[g] = fd;
    p += 3;
  }
}

/** Reads the built-in encoding (formats 0/1, supplements) or the predefined Standard encoding. */
function readEncoding(r: Reader, off: number, numGlyphs: number, charset: Int32Array, sidName: (sid: number) => string | undefined, out: Int32Array): void {
  if (off <= 1) {
    // Predefined: Standard (0), or Expert (1, not carried: treated as Standard). Codes map by glyph name
    const byName = buildNameMap(numGlyphs, charset, sidName);
    for (let c = 0; c < 256; c++) { const n = STANDARD_ENCODING[c]; if (n !== undefined) out[c] = byName.get(n) ?? 0; }
    return;
  }
  let p = off;
  const fmt = r.u8(p++);
  if ((fmt & 0x7f) === 0) {
    // Format 0: one code per glyph starting at glyph 1
    const n = r.u8(p++);
    for (let i = 0; i < n; i++) { const code = r.u8(p++); if (i + 1 < numGlyphs) out[code] = i + 1; }
  } else {
    // Format 1: ranges of consecutive codes assigned to consecutive glyphs
    const nr = r.u8(p++);
    let g = 1;
    for (let i = 0; i < nr; i++) {
      const first = r.u8(p++), left = r.u8(p++);
      for (let k = 0; k <= left; k++) { if (first + k < 256 && g < numGlyphs) out[first + k] = g; g++; }
    }
  }
  // Supplemental encodings add (code, SID) pairs
  if (fmt & 0x80) {
    const n = r.u8(p++);
    const byName = buildNameMap(numGlyphs, charset, sidName);
    for (let i = 0; i < n; i++) { const code = r.u8(p), sid = r.u16(p + 1); p += 3; const nm = sidName(sid); const g = nm === undefined ? undefined : byName.get(nm); if (g !== undefined) out[code] = g; }
  }
}

/** Runs one glyph's Type 2 charstring. */
function interpretCharstring(gid: number, charstrings: readonly Uint8Array[], priv: PrivateData, gsubrs: readonly Uint8Array[], seacGid: (code: number) => number | undefined): { path: PdfPath | undefined; width: number | undefined } {
  const path = new PdfPath();
  const stack: number[] = [];
  let x = 0, y = 0, nStems = 0, ops = 0;
  let width: number | undefined;
  let haveWidth = false;
  let open = false;
  const gb = bias(gsubrs.length), lb = bias(priv.subrs.length);
  // Records the optional width argument: the first stack-clearing operator has one extra operand when a width is present
  const takeWidth = (expectedEven: boolean, count: number): void => {
    if (haveWidth) return;
    haveWidth = true;
    // An extra first operand on the first stack-clearing operator is the glyph width
    if (expectedEven ? stack.length % 2 === 1 : stack.length > count) width = stack.shift();
  };
  const moveTo = (dx: number, dy: number): void => {
    // A move closes the previous subpath
    if (open) path.close();
    x += dx; y += dy;
    path.moveTo(x, y);
    open = true;
  };
  const lineTo = (dx: number, dy: number): void => { x += dx; y += dy; path.lineTo(x, y); };
  const curveTo = (a: number, b: number, c: number, d: number, e: number, f: number): void => {
    const x1 = x + a, y1 = y + b, x2 = x1 + c, y2 = y1 + d;
    x = x2 + e; y = y2 + f;
    path.curveTo(x1, y1, x2, y2, x, y);
  };
  // Executes a charstring; returns true when `endchar` was reached
  const exec = (code: Uint8Array, depth: number): boolean => {
    if (depth > MAX_SUBR_DEPTH) return false;
    for (let i = 0; i < code.length; ) {
      if (++ops > MAX_OPS) return true;
      const b = code[i++]!;
      // Numbers
      // Numbers: 28 is a 16-bit integer, 32 to 246 one byte, 247 to 254 two bytes, 255 a 16.16 fixed value
      if (b >= 32 || b === 28) {
        if (b === 28) { stack.push(((code[i]! << 8) | code[i + 1]!) << 16 >> 16); i += 2; }
        else if (b <= 246) stack.push(b - 139);
        else if (b <= 250) stack.push((b - 247) * 256 + (code[i++] ?? 0) + 108);
        else if (b <= 254) stack.push(-(b - 251) * 256 - (code[i++] ?? 0) - 108);
        else { stack.push((((code[i]! << 24) | (code[i + 1]! << 16) | (code[i + 2]! << 8) | code[i + 3]!) | 0) / 65536); i += 4; }
        if (stack.length > 96) stack.length = 96;
        continue;
      }
      switch (b) {
        case 1: case 3: case 18: case 23: takeWidth(true, 0); nStems += stack.length >> 1; stack.length = 0; break;
        case 19: case 20: takeWidth(true, 0); nStems += stack.length >> 1; stack.length = 0; i += (nStems + 7) >> 3; break;
        case 21: takeWidth(false, 2); { const dy = stack.pop() ?? 0, dx = stack.pop() ?? 0; moveTo(dx, dy); } stack.length = 0; break;
        case 22: takeWidth(false, 1); moveTo(stack.pop() ?? 0, 0); stack.length = 0; break;
        case 4: takeWidth(false, 1); moveTo(0, stack.pop() ?? 0); stack.length = 0; break;
        case 5: for (let k = 0; k + 1 < stack.length; k += 2) lineTo(stack[k]!, stack[k + 1]!); stack.length = 0; break;
        case 6: case 7: {
          // Alternating horizontal and vertical lines, starting with the operator's own direction
          // hlineto and vlineto alternate direction after the first operand
          let horiz = b === 6;
          for (const v of stack) { if (horiz) lineTo(v, 0); else lineTo(0, v); horiz = !horiz; }
          stack.length = 0;
          break;
        }
        case 8: for (let k = 0; k + 5 < stack.length; k += 6) curveTo(stack[k]!, stack[k + 1]!, stack[k + 2]!, stack[k + 3]!, stack[k + 4]!, stack[k + 5]!); stack.length = 0; break;
        case 24: {
          // rcurveline: curves, then one final line
          let k = 0;
          for (; k + 5 < stack.length - 2; k += 6) curveTo(stack[k]!, stack[k + 1]!, stack[k + 2]!, stack[k + 3]!, stack[k + 4]!, stack[k + 5]!);
          lineTo(stack[k] ?? 0, stack[k + 1] ?? 0);
          stack.length = 0;
          break;
        }
        case 25: {
          // rlinecurve: lines, then one final curve
          let k = 0;
          for (; k + 1 < stack.length - 6; k += 2) lineTo(stack[k]!, stack[k + 1]!);
          curveTo(stack[k] ?? 0, stack[k + 1] ?? 0, stack[k + 2] ?? 0, stack[k + 3] ?? 0, stack[k + 4] ?? 0, stack[k + 5] ?? 0);
          stack.length = 0;
          break;
        }
        case 26: {
          // vvcurveto: optional dx1, then groups of (dya dxb dyb dyc)
          let k = 0;
          let dx1 = 0;
          // vvcurveto: an odd extra first operand is the initial x offset
          if (stack.length % 4 === 1) dx1 = stack[k++]!;
          for (; k + 3 < stack.length; k += 4) { curveTo(dx1, stack[k]!, stack[k + 1]!, stack[k + 2]!, 0, stack[k + 3]!); dx1 = 0; }
          stack.length = 0;
          break;
        }
        case 27: {
          // hhcurveto: optional dy1, then groups of (dxa dxb dyb dxc)
          let k = 0;
          let dy1 = 0;
          // hhcurveto: an odd extra first operand is the initial y offset
          if (stack.length % 4 === 1) dy1 = stack[k++]!;
          for (; k + 3 < stack.length; k += 4) { curveTo(stack[k]!, dy1, stack[k + 1]!, stack[k + 2]!, stack[k + 3]!, 0); dy1 = 0; }
          stack.length = 0;
          break;
        }
        case 30: case 31: {
          // vhcurveto / hvcurveto: curves alternate between starting vertical and horizontal; a last odd argument bends the end
          // hvcurveto and vhcurveto alternate start direction; a final odd operand bends the last curve's end
          let horiz = b === 31;
          let k = 0;
          while (k + 3 < stack.length) {
            const last = stack.length - k === 5 ? stack[k + 4]! : 0;
            if (horiz) curveTo(stack[k]!, 0, stack[k + 1]!, stack[k + 2]!, last, stack[k + 3]!);
            else curveTo(0, stack[k]!, stack[k + 1]!, stack[k + 2]!, stack[k + 3]!, last);
            horiz = !horiz;
            k += 4;
          }
          stack.length = 0;
          break;
        }
        case 10: case 29: {
          // callsubr / callgsubr: the operand plus the bias indexes the subroutine
          // The operand plus the subroutine bias indexes the local or global subroutine
          const idx = (stack.pop() ?? 0) + (b === 10 ? lb : gb);
          const sub = (b === 10 ? priv.subrs : gsubrs)[idx];
          if (sub && exec(sub, depth + 1)) return true;
          break;
        }
        case 11: return false;
        case 14: {
          // endchar: an optional width, and four more operands for the deprecated accented-character form
          takeWidth(false, stack.length >= 4 ? 4 : 0);
          if (open) path.close();
          open = false;
          if (stack.length >= 4 && depth < 3) {
            const [adx, ady, bchar, achar] = stack.slice(-4) as [number, number, number, number];
            stack.length = 0;
            const bg = seacGid(bchar), ag = seacGid(achar);
            const base = bg !== undefined ? interpretCharstring(bg, charstrings, priv, gsubrs, seacGid).path : undefined;
            const acc = ag !== undefined ? interpretCharstring(ag, charstrings, priv, gsubrs, seacGid).path : undefined;
            if (base) appendPath(path, base, 0, 0);
            if (acc) appendPath(path, acc, adx, ady);
          }
          return true;
        }
        case 12: {
          const b2 = code[i++] ?? 0;
          i = escape(b2, i);
          break;
        }
        default: stack.length = 0;
      }
    }
    return false;
  };
  // The two-byte (escape) operators: flexes and a few arithmetic ones
  const escape = (b2: number, at: number): number => {
    const s = stack;
    switch (b2) {
      // Flex operators draw two curves from 12, 7, 9 or 11 operands
      case 35: if (s.length >= 12) { curveTo(s[0]!, s[1]!, s[2]!, s[3]!, s[4]!, s[5]!); curveTo(s[6]!, s[7]!, s[8]!, s[9]!, s[10]!, s[11]!); } s.length = 0; break;
      // hflex, flex1 and hflex1 are the horizontal variants of flex with fewer operands
      case 34: if (s.length >= 7) { curveTo(s[0]!, 0, s[1]!, s[2]!, s[3]!, 0); curveTo(s[4]!, 0, s[5]!, -s[2]!, s[6]!, 0); } s.length = 0; break;
      case 36: if (s.length >= 9) { curveTo(s[0]!, s[1]!, s[2]!, s[3]!, s[4]!, 0); curveTo(s[5]!, 0, s[6]!, s[7]!, s[8]!, -(s[1]! + s[3]! + s[7]!)); } s.length = 0; break;
      case 37: {
        if (s.length >= 11) {
          // flex1: the last argument is dx or dy depending on which direction moved more
          const dx = s[0]! + s[2]! + s[4]! + s[6]! + s[8]!, dy = s[1]! + s[3]! + s[5]! + s[7]! + s[9]!;
          curveTo(s[0]!, s[1]!, s[2]!, s[3]!, s[4]!, s[5]!);
          if (Math.abs(dx) > Math.abs(dy)) curveTo(s[6]!, s[7]!, s[8]!, s[9]!, s[10]!, -dy);
          else curveTo(s[6]!, s[7]!, s[8]!, s[9]!, -dx, s[10]!);
        }
        s.length = 0;
        break;
      }
      // The arithmetic operators are rare; only the common ones are implemented and the rest clear the stack
      case 9: s.push(Math.abs(s.pop() ?? 0)); break;
      case 10: { const b = s.pop() ?? 0, a = s.pop() ?? 0; s.push(a + b); break; }
      case 11: { const b = s.pop() ?? 0, a = s.pop() ?? 0; s.push(a - b); break; }
      case 12: { const b = s.pop() ?? 0, a = s.pop() ?? 0; s.push(b === 0 ? 0 : a / b); break; }
      case 14: s.push(-(s.pop() ?? 0)); break;
      case 18: s.pop(); break;
      case 24: { const b = s.pop() ?? 0, a = s.pop() ?? 0; s.push(a * b); break; }
      case 27: s.push(s[s.length - 1] ?? 0); break;
      case 28: { const b = s.pop() ?? 0, a = s.pop() ?? 0; s.push(b, a); break; }
      default: s.length = 0;
    }
    return at;
  };
  exec(charstrings[gid]!, 0);
  if (open) path.close();
  return { path: path.empty ? undefined : path, width };
}

/** Appends `src` translated by (dx, dy) to `dst`. */
function appendPath(dst: PdfPath, src: PdfPath, dx: number, dy: number): void {
  dst.verbs.push(...src.verbs);
  // Every coordinate pair shifts by the offset
  for (let i = 0; i + 1 < src.coords.length; i += 2) dst.coords.push(src.coords[i]! + dx, src.coords[i + 1]! + dy);
}
