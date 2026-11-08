// TrueType (glyf) font reader: metrics, character map and glyph outlines. Fonts come from the OFL pack or the
// system (never from the network). Every offset is bounds-checked: font files are untrusted input too.
// Engine: $WORDCRAFT fonts (skrifa) / $DECKCRAFT fonts — a minimal TypeScript port (ADR 0018).

/** One contour point in font units; `on` = on-curve. */
export interface GlyphPoint { readonly x: number; readonly y: number; readonly on: boolean }
/** A glyph outline as closed contours. */
export interface GlyphOutline { readonly contours: readonly (readonly GlyphPoint[])[] }

/** Parsed font with lazy glyph decoding. */
export interface TrueTypeFont {
  readonly family: string;
  readonly bold: boolean;
  readonly italic: boolean;
  readonly unitsPerEm: number;
  readonly ascender: number;
  readonly descender: number;
  readonly lineGap: number;
  /** Glyph id for a code point (0 = .notdef). */
  glyphId(cp: number): number;
  /** Advance width in font units. */
  advance(gid: number): number;
  /** Pair kerning in font units (0 when none). */
  kerning(left: number, right: number): number;
  /** False when the font has no classic kerning pairs, so callers can skip the lookup. */
  readonly hasKerning: boolean;
  outline(gid: number): GlyphOutline | undefined;
  /** Number of glyphs in the font (from `maxp`). */
  readonly numGlyphs: number;
  /** True when the font has a cmap subtable for this platform and encoding. */
  hasCmap(platformId: number, encodingId: number): boolean;
  /** Glyph id for a character code in the given cmap subtable (formats 0, 4, 6 and 12); 0 when absent or unmapped. PDF simple fonts need this. */
  cmapLookup(platformId: number, encodingId: number, code: number): number;
}

/** Options for `parseTrueType`. */
export interface ParseOptions {
  /** Accept fonts without a usable Unicode cmap (PDF subset fonts): `glyphId` then returns 0 for everything. */
  readonly lenient?: boolean;
}

/** Thrown for structurally invalid fonts (callers skip the font). */
export class FontFormatError extends Error {}

/** Big-endian reader with bounds checks. */
class Reader {
  constructor(readonly b: Uint8Array) {}
  u8(o: number): number { if (o < 0 || o >= this.b.length) throw new FontFormatError("offset"); return this.b[o]!; }
  u16(o: number): number { return (this.u8(o) << 8) | this.u8(o + 1); }
  i16(o: number): number { const v = this.u16(o); return v & 0x8000 ? v - 0x10000 : v; }
  u32(o: number): number { return ((this.u16(o) << 16) | this.u16(o + 2)) >>> 0; }
}

