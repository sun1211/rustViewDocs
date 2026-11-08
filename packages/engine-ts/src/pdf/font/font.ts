// PDF fonts (ISO 32000-2 §9): simple fonts (Type 1, MMType1, TrueType), Type 0 composite fonts with CID-keyed
// descendants, and Type 3 fonts. A loaded font splits a string into glyphs (code, CID, width, Unicode) and returns each
// glyph's outline as a path in em units. Embedded programs: TrueType (glyf), CFF (Type1C, CIDFontType0C, OpenType/CFF)
// and Type 1. Fonts that are not embedded are drawn with the metric-compatible pack through `FontDb`, their glyphs
// stretched to the PDF's widths.
// Engine: hayro-interpret font/{mod,cid,true_type,type1,type3,standard_font,blob}.rs (TrueTypeFont::map_code etc.).

import { FontDb } from "../../fonts/font-db.js";
import { parseTrueType, type GlyphOutline, type TrueTypeFont } from "../../fonts/truetype.js";
import type { PdfDocument } from "../document.js";
import { PdfPath, type Matrix } from "../geometry.js";
import { PdfName, PdfStream, isArray, isDict, numberOf, type PdfDict, type PdfObj } from "../objects.js";
import { parseCff, type CffFont } from "./cff.js";
import { identityCMap, parseCMap, predefinedCMap, type CMap } from "./cmap.js";
import { dingbatsUnicode, glyphNameToUnicode, baseEncodingByName, STANDARD_ENCODING, symbolUnicode, type Encoding } from "./encodings.js";
import { parseType1, type Type1Font } from "./type1.js";

/** One glyph of a shown string. */
export interface PdfGlyph {
  /** The character code (simple fonts: the byte; composite: the code of the CMap's codespace). */
  readonly code: number;
  /** Advance in 1/1000 of the text-space unit (Type 3 widths are scaled by the font matrix). */
  readonly width: number;
  /** Unicode text for extraction (may be empty when unknown). */
  readonly unicode: string;
  /** True for the single-byte code 32, the only code word spacing applies to. */
  readonly isSpace: boolean;
  /** Glyph key used by `outline` (CID for composite fonts, the code for simple ones). */
  readonly key: number;
  /** Vertical writing: the position vector (1/1000) and vertical advance (1/1000, normally negative). */
  readonly vx?: number;
  readonly vy?: number;
  readonly w1?: number;
}

/** What the interpreter needs from a Type 3 font. */
export interface Type3Info {
  readonly matrix: Matrix;
  readonly resources: PdfDict | undefined;
  /** The glyph procedure stream for a code, if the font defines one. */
  proc(code: number): PdfStream | undefined;
}

/** A loaded font. */
export interface PdfFont {
  readonly vertical: boolean;
  /** Base font name without the subset prefix. */
  readonly name: string;
  /** True when the font program is embedded in the file. */
  readonly embedded: boolean;
  /** Family substituted from the font pack when not embedded and not one of the standard 14 (for the missing-font report). */
  readonly missing: string | undefined;
  /** Ascent and descent in 1/1000 em (for text boxes). */
  readonly ascent: number;
  readonly descent: number;
  readonly type3: Type3Info | undefined;
  /** Splits a shown string into glyphs. */
  decode(bytes: Uint8Array): readonly PdfGlyph[];
  /** The glyph's outline in em units (1 = font size), y up; undefined for blank glyphs. */
  outline(g: PdfGlyph): PdfPath | undefined;
}

/** What loading a font needs from its surroundings. */
export interface FontContext { readonly doc: PdfDocument; readonly fonts: FontDb }

/** Standard-14 family test on a normalised base font name. */
const STD14 = /^(helvetica|arial|times|timesnewroman|courier|couriernew|symbol|zapfdingbats)/i;

/** Strips the six-letter subset prefix (`ABCDEF+Name`). */
function stripSubset(name: string): string {
  return /^[A-Z]{6}\+/.test(name) ? name.slice(7) : name;
}

/** Largest embedded font program accepted. */
const MAX_FONT_BYTES = 64 * 1024 * 1024;

