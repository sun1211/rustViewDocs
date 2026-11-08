// Text objects of a VectorCraft document: point text and area text laid out left to right from the engine's font pack, drawn as
// glyph outlines (one fill per run), plus the text runs the viewer searches and copies. Shaping, bidirectional text, vertical text,
// text on a path, ruby, OpenType features and threads are not drawn as such: a text object that needs them is drawn with the simple
// layout (or skipped for text on a path) and noted.
// Engine: $VECTORCRAFT doc::text (TextObject, TextKind::{Point, Area, OnPath}, CharStyle, ParaStyle::{justify, auto_leading}),
// render::renderer::text (outlines from the font), text::layout (lines and baselines; here a reduced version).

import type { TextRun } from "@viewdocs/core";
import type { FontDb } from "../fonts/font-db.js";
import { PdfPath, multiply, type Matrix } from "../pdf/geometry.js";
import { outlineToPath } from "../pdf/font/font.js";
import type { Paint } from "../pdf/display.js";
import type { TrueTypeFont } from "../fonts/truetype.js";
import { paintOf, type Env, type State } from "./context.js";
import { isRec, matrix, num, readPaint, readPath, str, type VArtboard, type VItem, type VNode, type VPaint } from "./model.js";
import { fromPdfPath, pathBounds } from "./paths.js";

/** Most characters laid out in one text object (a hostile object could hold megabytes). */
const MAX_CHARS = 100_000;

/** One styled stretch of text. */
interface Run {
  readonly text: string;
  readonly family: string;
  readonly bold: boolean;
  readonly italic: boolean;
  readonly size: number;
  /** Tracking in thousandths of an em. */
  readonly tracking: number;
  readonly baselineShift: number;
  readonly hScale: number;
  readonly vScale: number;
  readonly fill: VPaint;
  readonly stroke: VPaint;
  readonly strokeWidth: number;
  readonly underline: boolean;
  readonly strike: boolean;
}

/** A text object as read. */
interface TextObj {
  readonly kind: "point" | "area" | "onpath";
  readonly frame: readonly [number, number, number, number] | undefined;
  readonly xf: Matrix;
  readonly runs: readonly Run[];
  readonly justify: "left" | "center" | "right";
  readonly leading: number;
}

/** A laid-out character. */
interface Placed { readonly ch: number; readonly x: number; readonly adv: number; readonly run: Run; readonly line: number }
/** A laid-out line: characters with x relative to the alignment origin, and the baseline. */
interface Line { readonly chars: Placed[]; readonly baseline: number; readonly width: number; readonly size: number }

/** Reads a text object's record. */
function readText(raw: Readonly<Record<string, unknown>>, env: Env): TextObj | undefined {
  // 1. The kind: point (default), area with its frame, or on a path
  const k = isRec(raw["kind"]) ? raw["kind"] : {};
  // The paragraph's alignment and auto leading
  const kind = str(k["kind"], "point") === "area" ? "area" : str(k["kind"], "point") === "onpath" ? "onpath" : "point";
  const framePath = kind === "area" ? readPath(k["frame"], { nodes: 0, anchors: 0, notes: new Set() }) : undefined;
  const frame = framePath ? pathBounds(framePath) : undefined;
  // 2. Runs with their character styles (at most 4096 runs)
  const runs: Run[] = [];
  const ctx = { nodes: 0, anchors: 0, notes: new Set<string>() };
  for (const r of (Array.isArray(raw["runs"]) ? raw["runs"] : []).slice(0, 4096)) {
    if (!isRec(r) || typeof r["text"] !== "string" || !isRec(r["style"])) continue;
    const st = r["style"];
    const style = str(st["font_style"], "Regular");
    const caps = st["all_caps"] === true;
    runs.push({
      text: caps ? r["text"].toUpperCase() : r["text"], family: str(st["font_family"], "Liberation Sans"), bold: /bold|black|heavy|semibold|demi|extra/i.test(style), italic: /italic|oblique/i.test(style),
      size: Math.min(2000, Math.max(0.1, num(st["size"], 12))), tracking: num(st["tracking"], 0), baselineShift: num(st["baseline_shift"], 0),
      hScale: Math.max(1, num(st["h_scale"], 100)), vScale: Math.max(1, num(st["v_scale"], 100)), fill: readPaint(st["fill"], ctx), stroke: readPaint(st["stroke"], ctx),
      strokeWidth: Math.max(0, num(st["stroke_width"], 0)), underline: st["underline"] === true, strike: st["strikethrough"] === true,
    });
  }
  if (kind === "onpath") env.note("text-on-path");
  if (raw["vertical"] === true) env.note("text-vertical");
  const para = isRec(raw["para"]) ? raw["para"] : {};
  const j = str(para["justify"], "Left");
  return { kind, frame, xf: matrix(raw["xf"]), runs, justify: /center/i.test(j) ? "center" : /^right|justifyright/i.test(j) ? "right" : "left", leading: Math.max(0, num(para["auto_leading"], 120)) / 100 };
}

