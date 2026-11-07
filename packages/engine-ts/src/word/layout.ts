// Word layout: blocks → line units → pages (or one continuous page in web view).
// Engine: $WORDCRAFT layout::layout (line breaking, tabs, pagination, tables, notes, headers/footers, floats) —
// a reduced TypeScript port (ADR 0018). Units are points.

import type { LinkRegion, LinkTarget, TextRun, WordView } from "@viewdocs/core";
import type { BoxPt, FontSpec, Scene, SceneItem } from "../scene/scene.js";
import { offsetItem, scalePath } from "../scene/offset.js";
import { formatNum } from "./numfmt.js";
import { Hyphenator, type HyphenSettings } from "./hyphenate.js";
import { bidiClass, bidiLevels, needsBidi, reverseRun, visualOrder, type BidiClass } from "../fonts/bidi.js";
import { DEFAULT_RUN, DEFAULT_SECTION, type Block, type BorderLine, type CellMargins, type FloatPos, type Inline, type Measurer, type PageBorderEdge, type PageBorders, type DrawAt, type Para, type ParaProps, type RunStyle, type SectionProps, type TabStop, type Table, type TextBody, type VectorDraw, type VectorResult, type Watermark, type WordModel } from "./model.js";

/** Text metrics provider (the engine's FontDb). */
export type { Measurer } from "./model.js";

/** One laid-out page. */
export interface PageResult { readonly scene: Scene; readonly links: readonly LinkRegion[]; readonly runs: readonly TextRun[] }
/** A heading for the outline. */
export interface Heading { readonly title: string; readonly level: number; readonly page: number }
/** The whole layout. */
export interface LayoutResult { readonly pages: readonly PageResult[]; readonly headings: readonly Heading[]; readonly anchors: ReadonlyMap<string, number>; readonly truncated: boolean }

/** Options derived from the Word view. */
export interface LayoutOptions { readonly view: WordView; readonly maxPages: number }

/** Colours used for review markup (Word's first-author defaults). */
const INS_COLOR = "#b5082e", DEL_COLOR = "#b5082e", COMMENT_FILL = "#fff2a8", LINK_COLOR = "#0563c1";
/** Leader characters for tab leaders. */
const LEADER: Readonly<Record<TabStop["leader"], string>> = { none: "", dot: ".", hyphen: "-", underscore: "_", middleDot: "·" };

/** Where drawn things go for one page. */
interface Sink {
  readonly items: SceneItem[];
  readonly behind: SceneItem[];
  readonly links: LinkRegion[];
  readonly runs: TextRun[];
  readonly marks: string[];
  readonly comments: { id: number; y: number }[];
  page: number;
  pages: number;
  /** The page's number as shown by PAGE fields (section start and number format applied); default page + 1. */
  pageText?: string;
}

/** A unit of page flow: a line, a table row, a separator. */
interface Unit {
  h: number;
  keepNext: boolean;
  breakBefore: boolean;
  breakAfter: "none" | "page" | "column";
  marks: readonly string[];
  heading?: { readonly title: string; readonly level: number };
  footnotes: readonly number[];
  /** Line position within its paragraph (for widow/orphan and keep-lines). */
  para?: { readonly id: number; readonly line: number; readonly lines: number; readonly widow: boolean; readonly keepLines: boolean };
  /** Table rows: the table id and its header rows to repeat on a new page. */
  table?: { readonly id: number; readonly header: readonly Unit[]; readonly isHeader: boolean };
  /** Splits a tall row so its first part fits `avail`; undefined when it cannot split. */
  split?: (avail: number) => [Unit, Unit] | undefined;
  floats?: readonly Inline[];
  /** Body paragraph lines: where the baseline sits below the unit's top, and whether numbering skips the line. */
  lineNumber?: { readonly baseline: number; readonly suppress: boolean };
  /** First line of a paragraph only: lays the paragraph out again with text kept out of wrap boxes. */
  relayout?: (exclude: Exclusion) => Unit[];
  draw(sink: Sink, x: number, y: number): void;
}

/**
 * Boxes text must avoid near a line that starts `yRel` below the paragraph's top and is about `h` tall, in
 * coordinates relative to the paragraph's left edge and top (text wrapping around floating objects).
 */
export type Exclusion = (yRel: number, h: number) => readonly { readonly x: number; readonly y: number; readonly w: number; readonly h: number }[];

type Atom =
  | { k: "word"; text: string; w: number; style: RunStyle; font: FontSpec; link?: string; field?: "page" | "pages"; glue?: boolean; soft?: readonly number[]; softAfter?: boolean }
  | { k: "space"; text: string; w: number; style: RunStyle; font: FontSpec; link?: string }
  | { k: "tab"; style: RunStyle; font: FontSpec; leader: string; w: number }
  | { k: "br"; kind: "line" | "page" | "column" }
  | { k: "image"; w: number; h: number; mime: string; bytes: Uint8Array; link?: string; crop?: { l: number; t: number; r: number; b: number }; draw?: VectorDraw; descent?: number; flipH?: boolean; flipV?: boolean };

interface Placed { x: number; atom: Atom; w: number }
interface Line {
  placed: Placed[]; width: number; ascent: number; descent: number; gap: number; endsWithBreak: boolean; hasImage: boolean; breakAfter: "none" | "page" | "column"; maxSize: number;
  /** Extra left/right indent and space above the line, from text wrapping around floating objects. */
  inL: number; inR: number; drop: number;
}

/** Builds layout for a Word model. Stateless: everything lives in the returned result. */
export class WordLayout {
  private paraSeq = 0;
  private tableSeq = 0;
  private readonly fontScale: number;
  /** Automatic hyphenation: the document's settings and the pattern cache (text boxes share their page's). */
  private readonly hyph: { readonly settings: HyphenSettings; readonly hyphenator: Hyphenator } | undefined;
  /** The hyphenation context, handed to objects drawn on the page (floating text boxes). */
  get hyphenation(): DrawAt["hyph"] { return this.hyph; }
  constructor(private readonly model: WordModel, private readonly m: Measurer, private readonly o: LayoutOptions, hyph?: { readonly settings: HyphenSettings; readonly hyphenator: Hyphenator }) {
    this.hyph = hyph ?? (model.hyphenation ? { settings: model.hyphenation, hyphenator: new Hyphenator() } : undefined);
    // Read mode enlarges text for reading on screens
    this.fontScale = o.view.mode === "read" ? 1.15 : 1;
  }

  /** Font spec for a run (superscript/subscript are smaller). */
  private fontOf(s: RunStyle): FontSpec {
    return { family: s.font, size: (s.vert ? s.size * 0.65 : s.size) * this.fontScale, bold: s.bold, italic: s.italic };
  }

  /** Advance of text in a run: the font's width, scaled (w:w) and with the run's character spacing after each character. */
  private width(text: string, font: FontSpec, st: RunStyle): number {
    const w = this.m.measure(text, font);
    // The common case has neither: no extra work
    if (st.scale === undefined && st.spacing === undefined) return w;
    return w * (st.scale ?? 1) + (st.spacing ?? 0) * text.length;
  }

  /** Character boundaries of text in a run (see `width`): scaled, plus the spacing after each earlier character. */
  private edgesOf(text: string, font: FontSpec, st: RunStyle): number[] {
    const e = this.m.edges(text, font);
    if (st.scale === undefined && st.spacing === undefined) return e;
    return e.map((v, i) => v * (st.scale ?? 1) + (st.spacing ?? 0) * i);
  }

  /** Applies review markup: deleted text is hidden without markup; marked with colour/strike/underline with it. */
  private reviewStyle(s: RunStyle): RunStyle | undefined {
    // Without markup a deletion disappears entirely
    if (s.revision === "del" && !this.o.view.markup) return undefined;
    if (!this.o.view.markup) return s;
    // With markup: insertions underlined and deletions struck through in the reviewer colour; comments get a highlight
    let out = s;
    if (s.revision === "ins") out = { ...out, color: INS_COLOR, underline: true };
    if (s.revision === "del") out = { ...out, color: DEL_COLOR, strike: true };
    if (s.comment !== undefined && !s.highlight) out = { ...out, highlight: COMMENT_FILL };
    return out;
  }