/** Converts a TrueType outline (quadratic contours with on/off points) into a path in em units. */
export function outlineToPath(o: GlyphOutline | undefined, unitsPerEm: number, shear = 0): PdfPath | undefined {
  if (!o || o.contours.length === 0) return undefined;
  // Font units become em fractions; the optional shear slants the glyph for synthetic italics
  const k = 1 / unitsPerEm;
  const path = new PdfPath();
  const mx = (x: number, y: number): number => (x + shear * y) * k;
  // Each contour starts at an on-curve point (or the midpoint of two off-curve ones) and walks its points
  for (const c of o.contours) {
    const n = c.length;
    if (n < 2) continue;
    let startIdx = c.findIndex((p) => p.on);
    let sx: number, sy: number;
    if (startIdx >= 0) { sx = c[startIdx]!.x; sy = c[startIdx]!.y; }
    else { sx = (c[0]!.x + c[n - 1]!.x) / 2; sy = (c[0]!.y + c[n - 1]!.y) / 2; startIdx = -1; }
    path.moveTo(mx(sx, sy), sy * k);
    let cx = sx, cy = sy;
    // Quadratic segment as a cubic: control points two thirds of the way to the quadratic control point
    const quad = (qx: number, qy: number, ex: number, ey: number): void => {
      path.curveTo(mx(cx + (2 / 3) * (qx - cx), cy + (2 / 3) * (qy - cy)), (cy + (2 / 3) * (qy - cy)) * k, mx(ex + (2 / 3) * (qx - ex), ey + (2 / 3) * (qy - ey)), (ey + (2 / 3) * (qy - ey)) * k, mx(ex, ey), ey * k);
      cx = ex; cy = ey;
    };
    // A pending off-curve point waits for the next point to become a quadratic segment
    let pending: { x: number; y: number } | undefined;
    const first = startIdx >= 0 ? startIdx + 1 : 0;
    const count = startIdx >= 0 ? n - 1 : n;
    for (let i = 0; i < count; i++) {
      const p = c[(first + i) % n]!;
      if (p.on) {
        if (pending) { quad(pending.x, pending.y, p.x, p.y); pending = undefined; }
        else { path.lineTo(mx(p.x, p.y), p.y * k); cx = p.x; cy = p.y; }
      } else {
        // Two off-curve points in a row imply an on-curve point at their midpoint
        if (pending) quad(pending.x, pending.y, (pending.x + p.x) / 2, (pending.y + p.y) / 2);
        pending = { x: p.x, y: p.y };
      }
    }
    if (pending) quad(pending.x, pending.y, sx, sy);
    path.close();
  }
  return path.empty ? undefined : path;
}

/** Scales a font-unit path into em units by a FontMatrix. */
function matrixPath(p: PdfPath | undefined, m: readonly number[]): PdfPath | undefined {
  if (!p) return undefined;
  return p.transform([m[0] ?? 0.001, m[1] ?? 0, m[2] ?? 0, m[3] ?? 0.001, m[4] ?? 0, m[5] ?? 0]);
}

/** The kind of font program found in a stream. */
function sniffProgram(b: Uint8Array): "cff" | "sfnt" | "type1" | "unknown" {
  // Programs are recognised by their first bytes: CFF header, sfnt version tags, or PostScript/PFB for Type 1
  if (b.length < 4) return "unknown";
  if (b[0] === 1 && b[1] === 0 && b[2]! >= 4) return "cff";
  const tag = String.fromCharCode(b[0]!, b[1]!, b[2]!, b[3]!);
  if ((b[0] === 0 && b[1] === 1 && b[2] === 0 && b[3] === 0) || tag === "OTTO" || tag === "true" || tag === "ttcf") return "sfnt";
  if (b[0] === 0x80 || tag.startsWith("%!")) return "type1";
  return "unknown";
}

/** The bytes of an sfnt table, or undefined. */
function sfntTable(b: Uint8Array, tag: string): Uint8Array | undefined {
  if (b.length < 12) return undefined;
  // The number of tables is bounded below so a hostile header cannot make the walk long
  const n = (b[4]! << 8) | b[5]!;
  // Table directory: 16 bytes per entry after the 12-byte header
  for (let i = 0; i < n && i < 200; i++) {
    const p = 12 + i * 16;
    if (p + 16 > b.length) return undefined;
    if (String.fromCharCode(b[p]!, b[p + 1]!, b[p + 2]!, b[p + 3]!) === tag) {
      const off = ((b[p + 8]! << 24) | (b[p + 9]! << 16) | (b[p + 10]! << 8) | b[p + 11]!) >>> 0;
      const len = ((b[p + 12]! << 24) | (b[p + 13]! << 16) | (b[p + 14]! << 8) | b[p + 15]!) >>> 0;
      return off + len <= b.length ? b.subarray(off, off + len) : undefined;
    }
  }
  return undefined;
}