/** The glyph (font, id) a character resolves to in a face (family, bold, italic): the face or its substitute, then a symbol face for a character it lacks. */
export function glyphFor(fonts: FontDb, family: string, bold: boolean, italic: boolean, cp: number): { readonly font: TrueTypeFont; readonly gid: number; readonly shear: number } | undefined {
  // The requested face (or its substitute), then a symbol face for a character it lacks
  const face = fonts.resolve(family, bold, italic);
  if (!face) return undefined;
  let font = face.font;
  let gid = font.glyphId(cp);
  if (gid === 0) {
    const fb = fonts.glyphFallback(cp, font, bold, italic);
    if (fb) { font = fb.font; gid = fb.glyph; }
  }
  // Synthetic italics shear the outline
  return { font, gid, shear: face.syntheticItalic ? 0.2 : 0 };
}

/** The glyph a character resolves to in a run's face. */
function glyphOf(fonts: FontDb, run: Run, cp: number): { readonly font: TrueTypeFont; readonly gid: number; readonly shear: number } | undefined {
  return glyphFor(fonts, run.family, run.bold, run.italic, cp);
}

/** Lays the text out: characters with advances, broken into lines (at newlines, and for area text at spaces within the frame width). */
function layout(fonts: FontDb, t: TextObj): readonly Line[] {
  // 1. Every character with its advance (em fraction times size, horizontal scale, plus tracking)
  const width = t.frame ? t.frame[2] - t.frame[0] : Infinity;
  const lines: Line[] = [];
  let cur: Placed[] = [], x = 0, lineSize = 0, lastSpace = -1, count = 0;
  const flush = (): void => {
    // A finished line keeps its width and the largest size on it; the baseline is set once all lines are known
    lines.push({ chars: cur, baseline: 0, width: x, size: lineSize || t.runs[0]?.size || 12 });
    cur = []; x = 0; lineSize = 0; lastSpace = -1;
  };
  for (const run of t.runs) {
    for (const ch of run.text) {
      if (++count > MAX_CHARS) break;
      const cp = ch.codePointAt(0)!;
      if (cp === 10 || cp === 13 || cp === 0x2028 || cp === 0x2029) { flush(); continue; }
      const g = glyphOf(fonts, run, cp);
      const adv = g ? (g.font.advance(g.gid) / g.font.unitsPerEm) * run.size * (run.hScale / 100) + (run.tracking / 1000) * run.size : run.size * 0.5;
      // 2. Area text wraps at the last space when the next character would pass the frame's right edge
      if (t.kind === "area" && cur.length > 0 && x + adv > width && cp !== 32) {
        if (lastSpace >= 0) {
          const rest = cur.splice(lastSpace + 1);
          const w = rest.reduce((s, c) => s + c.adv, 0);
          x -= w;
          flush();
          cur = rest; x = w; lastSpace = -1;
        } else flush();
      }
      cur.push({ ch: cp, x, adv, run, line: lines.length });
      x += adv; lineSize = Math.max(lineSize, run.size);
      if (cp === 32) lastSpace = cur.length - 1;
    }
  }
  if (cur.length > 0 || lines.length === 0) flush();
  // 3. Baselines: the first at the origin (point text) or one ascent below the frame's top (area text); the rest one leading apart
  let y = 0;
  const first = lines[0];
  const ascent = first ? first.size * 0.9 : 0;
  return lines.map((l, i) => { if (i === 0) y = t.kind === "area" ? ascent : 0; else y += l.size * t.leading; return { ...l, baseline: y }; });
}

/** The x offset of a line for the paragraph alignment (relative to the origin, or to the frame for area text). */
function alignX(t: TextObj, line: Line): number {
  const room = t.frame ? t.frame[2] - t.frame[0] : 0;
  const ref = t.kind === "area" ? room : 0;
  // Point text aligns about the origin; area text within the frame
  if (t.justify === "center") return (t.kind === "area" ? ref / 2 : 0) - line.width / 2;
  if (t.justify === "right") return ref - line.width;
  return 0;
}