  /** Inlines → atoms: words/spaces measured, fields resolved per view, markup applied. */
  private toAtoms(p: Para, maxWidth: number): { atoms: Atom[]; floats: Inline[] } {
    // Atoms are the line breaker's units; floating pictures are collected separately (they do not flow with text)
    const atoms: Atom[] = [];
    const floats: Inline[] = [];
    const firstText = p.inlines.find((i): i is Extract<Inline, { t: "text" }> => i.t === "text");
    const words = (text: string, style: RunStyle, link?: string, field?: "page" | "pages"): void => {
      // Review markup may hide the run (deletions) or recolour it
      const st = this.reviewStyle(style);
      if (!st || st.size <= 0) return;
      const font = this.fontOf(st);
      const t = st.caps ? text.toUpperCase() : text;
      // Small capitals: lower-case letters become capitals at 80 % size, in one style shared by the run so they merge
      const small: RunStyle | undefined = st.smallCaps && !st.caps ? { ...st, size: st.size * 0.8, smallCaps: false, caps: true } : undefined;
      const smallFont = small ? this.fontOf(small) : undefined;
      // Words and whitespace become separate atoms; runs of spaces are capped so hostile input cannot create huge atoms
      for (const part of t.split(/(\s+)/)) {
        if (part === "") continue;
        const space = /^\s+$/.test(part);
        const s = space ? " ".repeat(Math.min(part.length, 8)) : part;
        if (small && smallFont && !space) {
          // A small-caps word is pieces of capitals and smaller capitals, glued so the line never breaks inside it
          (s.match(/\p{Ll}+|[^\p{Ll}]+/gu) ?? [s]).forEach((pc, i) => {
            const lower = /\p{Ll}/u.test(pc), ps = lower ? small : st, pf = lower ? smallFont : font, txt = pc.toUpperCase();
            atoms.push({ k: "word", text: txt, w: this.width(txt, pf, ps), style: ps, font: pf, ...(link ? { link } : {}), ...(field ? { field } : {}), ...(i ? { glue: true } : {}) });
          });
          continue;
        }
        // Soft hyphens are break points only: removed from the text, their positions kept
        let tx = s;
        const soft: number[] = [];
        if (!space && s.includes("\u00ad")) { tx = ""; for (const ch of s) { if (ch === "\u00ad") soft.push(tx.length); else tx += ch; } }
        // A run that is only a soft hyphen marks a break point after the word before it
        if (!tx) { const last = atoms[atoms.length - 1]; if (soft.length && last?.k === "word") atoms[atoms.length - 1] = { ...last, softAfter: true }; continue; }
        const base = { text: tx, w: this.width(tx, font, st), style: st, font, ...(link ? { link } : {}) };
        atoms.push(space ? { k: "space", ...base } : { k: "word", ...base, ...(field ? { field } : {}), ...(soft.length ? { soft } : {}) });
      }
    };
    // List label followed by a tab to the text indent
    if (p.props.label) {
      // The label has its own formatting when the list level gives one; else it looks like the first run
      const st = p.props.labelStyle ?? { ...(firstText?.style ?? DEFAULT_RUN), underline: false, strike: false };
      words(p.props.label, st);
      // What separates label and text: a tab to the indent (default), a space, or nothing
      if (p.props.labelSuffix === "space") words(" ", st);
      else if (p.props.labelSuffix !== "nothing") atoms.push({ k: "tab", style: st, font: this.fontOf(st), leader: "", w: 0 });
    }
    // Nesting depth of a field whose result is being skipped (field-code view)
    let skipField = 0;
    for (const i of p.inlines) {
      // Field-code view shows "{ INSTR }" and hides results until the matching field end
      if (skipField > 0) { if (i.t === "field-begin") skipField++; else if (i.t === "field-end") skipField--; continue; }
      switch (i.t) {
        case "text": words(i.text, i.style, i.link); break;
        case "tab": { const st = this.reviewStyle(i.style); if (st) atoms.push({ k: "tab", style: st, font: this.fontOf(st), leader: "", w: 0 }); break; }
        case "br": atoms.push({ k: "br", kind: i.kind }); break;
        case "noteref": words(String(i.num), i.style); break;
        case "field-begin":
          if (this.o.view.fieldCodes) { words(`{ ${i.instr} }`, i.style); skipField = 1; }
          // Live fields render a placeholder measured as two digits; the value is filled in at draw time
          else if (i.live) words("00", i.style, undefined, i.live);
          break;
        case "field-end": break;
        case "rule": {
          // A horizontal rule: its share of the text width, aligned in the line, drawn as one filled bar
          const w = Math.max(1, maxWidth * i.pct), dx = i.align === "left" ? 0 : i.align === "right" ? maxWidth - w : (maxWidth - w) / 2;
          const bar: SceneItem = { type: "rect", x: dx, y: 0, w, h: i.h, fill: i.color };
          atoms.push({ k: "image", w: maxWidth, h: i.h, mime: "", bytes: EMPTY, draw: () => ({ items: [bar] }) });
          break;
        }
        case "image": {
          if (i.float) { floats.push(i); break; }
          // Inline pictures wider than the text area are scaled down proportionally
          const s = Math.min(1, maxWidth / i.w);
          atoms.push({ k: "image", w: i.w * s, h: i.h * s, mime: i.mime, bytes: i.bytes, ...(i.link ? { link: i.link } : {}), ...(i.crop ? { crop: i.crop } : {}), ...(i.flipH ? { flipH: true } : {}), ...(i.flipV ? { flipV: true } : {}) });
          break;
        }
        case "vector": {
          // Charts and SmartArt flow like pictures; their primitives are drawn at the placed position
          if (i.float) {
            // Objects sized by font metrics (drop caps) are measured now, before they claim a wrap box
            const f = i.fit?.(this.m);
            floats.push(f ? { ...i, w: f.w, h: f.h, float: { ...i.float, x: i.float.x + (f.dx ?? 0) } } : i);
            break;
          }
          // Objects sized by font metrics (equations) are measured now; wider than the text they scale down
          const f = i.fit?.(this.m), w0 = f?.w ?? i.w, h0 = f?.h ?? i.h;
          const s = Math.min(1, maxWidth / w0), w = w0 * s, desc = (f?.descent ?? 0) * s;
          let draw = s < 1 ? scaled(i.draw, s) : i.draw;
          // Display equations take the whole line, the drawing shifted to their alignment
          const dx = i.display && w < maxWidth ? (i.display === "left" ? 0 : i.display === "right" ? maxWidth - w : (maxWidth - w) / 2) : 0;
          if (dx) draw = shifted(draw, dx);
          atoms.push({ k: "image", w: i.display ? Math.max(w, maxWidth) : w, h: h0 * s, mime: "", bytes: EMPTY, draw, ...(desc ? { descent: desc } : {}), ...(i.link ? { link: i.link } : {}) });
          break;
        }
      }
    }
    return { atoms: joinWords(atoms, (t, a) => this.width(t, a.font, a.style)), floats };
  }

  /** Greedy line breaking with tab stops (left/center/right/decimal + leaders) and long-word splitting. */
  private breakLines(p: Para, atoms: Atom[], width: number, exclude?: Exclusion, pitch = 0): Line[] {
    // Line state: placed atoms of the current line and the running x (first line starts at the first-line indent)
    const props = p.props;
    const lines: Line[] = [];
    let cur: Placed[] = [];
    let x = props.left + props.firstLine;
    let limit = width - props.right;
    // Wrapping state: where the next line starts below the paragraph top, and its indents from wrap boxes
    let yRel = props.before + (props.borders?.top ? props.borders.top.width + 1 : 0);
    const firstStyle = p.inlines.find((i): i is Extract<Inline, { t: "text" }> => i.t === "text")?.style ?? DEFAULT_RUN;
    let estH = this.fontOf(firstStyle).size * 1.2;
    let inL = 0, inR = 0, drop = 0;
    const begin = (first: boolean): void => {
      // Indents for the boxes beside this line; when too little room is left, move the line below the box
      inL = 0; inR = 0; drop = 0;
      for (let tries = 0; exclude && tries < 6; tries++) {
        const textL = props.left, textR = width - props.right;
        let l = 0, r = 0, below = 0;
        for (const b of exclude(yRel + drop, estH)) {
          // A box left of the text centre pushes the left edge, otherwise the right edge
          if (b.x + b.w / 2 < (textL + textR) / 2) l = Math.max(l, b.x + b.w - textL); else r = Math.max(r, textR - b.x);
          below = Math.max(below, b.y + b.h - (yRel + drop));
        }
        if (textR - textL - l - r >= 48 || below <= 0) { inL = Math.max(0, l); inR = Math.max(0, r); break; }
        drop += below;
      }
      x = props.left + inL + (first ? props.firstLine : 0);
      limit = width - props.right - inR;
    };
    begin(true);
    // A pending aligned tab: the following segment is shifted when the segment ends
    let pending: { idx: number; stop: TabStop } | undefined;
    const resolvePending = (): void => {
      // The aligned segment is everything placed after the pending tab
      if (!pending) return;
      const seg = cur.slice(pending.idx + 1);
      const segW = seg.reduce((a, s) => a + s.w, 0);
      // Decimal tabs align the first "." (or the end of a number) on the stop
      let before = segW;
      if (pending.stop.align === "decimal") {
        before = 0;
        for (const s of seg) { if (s.atom.k === "word" && s.atom.text.includes(".")) { before += this.m.measure(s.atom.text.slice(0, s.atom.text.indexOf(".")), s.atom.font); break; } before += s.w; }
      }
      // Widen the tab so the segment ends (right), centres (center) or puts its decimal point (decimal) on the stop
      const tab = cur[pending.idx]!;
      const want = pending.stop.align === "center" ? pending.stop.pos - segW / 2 : pending.stop.pos - before;
      const shift = Math.max(0, want - tab.x);
      tab.w = shift;
      (tab.atom as Extract<Atom, { k: "tab" }>).w = shift;
      for (const s of seg) s.x += shift;
      x += shift;
      pending = undefined;
    };
    let atEnd = false;
    const finish = (endsWithBreak: boolean, breakAfter: Line["breakAfter"] = "none"): void => {
      resolvePending();
      // Trailing spaces do not count toward the line width
      while (cur.length && cur[cur.length - 1]!.atom.k === "space") cur.pop();
      // A line broken right after a soft hyphen shows the hyphen
      const tail = cur[cur.length - 1];
      if (!atEnd && !endsWithBreak && tail && tail.atom.k === "word" && tail.atom.softAfter) {
        const text = `${tail.atom.text}-`, w = this.width(text, tail.atom.font, tail.atom.style);
        cur[cur.length - 1] = { ...tail, atom: { ...tail.atom, text, w, softAfter: false }, w };
      }
      // Line metrics: largest ascent/descent/gap of the fonts on the line; pictures raise the ascent
      const last = cur[cur.length - 1];
      let ascent = 0, descent = 0, gap = 0, imgH = 0, maxSize = 0;
      for (const pl of cur) {
        const a = pl.atom;
        // Pictures stand on the baseline; equations also reach below it by their descent
        if (a.k === "image") { imgH = Math.max(imgH, a.h - (a.descent ?? 0)); descent = Math.max(descent, a.descent ?? 0); continue; }
        if (a.k === "br") continue;
        const v = this.m.vertical(a.font);
        ascent = Math.max(ascent, v.ascent); descent = Math.max(descent, v.descent); gap = Math.max(gap, v.lineGap); maxSize = Math.max(maxSize, a.font.size);
      }
      // Empty lines take the metrics of the paragraph's first run
      if (maxSize === 0) {
        const st = p.inlines.find((i): i is Extract<Inline, { t: "text" }> => i.t === "text")?.style ?? DEFAULT_RUN;
        const v = this.m.vertical(this.fontOf(st));
        ascent = v.ascent; descent = v.descent; gap = v.lineGap; maxSize = this.fontOf(st).size;
      }
      // Store the finished line and start the next one at the left indent
      const line: Line = { placed: cur, width: last ? last.x + last.w : props.left + inL, ascent: Math.max(ascent, imgH), descent, gap, endsWithBreak, hasImage: imgH > 0, breakAfter, maxSize, inL, inR, drop };
      lines.push(line);
      // The next line starts below this one; its height is the estimate for the next wrap query
      estH = this.lineHeight(p, line, pitch);
      yRel += drop + estH;
      cur = [];
      begin(false);
    };
    const put = (atom: Atom, w: number): void => { cur.push({ x, atom, w }); x += w; };
    // Tab stops: custom stops, the hanging indent, then defaults every 36 pt
    const stopAfter = (pos: number): TabStop => {
      // The first custom stop right of the current position wins
      const custom = props.tabs.find((t) => t.pos > pos + 0.5);
      if (custom) return custom;
      if (props.firstLine < 0 && props.left > pos + 0.5) return { pos: props.left, align: "left", leader: "none" };
      return { pos: (Math.floor(pos / 36) + 1) * 36, align: "left", leader: "none" };
    };

    // Width of each word with the glued pieces after it (small capitals split a word into pieces)
    const ahead = atoms.map(() => 0);
    for (let i = atoms.length - 2; i >= 0; i--) { const n = atoms[i + 1]!; if (n.k === "word" && n.glue) ahead[i] = n.w + ahead[i + 1]!; }
    // Place atoms left to right; breaks end lines, tabs jump to stops, words wrap greedily
    // Lines in a row that ended with a hyphen (Word's consecutive-hyphen limit)
    let hyphRun = 0;
    for (let ai = 0; ai < atoms.length; ai++) {
      let a = atoms[ai]!;
      // Explicit breaks: a line break ends the line; page/column breaks also end it and are carried to the paginator
      if (a.k === "br") { finish(true, a.kind === "line" ? "none" : a.kind); continue; }
      if (a.k === "tab") {
        resolvePending();
        const stop = stopAfter(x);
        const atom = { ...a, leader: LEADER[stop.leader] };
        if (stop.align === "left") { const w = Math.max(0, Math.min(stop.pos, limit) - x); atom.w = w; put(atom, w); }
        else { pending = { idx: cur.length, stop }; put(atom, 0); }
        continue;
      }
      // Spaces at the start of a wrapped line are dropped
      if (a.k === "space") { if (cur.length) put(a, a.w); continue; }
      // A glued piece always follows its word on the same line
      if (a.k === "word" && a.glue) { put(a, a.w); continue; }
      // Wrap when the atom (with its glued pieces) does not fit and the line already has content; a word may first be
      // hyphenated so its head stays on this line
      if (x + a.w + (ahead[ai] ?? 0) > limit + 0.01 && cur.some((c) => c.atom.k !== "space")) {
        const split = a.k === "word" && !ahead[ai] ? this.hyphenSplit(p, a, limit - x, hyphRun) : undefined;
        if (split) { put(split[0], split[0].w); finish(false); hyphRun++; a = split[1]; }
        else { finish(false); hyphRun = 0; }
      }
      if (a.k === "word" && x + a.w > limit + 0.01 && limit - props.left > 8) {
        // A single word wider than the line: split it by characters
        let rest = a.text;
        while (rest.length) {
          let n = 1;
          while (n < rest.length && x + this.width(rest.slice(0, n + 1), a.font, a.style) <= limit) n++;
          const piece = rest.slice(0, n);
          const w = this.width(piece, a.font, a.style);
          put({ ...a, text: piece, w }, w);
          rest = rest.slice(n);
          if (rest.length) finish(false);
        }
        continue;
      }
      put(a, a.w);
    }
    atEnd = true;
    finish(false);
    return lines;
  }

