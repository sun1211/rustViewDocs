// Type 1 font programs (Adobe Type 1 Font Format): the clear-text header (FontMatrix, Encoding), the eexec-encrypted
// private part (Subrs, CharStrings), charstring decryption and the Type 1 charstring interpreter (flex, hint
// replacement, seac). Embedded in PDFs as /FontFile (LaTeX and many older producers). Hints are ignored.
// Bounded: private data size, glyph and subroutine counts, charstring operations and subroutine depth.
// Engine: hayro-interpret font/type1.rs (via skrifa's Type 1 reader); written from the Type 1 specification.

import { PdfPath } from "../geometry.js";
import { STANDARD_ENCODING } from "./encodings.js";

/** Thrown for structurally invalid Type 1 programs; callers skip the font. */
export class Type1FormatError extends Error {}

/** A parsed Type 1 font. Outlines are in font units, y up. */
export interface Type1Font {
  readonly fontMatrix: readonly number[];
  /** The font's own encoding: code → glyph name (the Standard encoding when it says `StandardEncoding`). */
  readonly encoding: readonly (string | undefined)[];
  /** True when the font defines this glyph name. */
  has(name: string): boolean;
  /** Outline of a named glyph, or undefined when absent or empty. */
  outline(name: string): PdfPath | undefined;
  /** Advance width (from `hsbw`/`sbw`). */
  width(name: string): number | undefined;
}

/** Largest private (decrypted) part accepted. */
const MAX_PRIVATE = 64 * 1024 * 1024;
/** Operations per charstring and subroutine nesting depth. */
const MAX_OPS = 100_000;
const MAX_DEPTH = 10;

/** Type 1 decryption (spec §7.2): `r` is 55665 for eexec and 4330 for charstrings. */
function decrypt(data: Uint8Array, r: number, skip: number): Uint8Array {
  // The first `skip` plaintext bytes are random padding and are dropped
  const out = new Uint8Array(Math.max(0, data.length - skip));
  // Each cipher byte is XORed with the high byte of the running key; the key then absorbs the cipher byte
  for (let i = 0; i < data.length; i++) {
    const c = data[i]!;
    const p = c ^ (r >> 8);
    r = (((c + r) * 52845 + 22719) & 0xffff) >>> 0;
    if (i >= skip) out[i - skip] = p;
  }
  return out;
}

/** Joins the segments of a PFB file (0x80 type length) into clear and binary parts; a plain program is returned unchanged. */
function unwrapPfb(d: Uint8Array): Uint8Array {
  if (d[0] !== 0x80) return d;
  const parts: Uint8Array[] = [];
  let i = 0;
  // Segments: 0x80, type (1 ASCII, 2 binary, 3 end), little-endian length, data
  while (i + 6 <= d.length && d[i] === 0x80 && d[i + 1] !== 3) {
    const len = d[i + 2]! | (d[i + 3]! << 8) | (d[i + 4]! << 16) | (d[i + 5]! << 24);
    if (len < 0 || i + 6 + len > d.length) break;
    parts.push(d.subarray(i + 6, i + 6 + len));
    i += 6 + len;
  }
  // Join the segments; a plain (non-PFB) program was returned unchanged above
  const out = new Uint8Array(parts.reduce((a, p) => a + p.length, 0));
  let o = 0;
  for (const p of parts) { out.set(p, o); o += p.length; }
  return out;
}

/** Index of `needle` (ASCII) in `d` from `from`, or -1. */
function find(d: Uint8Array, needle: string, from = 0): number {
  // Plain byte search for an ASCII keyword (the program is small compared with the file)
  outer: for (let i = from; i + needle.length <= d.length; i++) {
    for (let j = 0; j < needle.length; j++) if (d[i + j] !== needle.charCodeAt(j)) continue outer;
    return i;
  }
  return -1;
}

const isSp = (c: number): boolean => c === 32 || c === 10 || c === 13 || c === 9 || c === 12 || c === 0;
const isHex = (c: number): boolean => (c >= 48 && c <= 57) || (c >= 65 && c <= 70) || (c >= 97 && c <= 102);