/** An embedded font program of any supported kind. */
interface Program {
  readonly tt?: TrueTypeFont;
  readonly cff?: CffFont;
  readonly t1?: Type1Font;
}

/** Reads the embedded program named by the font descriptor, or undefined. */
function loadProgram(ctx: FontContext, descriptor: PdfDict | undefined): Program | undefined {
  if (!descriptor) return undefined;
  // The descriptor holds at most one embedded program, under a key that names its kind
  for (const key of ["FontFile", "FontFile2", "FontFile3"]) {
    // A missing or non-stream entry means this key has no program
    const s = ctx.doc.resolve(descriptor.get(key));
    if (!(s instanceof PdfStream)) continue;
    let bytes: Uint8Array;
    try { bytes = ctx.doc.bytes(s, MAX_FONT_BYTES); } catch { continue; }
    try {
      switch (sniffProgram(bytes)) {
        case "cff": return { cff: parseCff(bytes) };
        case "type1": return { t1: parseType1(bytes) };
        case "sfnt": {
          // OpenType with a CFF table has no glyf outlines: use the CFF program (its cmap is not needed for CFF lookups)
          const cffTable = sfntTable(bytes, "CFF ");
          if (cffTable) return { cff: parseCff(cffTable) };
          return { tt: parseTrueType(bytes, { lenient: true }) };
        }
        default: break;
      }
    } catch {
      // A damaged program is dropped: the font is drawn through the substitute path
      ctx.doc.warn("font-not-loaded");
    }
  }
  return undefined;
}

/** Family, weight and style for the substitute face from the base font name and descriptor flags. */
function substituteFace(name: string, flags: number, descriptor: PdfDict | undefined, doc: PdfDocument): { family: string; bold: boolean; italic: boolean } {
  // Style words in the base font name, then the descriptor flags and weight, decide bold and italic
  const n = name.replace(/[\s,_-]+/g, "").toLowerCase();
  const weight = doc.num(descriptor, "FontWeight") ?? 400;
  const bold = /bold|black|heavy|demi|semibold/.test(n) || (flags & 0x40000) !== 0 || weight >= 600;
  const italic = /italic|oblique|ital|slanted/.test(n) || (flags & 0x40) !== 0 || (doc.num(descriptor, "ItalicAngle") ?? 0) !== 0;
  // Families: monospace, serif and sans-serif classes decide which pack family stands in
  const mono = /courier|mono|consolas|typewriter|lucidaconsole/.test(n) || (flags & 1) !== 0;
  const serif = /times|serif|georgia|garamond|palatino|cambria|bookantiqua|century|minion|roman/.test(n) && !/sans/.test(n);
  // The family class (monospace, serif, sans) picks the metric-compatible pack face
  const family = mono ? "Liberation Mono" : serif || ((flags & 2) !== 0 && !/arial|helvetica|sans/.test(n)) ? "Liberation Serif" : "Liberation Sans";
  return { family, bold, italic };
}

/** Parses `/Widths`-style simple width data: FirstChar, LastChar, Widths, MissingWidth. */
function simpleWidths(doc: PdfDocument, d: PdfDict, descriptor: PdfDict | undefined): { width(code: number): number | undefined } {
  // Widths are indexed from /FirstChar; codes outside the table use /MissingWidth (0 when absent)
  const first = doc.num(d, "FirstChar") ?? 0;
  const widths = doc.array(d, "Widths");
  const missing = doc.num(descriptor, "MissingWidth");
  return {
    width(code) {
      // A font without /Widths has no table at all: the caller then uses the program's or substitute's own advances
      const w = widths ? numberOf(widths[code - first]) : undefined;
      return w ?? (widths ? missing ?? 0 : undefined);
    },
  };
}