  /**
   * Splits a word that does not fit in `room` at its last break point that still fits with a hyphen: soft hyphens
   * first, then automatic hyphenation when the document asks for it (outside the hyphenation zone, within the
   * consecutive-hyphen limit, capitals only if allowed). Returns the head (with its hyphen) and the rest.
   */
  private hyphenSplit(p: Para, a: Extract<Atom, { k: "word" }>, room: number, run: number): [Extract<Atom, { k: "word" }>, Extract<Atom, { k: "word" }>] | undefined {
    const h = this.hyph?.settings;
    // Automatic points only where Word would hyphenate: setting on, paragraph allows it, room beyond the zone, limit
    const auto = !!h?.auto && !p.props.noHyphens && room >= h.zone && (h.limit === 0 || run < h.limit) && (h.caps || a.text !== a.text.toUpperCase());
    const points = a.soft?.length ? a.soft : auto && !a.field ? this.hyph!.hyphenator.points(a.text, a.style.lang) : [];
    // The longest head that fits with its hyphen
    for (let i = points.length - 1; i >= 0; i--) {
      const at = points[i]!;
      if (at <= 0 || at >= a.text.length) continue;
      const head = `${a.text.slice(0, at)}-`, hw = this.width(head, a.font, a.style);
      if (hw > room + 0.01) continue;
      const rest = a.text.slice(at), restSoft = (a.soft ?? []).filter((k) => k > at).map((k) => k - at);
      return [{ ...a, text: head, w: hw, soft: [] }, { ...a, text: rest, w: this.width(rest, a.font, a.style), ...(restSoft.length ? { soft: restSoft } : { soft: [] }) }];
    }
    return undefined;
  }

  /** Line height: images use their natural height; exact/atLeast/multiple spacing per paragraph. */
  private lineHeight(p: Para, l: Line, pitch = 0): number {
    // Natural height: ascent + descent + the font's line gap
    const natural = l.ascent + l.descent + l.gap;
    if (l.hasImage) return l.ascent + l.descent;
    // Exact spacing fixes the height; at-least raises it to a minimum; otherwise the multiple scales the natural height
    if (p.props.lineExact !== undefined) return p.props.lineExact;
    // Document grid (w:docGrid lines): a line takes whole grid steps, the multiple counting in steps
    const snapped = pitch > 0 && p.props.snapToGrid !== false ? Math.max(1, Math.ceil(natural / pitch - 0.01)) * pitch : 0;
    if (p.props.lineAtLeast !== undefined) return Math.max(snapped || natural, p.props.lineAtLeast);
    return (snapped || natural) * p.props.lineMul;
  }

  /** A paragraph as line units. */
  private paraUnits(p: Para, width: number, exclude?: Exclusion, pitch = 0): Unit[] {
    // Unique id per paragraph lets the paginator recognise its lines (widow/orphan, keep lines)
    const props = p.props;
    const id = ++this.paraSeq;
    const { atoms, floats } = this.toAtoms(p, Math.max(24, width - props.left - props.right));
    const lines = this.breakLines(p, atoms, width, exclude, pitch);
    // Heading text for the outline (whitespace collapsed)
    const text = p.inlines.map((i) => (i.t === "text" ? i.text : i.t === "tab" ? " " : "")).join("").replace(/\s+/g, " ").trim();
    // Footnote numbers referenced on a line: superscript digits that match a note reference of this paragraph
    const notes = (l: Line): number[] => l.placed.flatMap((pl) => (pl.atom.k === "word" && pl.atom.style.vert === "sup" && /^\d+$/.test(pl.atom.text) && this.isNoteRef(p, pl.atom.text) ? [Number(pl.atom.text)] : []));
    return lines.map((line, idx): Unit => {
      // Paragraph spacing only on the first (before) and last (after) line
      const isFirst = idx === 0, isLast = idx === lines.length - 1;
      const lh = this.lineHeight(p, line, pitch);
      // Borders add their width plus 1 pt of padding at the top of the first and bottom of the last line
      const bTop = isFirst && props.borders?.top ? props.borders.top.width + 1 : 0;
      const bBot = isLast && props.borders?.bottom ? props.borders.bottom.width + 1 : 0;
      const before = isFirst ? props.before : 0, after = isLast ? props.after : 0;
      // One unit per line; keep-lines chains every line but the last to its successor
      const unit: Unit = {
        h: before + bTop + line.drop + lh + bBot + after,
        keepNext: props.keepNext || (props.keepLines && !isLast),
        breakBefore: isFirst && props.pageBreakBefore,
        breakAfter: line.breakAfter,
        marks: isFirst ? p.bookmarks : [],
        footnotes: notes(line),
        para: { id, line: idx, lines: lines.length, widow: props.widowControl, keepLines: props.keepLines },
        // Baseline below the unit top: spacing, border, wrap drop, then the line's own centring (as drawLine does)
        lineNumber: { baseline: before + bTop + line.drop + Math.max(0, (lh - (line.ascent + line.descent + line.gap)) / 2) + line.gap / 2 + line.ascent, suppress: props.suppressLineNumbers === true },
        ...(isFirst && props.heading && text ? { heading: { title: text, level: props.heading } } : {}),
        ...(isFirst && floats.length ? { floats } : {}),
        // A paragraph laid out without wrap boxes can be laid out again around them (once)
        ...(isFirst && !exclude ? { relayout: (ex: Exclusion) => this.paraUnits(p, width, ex, pitch) } : {}),
        // Drawing is deferred: the paginator decides where the line goes
        draw: (sink, x0, y0) => this.drawLine(sink, p, line, width, x0, y0 + before + bTop + line.drop, lh, { isFirst, isLast, before, after, bTop, bBot, y0: y0 + line.drop }),
      };
      return unit;
    });
  }

  /** True when a superscript number in the paragraph is a footnote reference. */
  private isNoteRef(p: Para, text: string): boolean {
    return p.inlines.some((i) => i.t === "noteref" && i.kind === "foot" && String(i.num) === text);
  }

