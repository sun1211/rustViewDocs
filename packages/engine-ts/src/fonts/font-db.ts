// Font registry, Office-font substitution and text measurement. One instance per engine (no module state).
// Engine: $DECKCRAFT fonts::substitutes (Calibri→Carlito …), $WORDCRAFT fonts substitution; mirrored in
// @viewdocs/fonts/manifest.json (`substitutes`).

import type { FontFile, FontSpec } from "../scene/scene.js";
import { parseTrueType, type TrueTypeFont } from "./truetype.js";

/** Office family → open metric-compatible family (lower-case keys). */
export const SUBSTITUTES: Readonly<Record<string, string>> = {
  calibri: "Carlito", "calibri light": "Carlito", aptos: "Carlito", "segoe ui": "Carlito", tahoma: "Carlito", verdana: "Carlito", candara: "Carlito", corbel: "Carlito",
  cambria: "Caladea", georgia: "Caladea", garamond: "Caladea", palatino: "Caladea", "palatino linotype": "Caladea", constantia: "Caladea", "book antiqua": "Caladea",
  arial: "Liberation Sans", helvetica: "Liberation Sans", "arial narrow": "Liberation Sans", "century gothic": "Liberation Sans", "franklin gothic": "Liberation Sans", "trebuchet ms": "Liberation Sans", "gill sans mt": "Liberation Sans",
  "times new roman": "Liberation Serif", times: "Liberation Serif",
  "courier new": "Liberation Mono", courier: "Liberation Mono", consolas: "Liberation Mono", "lucida console": "Liberation Mono",
};

/** A resolved face plus the synthetic styles needed when the family lacks bold/italic. */
export interface ResolvedFace { readonly font: TrueTypeFont; readonly syntheticBold: boolean; readonly syntheticItalic: boolean }

/** Style key of a face. */
const styleKey = (bold: boolean, italic: boolean): string => (bold ? "b" : "") + (italic ? "i" : "");

/** Registered fonts by family and style. A child database (document-embedded fonts) falls back to its parent. */
export class FontDb {
  private readonly families = new Map<string, Map<string, TrueTypeFont>>();
  private readonly ids = new Set<string>();
  private readonly resolved = new Map<string, ResolvedFace | undefined>();
  /** Faces by the family exactly as the caller wrote it, then by style slot (bold = 1, italic = 2): no lower-casing or key building on a hit. */
  private readonly byCaller = new Map<string, ({ readonly face: ResolvedFace | undefined } | undefined)[]>();

  constructor(private readonly parent?: FontDb) {}

  /**
   * A database for one document: its embedded fonts first, then everything registered here. Embedded fonts never
   * leak into other documents. Engine: $WORDCRAFT docx::fonts::embedded_fonts, $DECKCRAFT engine::fonts::install_embedded_fonts.
   */
  withDocumentFonts(fonts: readonly FontFile[]): FontDb {
    // Nothing embedded (or nothing parseable): the shared database itself
    const child = new FontDb(this);
    return child.add(fonts) > 0 ? child : this;
  }

  /** Adds fonts; unparseable fonts are skipped (returns how many were added). */
  add(fonts: readonly FontFile[]): number {
    let n = 0;
    for (const f of fonts) {
      // Idempotent per id
      if (this.ids.has(f.id)) continue;
      try {
        const tt = parseTrueType(f.bytes);
        const fam = f.family.toLowerCase();
        let styles = this.families.get(fam);
        if (!styles) { styles = new Map(); this.families.set(fam, styles); }
        const bold = f.style === "bold" || f.style === "bold-italic", italic = f.style === "italic" || f.style === "bold-italic";
        styles.set(styleKey(bold, italic), tt);
        this.ids.add(f.id);
        n++;
      } catch {
        // CFF-only or damaged fonts are ignored: text falls back to another family
      }
    }
    // New fonts can change earlier resolutions
    this.resolved.clear();
    this.byCaller.clear();
    return n;
  }