/** Builds the 256-entry encoding of a simple font: base encoding, then `/Differences`. */
function buildEncoding(doc: PdfDocument, d: PdfDict, builtin: Encoding | undefined, symbolicDefault: boolean): { names: (string | undefined)[]; explicit: boolean } {
  const enc = doc.resolve(d.get("Encoding"));
  let base: Encoding | undefined;
  let explicit = false;
  let diffs: readonly PdfObj[] | undefined;
  // /Encoding is a name (a base encoding) or a dictionary with /BaseEncoding and /Differences
  if (enc instanceof PdfName) { base = baseEncodingByName(enc.name); explicit = base !== undefined; }
  else if (isDict(enc)) {
    const be = doc.name(enc, "BaseEncoding");
    if (be) { base = baseEncodingByName(be); explicit = base !== undefined; }
    diffs = doc.array(enc, "Differences");
    explicit ||= diffs !== undefined;
  }
  // Without a base encoding: the font's own, else Standard (symbolic fonts keep an empty base so cmap lookups decide)
  const start = base ?? builtin ?? (symbolicDefault ? [] : STANDARD_ENCODING);
  const names: (string | undefined)[] = Array.from({ length: 256 }, (_, i) => start[i]);
  if (diffs) {
    let code = 0;
    // A number sets the next code; each name after it takes that code and advances
    for (const e of diffs) {
      if (typeof e === "number") code = Math.trunc(e);
      else if (e instanceof PdfName && code >= 0 && code < 256) names[code++] = e.name;
    }
  }
  return { names, explicit };
}

/** Loads a font dictionary. Returns undefined when it cannot be used at all (the interpreter then skips the text). */
export function loadFont(ctx: FontContext, fontDict: PdfDict): PdfFont | undefined {
  const doc = ctx.doc;
  // The subtype selects the loader; unknown subtypes give no font and their text is skipped
  const subtype = doc.name(fontDict, "Subtype");
  // The subset prefix (ABCDEF+) is dropped so names compare and report cleanly
  const baseName = stripSubset(doc.name(fontDict, "BaseFont") ?? "");
  switch (subtype) {
    case "Type0": return loadType0(ctx, fontDict, baseName);
    case "Type3": return loadType3(ctx, fontDict, baseName);
    case "Type1": case "MMType1": case "TrueType": return loadSimple(ctx, fontDict, baseName, subtype === "TrueType");
    default: return undefined;
  }
}

/** ToUnicode CMap of a font dictionary. */
function toUnicodeOf(doc: PdfDocument, d: PdfDict): CMap | undefined {
  const s = doc.resolve(d.get("ToUnicode"));
  if (!(s instanceof PdfStream)) return undefined;
  try { return parseCMap(doc.bytes(s, 4 * 1024 * 1024)); } catch { return undefined; }
}

/** Substitute-glyph source: resolves a Unicode code point to an outline in em units and its advance in 1/1000. */
function substituteGlyph(fonts: FontDb, face: { family: string; bold: boolean; italic: boolean }, cp: number): { path: PdfPath | undefined; advance: number } | undefined {
  // Resolve the face for the family and style, then the glyph for the code point
  const resolved = fonts.resolve(face.family, face.bold, face.italic);
  if (!resolved) return undefined;
  let font = resolved.font;
  let gid = font.glyphId(cp);
  // A character the face lacks may exist in another pack face (symbols, math)
  if (gid === 0) {
    const fb = fonts.glyphFallback(cp, font, face.bold, face.italic);
    if (fb) { font = fb.font; gid = fb.glyph; }
  }
  if (gid === 0 && cp !== 0x20 && cp !== 0xa0) return undefined;
  // A face without an italic style is slanted by about 11 degrees (tan = 0.2)
  const shear = resolved.syntheticItalic ? 0.2 : 0;
  return { path: outlineToPath(font.outline(gid), font.unitsPerEm, shear), advance: (font.advance(gid) / font.unitsPerEm) * 1000 };
}