  /** Draws one line: shading/borders, text runs merged by style, images, leaders, links and the text layer. */
  private drawLine(sink: Sink, p: Para, line: Line, width: number, x0: number, top: number, lh: number, f: { isFirst: boolean; isLast: boolean; before: number; after: number; bTop: number; bBot: number; y0: number }): void {
    const props = p.props;
    // Bookmarks on the first line record their page when the line is drawn
    for (const nm of f.isFirst ? p.bookmarks : []) sink.marks.push(nm);
    const avail = width - props.left - props.right;
    const boxTop = f.y0 + f.before, boxH = f.bTop + lh + f.bBot;
    // 1. Shading and borders span the paragraph's text area
    if (props.shade) sink.items.push({ type: "rect", x: x0 + props.left, y: boxTop, w: avail, h: boxH, fill: props.shade });
    const bd = props.borders;
    const line_ = (b: BorderLine | undefined, x1: number, y1: number, x2: number, y2: number): void => { if (b) sink.items.push(...borderItems(b, x1, y1, x2, y2)); };
    if (bd) {
      if (f.isFirst) line_(bd.top, x0 + props.left, boxTop, x0 + width - props.right, boxTop);
      if (f.isLast) line_(bd.bottom, x0 + props.left, boxTop + boxH, x0 + width - props.right, boxTop + boxH);
      // Inside a bordered group the side lines also cross the spacing between paragraphs, so the box has no gaps
      const g = props.borderGroup;
      const sideTop = f.isFirst && g && !g.first ? f.y0 : boxTop, sideBottom = f.isLast && g && !g.last ? boxTop + boxH + f.after : boxTop + boxH;
      line_(bd.left, x0 + props.left - 2, sideTop, x0 + props.left - 2, sideBottom);
      line_(bd.right, x0 + width - props.right + 2, sideTop, x0 + width - props.right + 2, sideBottom);
    }
    // 2. Horizontal shift for alignment; justify spreads free space over inner spaces. Right-to-left paragraphs
    // start at the right: Word stores their "left" as the start side, so left and right swap
    let shift = 0, extra = 0;
    const align = props.bidi ? (props.align === "left" ? "right" : props.align === "right" ? "left" : props.align === "justify" && (f.isLast || line.endsWithBreak) ? "right" : props.align) : props.align;
    // The line's own text area excludes the wrap indents
    const lineAvail = avail - line.inL - line.inR, used = line.width - props.left - line.inL;
    if (align === "center") shift = (lineAvail - used) / 2;
    else if (align === "right") shift = lineAvail - used;
    else if (props.align === "justify" && !f.isLast && !line.endsWithBreak) {
      const spaces = line.placed.filter((pl, i) => pl.atom.k === "space" && i > 0 && i < line.placed.length - 1).length;
      const free = width - props.right - line.inR - line.width;
      if (spaces > 0 && free > 0) extra = free / spaces;
    }
    // Final x of each atom: alignment shift plus, when justified, one share of extra space per preceding gap
    const xs: number[] = [];
    let seen = 0;
    for (let i = 0; i < line.placed.length; i++) { const pl = line.placed[i]!; xs.push(pl.x + shift + extra * seen); if (pl.atom.k === "space" && i > 0) seen++; }
    // Right-to-left text: the atoms are split into level runs and put in visual order (UAX #9)
    let placed = line.placed;
    if (props.bidi || line.placed.some((pl) => (pl.atom.k === "word" || pl.atom.k === "space") && needsBidi(pl.atom.text))) {
      const v = this.visualLine(line.placed, xs, props.bidi ? 1 : 0);
      placed = v.placed;
      xs.splice(0, xs.length, ...v.xs);
    }
    // 3. Baseline: line top + half the extra leading + ascent
    const baseline = top + Math.max(0, (lh - (line.ascent + line.descent + line.gap)) / 2) + line.gap / 2 + line.ascent;
    const runText: string[] = [];
    const edges: number[] = [];
    // Walk the placed atoms: pictures, breaks and tabs are handled one by one, text atoms are merged into runs
    let i = 0;
    while (i < placed.length) {
      const pl = placed[i]!;
      const a = pl.atom;
      const px = x0 + xs[i]!;
      if (a.k === "image") {
        // Vector objects emit their primitives at the picture position; pictures emit one image item
        if (a.draw) emitVector(sink.items, sink.runs, sink.links, a.draw(this.m, { page: sink.page, pages: sink.pages, view: this.o.view, ...(sink.pageText !== undefined ? { pageText: sink.pageText } : {}), ...(this.hyph ? { hyph: this.hyph } : {}) }), px, baseline - a.h + (a.descent ?? 0));
        else sink.items.push({ type: "image", x: px, y: baseline - a.h, w: a.w, h: a.h, mime: a.mime, bytes: a.bytes, ...(a.crop ? { crop: a.crop } : {}), ...(a.flipH ? { flipH: true } : {}), ...(a.flipV ? { flipV: true } : {}) });
        if (a.link) sink.links.push({ rect: { x: px, y: top, w: a.w, h: lh }, target: this.linkTarget(a.link) });
        i++; continue;
      }
      if (a.k === "br") { i++; continue; }
      if (a.k === "tab") {
        // Leaders fill the tab gap with repeated characters
        if (a.leader && pl.w > 0) {
          const cw = this.m.measure(a.leader, a.font) || 1;
          const n = Math.floor(pl.w / cw);
          if (n > 0) sink.items.push({ type: "text", x: px + pl.w - n * cw, y: baseline, text: a.leader.repeat(n), font: a.font, color: a.style.color ?? "#000000", width: n * cw });
        }
        // The text layer records a tab as one character spanning the gap
        if (edges.length === 0) edges.push(px);
        runText.push("\t"); edges.push(px + pl.w);
        i++; continue;
      }
      // Merge neighbouring atoms with the same style and link, as long as they are contiguous
      let j = i, text = "", w = 0;
      while (j < placed.length) {
        const b = placed[j]!.atom;
        if (b.k === "tab" || b.k === "br" || b.k === "image" || b.style !== a.style || b.link !== a.link) break;
        if (j > i && Math.abs(xs[j]! - (xs[j - 1]! + placed[j - 1]!.w)) > 0.01) break;
        if ((b.k === "word" && b.field) || (a.k === "word" && a.field)) { if (j > i) break; }
        text += b.text; w += placed[j]!.w; j++;
      }
      // Live fields show the page number or count known at draw time
      if (a.k === "word" && a.field) { text = a.field === "page" ? sink.pageText ?? String(sink.page + 1) : String(sink.pages); w = this.width(text, a.font, a.style); }
      const st = a.style;
      const color = st.color ?? (a.link ? LINK_COLOR : "#000000");
      if (st.highlight) sink.items.push({ type: "rect", x: px, y: top, w, h: lh, fill: st.highlight });
      // Superscript/subscript and a raised or lowered run (w:position) move the baseline
      const dy = (st.vert === "sup" ? -st.size * 0.35 * this.fontScale : st.vert === "sub" ? st.size * 0.15 * this.fontScale : 0) - (st.raise ?? 0) * this.fontScale;
      // Scaled runs stretch their glyphs; spacing is added after each glyph in the unscaled space, so divide it back
      const fit = { ...(st.scale !== undefined ? { stretch: st.scale } : {}), ...(st.spacing !== undefined ? { tracking: st.spacing / (st.scale ?? 1) } : {}) };
      // Underline look and colour travel with the item (hyperlinks keep the plain underline)
      const uline = st.underline ? { ...(st.underlineStyle ? { underlineStyle: st.underlineStyle } : {}), ...(st.underlineColor ? { underlineColor: st.underlineColor } : {}) } : {};
      sink.items.push({ type: "text", x: px, y: baseline + dy, text, font: a.font, color, width: w, underline: st.underline || (!!a.link && st.color === undefined), strike: st.strike, ...fit, ...uline });
      if (a.link) sink.links.push({ rect: { x: px, y: top, w, h: lh }, target: this.linkTarget(a.link) });
      if (st.comment !== undefined && this.o.view.markup && !sink.comments.some((c) => c.id === st.comment)) sink.comments.push({ id: st.comment, y: top });
      // Text layer: character edges in page coordinates (justified gaps belong to the space before them)
      const e = this.edgesOf(text, a.font, st);
      if (edges.length === 0) edges.push(px);
      else if (Math.abs(edges[edges.length - 1]! - px) > 0.01) { runText.push(" "); edges.push(px); }
      for (let k = 1; k < e.length; k++) edges.push(px + (e[k] ?? 0));
      runText.push(text);
      i = j;
    }
    const joined = runText.join("");
    if (joined.trim() && edges.length === joined.length + 1) {
      sink.runs.push({ rect: { x: edges[0]!, y: top, w: edges[edges.length - 1]! - edges[0]!, h: lh }, text: joined, edgesPt: edges });
    }
  }

  /**
   * The line's atoms in visual order: each text atom is split where its bidi level changes, the pieces are reordered
   * (UAX #9 L2) and right-to-left pieces are reversed and mirrored for drawing. Positions restart at the line's left
   * edge, every piece keeping its advance (justified space included). Engine: not in the reference as code (it uses
   * the unicode-bidi crate); see fonts/bidi.ts for what is reduced.
   */
  private visualLine(placed: readonly Placed[], xs: readonly number[], para: 0 | 1): { placed: Placed[]; xs: number[] } {
    // 1. Characters with their classes; objects are neutral, tabs separate segments, breaks are paragraph-level
    const classes: BidiClass[] = [], owner: number[] = [];
    placed.forEach((pl, i) => {
      const a = pl.atom;
      if (a.k === "word" || a.k === "space") for (const ch of a.text) { classes.push(bidiClass(ch.codePointAt(0) ?? 0)); owner.push(i); }
      else { classes.push(a.k === "tab" ? "S" : a.k === "br" ? "B" : "ON"); owner.push(i); }
    });
    const levels = bidiLevels(classes, para);
    // 2. Pieces: runs of one level inside each atom, with their advance (the last piece takes the rounding rest)
    interface Piece { pl: Placed; level: number; adv: number }
    const pieces: Piece[] = [];
    let ci = 0;
    placed.forEach((pl, i) => {
      const a = pl.atom, adv = i + 1 < placed.length ? xs[i + 1]! - xs[i]! : pl.w;
      if (a.k !== "word" && a.k !== "space") { pieces.push({ pl, level: levels[ci++] ?? para, adv }); return; }
      // Consecutive characters of one level form a run
      const chars = [...a.text], runs: { text: string; level: number }[] = [];
      for (const ch of chars) {
        const lv = levels[ci++] ?? para, last = runs[runs.length - 1];
        if (last && last.level === lv) last.text += ch; else runs.push({ text: ch, level: lv });
      }
      // One run keeps the atom; several are measured one by one
      if (runs.length === 1) { pieces.push({ pl, level: runs[0]!.level, adv }); return; }
      let used = 0;
      runs.forEach((r, k) => {
        const w = this.m.measure(r.text, a.font), pa = k === runs.length - 1 ? Math.max(0, adv - used) : w;
        used += w;
        pieces.push({ pl: { x: pl.x, atom: { ...a, text: r.text, w }, w }, level: r.level, adv: pa });
      });
    });
    // 3. Visual order; right-to-left text pieces draw their characters reversed and mirrored
    const order = visualOrder(pieces.map((p) => p.level));
    const outP: Placed[] = [], outX: number[] = [];
    // Pieces are laid left to right from the line's first position, each by its advance
    let x = xs[0] ?? 0;
    for (const k of order) {
      const p = pieces[k]!, a = p.pl.atom;
      const atom = p.level % 2 === 1 && (a.k === "word" || a.k === "space") ? { ...a, text: reverseRun(a.text) } : a;
      outP.push({ x, atom, w: p.pl.w });
      outX.push(x);
      x += p.adv;
    }
    return { placed: outP, xs: outX };
  }

  /** Link string → target: "#bookmark" is internal, everything else a URL (policy is applied in core). */
  private linkTarget(link: string): LinkTarget {
    return link.startsWith("#") ? { kind: "bookmark", name: link.slice(1) } : { kind: "url", url: link };
  }