/** Glyph and underline paths per run of a laid-out text object under `place`, and the text's own box (in its frame). */
function glyphPaths(env: Env, t: TextObj, place: Matrix): { readonly paths: Map<Run, PdfPath>; readonly rules: Map<Run, PdfPath>; readonly box: readonly [number, number, number, number] | undefined } {
  const lines = layout(env.fonts, t);
  // Prepare paths
  const paths = new Map<Run, PdfPath>();
  const rules = new Map<Run, PdfPath>();
  // Prepare box
  const box: [number, number, number, number] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const line of lines) {
    const dx = alignX(t, line);
    for (const c of line.chars) {
      const run = c.run;
      // 1. Glyph outline in em units (y up) → size and scale → position on the line → page
      const g = glyphOf(env.fonts, run, c.ch);
      const x = dx + c.x, y = line.baseline - run.baselineShift;
      box[0] = Math.min(box[0], x); box[1] = Math.min(box[1], y - run.size * 0.9); box[2] = Math.max(box[2], x + c.adv); box[3] = Math.max(box[3], y + run.size * 0.25);
      if (g && g.gid !== 0) {
        const p = outlineToPath(g.font.outline(g.gid), g.font.unitsPerEm, g.shear);
        if (p) {
          const m = multiply([(run.size * run.hScale) / 100, 0, 0, -(run.size * run.vScale) / 100, x, y], place);
          const target = paths.get(run) ?? new PdfPath();
          appendPath(target, p, m);
          paths.set(run, target);
        }
      }
      // 2. Underline and strike-through as thin rectangles over the character's advance
      if (run.underline || run.strike) {
        const r = rules.get(run) ?? new PdfPath();
        const th = run.size * 0.05, yy = run.underline ? y + run.size * 0.12 : y - run.size * 0.3;
        appendRect(r, x, yy, c.adv, th, place);
        rules.set(run, r);
      }
    }
  }
  return { paths, rules, box: box[0] <= box[2] ? box : undefined };
}

/** The matrix from the text's own frame (origin at the first baseline, or the frame's corner for area text) to the document. */
function textFrame(t: TextObj): Matrix {
  return multiply(t.kind === "area" && t.frame ? [1, 0, 0, 1, t.frame[0], t.frame[1]] : [1, 0, 0, 1, 0, 0], t.xf);
}

/** Lowers a text object into `s.out`: one fill per run for its glyph outlines, a stroke when the run has one, lines for underline and strike-through. */
export function lowerText(env: Env, n: VNode, s: State): void {
  if (n.kind.t !== "text") return;
  const t = readText(n.kind.raw, env);
  if (!t || t.kind === "onpath" || t.runs.length === 0) return;
  // The text object's own matrix, then the walk's
  const { paths, rules, box } = glyphPaths(env, t, multiply(textFrame(t), s.m));
  // One op per run: the fill (a gradient is fitted to the text's own box, in the text's frame), then its stroke; the object's opacity
  // and blend were applied by the group `lowerNode` wraps around it
  const local: State = { ...s, m: multiply(textFrame(t), s.m) };
  for (const [run, path] of paths) {
    const fill: Paint | undefined = paintOf(env, run.fill, box, local);
    if (fill) s.out.push({ t: "fill", path, evenOdd: false, paint: fill, clip: s.clip, alpha: 1, blend: "Normal", mask: undefined });
    const stroke = run.strokeWidth > 0 ? paintOf(env, run.stroke, box, local) : undefined;
    if (stroke) s.out.push({ t: "stroke", path, width: run.strokeWidth, cap: 0, join: 0, miter: 10, dash: [], phase: 0, paint: stroke, clip: s.clip, alpha: 1, blend: "Normal", mask: undefined });
  }
  for (const [run, path] of rules) {
    const fill: Paint | undefined = paintOf(env, run.fill, box, local);
    if (fill) s.out.push({ t: "fill", path, evenOdd: false, paint: fill, clip: s.clip, alpha: 1, blend: "Normal", mask: undefined });
  }
  env.ops += paths.size + rules.size;
}

/** A text object as path nodes in document space (one per run), so a warp or blend can bend the letters. */
export function textOutlines(env: Env, n: VNode): readonly VNode[] {
  if (n.kind.t !== "text") return [n];
  // Prepare t
  const t = readText(n.kind.raw, env);
  if (!t || t.kind === "onpath" || t.runs.length === 0) return [];
  const { paths } = glyphPaths(env, t, textFrame(t));
  const out: VNode[] = [];
  for (const [run, p] of paths) {
    // The run's fill and stroke become the path's appearance items
    const items: VItem[] = [];
    if (run.fill.t !== "none") items.push({ kind: "fill", paint: run.fill, opacity: 1, blend: "Normal", visible: true, effects: [], stroke: undefined });
    if (run.strokeWidth > 0 && run.stroke.t !== "none") items.push({ kind: "stroke", paint: run.stroke, opacity: 1, blend: "Normal", visible: true, effects: [], stroke: { width: run.strokeWidth, cap: 0, join: 0, miter: 10, align: "center", dash: [], dashOffset: 0, plain: true } });
    out.push({ ...n, items, effects: [], mask: undefined, kind: { t: "path", path: fromPdfPath(p), evenOdd: false, clipping: false, guide: false } });
  }
  return out;
}