/** Simple fonts: Type 1, MMType1 and TrueType. */
function loadSimple(ctx: FontContext, d: PdfDict, baseName: string, isTrueType: boolean): PdfFont {
  const doc = ctx.doc;
  const descriptor = doc.dict(d.get("FontDescriptor"));
  const flags = doc.num(descriptor, "Flags") ?? 0;
  const symbolic = (flags & 4) !== 0 && (flags & 32) === 0;
  const program = loadProgram(ctx, descriptor);
  const widths = simpleWidths(doc, d, descriptor);
  const toUni = toUnicodeOf(doc, d);
  const face = substituteFace(baseName, flags, descriptor, doc);
  const isSymbolFont = /^symbol/i.test(baseName.replace(/[\s,_-]/g, ""));
  const isDingbats = /zapfdingbats|dingbats/i.test(baseName.replace(/[\s,_-]/g, ""));
  // The font's own encoding as a base when /Encoding does not give one
  let builtin: Encoding | undefined;
  if (program?.t1) builtin = program.t1.encoding;
  else if (program?.cff && !program.cff.isCid) {
    const cff = program.cff;
    builtin = Array.from({ length: 256 }, (_, c) => { const g = cff.encodingGid(c); return g > 0 ? cff.glyphName(g) : undefined; });
  }
  const { names, explicit } = buildEncoding(doc, d, builtin, (symbolic && isTrueType) || isSymbolFont || isDingbats);
  const embedded = program !== undefined;
  const cache = new Map<number, PdfPath | undefined>();
  const subCache = new Map<number, { path: PdfPath | undefined; advance: number } | undefined>();
  // The Unicode a code stands for: ToUnicode, then glyph name, then the symbol fonts' own tables
  const unicodeOf = (code: number): string => {
    // ToUnicode wins: it is the file's own statement of what each code means
    const t = toUni?.unicode(code);
    if (t !== undefined) return t;
    const n = names[code];
    if (n) { const u = glyphNameToUnicode(n); if (u !== undefined) return u; }
    // The standard Symbol and ZapfDingbats fonts have built-in encodings that glyph names cannot express
    if (isSymbolFont) { const u = symbolUnicode(code); if (u !== undefined) return String.fromCodePoint(u); }
    if (isDingbats) { const u = dingbatsUnicode(code); if (u !== undefined) return String.fromCodePoint(u); }
    // With no encoding information at all, printable ASCII codes stand for themselves
    return !explicit && code >= 32 && code < 127 ? String.fromCharCode(code) : "";
  };
  // Substitute glyph for a code of a font that is not embedded
  const substitute = (code: number): { path: PdfPath | undefined; advance: number } | undefined => {
    // Substitute glyphs are cached per code, misses included
    if (subCache.has(code)) return subCache.get(code);
    const u = unicodeOf(code);
    const cp = u.length > 0 ? u.codePointAt(0)! : undefined;
    const r = cp === undefined ? undefined : substituteGlyph(ctx.fonts, face, cp);
    subCache.set(code, r);
    return r;
  };
  // Glyph id in an embedded TrueType program, by the rules of ISO 32000-2 §9.6.5.4
  const ttGid = (tt: TrueTypeFont, code: number): number => {
    // Non-symbolic fonts (or ones with an explicit encoding) go through glyph names and the Unicode cmap first
    const nonSymbolicWithEncoding = !symbolic || explicit;
    let g = 0;
    if (nonSymbolicWithEncoding) {
      const n = names[code];
      const u = n ? glyphNameToUnicode(n) : undefined;
      // Unicode (3,1) by glyph name, then Mac Roman (1,0) by code, then the symbol (3,0) forms
      if (u !== undefined) g = tt.cmapLookup(3, 1, u.codePointAt(0)!) || tt.cmapLookup(0, 3, u.codePointAt(0)!) || tt.cmapLookup(3, 10, u.codePointAt(0)!);
      if (!g) g = tt.cmapLookup(1, 0, code);
    }
    if (!g) {
      // Symbolic: the (3,0) table with the usual private-use offsets, then (1,0)
      for (const off of [0, 0xf000, 0xf100, 0xf200]) { g = tt.cmapLookup(3, 0, code + off); if (g) break; }
      if (!g) g = tt.cmapLookup(1, 0, code);
      if (!g && !tt.hasCmap(3, 0) && !tt.hasCmap(1, 0) && !tt.hasCmap(3, 1) && code < tt.numGlyphs) g = code;
    }
    return g;
  };
  const embeddedPath = (code: number): PdfPath | undefined => {
    // The embedded program's kind decides how a code finds its outline
    if (program?.tt) return outlineToPath(program.tt.outline(ttGid(program.tt, code)), program.tt.unitsPerEm);
    if (program?.cff) {
      const cff = program.cff;
      const n = names[code];
      // By name through the charset; else the font's own encoding
      const gid = (n !== undefined ? cff.gidByName(n) : undefined) ?? (cff.isCid ? cff.gidByCid(code) : undefined) ?? cff.encodingGid(code);
      return matrixPath(cff.outline(gid ?? 0), cff.fontMatrix);
    }
    if (program?.t1) {
      const n = names[code] ?? program.t1.encoding[code];
      return n ? matrixPath(program.t1.outline(n), program.t1.fontMatrix) : undefined;
    }
    return undefined;
  };
  // Width of a code: /Widths, else the font program's own advance, else the substitute's
  const widthOf = (code: number): number => {
    // /Widths first; without them the width comes from the embedded program, else from the substitute face
    const w = widths.width(code);
    if (w !== undefined) return w;
    if (program?.tt) return (program.tt.advance(ttGid(program.tt, code)) / program.tt.unitsPerEm) * 1000;
    if (program?.cff) { const n = names[code]; const g = n !== undefined ? program.cff.gidByName(n) : program.cff.encodingGid(code); const cw = g !== undefined ? program.cff.width(g) : undefined; return cw !== undefined ? cw * (program.cff.fontMatrix[0] ?? 0.001) * 1000 : 0; }
    if (program?.t1) { const n = names[code] ?? program.t1.encoding[code]; const w1 = n ? program.t1.width(n) : undefined; return w1 !== undefined ? w1 * (program.t1.fontMatrix[0] ?? 0.001) * 1000 : 0; }
    return substitute(code)?.advance ?? 500;
  };
  const missing = embedded || STD14.test(baseName.replace(/[\s,_-]/g, "")) ? undefined : baseName || "unnamed";
  return {
    vertical: false, name: baseName, embedded, missing, ascent: doc.num(descriptor, "Ascent") ?? 800, descent: doc.num(descriptor, "Descent") ?? -200, type3: undefined,
    decode(bytes) {
      const out: PdfGlyph[] = [];
      // Each byte is one glyph; the width and Unicode are looked up per code
      for (let i = 0; i < bytes.length; i++) {
        const code = bytes[i]!;
        out.push({ code, key: code, width: widthOf(code), unicode: unicodeOf(code), isSpace: code === 32 });
      }
      return out;
    },
    outline(g) {
      // Outlines are cached per code (the path is in em units and reused at every size)
      if (cache.has(g.code)) return cache.get(g.code);
      let p: PdfPath | undefined;
      if (embedded) p = embeddedPath(g.code);
      else {
        // Substituted glyph: stretched horizontally so its advance matches the PDF's width (bounded: wild ratios mean a wrong font)
        const s = substitute(g.code);
        if (s?.path) {
          const k = s.advance > 0 && g.width > 0 ? Math.max(0.5, Math.min(2, g.width / s.advance)) : 1;
          p = k === 1 ? s.path : s.path.transform([k, 0, 0, 1, 0, 0]);
        }
      }
      cache.set(g.code, p);
      return p;
    },
  };
}