  /** A table as row units (header rows repeat; rows split across pages unless "can't split"). */
  private tableUnits(t: Table, width: number, depth: number, pitch = 0): Unit[] {
    // The id groups the row units of one table (header rows repeat only within the same table)
    const id = ++this.tableSeq;
    // Readers without cell margins get this padding (Word's default left/right margin, a little air above and below)
    const PAD: CellMargins = { l: 5.4, t: 1.5, r: 5.4, b: 1.5 };
    // Columns are scaled down when the grid is wider than the available width
    const total = t.grid.reduce((a, b) => a + b, 0) || 1;
    const avail = Math.max(24, width - t.indent);
    const scale = total > avail ? avail / total : 1;
    const grid = t.grid.map((g) => g * scale);
    // A centred or right-aligned table moves by the room left beside it
    const shiftX = t.align === "center" ? Math.max(0, (avail - total * scale) / 2) : t.align === "right" ? Math.max(0, avail - total * scale) : 0;
    const colX = (c: number): number => grid.slice(0, c).reduce((a, b) => a + b, 0);
    // Vertical merges: which grid columns continue into the next row
    const startCols = t.rows.map((r) => { let c = 0; return r.cells.map((cell) => { const s = c; c += cell.span; return s; }); });
    const contAt = (row: number, col: number): boolean => {
      // A grid column "continues" when the next row's cell starting there is a vertical-merge continuation
      const r = t.rows[row];
      if (!r) return false;
      const k = startCols[row]!.indexOf(col);
      return k >= 0 && r.cells[k]?.vmerge === "cont";
    };
    // Header rows (a leading run of them) and every row unit, in order
    const header: Unit[] = [];
    const out: Unit[] = [];
    t.rows.forEach((row, ri) => {
      const cells = row.cells.map((c, ci) => {
        // Cell geometry from the grid columns it spans; continuation cells of a vertical merge lay out no content
        const col = startCols[ri]![ci]!;
        const x = colX(col), w = grid.slice(col, col + c.span).reduce((a, b) => a + b, 0) || grid[col] || 72;
        const pad = c.margins ?? PAD;
        const inner = c.vmerge === "cont" ? [] : this.blockUnits(c.blocks, Math.max(12, w - pad.l - pad.r), depth + 1, pitch);
        return { c, x, w, inner, col, pad };
      });
      const makeRow = (parts: { c: typeof cells[number]; inner: Unit[] }[], isHeader: boolean, continued: boolean): Unit => {
        // Row height: tallest cell with its margins, at least the stored height; an exact height is used as stated.
        // Readers without margins keep a 14 pt minimum.
        const contentH = (p: { c: typeof cells[number]; inner: Unit[] }): number => p.inner.reduce((a, u) => a + u.h, 0) + p.c.pad.t + p.c.pad.b;
        const legacyMin = parts.some((p) => !p.c.c.margins) ? 14 : 0;
        const h = row.exact && row.height ? row.height : Math.max(row.height ?? 0, legacyMin, ...parts.map(contentH));
        // The row unit draws shading, borders and contents wherever the paginator places it
        const unit: Unit = {
          h, keepNext: false, breakBefore: false, breakAfter: "none", marks: [], footnotes: parts.flatMap((p) => p.inner.flatMap((u) => u.footnotes)),
          table: { id, header, isHeader },
          draw: (sink, x0, y0) => {
            for (const part of parts) {
              const { c: cell, inner } = part;
              // Cell box: table indent, alignment shift and the cell's column offset
              const cx = x0 + t.indent + shiftX + cell.x;
              if (cell.c.shade) sink.items.push({ type: "rect", x: cx, y: y0, w: cell.w, h, fill: cell.c.shade });
              const ed = cell.c.edges;
              if (ed) {
                // Per-edge borders: a merged cell's continuation has no top, a cell continuing below has no bottom
                const line = (b: BorderLine | undefined, x1: number, y1: number, x2: number, y2: number): void => { if (b) sink.items.push(...borderItems(b, x1, y1, x2, y2)); };
                if (cell.c.vmerge !== "cont" || continued) line(ed.top, cx, y0, cx + cell.w, y0);
                if (!contAt(ri + 1, cell.col)) line(ed.bottom, cx, y0 + h, cx + cell.w, y0 + h);
                line(ed.left, cx, y0, cx, y0 + h); line(ed.right, cx + cell.w, y0, cx + cell.w, y0 + h);
              } else if (cell.c.borders) {
                // Borders per edge so merged cells show no inner lines
                const ln = (x1: number, y1: number, x2: number, y2: number): void => { sink.items.push({ type: "line", x1, y1, x2, y2, color: "#000000", width: 0.5 }); };
                if (cell.c.vmerge !== "cont" || continued) ln(cx, y0, cx + cell.w, y0);
                if (!contAt(ri + 1, cell.col)) ln(cx, y0 + h, cx + cell.w, y0 + h);
                ln(cx, y0, cx, y0 + h); ln(cx + cell.w, y0, cx + cell.w, y0 + h);
              }
              // Vertical alignment moves the content down by the room left in the row
              const room = h - contentH(part);
              let y = y0 + cell.pad.t + (cell.c.vAlign === "center" ? Math.max(0, room / 2) : cell.c.vAlign === "bottom" ? Math.max(0, room) : 0);
              for (const u of inner) { u.draw(sink, cx + cell.pad.l, y); y += u.h; }
            }
          },
        };
        // Splitting moves whole inner units of every cell to the continuation row
        if (!row.cantSplit) unit.split = (availH: number) => {
          // Fill the first part with whole units that fit; the remainder continues on the next page
          const first: { c: typeof cells[number]; inner: Unit[] }[] = [], rest: { c: typeof cells[number]; inner: Unit[] }[] = [];
          let moved = false;
          for (const p of parts) {
            let used = p.c.pad.t + p.c.pad.b, k = 0;
            while (k < p.inner.length && used + p.inner[k]!.h <= availH) { used += p.inner[k]!.h; k++; }
            // Each cell must keep at least one unit on the first page, or the split makes no progress
            if (k === 0 && p.inner.length) k = 1;
            first.push({ c: p.c, inner: p.inner.slice(0, k) });
            rest.push({ c: p.c, inner: p.inner.slice(k) });
            if (k < p.inner.length) moved = true;
          }
          return moved ? [makeRow(first, isHeader, continued), makeRow(rest, isHeader, true)] : undefined;
        };
        return unit;
      };
      // Header rows are remembered for repetition on later pages
      const u = makeRow(cells.map((c) => ({ c, inner: c.inner })), row.header, false);
      if (row.header && out.every((x) => x.table?.isHeader)) header.push(u);
      out.push(u);
    });
    return out;
  }

  /** Blocks → units at a width. */
  blockUnits(blocks: readonly Block[], width: number, depth = 0, pitch = 0): Unit[] {
    // Paragraphs become line units, tables row units; tables nested deeper than 6 levels are dropped
    const out: Unit[] = [];
    for (const b of blocks) {
      if (b.t === "p") out.push(...this.paraUnits(b, width, undefined, pitch));
      else if (depth < 6) out.push(...this.tableUnits(b, width, depth, pitch));
    }
    return out;
  }

  /** Lays out the whole document. */
  layout(): LayoutResult {
    const first = paginate(this, this.model, this.o, this.m, 0);
    // NUMPAGES in the body is drawn while paginating, before the count is known: lay out once more with the count.
    // The field was measured as two digits both times, so the second pass breaks lines and pages identically.
    return this.model.bodyPageCount ? paginate(this, this.model, this.o, this.m, first.pages.length) : first;
  }
}

/** Column geometry of a section. */
function columnsOf(sec: SectionProps): { readonly width: number; readonly count: number; readonly space: number } {
  const count = Math.max(1, sec.columns.count);
  const content = sec.w - sec.left - sec.right;
  const width = count > 1 ? (content - sec.columns.space * (count - 1)) / count : content;
  // Columns narrower than an inch are not usable: fall back to one column
  return width < 72 ? { width: content, count: 1, space: 0 } : { width, count, space: sec.columns.space };
}

/** The view's page geometry for a section (web and read modes change the page). */
function viewSection(sec: SectionProps, view: WordView): SectionProps {
  if (view.mode === "web") return { ...sec, w: view.webWidthPt ?? 816, h: 1e7, top: 36, bottom: 36, left: 36, right: 36, columns: { count: 1, space: 0 } };
  if (view.mode === "read") return { ...sec, w: 480, h: 680, top: 40, bottom: 40, left: 36, right: 36, columns: { count: 1, space: 0 } };
  return sec;
}