/** Parses a TrueType/OpenType font with `glyf` outlines (CFF-only fonts are rejected). */
export function parseTrueType(bytes: Uint8Array, opts: ParseOptions = {}): TrueTypeFont {
  const r = new Reader(bytes);
  // 1. Table directory: tag → offset/length
  const numTables = r.u16(4);
  if (numTables > 200) throw new FontFormatError("tables");
  const tables = new Map<string, { off: number; len: number }>();
  for (let i = 0; i < numTables; i++) {
    const p = 12 + i * 16;
    const tag = String.fromCharCode(r.u8(p), r.u8(p + 1), r.u8(p + 2), r.u8(p + 3));
    const off = r.u32(p + 8), len = r.u32(p + 12);
    // A table must lie inside the file
    if (off + len > bytes.length) throw new FontFormatError(`table ${tag}`);
    tables.set(tag, { off, len });
  }
  const t = (tag: string): { off: number; len: number } => {
    const x = tables.get(tag);
    if (!x) throw new FontFormatError(`missing ${tag}`);
    return x;
  };
  // 2. Global metrics
  const head = t("head").off, hhea = t("hhea").off, maxp = t("maxp").off;
  const unitsPerEm = r.u16(head + 18) || 1000;
  const indexToLoc = r.i16(head + 50);
  const macStyle = r.u16(head + 44);
  const numGlyphs = r.u16(maxp + 4);
  const ascender = r.i16(hhea + 4), descender = r.i16(hhea + 6), lineGap = r.i16(hhea + 8);
  const numHMetrics = r.u16(hhea + 34);
  const hmtx = t("hmtx").off;
  // OS/2 weight and fsSelection describe bold/italic better than macStyle when present
  let bold = (macStyle & 1) !== 0, italic = (macStyle & 2) !== 0;
  const os2 = tables.get("OS/2");
  if (os2) { bold = r.u16(os2.off + 4) >= 600; italic = (r.u16(os2.off + 62) & 1) !== 0; }

  // 3. Character map: prefer Unicode full (format 12), else BMP (format 4)
  // A lenient parse (PDF subset fonts) tolerates a missing cmap table
  const cmapTable = opts.lenient ? tables.get("cmap") : t("cmap");
  const cmap = cmapTable ? cmapTable.off : -1;
  let cmap4 = -1, cmap12 = -1;
  const subtables: { pid: number; eid: number; sub: number; fmt: number }[] = [];
  for (let i = 0; i < (cmap >= 0 ? r.u16(cmap + 2) : 0) && i < 64; i++) {
    const p = cmap + 4 + i * 8;
    const pid = r.u16(p), eid = r.u16(p + 2), sub = cmap + r.u32(p + 4);
    const fmt = r.u16(sub);
    // Every subtable is remembered with its platform and encoding for raw lookups by PDF simple fonts
    subtables.push({ pid, eid, sub, fmt });
    if (fmt === 12 && (pid === 3 && eid === 10 || pid === 0)) cmap12 = sub;
    if (fmt === 4 && (pid === 3 && (eid === 1 || eid === 0) || pid === 0)) cmap4 = sub;
  }
  if (cmap4 < 0 && cmap12 < 0 && !opts.lenient) throw new FontFormatError("cmap");
  const cache = new Map<number, number>();
  // Latin-1 (the code points nearly all text uses) in a flat table: -1 = not looked up yet
  const latin = new Int32Array(256).fill(-1);
  const lookupGlyph = (cp: number): number => {
    let g = 0;
    // A lenient parse of a font with no Unicode cmap (PDF subsets) maps nothing through Unicode
    if (cmap12 < 0 && cmap4 < 0) return 0;
    if (cmap12 >= 0) {
      // Format 12: sequential groups (start, end, startGlyph), binary search
      const n = r.u32(cmap12 + 12);
      let lo = 0, hi = Math.min(n, 100_000) - 1;
      while (lo <= hi) {
        const mid = (lo + hi) >> 1, p = cmap12 + 16 + mid * 12;
        const s = r.u32(p), e = r.u32(p + 4);
        if (cp < s) hi = mid - 1; else if (cp > e) lo = mid + 1; else { g = r.u32(p + 8) + (cp - s); break; }
      }
    } else if (cp <= 0xffff) {
      // Format 4: segments with deltas or a glyph-index array
      const segX2 = r.u16(cmap4 + 6);
      const ends = cmap4 + 14, starts = ends + segX2 + 2, deltas = starts + segX2, ranges = deltas + segX2;
      for (let s = 0; s < segX2; s += 2) {
        if (cp > r.u16(ends + s)) continue;
        const start = r.u16(starts + s);
        if (cp < start) break;
        const delta = r.i16(deltas + s), ro = r.u16(ranges + s);
        if (ro === 0) g = (cp + delta) & 0xffff;
        else { const gi = r.u16(ranges + s + ro + (cp - start) * 2); g = gi === 0 ? 0 : (gi + delta) & 0xffff; }
        break;
      }
    }
    // Glyph ids beyond the glyph count are treated as missing
    if (g >= numGlyphs) g = 0;
    return g;
  };
  const glyphId = (cp: number): number => {
    // Memoised per code point: a table for Latin-1, a map for the rest
    if (cp < 256 && cp >= 0) {
      const hit = latin[cp]!;
      if (hit >= 0) return hit;
      // First sight of this Latin-1 character: read the cmap once and keep the answer
      const g = lookupGlyph(cp);
      latin[cp] = g;
      return g;
    }
    const hit = cache.get(cp);
    if (hit !== undefined) return hit;
    // Anything else goes through the map, filled the same way
    const g = lookupGlyph(cp);
    cache.set(cp, g);
    return g;
  };

  // 4. Horizontal advances: the last metric repeats for the remaining glyphs (memoised per glyph, -1 = not read yet)
  let advances: Int32Array | undefined;
  const advance = (gid: number): number => {
    // Glyph ids outside the font are read directly (and bounds-checked) like before
    if (gid < 0 || gid >= numGlyphs) return r.u16(hmtx + Math.min(gid, numHMetrics - 1) * 4);
    advances ??= new Int32Array(numGlyphs).fill(-1);
    const hit = advances[gid]!;
    if (hit >= 0) return hit;
    // First request for this glyph: read its metric from hmtx and remember it
    const v = r.u16(hmtx + Math.min(gid, numHMetrics - 1) * 4);
    advances[gid] = v;
    return v;
  };

  // 5. Kerning (classic `kern` format 0 only; GPOS kerning is not applied)
  const kernPairs = new Map<number, number>();
  const kern = tables.get("kern");
  if (kern && r.u16(kern.off) === 0) {
    let p = kern.off + 4;
    for (let i = 0; i < r.u16(kern.off + 2) && i < 16; i++) {
      const len = r.u16(p + 2), cov = r.u16(p + 4);
      if ((cov >> 8) === 0) {
        const n = Math.min(r.u16(p + 6), 50_000);
        for (let k = 0; k < n; k++) { const q = p + 14 + k * 6; kernPairs.set(r.u32(q), r.i16(q + 4)); }
      }
      p += len;
    }
  }

  // 6. Glyph outlines from loca/glyf (decoded on demand, composites resolved with a depth limit)
  const loca = t("loca").off, glyf = t("glyf").off, glyfLen = t("glyf").len;
  const glyphRange = (gid: number): [number, number] | undefined => {
    if (gid < 0 || gid >= numGlyphs) return undefined;
    const a = indexToLoc === 0 ? r.u16(loca + gid * 2) * 2 : r.u32(loca + gid * 4);
    const b = indexToLoc === 0 ? r.u16(loca + gid * 2 + 2) * 2 : r.u32(loca + gid * 4 + 4);
    // Empty glyphs (space) have equal offsets
    if (b <= a || b > glyfLen) return undefined;
    return [glyf + a, glyf + b];
  };
  const outlines = new Map<number, GlyphOutline | undefined>();
  const decode = (gid: number, depth: number): GlyphOutline | undefined => {
    // Glyph byte range from loca; recursion is depth-limited for hostile composites
    const rng = glyphRange(gid);
    if (!rng || depth > 6) return undefined;
    const p = rng[0];
    const nc = r.i16(p);
    if (nc >= 0) return decodeSimple(r, p, nc);
    // Composite: components with offsets and optional scale
    const contours: GlyphPoint[][] = [];
    let q = p + 10;
    for (let guard = 0; guard < 64; guard++) {
      const flags = r.u16(q), comp = r.u16(q + 2);
      q += 4;
      let dx = 0, dy = 0;
      if (flags & 1) { dx = r.i16(q); dy = r.i16(q + 2); q += 4; } else { dx = (r.u8(q) << 24) >> 24; dy = (r.u8(q + 1) << 24) >> 24; q += 2; }
      let a = 1, b = 0, c = 0, d = 1;
      const f2 = (o: number): number => r.i16(o) / 16384;
      if (flags & 8) { a = d = f2(q); q += 2; } else if (flags & 0x40) { a = f2(q); d = f2(q + 2); q += 4; } else if (flags & 0x80) { a = f2(q); b = f2(q + 2); c = f2(q + 4); d = f2(q + 6); q += 8; }
      const sub = decode(comp, depth + 1);
      // Only offset-style components (ARGS_ARE_XY_VALUES) are positioned; point matching is rare and skipped
      if (sub && flags & 2) for (const ct of sub.contours) contours.push(ct.map((pt) => ({ x: pt.x * a + pt.y * c + dx, y: pt.x * b + pt.y * d + dy, on: pt.on })));
      if (!(flags & 0x20)) break;
    }
    return { contours };
  };
  const outline = (gid: number): GlyphOutline | undefined => {
    // A glyph that fails to decode is cached as missing so it is not retried
    if (!outlines.has(gid)) {
      try { outlines.set(gid, decode(gid, 0)); } catch { outlines.set(gid, undefined); }
    }
    return outlines.get(gid);
  };

  // Raw subtable lookup by platform/encoding (PDF §9.6.5.4 picks subtables itself): formats 0, 4, 6 and 12
  // Raw subtable lookup by format; PDF picks subtables itself (ISO 32000-2 §9.6.5.4)
  const rawLookup = (sub: number, fmt: number, code: number): number => {
    let g = 0;
    // Format 0 is a flat table of 256 glyph ids
    if (fmt === 0) g = code >= 0 && code < 256 ? r.u8(sub + 6 + code) : 0;
    else if (fmt === 6) {
      // Trimmed table: first code, count, then glyph ids
      const first = r.u16(sub + 6), count = r.u16(sub + 8);
      g = code >= first && code < first + count ? r.u16(sub + 10 + (code - first) * 2) : 0;
    } else if (fmt === 4 && code >= 0 && code <= 0xffff) {
      const segX2 = r.u16(sub + 6);
      const ends = sub + 14, starts = ends + segX2 + 2, deltas = starts + segX2, ranges = deltas + segX2;
      // Segments are sorted by end code: the first one whose end is at or after the code is the candidate
      for (let s = 0; s < segX2 && s < 2 * 65535; s += 2) {
        if (code > r.u16(ends + s)) continue;
        const start = r.u16(starts + s);
        if (code < start) break;
        const delta = r.i16(deltas + s), ro = r.u16(ranges + s);
        if (ro === 0) g = (code + delta) & 0xffff;
        else { const gi = r.u16(ranges + s + ro + (code - start) * 2); g = gi === 0 ? 0 : (gi + delta) & 0xffff; }
        break;
      }
    } else if (fmt === 12) {
      const n = Math.min(r.u32(sub + 12), 100_000);
      let lo = 0, hi = n - 1;
      // Binary search over (start, end, startGlyph) groups
      while (lo <= hi) {
        const mid = (lo + hi) >> 1, q = sub + 16 + mid * 12;
        const s = r.u32(q), e = r.u32(q + 4);
        if (code < s) hi = mid - 1; else if (code > e) lo = mid + 1; else { g = r.u32(q + 8) + (code - s); break; }
      }
    }
    return g >= numGlyphs ? 0 : g;
  };
  return {
    numGlyphs,
    hasCmap: (pid, eid) => subtables.some((s) => s.pid === pid && s.eid === eid),
    cmapLookup: (pid, eid, code) => {
      // A damaged subtable only loses its lookups
      const s = subtables.find((x) => x.pid === pid && x.eid === eid);
      if (!s) return 0;
      try { return rawLookup(s.sub, s.fmt, code); } catch { return 0; }
    },
    family: readFamily(r, tables.get("name")) ?? "Unknown", bold, italic, unitsPerEm, ascender, descender, lineGap,
    glyphId, advance, outline, kerning: (a, b) => kernPairs.get((a << 16) | b) ?? 0, hasKerning: kernPairs.size > 0,
  };
}

