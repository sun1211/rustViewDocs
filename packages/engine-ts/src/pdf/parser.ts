// PDF lexer and object parser (ISO 32000-2 §7.2–7.3): tolerant, bounds-checked, depth-limited. Shared by the file
// reader and the content-stream interpreter (operators come back as `PdfKeyword`).
// Engine: $PDFCRAFT cos::parser, hayro-syntax object/*, reader.rs, content/mod.rs (MAX_CONTAINER_DEPTH 128).

import { CorruptDocumentError } from "@viewdocs/core";
import { PdfKeyword, PdfName, PdfRef, PdfStream, PdfString, isDict, numberOf, type PdfDict, type PdfObj } from "./objects.js";

/** Containers nest at most this deep (hostile files nest thousands of `[` to exhaust the stack). Engine: hayro MAX_CONTAINER_DEPTH. */
export const MAX_NESTING = 128;

/** Character classes: bit 1 = white space, bit 2 = delimiter (ISO 32000-2 Table 1, Table 2). */
const CLASS = ((): Uint8Array => {
  const t = new Uint8Array(256);
  // White space: NUL, TAB, LF, FF, CR, SPACE
  for (const c of [0, 9, 10, 12, 13, 32]) t[c] = 1;
  // Delimiters: ( ) < > [ ] { } / %
  for (const c of "()<>[]{}/%") t[c.charCodeAt(0)] = 2;
  return t;
})();

/** True when the byte is white space. */
const isWs = (c: number): boolean => ((CLASS[c] ?? 0) & 1) !== 0;
/** True when the byte is a regular character (neither white space nor a delimiter). */
const isRegular = (c: number): boolean => (CLASS[c] ?? 0) === 0;
/** Value of an ASCII hex digit, or -1. */
const hexVal = (c: number): number => (c >= 48 && c <= 57 ? c - 48 : c >= 65 && c <= 70 ? c - 55 : c >= 97 && c <= 102 ? c - 87 : -1);

/** Reads PDF syntax from a byte window. `pos` is public so callers can seek and resume. */
export class Lexer {
  pos: number;

  constructor(readonly data: Uint8Array, pos = 0, readonly end = data.length) {
    // Clamp the start into the window: a hostile offset must not index outside it
    this.pos = Math.max(0, Math.min(pos, end));
  }

  /** Skips white space and `%` comments. */
  skipWs(): void {
    const d = this.data;
    // Loop until a significant byte; a comment runs to the end of the line
    while (this.pos < this.end) {
      const c = d[this.pos]!;
      if (isWs(c)) this.pos++;
      // A comment runs to the end of the line
      else if (c === 0x25) { while (this.pos < this.end && d[this.pos] !== 10 && d[this.pos] !== 13) this.pos++; }
      else break;
    }
  }

  /** True when only white space and comments remain. */
  atEnd(): boolean {
    this.skipWs();
    return this.pos >= this.end;
  }

  /** The next byte after white space without consuming it (-1 at the end). */
  peekByte(): number {
    this.skipWs();
    return this.pos < this.end ? this.data[this.pos]! : -1;
  }

  /**
   * Reads one object. `refs` turns `N G R` into a reference (file objects); content streams pass false. A keyword comes
   * back as `PdfKeyword`. At the end of the window the result is `undefined` (check `atEnd()` first to tell it from `null`).
   */
  readObject(refs: boolean, depth = 0): PdfObj {
    if (depth > MAX_NESTING) throw new CorruptDocumentError("nesting too deep");
    this.skipWs();
    if (this.pos >= this.end) return undefined;
    const d = this.data;
    const c = d[this.pos]!;
    // Dispatch on the first byte: delimiters start strings, names and containers; digits and signs start numbers
    switch (c) {
      case 0x2f: return this.readName();
      case 0x28: return this.readLiteralString();
      case 0x3c: {
        // "<<" opens a dictionary, "<" alone a hex string
        if (d[this.pos + 1] === 0x3c) { this.pos += 2; return this.readDictBody(refs, depth); }
        return this.readHexString();
      }
      case 0x5b: { this.pos++; return this.readArrayBody(refs, depth); }
      case 0x5d: case 0x3e: case 0x29: case 0x7b: case 0x7d: {
        // A stray closing delimiter or brace: consume it as a one-character keyword so loops make progress
        this.pos++;
        return new PdfKeyword(String.fromCharCode(c));
      }
      default: break;
    }
    // Numbers: digits, signs and the decimal point
    if ((c >= 48 && c <= 57) || c === 0x2b || c === 0x2d || c === 0x2e) return this.readNumberOrRef(refs);
    return this.readKeyword();
  }