/** Pagination with sections, columns, footnotes, widow/orphan control, table headers and row splitting. */
function paginate(lay: WordLayout, model: WordModel, o: LayoutOptions, m: Measurer, pageCount: number): LayoutResult {
  const web = o.view.mode === "web";
  // 1. Section per block (a section's properties sit on its last paragraph)
  const secOf: SectionProps[] = new Array(model.blocks.length);
  let start = 0;
  model.blocks.forEach((b, i) => { if (b.t === "p" && b.sectionEnd) { for (let k = start; k <= i; k++) secOf[k] = viewSection(b.sectionEnd, o.view); start = i + 1; } });
  const finalSec = viewSection(model.finalSection, o.view);
  for (let k = start; k < model.blocks.length; k++) secOf[k] = finalSec;
  // 2. Units at each section's column width; endnotes go after the last block
  const flat: { u: Unit; sec: SectionProps }[] = [];
  model.blocks.forEach((b, i) => { const sec = secOf[i]!; for (const u of lay.blockUnits([b], columnsOf(sec).width, 0, sec.linePitch ?? 0)) flat.push({ u, sec }); });
  const notesAtEnd = new Map<number, readonly Block[]>([...model.endnotes, ...(web ? model.footnotes : [])]);
  if (notesAtEnd.size) {
    const sep: Unit = { h: 18, keepNext: true, breakBefore: false, breakAfter: "none", marks: [], footnotes: [], draw: (sink, x, y) => { sink.items.push({ type: "line", x1: x, y1: y + 9, x2: x + 144, y2: y + 9, color: "#000000", width: 0.5 }); } };
    flat.push({ u: sep, sec: finalSec });
    for (const [, blocks] of [...notesAtEnd].sort((a, b) => a[0] - b[0])) for (const u of lay.blockUnits(blocks, columnsOf(finalSec).width, 0, finalSec.linePitch ?? 0)) flat.push({ u, sec: finalSec });
  }
  if (flat.length === 0) flat.push({ u: { h: 0, keepNext: false, breakBefore: false, breakAfter: "none", marks: [], footnotes: [], draw() {} }, sec: finalSec });

  interface Pg { readonly sec: SectionProps; readonly number: number; readonly sink: Sink; readonly foot: { nums: number[]; h: number }; col: number; floatsDone: number; readonly wraps: { x: number; y: number; w: number; h: number }[] }
  const pages: Pg[] = [];
  const headings: Heading[] = [];
  const anchors = new Map<string, number>();
  let y = 0, truncated = false;
  let forceBreak: "none" | "page" | "column" = "none";
  const fnCache = new Map<number, Unit[]>();
  const fnUnits = (num: number, sec: SectionProps): Unit[] => {
    let u = fnCache.get(num);
    if (!u) { u = web ? [] : lay.blockUnits(model.footnotes.get(num) ?? [], sec.w - sec.left - sec.right, 0, sec.linePitch ?? 0); fnCache.set(num, u); }
    return u;
  };
  const SEP = 10;
  // The number PAGE shows: restarts where a section asks for it, otherwise one more than the previous page's
  let pageNo = 0;
  const newPage = (sec: SectionProps): Pg => {
    const prev = pages[pages.length - 1];
    pageNo = sec.pageStart !== undefined && (!prev || prev.sec !== sec) ? sec.pageStart : pageNo + 1;
    // A new page starts at the section's top margin with an empty sink and no footnotes
    const pg: Pg = { sec, number: pageNo, sink: { items: [], behind: [], links: [], runs: [], marks: [], comments: [], page: pages.length, pages: pageCount, pageText: formatNum(pageNo, sec.pageFormat ?? "decimal") }, foot: { nums: [], h: 0 }, col: 0, floatsDone: 0, wraps: [] };
    pages.push(pg);
    y = sec.top;
    return pg;
  };
  const bottomOf = (pg: Pg): number => pg.sec.h - pg.sec.bottom - pg.foot.h;
  // Extra footnote height a unit adds to the page (separator counted once)
  const extraFor = (pg: Pg, u: Unit): { fresh: number[]; h: number } => {
    const fresh = u.footnotes.filter((n) => !pg.foot.nums.includes(n) && model.footnotes.has(n));
    const h = fresh.reduce((a, n) => a + fnUnits(n, pg.sec).reduce((x, f) => x + f.h, 0), 0);
    return { fresh, h: h + (fresh.length && pg.foot.nums.length === 0 ? SEP : 0) };
  };
  // Moves to the next column, or to a new page after the last column
  const advance = (pg: Pg, sec: SectionProps): Pg => {
    const cols = columnsOf(pg.sec);
    if (pg.sec === sec && pg.col + 1 < cols.count) { pg.col++; y = pg.sec.top; return pg; }
    return newPage(sec);
  };
  let lastTable = -1;
  // Line numbering counter and the page/section it last counted on (restart rules)
  let lineNo = 0, lineNoPage = -1, lineNoSec: SectionProps | undefined;
  const queue = [...flat];
  for (let i = 0; i < queue.length; i++) {
    const { u, sec } = queue[i]!;
    let pg = pages[pages.length - 1];
    // a) Page/section transitions: first unit, a non-continuous section change, forced breaks, page-break-before
    const contOk = !!pg && sec.continuous && pg.sec.w === sec.w && pg.sec.h === sec.h;
    if (!pg || (pg.sec !== sec && !contOk) || forceBreak === "page" || (u.breakBefore && y > sec.top + 0.5 && !web)) {
      if (pages.length >= o.maxPages) { truncated = true; break; }
      pg = newPage(sec);
    } else if (forceBreak === "column") {
      pg = advance(pg, sec);
    }
    forceBreak = "none";
    // b) Does the unit fit? Web view never breaks
    const fits = (h: number): boolean => web || y + h <= bottomOf(pg!) + 0.01 || y <= pg!.sec.top + 0.5;
    let need = u.h + extraFor(pg, u).h;
    // c) Widow/orphan control: never leave a paragraph's first line alone at a page end, or its last line alone at the top
    const pr = u.para;
    if (!web && pr && pr.lines > 1) {
      const next = queue[i + 1]?.u;
      if (pr.widow && pr.line === 0 && next && next.para?.id === pr.id && fits(need) && !fits(need + next.h)) need = Infinity;
      if (pr.widow && pr.line === pr.lines - 2 && next && next.para?.id === pr.id && fits(need) && !fits(need + next.h) && pr.lines > 2) need = Infinity;
      // Keep-lines: a whole paragraph moves if it does not fit and the page already has content
      if (pr.keepLines && pr.line === 0) { let total = 0; for (let k = i; k < queue.length && queue[k]!.u.para?.id === pr.id; k++) total += queue[k]!.u.h; if (!fits(total) && total <= pg.sec.h - pg.sec.top - pg.sec.bottom) need = Infinity; }
    }
    // d) Keep-with-next (headings) moves together with the following unit
    if (!web && u.keepNext && queue[i + 1] && queue[i + 1]!.sec === sec && fits(need) && !fits(need + queue[i + 1]!.u.h)) need = Infinity;
    if (!fits(need)) {
      // Rows taller than the remaining space split when allowed; otherwise move to the next column/page
      const room = bottomOf(pg) - y;
      const parts = u.split && room > 24 ? u.split(room) : undefined;
      if (parts) { queue.splice(i, 1, { u: parts[0], sec }, { u: parts[1], sec }); i--; continue; }
      if (pages.length >= o.maxPages && columnsOf(pg.sec).count === pg.col + 1) { truncated = true; break; }
      pg = advance(pg, sec);
      // Repeat the table's header rows at the top of the new page/column
      if (u.table && u.table.id === lastTable && !u.table.isHeader) for (const h of u.table.header) { h.draw(pg.sink, pg.sec.left + columnX(pg), y); y += h.h; }
    }
    // e) Text wrap: floats of this paragraph claim their boxes first, then a paragraph beside a box is laid out again
    if (u.relayout && u.para?.line === 0 && !web) {
      const x0 = pg.sec.left + columnX(pg);
      for (const f of u.floats ?? []) { const r = wrapBox(pg.sec, f, x0, y); if (r) pg.wraps.push(r); }
      const top = y, bottom = bottomOf(pg), page = pg;
      // Boxes overlapping the queried line, relative to the paragraph; nothing below the page's text area
      const exclude: Exclusion = (yRel, h) => (top + yRel >= bottom ? [] : page.wraps.filter((r) => r.y < top + yRel + h && r.y + r.h > top + yRel).map((r) => ({ x: r.x - x0, y: r.y - top, w: r.w, h: r.h })));
      const own = queue.slice(i).findIndex((q) => q.u.para?.id !== u.para!.id);
      const count = own < 0 ? queue.length - i : own;
      const total = queue.slice(i, i + count).reduce((a, q) => a + q.u.h, 0);
      if (pg.wraps.some((r) => r.y < top + total && r.y + r.h > top)) {
        // Replace the paragraph's line units with wrapped ones and place them from the first again
        queue.splice(i, count, ...u.relayout(exclude).map((nu) => ({ u: nu, sec })));
        i--;
        continue;
      }
    }
    // f) Draw at the running position and record anchors, headings, footnotes and floats
    const ex = extraFor(pg, u);
    pg.foot.nums.push(...ex.fresh);
    pg.foot.h += ex.h;
    const x = pg.sec.left + columnX(pg);
    u.draw(pg.sink, x, y);
    // Line numbers in the left margin, right-aligned `distance` before the text
    const ln = pg.sec.lineNumbers;
    if (ln && u.lineNumber && !u.lineNumber.suppress && !web) {
      if ((ln.restart === "page" && lineNoPage !== pages.length - 1) || (ln.restart === "section" && lineNoSec !== sec)) lineNo = 0;
      lineNoPage = pages.length - 1; lineNoSec = sec;
      const n = ln.start + lineNo++;
      if (n % ln.countBy === 0) {
        const text = String(n), font: FontSpec = { family: DEFAULT_RUN.font, size: DEFAULT_RUN.size, bold: false, italic: false };
        pg.sink.items.push({ type: "text", x: x - ln.distance, y: y + u.lineNumber.baseline, text, font, color: "#000000", width: m.measure(text, font), anchor: "end" });
      }
    }
    if (u.floats) for (const f of u.floats) drawFloat(pg, f, x, y, m, o.view, lay.hyphenation);
    for (const nm of pg.sink.marks.splice(0)) if (!anchors.has(nm)) anchors.set(nm, pages.length - 1);
    if (u.heading) headings.push({ ...u.heading, page: pages.length - 1 });
    y += u.h;
    if (u.table) lastTable = u.table.id;
    if (u.breakAfter !== "none") forceBreak = u.breakAfter;
  }

  // 3. Second pass: page numbers are known now → headers, footers, footnotes, comment balloons
  const hfCache = new Map<readonly Block[], Unit[]>();
  const hf = (blocks: readonly Block[] | undefined, sec: SectionProps): Unit[] => {
    if (!blocks || web) return [];
    // Header/footer blocks are shared by many pages: lay them out once
    let u = hfCache.get(blocks);
    if (!u) { u = lay.blockUnits(blocks, sec.w - sec.left - sec.right, 0, sec.linePitch ?? 0); hfCache.set(blocks, u); }
    return u;
  };
  pages.forEach((pg, idx) => {
    const sec = pg.sec;
    pg.sink.page = idx; pg.sink.pages = pages.length;
    // Title-page sections show the "first" variant on their first page only
    const first = idx === 0 || pages[idx - 1]!.sec !== sec;
    const useFirst = !!sec.titlePg && first;
    // Different odd and even pages: even page numbers take the even header and footer (falling back to the default)
    const even = !useFirst && !!model.evenAndOdd && pg.number % 2 === 0;
    let hy = sec.headerDist ?? 36;
    // Header and footer units draw their floating objects too (logos, shapes, picture watermarks)
    for (const u of hf(useFirst ? sec.firstHeader : even ? sec.evenHeader ?? sec.header : sec.header, sec)) { u.draw(pg.sink, sec.left, hy); for (const f of u.floats ?? []) drawFloat(pg, f, sec.left, hy, m, o.view, lay.hyphenation); hy += u.h; }
    const footer = hf(useFirst ? sec.firstFooter : even ? sec.evenFooter ?? sec.footer : sec.footer, sec);
    let fy = sec.h - (sec.footerDist ?? 36) - footer.reduce((a, u) => a + u.h, 0);
    for (const u of footer) { u.draw(pg.sink, sec.left, fy); for (const f of u.floats ?? []) drawFloat(pg, f, sec.left, fy, m, o.view, lay.hyphenation); fy += u.h; }
    if (pg.foot.nums.length) {
      // Footnotes: a short separator rule, then each body stacked above the bottom margin
      let y0 = sec.h - sec.bottom - pg.foot.h + SEP;
      pg.sink.items.push({ type: "line", x1: sec.left, y1: y0 - SEP / 2, x2: sec.left + 72, y2: y0 - SEP / 2, color: "#000000", width: 0.5 });
      for (const n of pg.foot.nums) for (const u of fnUnits(n, sec)) { u.draw(pg.sink, sec.left, y0); y0 += u.h; }
    }
    // Page decorations last so they know the final page geometry
    if (!web && model.watermark) drawWatermark(pg.sink, sec, model.watermark, m);
    if (!web && sec.pageBorders) drawPageBorders(pg.sink, sec, sec.pageBorders);
    drawBalloons(pg.sink, model, sec, m);
  });

  // 4. Web view: one page as tall as its content
  const results: PageResult[] = pages.map((p) => ({
    scene: { width: p.sec.w, height: web ? Math.max(200, y + p.sec.bottom) : p.sec.h, background: model.background ?? "#ffffff", items: [...p.sink.behind, ...p.sink.items] },
    // Bookmark links become page targets now that every anchor has a page
    links: p.sink.links.map((l) => {
      if (l.target.kind !== "bookmark") return l;
      const page = anchors.get(l.target.name);
      return page === undefined ? l : { ...l, target: { kind: "page" as const, page } };
    }),
    runs: p.sink.runs,
  }));
  return { pages: results, headings, anchors, truncated };
}

/** x offset of the current column inside the content area. */
function columnX(pg: { readonly sec: SectionProps; col: number }): number {
  const c = columnsOf(pg.sec);
  return pg.col * (c.width + c.space);
}

/** Empty byte array for vector atoms (they carry a draw function instead of picture bytes). */
const EMPTY = new Uint8Array(0);

/** A vector drawing shrunk by s (inline objects wider than the text area). */
/** A vector drawing moved right by dx (aligned display equations). */
function shifted(draw: VectorDraw, dx: number): VectorDraw {
  return (m, at) => moved(draw(m, at), dx, 0);
}

function scaled(draw: VectorDraw, s: number): VectorDraw {
  return (m, at) => {
    // 1. Draw at full size, passing the page along (text boxes need it for live fields)
    const r = draw(m, at);
    // 2. Primitives, text-run and link geometry shrink together so selection and clicks still match the drawing
    const box = (b: { x: number; y: number; w: number; h: number }): { x: number; y: number; w: number; h: number } => ({ x: b.x * s, y: b.y * s, w: b.w * s, h: b.h * s });
    // 3. Link and run boxes keep their order; only the numbers scale
    return {
      items: r.items.map((it) => scaleItem(it, s)),
      runs: (r.runs ?? []).map((t) => ({ ...t, rect: box(t.rect), edgesPt: t.edgesPt.map((e) => e * s), ...(t.turn ? { turn: { ...t.turn, cx: t.turn.cx * s, cy: t.turn.cy * s } } : {}) })),
      ...(r.links ? { links: r.links.map((l) => ({ ...l, rect: box(l.rect) })) } : {}),
    };
  };
}