  /** True when the family itself (not a substitute) is registered here or in the parent. */
  has(family: string): boolean { return this.families.has(family.toLowerCase()) || (this.parent?.has(family) ?? false); }

  /** Resolves a requested face: exact family → substitute → generic class → any font. */
  resolve(family: string, bold: boolean, italic: boolean): ResolvedFace | undefined {
    // Layout asks for the same few (family, style) pairs millions of times: answer from a table keyed by the caller's string
    const slot = (bold ? 1 : 0) | (italic ? 2 : 0);
    let row = this.byCaller.get(family);
    if (row === undefined) { row = [undefined, undefined, undefined, undefined]; this.byCaller.set(family, row); }
    const hit = row[slot];
    if (hit !== undefined) return hit.face;
    // First sight of this pair: the full lookup (itself memoised), then remember it, misses included
    const face = this.resolveFull(family, bold, italic);
    row[slot] = { face };
    return face;
  }

  /** The lookup behind `resolve`; memoised per lower-cased family and style. */
  private resolveFull(family: string, bold: boolean, italic: boolean): ResolvedFace | undefined {
    // Memoised per family and style; candidates: the family, its metric substitute, a generic, then anything
    const key = `${family.toLowerCase()}|${styleKey(bold, italic)}`;
    if (this.resolved.has(key)) return this.resolved.get(key);
    const fam = family.toLowerCase();
    // A document database answers only for its own families; everything else is the parent's resolution
    if (this.parent) {
      const own = this.families.get(fam);
      const exact = own?.get(styleKey(bold, italic));
      const base = own ? exact ?? own.get(styleKey(false, italic)) ?? own.get(styleKey(bold, false)) ?? own.get("") ?? [...own.values()][0] : undefined;
      const out = base ? { font: base, syntheticBold: !exact && bold && !base.bold, syntheticItalic: !exact && italic && !base.italic } : this.parent.resolve(family, bold, italic);
      this.resolved.set(key, out);
      return out;
    }
    const generic = /mono|courier|consol/i.test(fam) ? "liberation mono" : /serif|times|roman|georgia|garamond|cambria|book/i.test(fam) && !/sans/i.test(fam) ? "liberation serif" : "carlito";
    const candidates = [fam, (SUBSTITUTES[fam] ?? "").toLowerCase(), generic, "liberation sans", ...this.families.keys()];
    let out: ResolvedFace | undefined;
    for (const c of candidates) {
      const styles = c ? this.families.get(c) : undefined;
      if (!styles) continue;
      // Prefer the exact style, then synthesise bold/italic from the closest available face
      const exact = styles.get(styleKey(bold, italic));
      if (exact) { out = { font: exact, syntheticBold: false, syntheticItalic: false }; break; }
      const base = styles.get(styleKey(false, italic)) ?? styles.get(styleKey(bold, false)) ?? styles.get("") ?? [...styles.values()][0];
      if (base) { out = { font: base, syntheticBold: bold && !base.bold, syntheticItalic: italic && !base.italic }; break; }
    }
    // Cache misses too, so an unknown family is resolved once
    this.resolved.set(key, out);
    return out;
  }

  /** Families from `requested` that are not registered themselves (they were substituted). */
  missing(requested: Iterable<string>): readonly string[] {
    const out = new Set<string>();
    for (const f of requested) if (f && !this.has(f) && !f.startsWith("+")) out.add(f);
    return [...out].sort();
  }