/** Parses a Type 1 font program (PFA, PFB or the raw /FontFile stream). */
export function parseType1(bytes: Uint8Array): Type1Font {
  const d = unwrapPfb(bytes);
  // 1. Split at "eexec": clear text before, encrypted private part after
  const ee = find(d, "eexec");
  if (ee < 0) throw new Type1FormatError("no eexec");
  const clear = new TextDecoder("latin1").decode(d.subarray(0, ee));
  let p = ee + 5;
  while (p < d.length && isSp(d[p]!)) p++;
  // 2. The private part is binary, or hex when its first four bytes are all hex digits
  let enc = d.subarray(p);
  if (enc.length >= 4 && isHex(enc[0]!) && isHex(enc[1]!) && isHex(enc[2]!) && isHex(enc[3]!)) {
    const raw: number[] = [];
    let hi = -1;
    for (const c of enc) {
      if (!isHex(c)) continue;
      const v = c <= 57 ? c - 48 : (c | 32) - 87;
      if (hi < 0) hi = v; else { raw.push(hi * 16 + v); hi = -1; }
      if (raw.length > MAX_PRIVATE) throw new Type1FormatError("private part too large");
    }
    enc = Uint8Array.from(raw);
  }
  if (enc.length > MAX_PRIVATE) throw new Type1FormatError("private part too large");
  const priv = decrypt(enc, 55665, 4);
  // 3. Clear-text header: FontMatrix and Encoding
  const m = /\/FontMatrix\s*\[([^\]]+)\]/.exec(clear);
  // A missing or malformed FontMatrix means the Type 1 default of 0.001
  const nums = m ? m[1]!.trim().split(/\s+/).map(Number) : [];
  const fontMatrix = nums.length === 6 && nums.every(Number.isFinite) ? nums : [0.001, 0, 0, 0.001, 0, 0];
  const encoding = readEncoding(clear);
  // 4. Private part: lenIV, Subrs, CharStrings
  const text = new TextDecoder("latin1").decode(priv);
  // lenIV (default 4) says how many random bytes lead each charstring; -1 means the charstrings are not encrypted
  const lenIvM = /\/lenIV\s+(-?\d+)/.exec(text);
  const lenIV = lenIvM ? Math.max(-1, Math.min(16, Number(lenIvM[1]))) : 4;
  const subrs = readSubrs(priv, text, lenIV);
  const glyphs = readCharStrings(priv, text, lenIV);
  if (glyphs.size === 0) throw new Type1FormatError("no CharStrings");
  const cache = new Map<string, { path: PdfPath | undefined; width: number | undefined }>();
  const run = (name: string): { path: PdfPath | undefined; width: number | undefined } => {
    // Glyph programs run once per name; results (even empty ones) are cached
    const hit = cache.get(name);
    if (hit) return hit;
    const r = interpret(name, glyphs, subrs, 0);
    cache.set(name, r);
    return r;
  };
  return {
    fontMatrix, encoding,
    has: (n) => glyphs.has(n),
    outline: (n) => (glyphs.has(n) ? run(n).path : undefined),
    width: (n) => (glyphs.has(n) ? run(n).width : undefined),
  };
}