/** A vector result moved by (dx, dy): primitives, text runs and link regions together. */
export function moved(r: VectorResult, dx: number, dy: number): VectorResult {
  // Text runs and links are in the same space as the primitives, so every box moves by the same offset (edges only in x)
  const box = (b: { x: number; y: number; w: number; h: number }): { x: number; y: number; w: number; h: number } => ({ ...b, x: b.x + dx, y: b.y + dy });
  return {
    items: r.items.map((it) => offsetItem(it, dx, dy)),
    ...(r.runs ? { runs: r.runs.map((t) => ({ ...t, rect: box(t.rect), edgesPt: t.edgesPt.map((e) => e + dx), ...(t.turn ? { turn: { ...t.turn, cx: t.turn.cx + dx, cy: t.turn.cy + dy } } : {}) })) } : {}),
    ...(r.links ? { links: r.links.map((l) => ({ ...l, rect: box(l.rect) })) } : {}),
  };
}

/** Emits a vector object's primitives, text runs and links, moved to (x, y). */
function emitVector(items: SceneItem[], runs: TextRun[], links: LinkRegion[], r: VectorResult, x: number, y: number): void {
  const at = moved(r, x, y);
  items.push(...at.items);
  // Text runs join the page's text layer (selection, copy, find); links its click regions
  runs.push(...(at.runs ?? []));
  links.push(...(at.links ?? []));
}

/** Scales one primitive about the origin (path data number by number; arcs keep their flags). */
function scaleItem(it: SceneItem, s: number): SceneItem {
  // A clip box scales with its item
  const out = scaleShape(it, s);
  return it.clip ? { ...out, clip: { x: it.clip.x * s, y: it.clip.y * s, w: it.clip.w * s, h: it.clip.h * s } } : out;
}

/** Scales the geometry of one primitive about the origin (without its clip). */
function scaleShape(it: SceneItem, s: number): SceneItem {
  // Positions and sizes scale about the origin; text scales its font too
  switch (it.type) {
    case "rect": return { ...it, x: it.x * s, y: it.y * s, w: it.w * s, h: it.h * s };
    case "image": return { ...it, x: it.x * s, y: it.y * s, w: it.w * s, h: it.h * s };
    case "text": return { ...it, x: it.x * s, y: it.y * s, width: it.width * s, font: { ...it.font, size: it.font.size * s }, ...(it.origin ? { origin: { x: it.origin.x * s, y: it.origin.y * s } } : {}) };
    case "line": return { ...it, x1: it.x1 * s, y1: it.y1 * s, x2: it.x2 * s, y2: it.y2 * s };
    // Path coordinates and radii scale; arc rotation and flags do not
    case "path": return { ...it, d: scalePath(it.d, s) };
  }
}

/** Page position of a floating object from its anchor (relative origin, then alignment or offset). */
function floatBox(sec: SectionProps, p: FloatPos, w: number, h: number, colX: number, paraY: number): { x: number; y: number } {
  const contentW = sec.w - sec.left - sec.right, contentH = sec.h - sec.top - sec.bottom;
  // Horizontal: relative origin and width, then alignment or offset
  const [ox, ow] = p.relH === "page" ? [0, sec.w] : p.relH === "margin" ? [sec.left, contentW] : [colX, contentW];
  const x = p.alignH === "center" ? ox + (ow - w) / 2 : p.alignH === "right" ? ox + ow - w : p.alignH === "left" ? ox : ox + p.x;
  // Vertical: page, margin, or the paragraph/line where the anchor sits
  const [oy, oh] = p.relV === "page" ? [0, sec.h] : p.relV === "margin" ? [sec.top, contentH] : [paraY, h];
  const y = p.alignV === "center" ? oy + (oh - h) / 2 : p.alignV === "bottom" ? oy + oh - h : p.alignV === "top" ? oy : oy + p.y;
  return { x, y };
}

/** The box text must keep out of for a wrapping float (its position plus the wrap distances), if it wraps. */
function wrapBox(sec: SectionProps, f: Inline, colX: number, paraY: number): { x: number; y: number; w: number; h: number } | undefined {
  if ((f.t !== "image" && f.t !== "vector") || !f.float?.wrap || f.float.behind) return undefined;
  const d = f.float.wrap, { x, y } = floatBox(sec, f.float, f.w, f.h, colX, paraY);
  return { x: x - d.left, y: y - d.top, w: f.w + d.left + d.right, h: f.h + d.top + d.bottom };
}

/** Places a floating object by its anchor (wrapping text around it is handled by the paginator). */
function drawFloat(pg: { readonly sec: SectionProps; readonly sink: Sink }, f: Inline, colX: number, paraY: number, m: Measurer, view: WordView, hyph?: DrawAt["hyph"]): void {
  if ((f.t !== "image" && f.t !== "vector") || !f.float) return;
  const p: FloatPos = f.float;
  const { x, y } = floatBox(pg.sec, f.float, f.w, f.h, colX, paraY);
  const into = p.behind ? pg.sink.behind : pg.sink.items;
  // Vector objects (charts, SmartArt) emit their primitives and text runs; pictures one image
  if (f.t === "vector") { emitVector(into, pg.sink.runs, pg.sink.links, f.draw(m, { page: pg.sink.page, pages: pg.sink.pages, view, ...(pg.sink.pageText !== undefined ? { pageText: pg.sink.pageText } : {}), ...(hyph ? { hyph } : {}) }), x, y); return; }
  into.push({ type: "image", x, y, w: f.w, h: f.h, mime: f.mime, bytes: f.bytes, ...(f.crop ? { crop: f.crop } : {}), ...(f.flipH ? { flipH: true } : {}), ...(f.flipV ? { flipV: true } : {}) });
}

/** Blocks with every run restyled by `style` and every paragraph by `para` (tables recurse; nesting is bounded by the reader). */
function restyled(blocks: readonly Block[], style: (s: RunStyle) => RunStyle, para: (p: ParaProps) => ParaProps): Block[] {
  return blocks.map((b): Block => {
    // Tables restyle their cells' blocks; paragraphs their properties and every inline that carries a run style
    if (b.t === "tbl") return { ...b, rows: b.rows.map((r) => ({ ...r, cells: r.cells.map((c) => ({ ...c, blocks: restyled(c.blocks, style, para) })) })) };
    return { ...b, props: para(b.props), inlines: b.inlines.map((i) => ("style" in i ? { ...i, style: style(i.style) } : i)) };
  });
}

/**
 * The size Word blocks take when laid out at `width` (frames, floating tables): their stacked height, and their width —
 * `width` itself, or with `auto` the widest line (at most `width`), as a frame without a stated width shrinks to.
 */
export function measureBlocks(blocks: readonly Block[], width: number, m: Measurer, auto = false): { readonly w: number; readonly h: number } {
  // A layout without a document (no hyphenation: sizes only need to be close, the drawing lays out again)
  const lay = new WordLayout({ blocks: [], finalSection: DEFAULT_SECTION, footnotes: new Map(), endnotes: new Map(), comments: new Map(), warnings: new Map(), fonts: new Set(), sourceFormat: "docx" }, m, { view: { mode: "print", markup: false, fieldCodes: false, paper: "light" }, maxPages: 1 });
  const units = lay.blockUnits(blocks, Math.max(12, width));
  const h = units.reduce((a, u) => a + u.h, 0);
  if (!auto) return { w: width, h };
  // Auto width: draw once and take the right edge of the text and boxes
  const sink: Sink = { items: [], behind: [], links: [], runs: [], marks: [], comments: [], page: 0, pages: 1 };
  let y = 0;
  for (const u of units) { u.draw(sink, 0, y); y += u.h; }
  const right = sink.items.reduce((a, it) => (it.type === "text" ? Math.max(a, it.x + it.width) : it.type === "rect" ? Math.max(a, it.x + it.w) : a), 0);
  return { w: Math.min(width, Math.max(12, Math.ceil(right))), h };
}

/**
 * Lays Word blocks out in a text box of `box.w` × `box.h` points and returns the primitives, text runs and links relative
 * to the box's top-left corner. The text area is the box minus its insets; the stack is anchored to the top, middle or
 * bottom of it. Text is never clipped: what overflows the box is drawn anyway, so no content is lost.
 * Engine: $WORDCRAFT layout of PartKind::TextBox stories (insets, vertical anchor, wrap); reduced: linked boxes are not
 * chained, text is not turned, and there is no clipping.
 */
export function layoutTextBox(blocks: readonly Block[], box: { readonly w: number; readonly h: number }, body: TextBody, m: Measurer, at: DrawAt | undefined): VectorResult {
  // 1. Text area inside the insets; never narrower than 12 pt so a huge inset cannot break line breaking
  const { l, t, r, b } = body.inset;
  const innerW = Math.max(12, box.w - l - r), innerH = Math.max(0, box.h - t - b);
  // 2. Style adjustments the shape asks for: the default text colour and the autofit shrink Word stored
  const { color, shrink } = body;
  const content = color === undefined && shrink === undefined ? blocks : restyled(
    blocks,
    (s) => ({ ...s, ...(s.color === undefined && color !== undefined ? { color } : {}), ...(shrink ? { size: s.size * shrink.fontScale } : {}) }),
    (p) => (shrink ? { ...p, lineMul: p.lineMul * (1 - shrink.lineReduction) } : p),
  );
  // 3. A layout engine without a document behind it: only `blockUnits` and the units' own drawing are used
  const view: WordView = at?.view ?? { mode: "print", markup: false, fieldCodes: false, paper: "light" };
  const lay = new WordLayout({ blocks: [], finalSection: DEFAULT_SECTION, footnotes: new Map(), endnotes: new Map(), comments: new Map(), warnings: new Map(), fonts: new Set(), sourceFormat: "docx" }, m, { view, maxPages: 1 }, at?.hyph);
  // Floats inside the box are positioned against a pseudo-section the size of the box
  const sec: SectionProps = { ...DEFAULT_SECTION, w: box.w, h: box.h, left: l, right: r, top: t, bottom: b };
  const place = (blks: readonly Block[], width: number): { sink: Sink; total: number; units: Unit[] } => {
    const units = lay.blockUnits(blks, width);
    const total = units.reduce((a, u) => a + u.h, 0);
    return { sink: { items: [], behind: [], links: [], runs: [], marks: [], comments: [], page: at?.page ?? 0, pages: at?.pages ?? 1, ...(at?.pageText !== undefined ? { pageText: at.pageText } : {}) }, total, units };
  };
  // 4. wrap="none": measure the longest line unbroken (left aligned so alignment cannot inflate it), then lay out that wide
  let width = innerW;
  if (!body.wrap) {
    const probe = place(restyled(content, (s) => s, (p) => ({ ...p, align: "left" })), 20000);
    for (const u of probe.units) u.draw(probe.sink, 0, 0);
    const widest = probe.sink.items.reduce((a, it) => (it.type === "text" ? Math.max(a, it.x + it.width) : a), 0);
    width = Math.max(innerW, Math.ceil(widest));
  }
  // 5. Stack the units from the anchored start; each unit draws itself and then its floating objects
  const { sink, total, units } = place(content, width);
  let y = t + (body.anchor === "ctr" ? (innerH - total) / 2 : body.anchor === "b" ? innerH - total : 0);
  for (const u of units) {
    u.draw(sink, l, y);
    for (const f of u.floats ?? []) drawFloat({ sec, sink }, f, l, y, m, view, at?.hyph);
    y += u.h;
  }
  // 6. Floats behind the text go first, then the text; the text layer and links come along
  return clipped({ items: [...sink.behind, ...sink.items], runs: sink.runs, links: sink.links }, body.clip ? box : undefined);
}