  /** Reads a name; `#xx` escapes are decoded. */
  private readName(): PdfName {
    const d = this.data;
    // Skip the slash, then take regular characters
    this.pos++;
    let s = "";
    while (this.pos < this.end && isRegular(d[this.pos]!)) {
      const c = d[this.pos]!;
      // "#xx" with two hex digits is one byte
      if (c === 0x23 && this.pos + 2 < this.end && hexVal(d[this.pos + 1] ?? 0) >= 0 && hexVal(d[this.pos + 2] ?? 0) >= 0) {
        s += String.fromCharCode(hexVal(d[this.pos + 1]!) * 16 + hexVal(d[this.pos + 2]!));
        this.pos += 3;
      } else { s += String.fromCharCode(c); this.pos++; }
    }
    return new PdfName(s);
  }

  /** Reads a bare word: `true`, `false` and `null` become values, anything else a keyword. */
  private readKeyword(): PdfObj {
    const d = this.data;
    const start = this.pos;
    while (this.pos < this.end && isRegular(d[this.pos]!)) this.pos++;
    // A byte that is neither regular nor handled above cannot start a token; skip it so the caller advances
    // A byte that is neither regular nor handled above must still be consumed so loops make progress
    if (this.pos === start) this.pos++;
    let w = "";
    for (let i = start; i < this.pos; i++) w += String.fromCharCode(d[i]!);
    // true, false and null are values; every other bare word is a keyword (operator)
    if (w === "true") return true;
    if (w === "false") return false;
    if (w === "null") return undefined;
    return new PdfKeyword(w);
  }

  /** Reads a number, or `N G R` when `refs` is set. Malformed numbers read as 0 (as Acrobat does). */
  private readNumberOrRef(refs: boolean): PdfObj {
    const d = this.data;
    const start = this.pos;
    let i = this.pos;
    // Leading signs (some writers emit "--5" or "+-5"): negative when the first is a minus
    let neg = false;
    if (d[i] === 0x2d) neg = true;
    while (i < this.end && (d[i] === 0x2d || d[i] === 0x2b)) i++;
    // Integer part
    let value = 0;
    let digits = 0;
    while (i < this.end && d[i]! >= 48 && d[i]! <= 57) { value = value * 10 + (d[i]! - 48); i++; digits++; }
    let isReal = false;
    // Fraction
    if (i < this.end && d[i] === 0x2e) {
      isReal = true;
      i++;
      let scale = 0.1;
      while (i < this.end && d[i]! >= 48 && d[i]! <= 57) { value += (d[i]! - 48) * scale; scale /= 10; i++; digits++; }
    }
    // A second minus inside a number ("12-3") ends it; trailing garbage digits/dots are consumed with it
    while (i < this.end && (d[i] === 0x2d || d[i] === 0x2e || (d[i]! >= 48 && d[i]! <= 57))) i++;
    this.pos = i;
    if (!Number.isFinite(value)) value = 0;
    const n = neg ? -value : value;
    // Only a plain non-negative integer can start a reference: look ahead for "G R"
    if (refs && !isReal && !neg && digits > 0 && i === start + digits) {
      const ref = this.tryRef(n);
      if (ref) return ref;
    }
    return n;
  }

  /** After the integer `num`: reads `gen R` when it follows, restoring the position otherwise. */
  private tryRef(num: number): PdfRef | undefined {
    const d = this.data;
    const save = this.pos;
    let i = this.pos;
    // At least one white-space byte, then up to five digits of generation
    const ws0 = i;
    while (i < this.end && isWs(d[i]!)) i++;
    if (i === ws0) return undefined;
    let gen = 0;
    const g0 = i;
    while (i < this.end && d[i]! >= 48 && d[i]! <= 57 && i - g0 < 6) { gen = gen * 10 + (d[i]! - 48); i++; }
    if (i === g0) return undefined;
    // Then white space, the letter R and a non-regular byte (so "1 0 Rx" is not a reference)
    const ws1 = i;
    while (i < this.end && isWs(d[i]!)) i++;
    if (i === ws1 || d[i] !== 0x52 || (i + 1 < this.end && isRegular(d[i + 1]!))) { this.pos = save; return undefined; }
    this.pos = i + 1;
    return new PdfRef(num, gen);
  }