/** Decodes a simple glyph: end points, flags with repeats, then delta-encoded x and y coordinates. */
function decodeSimple(r: Reader, p: number, nc: number): GlyphOutline {
  const ends: number[] = [];
  for (let i = 0; i < nc; i++) ends.push(r.u16(p + 10 + i * 2));
  const n = nc ? (ends[nc - 1] ?? -1) + 1 : 0;
  if (n > 20_000) throw new FontFormatError("points");
  let q = p + 10 + nc * 2;
  // Skip hinting instructions
  q += 2 + r.u16(q);
  const flags: number[] = [];
  while (flags.length < n) {
    const f = r.u8(q++);
    flags.push(f);
    // Bit 3: repeat this flag the next byte's count times
    if (f & 8) { let rep = r.u8(q++); while (rep-- > 0 && flags.length < n) flags.push(f); }
  }
  const coord = (shortBit: number, sameBit: number): number[] => {
    // Delta-encoded coordinates: short (u8 with sign bit), repeat-previous, or i16
    const out: number[] = [];
    let v = 0;
    for (const f of flags) {
      // Short vector: one byte with the sign in `sameBit`; otherwise either "same as previous" or a 16-bit delta
      if (f & shortBit) { const d = r.u8(q++); v += f & sameBit ? d : -d; }
      else if (!(f & sameBit)) { v += r.i16(q); q += 2; }
      out.push(v);
    }
    return out;
  };
  const xs = coord(2, 16), ys = coord(4, 32);
  // Split the points into contours by the end-point indices
  const contours: GlyphPoint[][] = [];
  let s = 0;
  for (const e of ends) {
    const c: GlyphPoint[] = [];
    for (let i = s; i <= e && i < n; i++) c.push({ x: xs[i] ?? 0, y: ys[i] ?? 0, on: ((flags[i] ?? 0) & 1) === 1 });
    contours.push(c);
    s = e + 1;
  }
  return { contours };
}

