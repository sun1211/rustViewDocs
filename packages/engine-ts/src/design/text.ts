// Text nodes: one style per node, laid out inside the node's stored box (wrapping at spaces, alignment, line height, letter spacing, case), drawn as glyph
// outlines from the engine's font pack, plus the lines as text runs for search and copy.
// Engine: $FIGCRAFT text::layout (line box: baseline = top + (line height − (ascent + descent)) / 2 + ascent; "whole_px" line heights), render::draw_content.

import type { TextRun } from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import { PdfPath, type Matrix } from "../pdf/geometry.js";
import { outlineToPath } from "../pdf/font/font.js";
import { appendPath, glyphFor } from "../vector/text.js";
import type { DText } from "./model.js";

/** Most characters laid out in one node. */
const MAX_CHARS = 20_000;

/** A laid-out character: code point, x from the line's left edge, advance. */
interface Placed { readonly cp: number; readonly x: number; readonly adv: number }
/** A laid-out line: characters, width, baseline and line box top (node space). */
export interface Line { readonly chars: readonly Placed[]; readonly width: number; readonly baseline: number; readonly top: number; readonly height: number }

/** The text with the case transform applied. */
function cased(s: string, mode: string): string {
  if (mode === "upper") return s.toUpperCase();
  // Return early for the degenerate or already-answered case
  if (mode === "lower") return s.toLowerCase();
  if (mode === "title") return s.replace(/\b\p{L}/gu, (c) => c.toUpperCase());
  return s;
}

/** Lays out a text node's characters in a box `w` wide and `h` tall; the line boxes follow the style's line height. */
export function layoutText(fonts: FontDb, t: DText, w: number, h: number): readonly Line[] {
  const bold = /semibold|bold|black|heavy/i.test(t.weightName), italic = /italic|oblique/i.test(t.weightName);
  // 1. Metrics of the face: ascent, descent and the natural line height, scaled to the size
  const face = fonts.resolve(t.family, bold, italic);
  const upem = face?.font.unitsPerEm ?? 1000;
  const asc = face ? (face.font.ascender / upem) * t.size : t.size * 0.8, desc = face ? (Math.abs(face.font.descender) / upem) * t.size : t.size * 0.2;
  const natural = face ? ((face.font.ascender + Math.abs(face.font.descender) + Math.max(0, face.font.lineGap)) / upem) * t.size : t.size * 1.2;
  let lh = t.lineHeight.unit === "percent" ? (t.size * t.lineHeight.value) / 100 : t.lineHeight.unit === "pixels" ? t.lineHeight.value : natural;
  // The reference rounds a line height of a pixel or more to whole pixels
  if (!(lh > 0)) lh = natural;
  if (lh >= 1) lh = Math.floor(lh + 0.5);
  const spacing = t.letterSpacing.unit === "percent" ? (t.size * t.letterSpacing.value) / 100 : t.letterSpacing.value;
  const wrap = t.autoResize !== "widthAndHeight" && t.autoResize !== "width" && w > 0;
  // 2. Characters with advances, broken at newlines and (when wrapping) at the last space that fits
  const lines: Placed[][] = [[]];
  let x = 0, lastSpace = -1, count = 0;
  for (const ch of cased(t.characters, t.textCase)) {
    if (++count > MAX_CHARS) break;
    const cp = ch.codePointAt(0)!;
    if (cp === 10 || cp === 13 || cp === 0x2028 || cp === 0x2029) { lines.push([]); x = 0; lastSpace = -1; continue; }
    const g = glyphFor(fonts, t.family, bold, italic, cp);
    const adv = (g ? (g.font.advance(g.gid) / g.font.unitsPerEm) * t.size : t.size * 0.5) + spacing;
    let cur = lines[lines.length - 1]!;
    if (wrap && cur.length > 0 && cp !== 32 && x + adv > w + 1e-6) {
      // Move the characters after the last space to a new line (or break inside a word that has no space)
      const rest = lastSpace >= 0 ? cur.splice(lastSpace + 1) : [];
      const moved = rest.reduce((s, c) => s + c.adv, 0);
      lines.push(rest.map((c, i) => ({ ...c, x: rest.slice(0, i).reduce((s, d) => s + d.adv, 0) })));
      cur = lines[lines.length - 1]!;
      x = moved; lastSpace = -1;
    }
    cur.push({ cp, x, adv });
    x += adv;
    if (cp === 32) lastSpace = cur.length - 1;
  }
  // 3. Line boxes: baseline at the middle of the leading, aligned vertically within the box
  const total = lines.length * lh;
  const top0 = t.alignV === "center" ? Math.max(0, (h - total) / 2) : t.alignV === "bottom" ? Math.max(0, h - total) : 0;
  return lines.map((chars, i) => {
    // Trailing spaces do not count towards the line's width
    let end = chars.length;
    while (end > 0 && chars[end - 1]!.cp === 32) end--;
    const width = end > 0 ? chars[end - 1]!.x + chars[end - 1]!.adv - spacing : 0;
    const top = top0 + i * lh;
    return { chars, width, baseline: top + (lh - (asc + desc)) / 2 + asc, top, height: lh };
  });
}