  /** Advance width of `text` in points; heuristic metrics when no font is registered at all. */
  measure(text: string, font: FontSpec): number {
    const face = this.resolve(font.family, font.bold, font.italic);
    if (!face) return heuristicWidth(text, font);
    const tt = face.font, kerned = tt.hasKerning, n = text.length;
    // Walk the code points by index (no iterator objects); a lone surrogate is its own code point, as in `for...of`
    let w = 0, prev = -1, count = 0;
    for (let i = 0; i < n; i++) {
      let cp = text.charCodeAt(i);
      if (cp >= 0xd800 && cp <= 0xdbff && i + 1 < n) {
        const lo = text.charCodeAt(i + 1);
        if (lo >= 0xdc00 && lo <= 0xdfff) { cp = 0x10000 + ((cp - 0xd800) << 10) + (lo - 0xdc00); i++; }
      }
      const g = tt.glyphId(cp);
      // Kerning between neighbouring glyphs, then the glyph advance (font units are integers, so the sum is exact)
      if (kerned && prev >= 0) w += tt.kerning(prev, g);
      w += tt.advance(g);
      prev = g;
      count++;
    }
    // Synthetic bold widens strokes by ~2 % of the size per glyph
    return w * (font.size / tt.unitsPerEm) + (face.syntheticBold ? count * font.size * 0.02 : 0);
  }

  /** Character boundaries of `text` starting at x = 0 (length = characters + 1). */
  edges(text: string, font: FontSpec): number[] {
    const face = this.resolve(font.family, font.bold, font.italic);
    const n = text.length;
    // One pass: the boundary after each code point is the running width of everything before it (the same sums, in the
    // same order, that `measure` of each prefix would compute), so kerning stays consistent with `measure`
    const res: number[] = [0];
    let w = 0, prev = -1, count = 0;
    const tt = face?.font, kerned = tt?.hasKerning === true;
    const k = tt ? font.size / tt.unitsPerEm : 0;
    for (let i = 0; i < n; i++) {
      let cp = text.charCodeAt(i), pair = false;
      if (cp >= 0xd800 && cp <= 0xdbff && i + 1 < n) {
        const lo = text.charCodeAt(i + 1);
        if (lo >= 0xdc00 && lo <= 0xdfff) { cp = 0x10000 + ((cp - 0xd800) << 10) + (lo - 0xdc00); i++; pair = true; }
      }
      count++;
      let edge: number;
      if (face && tt) {
        const g = tt.glyphId(cp);
        if (kerned && prev >= 0) w += tt.kerning(prev, g);
        w += tt.advance(g);
        prev = g;
        edge = w * k + (face.syntheticBold ? count * font.size * 0.02 : 0);
      } else {
        // No font registered: the heuristic widths, accumulated the same way as `heuristicWidth`
        w += heuristicAdvance(cp);
        edge = w * font.size;
      }
      // UTF-16 offsets: surrogate pairs get the same boundary twice so indexes line up with string offsets
      res.push(edge);
      if (pair) res.push(edge);
    }
    return res;
  }

  /** Ascent, descent and line gap in points for a font size (from the resolved face, or typical proportions). */
  vertical(font: FontSpec): { readonly ascent: number; readonly descent: number; readonly lineGap: number } {
    const face = this.resolve(font.family, font.bold, font.italic);
    // Without fonts: typical proportions of an Office sans font
    if (!face) return { ascent: font.size * 0.9, descent: font.size * 0.25, lineGap: font.size * 0.07 };
    const k = font.size / face.font.unitsPerEm;
    return { ascent: face.font.ascender * k, descent: -face.font.descender * k, lineGap: Math.max(0, face.font.lineGap) * k };
  }
}

/** Advance of one code point in em for a generic proportional font (CJK full width, narrow punctuation, wide capitals). */
export function heuristicAdvance(c: number): number {
  // Rough per-class advances in em
  if (c >= 0x2e80) return 1;
  if (c === 0x20) return 0.28;
  const ch = String.fromCodePoint(c);
  return "il.,;:'|!".includes(ch) ? 0.25 : "fjtrI()[]-".includes(ch) ? 0.33 : "mwMW@%".includes(ch) ? 0.82 : c >= 0x41 && c <= 0x5a ? 0.62 : 0.5;
}

/** Width estimate for a generic proportional font, used only when no font is registered at all. */
export function heuristicWidth(text: string, font: FontSpec): number {
  let w = 0;
  for (const ch of text) w += heuristicAdvance(ch.codePointAt(0) ?? 32);
  return w * font.size;
}