/** A result whose items are cut off at `box` (intersected with any clip they already have). */
function clipped(r: VectorResult, box: { readonly w: number; readonly h: number } | undefined): VectorResult {
  // No box: nothing is cut (shapes that grow to fit their text, frames)
  if (!box) return r;
  // Intersect with an inner clip (a text box inside a text box) so neither escapes
  const inter = (c: BoxPt | undefined): BoxPt => {
    if (!c) return { x: 0, y: 0, w: box.w, h: box.h };
    const x0 = Math.max(0, c.x), y0 = Math.max(0, c.y), x1 = Math.min(box.w, c.x + c.w), y1 = Math.min(box.h, c.y + c.h);
    return { x: x0, y: y0, w: Math.max(0, x1 - x0), h: Math.max(0, y1 - y0) };
  };
  return { ...r, items: r.items.map((it) => ({ ...it, clip: inter(it.clip) })) };
}

/** One box of a chain of linked text boxes: its size and text placement. */
export interface LinkedBox { readonly w: number; readonly h: number; readonly body: TextBody }

/**
 * The part of a linked text box chain's story that box `index` shows: the story is laid out at the first box's text
 * width and its lines are dealt out in order, each box taking what fits its height (the last one takes the rest).
 * Engine: $WORDCRAFT docx read.rs link_text_boxes, layout of linked TextBox stories. Reduced: later boxes keep the
 * first box's line width.
 */
export function layoutLinkedBox(blocks: readonly Block[], boxes: readonly LinkedBox[], index: number, m: Measurer, at: DrawAt | undefined): VectorResult {
  const first = boxes[0], mine = boxes[index];
  if (!first || !mine) return { items: [] };
  // 1. The whole story at the first box's text width
  const view: WordView = at?.view ?? { mode: "print", markup: false, fieldCodes: false, paper: "light" };
  const lay = new WordLayout({ blocks: [], finalSection: DEFAULT_SECTION, footnotes: new Map(), endnotes: new Map(), comments: new Map(), warnings: new Map(), fonts: new Set(), sourceFormat: "docx" }, m, { view, maxPages: 1 }, at?.hyph);
  const units = lay.blockUnits(blocks, Math.max(12, first.w - first.body.inset.l - first.body.inset.r));
  // 2. Deal the lines out: each box takes whole lines while they fit (at least one, so the chain always advances)
  let k = 0, from = 0, to = 0;
  for (let bi = 0; bi <= index && bi < boxes.length; bi++) {
    const b = boxes[bi]!, avail = b.h - b.body.inset.t - b.body.inset.b;
    from = k;
    if (bi === boxes.length - 1) k = units.length;
    else { let used = 0; while (k < units.length && (k === from || used + units[k]!.h <= avail + 0.01)) { used += units[k]!.h; k++; } }
    to = k;
  }
  // 3. Draw this box's lines from its top inset
  const sink: Sink = { items: [], behind: [], links: [], runs: [], marks: [], comments: [], page: at?.page ?? 0, pages: at?.pages ?? 1, ...(at?.pageText !== undefined ? { pageText: at.pageText } : {}) };
  let y = mine.body.inset.t;
  for (const u of units.slice(from, to)) { u.draw(sink, mine.body.inset.l, y); y += u.h; }
  return clipped({ items: [...sink.behind, ...sink.items], runs: sink.runs, links: sink.links }, mine.body.clip ? mine : undefined);
}

/**
 * Page borders: from the page edge (offsetFrom="page") or around the text area (offsetFrom="text"), each edge
 * at its distance. Drawn behind the page content. Engine: $WORDCRAFT layout::page::page_border_rules.
 */
function drawPageBorders(sink: Sink, sec: SectionProps, b: PageBorders): void {
  // Box corners: page edge inwards by the space, or the margins outwards by it
  const fromPage = b.offsetFrom === "page";
  const x0 = fromPage ? b.left?.space ?? 24 : sec.left - (b.left?.space ?? 4);
  const x1 = fromPage ? sec.w - (b.right?.space ?? 24) : sec.w - sec.right + (b.right?.space ?? 4);
  const y0 = fromPage ? b.top?.space ?? 24 : sec.top - (b.top?.space ?? 1);
  const y1 = fromPage ? sec.h - (b.bottom?.space ?? 24) : sec.h - sec.bottom + (b.bottom?.space ?? 1);
  // One rule per visible edge, behind everything else on the page
  const rule = (e: PageBorderEdge | undefined, xa: number, ya: number, xb: number, yb: number): void => { if (e) sink.behind.unshift({ type: "line", x1: xa, y1: ya, x2: xb, y2: yb, color: e.line.color, width: e.line.width }); };
  rule(b.top, x0, y0, x1, y0); rule(b.bottom, x0, y1, x1, y1); rule(b.left, x0, y0, x0, y1); rule(b.right, x1, y0, x1, y1);
}

/**
 * A text watermark stretched over its box (the shape's size, or half the page across), centred on the text area and
 * turned 45° when diagonal; drawn behind the page content. Engine: $WORDCRAFT render draw_watermark, Watermark::frame.
 */
function drawWatermark(sink: Sink, sec: SectionProps, wm: Watermark, m: Measurer): void {
  // Box: the stored size, else half the page width (or diagonal) with a height from the character count
  const across = wm.diagonal ? Math.hypot(sec.w, sec.h) : sec.w;
  const bw = wm.size?.[0] ?? Math.min(2000, Math.max(36, across * 0.5));
  const bh = wm.size?.[1] ?? Math.min(400, Math.max(12, bw / (0.55 * Math.max(1, [...wm.text].length))));
  // Font size = box height; the text is stretched horizontally to the box width
  const font: FontSpec = { family: wm.font, size: Math.min(2000, bh), bold: false, italic: false };
  const raw = m.measure(wm.text, font), v = m.vertical(font);
  if (raw <= 0) return;
  const cx = sec.left + (sec.w - sec.left - sec.right) / 2, cy = sec.top + (sec.h - sec.top - sec.bottom) / 2;
  // Baseline: the em's foot on the box bottom (descent above it), the box centred on (cx, cy)
  const alpha = Math.round(wm.opacity * 255).toString(16).padStart(2, "0");
  sink.behind.unshift({
    type: "text", x: cx - bw / 2, y: cy + bh / 2 - (v.descent / Math.max(1, v.ascent + v.descent)) * bh, text: wm.text, font, color: `${wm.color}${alpha}`,
    width: raw, stretch: bw / raw, ...(wm.diagonal ? { rotate: -45, origin: { x: cx, y: cy } } : {}),
  });
}

/** Comment balloons in the right margin (markup view); a narrow margin gets a marker instead. */
function drawBalloons(sink: Sink, model: WordModel, sec: SectionProps, m: Measurer): void {
  let nextY = 0;
  // One balloon per comment on the page, stacked so they never overlap
  for (const c of sink.comments) {
    const com = model.comments.get(c.id);
    if (!com) continue;
    // Balloon column inside the right margin; a margin narrower than 48 pt only gets a marker
    const bx = sec.w - sec.right + 6, bw = sec.right - 12;
    if (bw < 48) { sink.items.push({ type: "rect", x: sec.w - sec.right + 2, y: c.y, w: 4, h: 10, fill: INS_COLOR }); continue; }
    // Wrap the comment into the balloon width (7 pt text), at most 6 lines
    const font: FontSpec = { family: "Calibri", size: 7, bold: false, italic: false };
    const words = `${com.author ? `${com.author}: ` : ""}${com.text}`.split(/\s+/);
    const lines: string[] = [];
    let cur = "";
    for (const w of words) { const t = cur ? `${cur} ${w}` : w; if (m.measure(t, font) > bw - 6 && cur) { lines.push(cur); cur = w; } else cur = t; }
    if (cur) lines.push(cur);
    const shown = lines.slice(0, 6);
    // Placed level with the commented line, or below the previous balloon
    const y = Math.max(c.y, nextY), h = shown.length * 8.5 + 4;
    sink.items.push({ type: "rect", x: bx, y, w: bw, h, fill: "#fdf0f2", stroke: INS_COLOR, strokeWidth: 0.5 });
    shown.forEach((t, k) => sink.items.push({ type: "text", x: bx + 3, y: y + 9 + k * 8.5, text: t, font, color: "#333333", width: m.measure(t, font) }));
    nextY = y + h + 4;
  }
}

/** Primitives for one border line: double lines as two thin rules, dashed and dotted ones dashed. */
function borderItems(b: BorderLine, x1: number, y1: number, x2: number, y2: number): SceneItem[] {
  if (b.style !== "double") return [{ type: "line", x1, y1, x2, y2, color: b.color, width: b.width, ...(b.style ? { dash: true } : {}) }];
  // Two rules a line width apart, offset across the line's direction
  const vertical = x1 === x2, d = Math.max(0.75, b.width);
  const w = Math.max(0.25, b.width / 2);
  return [-d, d].map((o): SceneItem => (vertical ? { type: "line", x1: x1 + o, y1, x2: x2 + o, y2, color: b.color, width: w } : { type: "line", x1, y1: y1 + o, x2, y2: y2 + o, color: b.color, width: w }));
}

/** Two run styles that look the same (adjacent runs Word split for bookkeeping, such as revision ids). */
function sameStyle(a: RunStyle, b: RunStyle): boolean {
  if (a === b) return true;
  const ka = Object.keys(a) as (keyof RunStyle)[], kb = Object.keys(b);
  return ka.length === kb.length && ka.every((k) => a[k] === b[k]);
}

/**
 * Words that continue the previous word with no space between (a formatting change inside a word) never break there:
 * pieces with the same look are merged into one word (so hyphenation sees all of it), others are glued to it. A soft
 * hyphen between them keeps the break allowed.
 */
function joinWords(atoms: Atom[], width: (text: string, a: Extract<Atom, { k: "word" }>) => number): Atom[] {
  const out: Atom[] = [];
  for (const a of atoms) {
    const prev = out[out.length - 1];
    // Only a word directly after a word, with no soft hyphen between them, joins
    if (a.k !== "word" || prev?.k !== "word" || a.glue || prev.softAfter || a.field || prev.field) { out.push(a); continue; }
    if (sameStyle(a.style, prev.style) && a.link === prev.link && !prev.glue) {
      // Same look: one word; soft hyphen offsets of the second piece shift by the first piece's length
      const text = prev.text + a.text, soft = [...(prev.soft ?? []), ...(a.soft ?? []).map((k) => k + prev.text.length)];
      const { soft: _s, softAfter: _a, ...rest } = prev;
      out[out.length - 1] = { ...rest, text, w: width(text, prev), ...(soft.length ? { soft } : {}), ...(a.softAfter ? { softAfter: true } : {}) };
    } else out.push({ ...a, glue: true });
  }
  return out;
}
