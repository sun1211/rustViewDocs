// Text layer of a PDF page: glyph placements recorded by the interpreter are grouped into runs (one per line piece)
// with per-character edges, for selection, copy, find and accessibility. Rotated text keeps its own frame (`turn`).
// Engine: $PDFCRAFT render/text.rs (PageText, TextGlyph: Unicode, box, writing direction; line grouping by baseline,
// word gaps from advances) and render/text/device.rs (the recording device).

import type { TextRun } from "@viewdocs/core";

/** One glyph as placed on the page, in page space (points, y down). */
export interface PlacedGlyph {
  /** Unicode text of the glyph (empty when unknown: the glyph still advances the line). */
  readonly unicode: string;
  /** Origin (left end of the baseline). */
  readonly x: number;
  readonly y: number;
  /** Advance along the writing direction, without character or word spacing. */
  readonly dx: number;
  readonly dy: number;
  /** Unit vector pointing from the baseline to the top of the glyphs. */
  readonly ux: number;
  readonly uy: number;
  /** Em size in page units. */
  readonly size: number;
  /** Ascent and descent as fractions of the em (descent is negative). */
  readonly ascent: number;
  readonly descent: number;
}

/** Glyphs one page may record (a hostile page could show a billion). */
export const MAX_PLACED_GLYPHS = 1_500_000;

/** Records placed glyphs in content order. */
export class TextCollector {
  readonly glyphs: PlacedGlyph[] = [];

  /** Adds a glyph; ignored past the cap. */
  add(g: PlacedGlyph): void {
    if (this.glyphs.length < MAX_PLACED_GLYPHS) this.glyphs.push(g);
  }
}

/** Run under construction: its baseline frame and the characters with their edges along it. */
interface Line {
  x0: number; y0: number;
  /** Unit direction along the baseline and unit up vector. */
  dx: number; dy: number; ux: number; uy: number;
  size: number; ascent: number; descent: number;
  text: string;
  /** Edge positions along the baseline, one per character boundary (starts with 0). */
  edges: number[];
  /** Length so far. */
  end: number;
}

/** Builds text runs from placed glyphs: glyphs on one baseline merge, spaces are added across visible gaps. */
export function buildRuns(glyphs: readonly PlacedGlyph[]): TextRun[] {
  const lines: Line[] = [];
  let cur: Line | undefined;
  // Walk glyphs in content order, appending each to the current line when it continues it
  for (const g of glyphs) {
    const len = Math.hypot(g.dx, g.dy);
    // A zero-advance glyph (a combining mark) keeps the direction of the line it joins
    const ux = len > 1e-9 ? g.dx / len : cur ? cur.dx : 1, uy = len > 1e-9 ? g.dy / len : cur ? cur.dy : 0;
    if (cur) {
      // Offsets of this glyph's origin from the line: along the baseline and across it
      const ox = g.x - cur.x0, oy = g.y - cur.y0;
      const along = ox * cur.dx + oy * cur.dy;
      const across = -ox * cur.dy + oy * cur.dx;
      const sameDir = ux * cur.dx + uy * cur.dy > 0.9986;
      const gap = along - cur.end;
      // Continues the line: same direction, same baseline (within a third of the em), and not a long jump either way
      if ((sameDir || len <= 1e-9) && Math.abs(across) < 0.35 * cur.size && gap > -0.6 * cur.size && gap < 3 * cur.size) {
        appendGlyph(cur, g, along, gap, len);
        continue;
      }
    }
    // Otherwise a new line starts at this glyph
    cur = { x0: g.x, y0: g.y, dx: ux, dy: uy, ux: g.ux, uy: g.uy, size: g.size, ascent: g.ascent, descent: g.descent, text: "", edges: [0], end: 0 };
    appendGlyph(cur, g, 0, 0, len);
    lines.push(cur);
  }
  const runs: TextRun[] = [];
  for (const l of lines) {
    // A line of only blanks adds nothing to select
    if (l.text.trim().length === 0) continue;
    runs.push(toRun(l));
  }
  return runs;
}

/** Appends a glyph's characters to a line; a visible gap before it becomes a space. */
function appendGlyph(l: Line, g: PlacedGlyph, along: number, gap: number, advance: number): void {
  const chars = g.unicode;
  // A gap wider than about a fifth of an em between two non-blank characters is a word space the file did not write
  if (gap > 0.2 * l.size && l.text.length > 0 && !/\s$/.test(l.text) && chars.length > 0 && !/^\s/.test(chars)) {
    const start = l.end;
    l.text += " ";
    l.edges.push(start + gap);
    l.end = start + gap;
  }
  // The glyph spans [along, along + advance]; its characters share that span evenly
  const from = Math.max(l.end, along);
  const to = Math.max(from, along + advance);
  const n = chars.length;
  if (n === 0) { l.end = Math.max(l.end, to); return; }
  // A gap before the glyph is absorbed by the previous edge so edges stay contiguous and ascending
  if (from > l.end && l.edges.length > 0) l.edges[l.edges.length - 1] = from;
  for (let k = 1; k <= n; k++) l.edges.push(from + ((to - from) * k) / n);
  l.text += chars;
  l.end = to;
}

/** Turns a finished line into a core TextRun (upright, or turned about its centre). */
function toRun(l: Line): TextRun {
  const h = (l.ascent - l.descent) * l.size;
  // Angle of the baseline in page space (y down: positive = clockwise on screen)
  const deg = (Math.atan2(l.dy, l.dx) * 180) / Math.PI;
  const upright = Math.abs(deg) < 0.5 && l.uy < 0;
  if (upright) {
    // Baseline left to right, glyph tops above it: the run box is in page coordinates directly
    return { rect: { x: l.x0, y: l.y0 - l.ascent * l.size, w: l.end, h }, text: l.text, edgesPt: l.edges.map((e) => l.x0 + e) };
  }
  // Turned: describe the run in its own unturned frame centred at the box centre, and say how it is turned
  const mid = ((l.ascent + l.descent) / 2) * l.size;
  const cx = l.x0 + l.dx * (l.end / 2) + l.ux * mid;
  const cy = l.y0 + l.dy * (l.end / 2) + l.uy * mid;
  const left = cx - l.end / 2;
  return { rect: { x: left, y: cy - h / 2, w: l.end, h }, text: l.text, edgesPt: l.edges.map((e) => left + e), turn: { deg, cx, cy } };
}

/** The plain text of a page's runs: runs on one baseline are joined by a space, others by a line feed. */
export function pageText(runs: readonly TextRun[]): string {
  let out = "";
  // Runs are in content order; a run right of the previous one on the same baseline continues its line
  let prev: TextRun | undefined;
  // Runs are in content order; a run that sits right of the previous one on the same baseline continues its line
  for (const r of runs) {
    if (prev) {
      const sameLine = !r.turn && !prev.turn && Math.abs(r.rect.y + r.rect.h - (prev.rect.y + prev.rect.h)) < 0.5 * prev.rect.h && r.rect.x >= prev.rect.x + prev.rect.w - 1;
      out += sameLine ? " " : "\n";
    }
    out += r.text;
    prev = r;
  }
  return out;
}