/** Family name from the `name` table (typographic family 16, else family 1), UTF-16BE or Mac Roman. */
function readFamily(r: Reader, name: { off: number; len: number } | undefined): string | undefined {
  // No name table: the caller falls back to "Unknown"
  if (!name) return undefined;
  try {
    const count = r.u16(name.off + 2), strings = name.off + r.u16(name.off + 4);
    let best: string | undefined, bestRank = 99;
    for (let i = 0; i < count && i < 500; i++) {
      const p = name.off + 6 + i * 12;
      const pid = r.u16(p), nameId = r.u16(p + 6), len = r.u16(p + 8), off = r.u16(p + 10);
      if (nameId !== 1 && nameId !== 16) continue;
      // Rank: typographic family before legacy family; Windows Unicode before Mac
      const rank = (nameId === 16 ? 0 : 2) + (pid === 3 ? 0 : 1);
      if (rank >= bestRank) continue;
      let s = "";
      if (pid === 3 || pid === 0) for (let k = 0; k + 1 < len; k += 2) s += String.fromCharCode(r.u16(strings + off + k));
      else for (let k = 0; k < len; k++) s += String.fromCharCode(r.u8(strings + off + k));
      best = s; bestRank = rank;
    }
    return best;
  } catch {
    // A broken name table only loses the name, not the font
    return undefined;
  }
}