/** The x offset of a line for the node's horizontal alignment. */
function alignX(t: DText, line: Line, w: number): number {
  if (t.alignH === "center") return (w - line.width) / 2;
  if (t.alignH === "right") return w - line.width;
  return 0;
}

/** The outline of every glyph of a text node (and its decoration lines) in node space, as one path, and the text's own box. */
export function textOutline(fonts: FontDb, t: DText, w: number, h: number): { readonly path: PdfPath; readonly lines: readonly Line[] } {
  const bold = /semibold|bold|black|heavy/i.test(t.weightName), italic = /italic|oblique/i.test(t.weightName);
  // Prepare lines
  const lines = layoutText(fonts, t, w, h);
  const out = new PdfPath();
  for (const line of lines) {
    const dx = alignX(t, line, w);
    for (const c of line.chars) {
      // Glyph outline in em units (y up) → size → position on the baseline
      const g = glyphFor(fonts, t.family, bold, italic, c.cp);
      if (!g || g.gid === 0) continue;
      const p = outlineToPath(g.font.outline(g.gid), g.font.unitsPerEm, g.shear);
      if (p) appendPath(out, p, [t.size, 0, 0, -t.size, dx + c.x, line.baseline] as Matrix);
    }
    // Underline and strike-through as thin rectangles across the line
    if (t.decoration !== "none" && line.width > 0) {
      const th = Math.max(1, t.size * 0.07), y = t.decoration === "underline" ? line.baseline + t.size * 0.12 : line.baseline - t.size * 0.3;
      out.moveTo(dx, y); out.lineTo(dx + line.width, y); out.lineTo(dx + line.width, y + th); out.lineTo(dx, y + th); out.close();
    }
  }
  return { path: out, lines };
}

/** The lines of a text node as text runs in page points under `m` (only for placements without rotation or mirroring). */
export function textRuns(fonts: FontDb, t: DText, w: number, h: number, m: Matrix): readonly TextRun[] {
  if (Math.abs(m[1]) > 1e-6 || Math.abs(m[2]) > 1e-6 || m[0] <= 0 || m[3] <= 0) return [];
  // Prepare out
  const out: TextRun[] = [];
  for (const line of layoutText(fonts, t, w, h)) {
    if (line.chars.length === 0 || line.width <= 0) continue;
    const dx = alignX(t, line, w);
    const text = line.chars.map((c) => String.fromCodePoint(c.cp)).join("").replace(/\s+$/, "");
    // Edges: the left edge of each character, then the right edge of the last; one edge per UTF-16 unit
    const edges: number[] = [];
    line.chars.slice(0, text.length > 0 ? [...text].length : 0).forEach((c) => { edges.push((dx + c.x) * m[0] + m[4]); if (c.cp > 0xffff) edges.push((dx + c.x) * m[0] + m[4]); });
    edges.push((dx + line.width) * m[0] + m[4]);
    const x0 = edges[0]!, x1 = edges[edges.length - 1]!;
    out.push({ rect: { x: x0, y: line.top * m[3] + m[5], w: x1 - x0, h: line.height * m[3] }, text, edgesPt: edges });
  }
  return out;
}