/** Appends `p` (a path in glyph space) under `m` to `target`. */
export function appendPath(target: PdfPath, p: PdfPath, m: Matrix): void {
  const q = p.transform(m);
  // Copy the transformed verbs and coordinates
  for (let i = 0, c = 0; i < q.verbs.length; i++) {
    const v = q.verbs[i]!;
    if (v === 0) { target.moveTo(q.coords[c]!, q.coords[c + 1]!); c += 2; } else if (v === 1) { target.lineTo(q.coords[c]!, q.coords[c + 1]!); c += 2; } else if (v === 2) { target.curveTo(q.coords[c]!, q.coords[c + 1]!, q.coords[c + 2]!, q.coords[c + 3]!, q.coords[c + 4]!, q.coords[c + 5]!); c += 6; } else target.close();
  }
}

/** Appends a rectangle (in the text's own frame) under `m`. */
function appendRect(target: PdfPath, x: number, y: number, w: number, h: number, m: Matrix): void {
  const r = new PdfPath();
  r.moveTo(x, y); r.lineTo(x + w, y); r.lineTo(x + w, y + h); r.lineTo(x, y + h); r.close();
  appendPath(target, r, m);
}

/** The text runs of an artboard for search and copy: one per laid-out line of every visible, unturned text object. */
export function textRunsOf(env: Env, board: VArtboard): readonly TextRun[] {
  const out: TextRun[] = [];
  // Layers that are templates and hidden nodes have no searchable text
  const root: Matrix = [1, 0, 0, 1, -board.x0, -board.y0];
  const walk = (nodes: readonly VNode[]): void => {
    for (const n of nodes) {
      // Hidden nodes have no searchable text
      if (!n.visible) continue;
      const k = n.kind;
      // Text objects add their lines; drawn layers and groups recurse
      if (k.t === "text") collect(env, readText(k.raw, env), root, out, board);
      else if ((k.t === "layer" && !k.template) || k.t === "group") walk(k.children);
    }
  };
  // Walk the visible tree and collect the lines of every text object
  walk(env.doc.layers);
  return out;
}

/** Adds the runs of one text object (lines with per-character edges in page points). */
function collect(env: Env, t: TextObj | undefined, root: Matrix, out: TextRun[], board: VArtboard): void {
  if (!t || t.kind === "onpath" || t.runs.length === 0) return;
  const m = multiply(multiply(t.kind === "area" && t.frame ? [1, 0, 0, 1, t.frame[0], t.frame[1]] : [1, 0, 0, 1, 0, 0], t.xf), root);
  // Only upright, unmirrored placements give axis-aligned runs
  if (Math.abs(m[1]) > 1e-6 || Math.abs(m[2]) > 1e-6 || m[0] <= 0 || m[3] <= 0) return;
  for (const line of layout(env.fonts, t)) {
    if (line.chars.length === 0) continue;
    const dx = alignX(t, line);
    const text = line.chars.map((c) => String.fromCodePoint(c.ch)).join("");
    // Edges: the left edge of each character, then the right edge of the last (page points)
    const edges = [...line.chars.map((c) => (dx + c.x) * m[0] + m[4]), (dx + line.width) * m[0] + m[4]];
    // Characters of one code point can be two UTF-16 units: the edge array is per UTF-16 unit
    const perUnit: number[] = [];
    line.chars.forEach((c, i) => { perUnit.push(edges[i]!); if (c.ch > 0xffff) perUnit.push(edges[i]!); });
    perUnit.push(edges[edges.length - 1]!);
    const top = (line.baseline - line.size * 0.9) * m[3] + m[5], h = line.size * 1.15 * m[3];
    // A line that lies wholly outside the artboard belongs to another artboard
    const w = perUnit[perUnit.length - 1]! - perUnit[0]!;
    if (perUnit[0]! > board.x1 - board.x0 || perUnit[0]! + w < 0 || top > board.y1 - board.y0 || top + h < 0) continue;
    out.push({ rect: { x: perUnit[0]!, y: top, w, h }, text, edgesPt: perUnit });
  }
}