/** Reads the clear-text /Encoding: StandardEncoding, or `dup code /name put` lines. */
function readEncoding(clear: string): (string | undefined)[] {
  const at = clear.indexOf("/Encoding");
  if (at < 0) return [...STANDARD_ENCODING];
  const rest = clear.slice(at, at + 200_000);
  // "/Encoding StandardEncoding def" uses the standard names
  if (/^\/Encoding\s+StandardEncoding/.test(rest)) return [...STANDARD_ENCODING];
  const enc: (string | undefined)[] = new Array<string | undefined>(256).fill(undefined);
  // Each entry: dup <code> /<name> put  (codes may be written 8#101 in radix form)
  const re = /dup\s+(?:(\d+)#([0-9a-fA-F]+)|(\d+))\s*\/(\S+)\s+put/g;
  for (let guard = 0; guard < 1024; guard++) {
    const mm = re.exec(rest);
    if (!mm) break;
    const code = mm[3] !== undefined ? Number(mm[3]) : parseInt(mm[2]!, Number(mm[1]));
    if (code >= 0 && code < 256) enc[code] = mm[4]!;
  }
  return enc;
}

/** Reads `/Subrs N array` then `dup i len RD <bytes> NP` entries. */
function readSubrs(priv: Uint8Array, text: string, lenIV: number): Uint8Array[] {
  // Subroutines are "dup index length RD <binary> NP" entries between /Subrs and /CharStrings
  const at = text.indexOf("/Subrs");
  if (at < 0) return [];
  const out: Uint8Array[] = [];
  const re = /dup\s+(\d+)\s+(\d+)\s+(?:RD|-\|)\s/g;
  re.lastIndex = at;
  const stop = text.indexOf("/CharStrings", at);
  // Each entry's binary data starts right after the single space following RD; the next match is searched after it
  for (let guard = 0; guard < 65536; guard++) {
    const mm = re.exec(text);
    if (!mm) break;
    if (stop >= 0 && mm.index > stop) break;
    const idx = Number(mm[1]), len = Number(mm[2]);
    const start = mm.index + mm[0].length;
    // A length or index outside the private data ends the table (hostile counts cannot over-read)
    if (len < 0 || start + len > priv.length || idx > 65535) break;
    out[idx] = lenIV < 0 ? priv.subarray(start, start + len) : decrypt(priv.subarray(start, start + len), 4330, lenIV);
    re.lastIndex = start + len;
  }
  return out;
}

/** Reads `/CharStrings N dict dup begin` then `/name len RD <bytes> ND` entries. */
function readCharStrings(priv: Uint8Array, text: string, lenIV: number): Map<string, Uint8Array> {
  const out = new Map<string, Uint8Array>();
  // Glyph programs are "/name length RD <binary> ND" entries after /CharStrings
  const at = text.indexOf("/CharStrings");
  if (at < 0) return out;
  const re = /\/(\S+)\s+(\d+)\s+(?:RD|-\|)\s/g;
  re.lastIndex = at + 12;
  // Same scheme as Subrs, keyed by glyph name
  for (let guard = 0; guard < 65536; guard++) {
    const mm = re.exec(text);
    if (!mm) break;
    const len = Number(mm[2]);
    const start = mm.index + mm[0].length;
    if (len < 0 || start + len > priv.length) break;
    if (!out.has(mm[1]!)) out.set(mm[1]!, lenIV < 0 ? priv.subarray(start, start + len) : decrypt(priv.subarray(start, start + len), 4330, lenIV));
    re.lastIndex = start + len;
  }
  return out;
}

/** Runs the charstring of a named glyph (Type 1 charstring interpreter). */
function interpret(name: string, glyphs: ReadonlyMap<string, Uint8Array>, subrs: readonly Uint8Array[], depth: number): { path: PdfPath | undefined; width: number | undefined } {
  // An unknown glyph name draws nothing
  const code = glyphs.get(name);
  if (!code) return { path: undefined, width: undefined };
  const path = new PdfPath();
  const stack: number[] = [];
  const ps: number[] = [];
  let x = 0, y = 0, sbx = 0, sby = 0, width: number | undefined, ops = 0;
  let open = false, flexing = false;
  // Flex points are collected between the flex-start and flex-end subroutine calls
  const flex: number[] = [];
  const moveTo = (dx: number, dy: number): void => {
    x += dx; y += dy;
    // While flexing, moves only collect the curve's control points
    if (flexing) { flex.push(x, y); return; }
    if (open) path.close();
    path.moveTo(x, y);
    open = true;
  };
  const lineTo = (dx: number, dy: number): void => {
    // A line without a current subpath starts one at the current point
    if (!open) { path.moveTo(x, y); open = true; }
    x += dx; y += dy;
    path.lineTo(x, y);
  };
  const curveTo = (a: number, b: number, c: number, d: number, e: number, f: number): void => {
    if (!open) { path.moveTo(x, y); open = true; }
    // Relative curve: control points are offsets from the previous point
    const x1 = x + a, y1 = y + b, x2 = x1 + c, y2 = y1 + d;
    x = x2 + e; y = y2 + f;
    path.curveTo(x1, y1, x2, y2, x, y);
  };
  // Executes a charstring; true when `endchar` or `seac` finished the glyph
  const exec = (cs: Uint8Array, d: number): boolean => {
    // Subroutine nesting is bounded (hostile fonts call themselves)
    if (d > MAX_DEPTH) return false;
    for (let i = 0; i < cs.length; ) {
      if (++ops > MAX_OPS) return true;
      const b = cs[i++]!;
      // Bytes 32 and up are numbers: one byte, two bytes with a bias, or a 32-bit integer
      if (b >= 32) {
        if (b <= 246) stack.push(b - 139);
        else if (b <= 250) stack.push((b - 247) * 256 + (cs[i++] ?? 0) + 108);
        else if (b <= 254) stack.push(-(b - 251) * 256 - (cs[i++] ?? 0) - 108);
        else { stack.push(((cs[i]! << 24) | (cs[i + 1]! << 16) | (cs[i + 2]! << 8) | cs[i + 3]!) | 0); i += 4; }
        if (stack.length > 64) stack.shift();
        continue;
      }
      switch (b) {
        // hsbw sets the left side bearing and the width and puts the pen at the bearing
        case 13: { const wx = stack[1] ?? 0; sbx = stack[0] ?? 0; width = wx; x = sbx; y = 0; stack.length = 0; break; }
        // Moves: rmoveto, hmoveto and vmoveto start new subpaths (or only collect points while a flex is active)
        case 21: { const dy = stack.pop() ?? 0, dx = stack.pop() ?? 0; moveTo(dx, dy); stack.length = 0; break; }
        case 22: moveTo(stack.pop() ?? 0, 0); stack.length = 0; break;
        case 4: moveTo(0, stack.pop() ?? 0); stack.length = 0; break;
        // Lines and curves are relative to the current point; the stack is cleared after every operator
        case 5: { const dy = stack.pop() ?? 0, dx = stack.pop() ?? 0; lineTo(dx, dy); stack.length = 0; break; }
        case 6: lineTo(stack.pop() ?? 0, 0); stack.length = 0; break;
        case 7: lineTo(0, stack.pop() ?? 0); stack.length = 0; break;
        case 8: { const s = stack.slice(-6); if (s.length === 6) curveTo(s[0]!, s[1]!, s[2]!, s[3]!, s[4]!, s[5]!); stack.length = 0; break; }
        case 30: { const s = stack.slice(-4); if (s.length === 4) curveTo(0, s[0]!, s[1]!, s[2]!, s[3]!, 0); stack.length = 0; break; }
        case 31: { const s = stack.slice(-4); if (s.length === 4) curveTo(s[0]!, 0, s[1]!, s[2]!, 0, s[3]!); stack.length = 0; break; }
        // closepath ends the subpath but leaves the current point where it was (Type 1 differs from PostScript here)
        case 9: if (open) { path.close(); open = false; } stack.length = 0; break;
        // callsubr: run subroutine n (an out-of-range index is ignored)
        case 10: {
          const idx = stack.pop() ?? -1;
          const sub = subrs[idx];
          if (sub && exec(sub, d + 1)) return true;
          break;
        }
        case 11: return false;
        // endchar finishes the glyph
        case 14: if (open) { path.close(); open = false; } return true;
        case 1: case 3: stack.length = 0; break;
        case 12: {
          const b2 = cs[i++] ?? 0;
          switch (b2) {
            case 7: { sbx = stack[0] ?? 0; sby = stack[1] ?? 0; width = stack[2] ?? 0; x = sbx; y = sby; stack.length = 0; break; }
            case 12: { const bb = stack.pop() ?? 1, aa = stack.pop() ?? 0; stack.push(bb === 0 ? 0 : aa / bb); break; }
            case 16: {
              // callothersubr: number, argument count, then the arguments (flex, hint replacement)
              const num = stack.pop() ?? 0, n = Math.max(0, Math.min(stack.length, stack.pop() ?? 0));
              const args = stack.splice(stack.length - n, n);
              if (num === 1) { flexing = true; flex.length = 0; }
              else if (num === 2) { /* a flex point was collected by the rmoveto */ }
              else if (num === 0) {
                // End of flex: seven points (reference, then two curves); the arguments are width, x and y of the end point
                flexing = false;
                if (flex.length >= 14) {
                  if (!open) { path.moveTo(flex[0]!, flex[1]!); open = true; }
                  path.curveTo(flex[2]!, flex[3]!, flex[4]!, flex[5]!, flex[6]!, flex[7]!);
                  path.curveTo(flex[8]!, flex[9]!, flex[10]!, flex[11]!, flex[12]!, flex[13]!);
                  x = flex[12]!; y = flex[13]!;
                }
                ps.push(args[2] ?? y, args[1] ?? x);
              } else for (let k = args.length - 1; k >= 0; k--) ps.push(args[k]!);
              break;
            }
            case 17: stack.push(ps.pop() ?? 0); break;
            case 33: x = stack[0] ?? x; y = stack[1] ?? y; stack.length = 0; break;
            case 6: {
              // seac: accented character = base glyph + accent glyph shifted by (adx − asb + sbx, ady)
              const [asb, adx, ady, bchar, achar] = stack.slice(-5) as [number, number, number, number, number];
              stack.length = 0;
              if (d < 2) {
                const bn = STANDARD_ENCODING[bchar ?? -1], an = STANDARD_ENCODING[achar ?? -1];
                if (open) { path.close(); open = false; }
                const base = bn ? interpret(bn, glyphs, subrs, d + 1).path : undefined;
                const acc = an ? interpret(an, glyphs, subrs, d + 1).path : undefined;
                if (base) { path.verbs.push(...base.verbs); path.coords.push(...base.coords); }
                if (acc) {
                  path.verbs.push(...acc.verbs);
                  for (let k = 0; k + 1 < acc.coords.length; k += 2) path.coords.push(acc.coords[k]! + (adx ?? 0) - (asb ?? 0) + sbx, acc.coords[k + 1]! + (ady ?? 0));
                }
              }
              return true;
            }
            default: stack.length = 0;
          }
          break;
        }
        default: stack.length = 0;
      }
    }
    return false;
  };
  exec(code, depth);
  if (open) path.close();
  return { path: path.empty ? undefined : path, width };
}