/** Type 3 fonts: glyphs are content streams. */
function loadType3(ctx: FontContext, d: PdfDict, baseName: string): PdfFont {
  const doc = ctx.doc;
  // Type 3 glyph space is defined by the font's own matrix (usually 0.001)
  const fm = doc.array(d, "FontMatrix")?.map((x) => numberOf(x) ?? 0);
  const matrix: Matrix = fm && fm.length === 6 ? [fm[0]!, fm[1]!, fm[2]!, fm[3]!, fm[4]!, fm[5]!] : [0.001, 0, 0, 0.001, 0, 0];
  // Type 3 glyphs are content streams under /CharProcs, named through the encoding's /Differences
  const procs = doc.dict(d.get("CharProcs"));
  const { names } = buildEncoding(doc, d, undefined, true);
  const widths = simpleWidths(doc, d, undefined);
  const toUni = toUnicodeOf(doc, d);
  // The interpreter runs the procedures itself, so the font only hands over the matrix, resources and streams
  const type3: Type3Info = {
    matrix, resources: doc.dict(d.get("Resources")),
    proc(code) {
      const n = names[code];
      const s = n !== undefined ? doc.resolve(procs?.get(n)) : undefined;
      return s instanceof PdfStream ? s : undefined;
    },
  };
  return {
    vertical: false, name: baseName, embedded: true, missing: undefined, ascent: 800, descent: -200, type3,
    decode(bytes) {
      const out: PdfGlyph[] = [];
      // Widths are in glyph space: the font matrix turns them into text space (then into 1/1000 for the interpreter)
      for (const code of bytes) {
        // Glyph-space width times the font matrix gives text-space width
        const w = (widths.width(code) ?? 0) * matrix[0] * 1000;
        const n = names[code];
        out.push({ code, key: code, width: w, unicode: toUni?.unicode(code) ?? (n ? glyphNameToUnicode(n) ?? "" : ""), isSpace: code === 32 });
      }
      return out;
    },
    outline: () => undefined,
  };
}