  /** Reads a `( … )` string with escapes and balanced parentheses. */
  private readLiteralString(): PdfString {
    const d = this.data;
    const out: number[] = [];
    let depth = 1;
    this.pos++;
    // Walk to the matching close parenthesis; an unterminated string ends at the end of the window
    while (this.pos < this.end && depth > 0) {
      const c = d[this.pos++]!;
      if (c === 0x28) { depth++; out.push(c); }
      else if (c === 0x29) { depth--; if (depth > 0) out.push(c); }
      // A backslash starts an escape: a named character, up to three octal digits, or a line continuation
      else if (c === 0x5c) {
        // Backslash escapes: named, octal (1–3 digits), and line continuation
        const e = d[this.pos++] ?? 0;
        if (e === 0x6e) out.push(10);
        else if (e === 0x72) out.push(13);
        else if (e === 0x74) out.push(9);
        else if (e === 0x62) out.push(8);
        else if (e === 0x66) out.push(12);
        else if (e >= 48 && e <= 55) {
          let v = e - 48;
          for (let k = 0; k < 2 && this.pos < this.end && d[this.pos]! >= 48 && d[this.pos]! <= 55; k++) v = v * 8 + (d[this.pos++]! - 48);
          out.push(v & 0xff);
        } else if (e === 13) { if (d[this.pos] === 10) this.pos++; }
        else if (e === 10) { /* line continuation: nothing is added */ }
        else out.push(e);
      // A raw CR or CRLF inside a string reads as one line feed
      } else if (c === 13) {
        // A raw CR or CRLF inside a string is one line feed
        if (d[this.pos] === 10) this.pos++;
        out.push(10);
      } else out.push(c);
    }
    return new PdfString(Uint8Array.from(out));
  }

  /** Reads a `< … >` hex string: non-hex bytes are ignored, a missing last digit counts as 0. */
  private readHexString(): PdfString {
    const d = this.data;
    const out: number[] = [];
    this.pos++;
    let hi = -1;
    // Pair up hex digits until ">"
    while (this.pos < this.end) {
      const c = d[this.pos++]!;
      // > ends the hex string
      if (c === 0x3e) break;
      const v = hexVal(c);
      if (v < 0) continue;
      if (hi < 0) hi = v; else { out.push(hi * 16 + v); hi = -1; }
    }
    if (hi >= 0) out.push(hi * 16);
    return new PdfString(Uint8Array.from(out));
  }

  /** Reads array elements up to `]`. A structural keyword (`endobj`) ends a damaged array without being consumed. */
  private readArrayBody(refs: boolean, depth: number): readonly PdfObj[] {
    const out: PdfObj[] = [];
    // Elements until the closing bracket; the guard bounds the loop by the window size
    for (let guard = 0; guard < this.end; guard++) {
      this.skipWs();
      if (this.pos >= this.end) break;
      if (this.data[this.pos] === 0x5d) { this.pos++; break; }
      const save = this.pos;
      const o = this.readObject(refs, depth + 1);
      // Structural words only appear in damaged arrays: stop and leave them for the caller
      if (o instanceof PdfKeyword && (o.word === "endobj" || o.word === "endstream" || o.word === "stream" || o.word === "obj")) { this.pos = save; break; }
      out.push(o);
    }
    return out;
  }

  /** Reads dictionary entries up to `>>`; damaged entries (a non-name key, a missing value) are skipped. */
  private readDictBody(refs: boolean, depth: number): PdfDict {
    const m = new Map<string, PdfObj>();
    for (let guard = 0; guard < this.end; guard++) {
      this.skipWs();
      if (this.pos >= this.end) break;
      // ">>" closes the dictionary
      if (this.data[this.pos] === 0x3e && this.data[this.pos + 1] === 0x3e) { this.pos += 2; break; }
      const save = this.pos;
      const key = this.readObject(refs, depth + 1);
      if (key instanceof PdfKeyword && (key.word === "endobj" || key.word === "stream" || key.word === "endstream")) { this.pos = save; break; }
      // Anything but a name where a key belongs is garbage: skip it
      if (!(key instanceof PdfName)) continue;
      this.skipWs();
      if (this.data[this.pos] === 0x3e && this.data[this.pos + 1] === 0x3e) { m.set(key.name, undefined); continue; }
      const vsave = this.pos;
      const value = this.readObject(refs, depth + 1);
      // A structural word where a value belongs: the value is missing and the word belongs to the caller
      if (value instanceof PdfKeyword && (value.word === "endobj" || value.word === "stream" || value.word === "endstream")) { this.pos = vsave; break; }
      m.set(key.name, value);
    }
    return m;
  }
}

/** Finds `pattern` in `data` from `from` (inclusive) before `to` (exclusive); -1 when absent. */
export function indexOfBytes(data: Uint8Array, pattern: string, from: number, to = data.length): number {
  const n = pattern.length;
  // Compare the first byte before the full pattern: most positions fail at once
  const first = pattern.charCodeAt(0);
  const last = Math.min(to, data.length) - n;
  // First-byte test before the full comparison keeps the scan cheap on large files
  outer: for (let i = Math.max(0, from); i <= last; i++) {
    if (data[i] !== first) continue;
    for (let j = 1; j < n; j++) if (data[i + j] !== pattern.charCodeAt(j)) continue outer;
    return i;
  }
  return -1;
}

/** Finds the last occurrence of `pattern` starting at or after `from`; -1 when absent. */
export function lastIndexOfBytes(data: Uint8Array, pattern: string, from: number): number {
  const n = pattern.length;
  // Walk backwards from the end; the window start bounds the work
  outer: for (let i = data.length - n; i >= Math.max(0, from); i--) {
    for (let j = 0; j < n; j++) if (data[i + j] !== pattern.charCodeAt(j)) continue outer;
    return i;
  }
  return -1;
}

/** An indirect object read from the file: its identity and value. */
export interface IndirectObject { readonly num: number; readonly gen: number; readonly obj: PdfObj; readonly end: number }

/**
 * Reads `N G obj … endobj` at `offset`. A stream's `/Length` may be indirect or wrong: `resolveLength` gives the
 * dictionary's value (or undefined), and the result is checked against the `endstream` keyword; on a mismatch the
 * bytes are found by scanning for it. Returns undefined when no object starts at `offset`.
 */
export function readIndirectObject(data: Uint8Array, offset: number, resolveLength: (o: PdfObj) => number | undefined): IndirectObject | undefined {
  const lex = new Lexer(data, offset);
  // 1. The header: two integers and "obj"
  const num = lex.readObject(false);
  const gen = lex.readObject(false);
  const kw = lex.readObject(false);
  if (typeof num !== "number" || typeof gen !== "number" || !(kw instanceof PdfKeyword) || kw.word !== "obj" || !Number.isInteger(num) || num < 0) return undefined;
  // 2. The body; an empty object is null
  let obj: PdfObj = lex.readObject(true);
  if (obj instanceof PdfKeyword && obj.word === "endobj") { return { num, gen, obj: undefined, end: lex.pos }; }
  // 3. A dictionary followed by "stream" is a stream object
  if (isDict(obj)) {
    lex.skipWs();
    const at = lex.pos;
    if (data[at] === 0x73 && data[at + 1] === 0x74 && data[at + 2] === 0x72 && data[at + 3] === 0x65 && data[at + 4] === 0x61 && data[at + 5] === 0x6d && !isRegular(data[at + 6] ?? 32)) {
      lex.pos = at + 6;
      const { raw, end } = readStreamBytes(data, lex.pos, resolveLength(obj.get("Length")));
      obj = new PdfStream(obj, raw, num, gen);
      return { num, gen, obj, end };
    }
  }
  return { num, gen, obj, end: lex.pos };
}

/** The bytes of a stream whose data starts after the `stream` keyword at `from`. */
function readStreamBytes(data: Uint8Array, from: number, length: number | undefined): { raw: Uint8Array; end: number } {
  // 1. Skip the end-of-line after the keyword: CRLF, LF (or a lone CR, which damaged files use)
  let start = from;
  if (data[start] === 13 && data[start + 1] === 10) start += 2;
  else if (data[start] === 10 || data[start] === 13) start += 1;
  // 2. Trust /Length only when "endstream" follows the data (after at most a few white-space bytes)
  if (length !== undefined && Number.isInteger(length) && length >= 0 && start + length <= data.length) {
    let q = start + length;
    const limit = Math.min(data.length, q + 16);
    while (q < limit && isWs(data[q]!)) q++;
    if (indexOfBytes(data, "endstream", q, q + 9) === q) return { raw: data.subarray(start, start + length), end: q + 9 };
  }
  // 3. Otherwise scan for "endstream" (or, failing that, "endobj") and drop one trailing end-of-line
  let e = indexOfBytes(data, "endstream", start);
  const close = e;
  if (e < 0) e = indexOfBytes(data, "endobj", start);
  if (e < 0) return { raw: data.subarray(start), end: data.length };
  let stop = e;
  if (stop > start && data[stop - 1] === 10) stop--;
  if (stop > start && data[stop - 1] === 13) stop--;
  return { raw: data.subarray(start, stop), end: close >= 0 ? close + 9 : e };
}

/** A non-negative integer from a number object, or undefined. */
export function intOf(o: PdfObj): number | undefined {
  const n = numberOf(o);
  return n !== undefined && Number.isInteger(n) ? n : undefined;
}