/** Type 0 composite fonts with one CID-keyed descendant. */
function loadType0(ctx: FontContext, d: PdfDict, baseName: string): PdfFont | undefined {
  const doc = ctx.doc;
  // A Type 0 font has exactly one descendant CID font that carries the descriptor and widths
  const desc = doc.dict(doc.array(d, "DescendantFonts")?.[0]);
  if (!desc) return undefined;
  const descriptor = doc.dict(desc.get("FontDescriptor"));
  const flags = doc.num(descriptor, "Flags") ?? 0;
  const program = loadProgram(ctx, descriptor);
  const toUni = toUnicodeOf(doc, d);
  // The encoding CMap: a name (Identity or an unsupported predefined one) or an embedded stream
  const enc = doc.resolve(d.get("Encoding"));
  let cmap: CMap | undefined;
  if (enc instanceof PdfName) {
    cmap = predefinedCMap(enc.name);
    if (!cmap) { doc.warn("feature-not-supported"); cmap = identityCMap(enc.name.endsWith("-V")); }
  } else if (enc instanceof PdfStream) {
    try { cmap = parseCMap(doc.bytes(enc, 8 * 1024 * 1024)); } catch { cmap = undefined; }
    const useV = doc.num(enc.dict, "WMode") === 1;
    if (cmap && useV && !cmap.vertical) cmap = { ...cmap, vertical: true };
  }
  cmap ??= identityCMap(false);
  const active = cmap;
  // Widths: /DW and the /W array (c [w…] and c1 c2 w forms)
  const dw = doc.num(desc, "DW") ?? 1000;
  const wmap = new Map<number, number>();
  const wArr = doc.array(desc, "W");
  if (wArr) {
    for (let i = 0; i < wArr.length && wmap.size < 200_000; ) {
      const c1 = numberOf(wArr[i]);
      const next = wArr[i + 1];
      if (c1 === undefined) { i++; continue; }
      if (isArray(next)) { next.forEach((w, k) => { const v = numberOf(doc.resolve(w)); if (v !== undefined) wmap.set(c1 + k, v); }); i += 2; }
      else {
        const c2 = numberOf(next), w = numberOf(wArr[i + 2]);
        if (c2 !== undefined && w !== undefined) for (let c = c1; c <= c2 && c - c1 < 70_000; c++) wmap.set(c, w);
        i += 3;
      }
    }
  }
  // Vertical metrics: /DW2 [vy w1] and /W2 (c [w1 vx vy …] and c1 c2 w1 vx vy)
  const dw2 = doc.array(desc, "DW2")?.map((x) => numberOf(x) ?? 0) ?? [880, -1000];
  const w2 = new Map<number, readonly [number, number, number]>();
  const w2Arr = doc.array(desc, "W2");
  if (w2Arr && active.vertical) {
    for (let i = 0; i < w2Arr.length && w2.size < 100_000; ) {
      const c1 = numberOf(w2Arr[i]);
      const next = w2Arr[i + 1];
      if (c1 === undefined) { i++; continue; }
      if (isArray(next)) { for (let k = 0; k + 2 < next.length; k += 3) w2.set(c1 + k / 3, [numberOf(next[k]) ?? 0, numberOf(next[k + 1]) ?? 0, numberOf(next[k + 2]) ?? 0]); i += 2; }
      else {
        const c2 = numberOf(next);
        if (c2 !== undefined) for (let c = c1; c <= c2 && c - c1 < 70_000; c++) w2.set(c, [numberOf(w2Arr[i + 2]) ?? 0, numberOf(w2Arr[i + 3]) ?? 0, numberOf(w2Arr[i + 4]) ?? 0]);
        i += 5;
      }
    }
  }
  // CIDToGIDMap for CIDFontType2: Identity or a stream of 16-bit glyph ids
  const c2g = doc.resolve(desc.get("CIDToGIDMap"));
  const c2gBytes = c2g instanceof PdfStream ? doc.bytes(c2g, 4 * 1024 * 1024) : undefined;
  const face = substituteFace(baseName, flags, descriptor, doc);
  const cache = new Map<number, PdfPath | undefined>();
  const embedded = program !== undefined;
  // Without ToUnicode, a TrueType program's own Unicode cmap is read backwards (glyph → character) on first need
  let reverse: Map<number, number> | undefined;
  // Without ToUnicode, glyph ids map back to characters through the program's own Unicode cmap (built once, on first need)
  const reverseUnicode = (gid: number): string => {
    const tt = program?.tt;
    if (!tt) return "";
    if (!reverse) {
      reverse = new Map();
      // Walk the Basic Multilingual Plane once, keeping the first character that maps to each glyph
      for (let cp = 0x20; cp < 0xfffe && reverse.size < tt.numGlyphs; cp++) { const g = tt.glyphId(cp) || tt.cmapLookup(3, 1, cp); if (g && !reverse.has(g)) reverse.set(g, cp); }
    }
    // A glyph the cmap does not reach has no known character
    const cp = reverse.get(gid);
    return cp === undefined ? "" : String.fromCodePoint(cp);
  };
  // CIDs reach glyphs differently per program kind
  const gidOfCid = (cid: number): number => {
    // CIDToGIDMap applies to TrueType; CFF programs map CIDs through their charset
    if (program?.cff) return program.cff.gidByCid(cid) ?? 0;
    if (c2gBytes) return cid * 2 + 1 < c2gBytes.length ? (c2gBytes[cid * 2]! << 8) | c2gBytes[cid * 2 + 1]! : 0;
    return cid;
  };
  const missing = embedded ? undefined : baseName || "unnamed";
  return {
    vertical: active.vertical, name: baseName, embedded, missing, ascent: doc.num(descriptor, "Ascent") ?? 880, descent: doc.num(descriptor, "Descent") ?? -120, type3: undefined,
    decode(bytes) {
      const out: PdfGlyph[] = [];
      // The CMap splits the string into codes and maps each to a CID; widths come from /W by CID
      for (let i = 0; i < bytes.length; ) {
        // The CMap's codespace ranges split the string; each code maps to a CID, which keys widths and glyphs
        const { code, length } = active.next(bytes, i);
        i += Math.max(1, length);
        const cid = active.cid(code, length);
        const width = wmap.get(cid) ?? dw;
        const uni = toUni?.unicode(code) ?? (embedded ? reverseUnicode(gidOfCid(cid)) : "");
        const m = w2.get(cid);
        out.push({
          code, key: cid, width, unicode: uni, isSpace: length === 1 && code === 32,
          ...(active.vertical ? { vx: m ? m[2] : width / 2, vy: m ? m[1] : (dw2[0] ?? 880), w1: m ? m[0] : (dw2[1] ?? -1000) } : {}),
        });
      }
      return out;
    },
    outline(g) {
      if (cache.has(g.key)) return cache.get(g.key);
      let p: PdfPath | undefined;
      // Embedded programs draw by CID through their glyph ids
      if (program?.tt) p = outlineToPath(program.tt.outline(gidOfCid(g.key)), program.tt.unitsPerEm);
      else if (program?.cff) p = matrixPath(program.cff.outline(gidOfCid(g.key)), program.cff.fontMatrix);
      else if (g.unicode.length > 0) {
        // Not embedded: draw the Unicode text from the substitute faces (CJK has no bundled face and stays blank)
        const s = substituteGlyph(ctx.fonts, face, g.unicode.codePointAt(0)!);
        if (s?.path) { const k = s.advance > 0 && g.width > 0 ? Math.max(0.5, Math.min(2, g.width / s.advance)) : 1; p = k === 1 ? s.path : s.path.transform([k, 0, 0, 1, 0, 0]); }
      }
      cache.set(g.key, p);
      return p;
    },
  };
}
