// Word layout: blocks -> line units -> pages. Greedy line breaking with an injectable text measurer.

import type { FontSpec, LinkRef, Scene, SceneItem, TextMeasurer, TextRun } from "@viewdocs/core";
import type { Block, Inline, Para, RunStyle, SectionProps, Table } from "./model.js";

export interface PageResult { scene: Scene; links: LinkRef[]; runs: TextRun[] }
export interface Heading { title: string; level: number; page: number }
export interface LayoutResult { pages: PageResult[]; headings: Heading[]; anchors: Map<string, number>; truncated: boolean }

interface Sink { items: SceneItem[]; links: LinkRef[]; runs: TextRun[]; marks: string[] }

interface Unit {
  h: number;
  keepNext: boolean;
  breakBefore: boolean;
  breakAfter: boolean;
  marks: string[];
  heading?: { title: string; level: number };
  draw(sink: Sink, x: number, y: number): void;
}

type Atom =
  | { k: "word"; text: string; w: number; style: RunStyle; link?: string }
  | { k: "space"; text: string; w: number; style: RunStyle; link?: string }
  | { k: "tab"; style: RunStyle }
  | { k: "br"; page: boolean }
  | { k: "image"; w: number; h: number; mime: string; bytes: Uint8Array; link?: string };

interface Placed { x: number; atom: Atom; w: number }
interface Line { placed: Placed[]; width: number; ascent: number; descent: number; endsWithBreak: boolean; hasImage: boolean; maxSize: number; breakAfter: boolean }

const LINK_COLOR = "#0563c1";
const fontOf = (s: RunStyle): FontSpec => ({ family: s.font, size: s.vert ? s.size * 0.65 : s.size, bold: s.bold, italic: s.italic });

function paragraphText(p: Para): string {
  return p.inlines.map((i) => (i.t === "text" ? i.text : i.t === "tab" ? " " : "")).join("").replace(/\s+/g, " ").trim();
}

function toAtoms(p: Para, m: TextMeasurer, maxWidth: number): Atom[] {
  const atoms: Atom[] = [];
  const first = p.inlines.find((i): i is Extract<Inline, { t: "text" }> => i.t === "text");
  if (p.props.label) {
    const st = first?.style ?? { font: "Calibri", size: 11, bold: false, italic: false, underline: false, strike: false, caps: false };
    const plain = { ...st, underline: false, strike: false };
    atoms.push({ k: "word", text: p.props.label, w: m.measure(p.props.label, fontOf(plain)), style: plain });
    atoms.push({ k: "tab", style: plain });
  }
  for (const i of p.inlines) {
    if (i.t === "text") {
      const text = i.style.caps ? i.text.toUpperCase() : i.text;
      for (const part of text.split(/(\s+)/)) {
        if (part === "") continue;
        const space = /^\s+$/.test(part);
        const t = space ? " ".repeat(Math.min(part.length, 8)) : part;
        atoms.push({ k: space ? "space" : "word", text: t, w: m.measure(t, fontOf(i.style)), style: i.style, link: i.link });
      }
    } else if (i.t === "tab") atoms.push({ k: "tab", style: i.style });
    else if (i.t === "br") atoms.push({ k: "br", page: i.kind !== "line" });
    else {
      let { w, h } = i;
      const s = Math.min(1, maxWidth / w);
      w *= s; h *= s;
      atoms.push({ k: "image", w, h, mime: i.mime, bytes: i.bytes, link: i.link });
    }
  }
  return atoms;
}

function breakLines(p: Para, atoms: Atom[], width: number, m: TextMeasurer): Line[] {
  const props = p.props;
  const lines: Line[] = [];
  const stops = [...props.tabs, ...(props.firstLine < 0 ? [props.left] : [])].sort((a, b) => a - b);
  let cur: Placed[] = [];
  let x = props.left + props.firstLine;
  const limit = () => width - props.right;
  const defaultSize = (first: Atom | undefined) => (first && "style" in first ? first.style.size : 11);

  const finish = (endsWithBreak: boolean, breakAfter = false) => {
    while (cur.length && cur[cur.length - 1]!.atom.k === "space") cur.pop();
    const last = cur[cur.length - 1];
    const w = last ? last.x + last.w : 0;
    let maxSize = 0, imgH = 0;
    for (const pl of cur) {
      if (pl.atom.k === "image") imgH = Math.max(imgH, pl.atom.h);
      else if ("style" in pl.atom) maxSize = Math.max(maxSize, pl.atom.style.vert ? pl.atom.style.size * 0.65 : pl.atom.style.size);
    }
    if (maxSize === 0) maxSize = defaultSize(atoms[0]);
    lines.push({ placed: cur, width: w, ascent: Math.max(maxSize * 0.95, imgH), descent: maxSize * 0.25, endsWithBreak, hasImage: imgH > 0, maxSize, breakAfter });
    cur = [];
    x = props.left;
  };

  const put = (atom: Atom, w: number) => { cur.push({ x, atom, w }); x += w; };

  for (const a of atoms) {
    if (a.k === "br") { finish(true, a.page); continue; }
    if (a.k === "tab") {
      const next = stops.find((s) => s > x + 0.5) ?? (Math.floor(x / 36) + 1) * 36;
      put(a, Math.max(0, Math.min(next, limit()) - x));
      continue;
    }
    if (a.k === "space") {
      if (cur.length === 0) continue; // spaces at the start of a wrapped line are dropped
      put(a, a.w);
      continue;
    }
    const w = a.w;
    if (x + w > limit() + 0.01 && cur.some((c) => c.atom.k !== "space")) finish(false);
    if (a.k === "word" && x + a.w > limit() + 0.01 && width - props.right - props.left > 8) {
      // A single word wider than the line: split it by characters.
      let rest = a.text;
      while (rest.length) {
        let n = 1;
        while (n < rest.length && x + m.measure(rest.slice(0, n + 1), fontOf(a.style)) <= limit()) n++;
        const piece = rest.slice(0, n);
        put({ ...a, text: piece, w: m.measure(piece, fontOf(a.style)) }, m.measure(piece, fontOf(a.style)));
        rest = rest.slice(n);
        if (rest.length) finish(false);
      }
      continue;
    }
    put(a, w);
  }
  finish(false);
  return lines;
}

function lineHeight(p: Para, l: Line): number {
  const natural = l.ascent + l.descent;
  const props = p.props;
  if (l.hasImage) return natural;
  if (props.lineExact !== undefined) return props.lineExact;
  if (props.lineAtLeast !== undefined) return Math.max(natural * 1.0, props.lineAtLeast);
  return l.maxSize * 1.2 * props.lineMul;
}

function paraUnits(p: Para, width: number, m: TextMeasurer): Unit[] {
  const props = p.props;
  const atoms = toAtoms(p, m, Math.max(24, width - props.left - props.right));
  const lines = breakLines(p, atoms, width, m);
  const units: Unit[] = [];
  const text = paragraphText(p);

  lines.forEach((line, idx) => {
    const isFirst = idx === 0, isLast = idx === lines.length - 1;
    const lh = lineHeight(p, line);
    const before = isFirst ? props.before : 0, after = isLast ? props.after : 0;
    const avail = width - props.left - props.right;
    let shift = 0, extra = 0;
    if (props.align === "center") shift = (avail - (line.width - props.left)) / 2;
    else if (props.align === "right") shift = avail - (line.width - props.left);
    else if (props.align === "justify" && !isLast && !line.endsWithBreak) {
      const spaces = line.placed.filter((pl, i) => pl.atom.k === "space" && i > 0 && i < line.placed.length - 1).length;
      const free = width - props.right - line.width;
      if (spaces > 0 && free > 0) extra = free / spaces;
    }
    units.push({
      h: before + lh + after,
      keepNext: props.keepNext,
      breakBefore: isFirst && props.pageBreakBefore,
      breakAfter: line.breakAfter,
      marks: isFirst ? p.bookmarks : [],
      heading: isFirst && props.heading && text ? { title: text, level: props.heading } : undefined,
      draw(sink, x0, y0) {
        const top = y0 + before;
        for (const nm of (isFirst ? p.bookmarks : [])) sink.marks.push(nm);
        if (props.shade) sink.items.push({ type: "rect", x: x0 + props.left, y: y0, w: avail, h: before + lh + after, fill: props.shade });
        const baseline = top + (lh - (line.ascent + line.descent)) / 2 + line.ascent;
        let spaceSeen = 0;
        const xs: number[] = [];
        for (let i = 0; i < line.placed.length; i++) {
          const pl = line.placed[i]!;
          if (pl.atom.k === "space" && i > 0) spaceSeen++;
          xs.push(pl.x + shift + (extra ? extra * spaceSeen : 0));
        }
        // Merge adjacent atoms of the same style into one text item.
        let i = 0;
        const lineText: string[] = [];
        let minX = Infinity, maxX = -Infinity;
        while (i < line.placed.length) {
          const pl = line.placed[i]!;
          const a = pl.atom;
          const px = x0 + xs[i]!;
          minX = Math.min(minX, px); maxX = Math.max(maxX, px + pl.w);
          if (a.k === "image") {
            sink.items.push({ type: "image", x: px, y: baseline - a.h, w: a.w, h: a.h, mime: a.mime, bytes: a.bytes });
            if (a.link) sink.links.push(linkRef(a.link, { x: px, y: top, w: a.w, h: lh }));
            i++; continue;
          }
          if (a.k === "tab" || a.k === "br") { lineText.push(a.k === "tab" ? " " : ""); i++; continue; }
          let j = i, text = "", w = 0;
          while (j < line.placed.length) {
            const b = line.placed[j]!.atom;
            if (b.k === "tab" || b.k === "br" || b.k === "image" || b.style !== a.style || b.link !== a.link) break;
            if (j > i && Math.abs(xs[j]! - (xs[j - 1]! + line.placed[j - 1]!.w)) > 0.01) break;
            text += b.text; w += line.placed[j]!.w; j++;
          }
          const st = a.style;
          const f = fontOf(st);
          const color = st.color ?? (a.link ? LINK_COLOR : "#000000");
          if (st.highlight) sink.items.push({ type: "rect", x: px, y: top, w, h: lh, fill: st.highlight });
          const dy = st.vert === "sup" ? -st.size * 0.35 : st.vert === "sub" ? st.size * 0.15 : 0;
          sink.items.push({ type: "text", x: px, y: baseline + dy, text, font: f, color, width: w, underline: st.underline || (!!a.link && st.color === undefined), strike: st.strike });
          if (a.link) sink.links.push(linkRef(a.link, { x: px, y: top, w, h: lh }));
          lineText.push(text);
          maxX = Math.max(maxX, px + w);
          i = j;
        }
        const joined = lineText.join("");
        if (joined.trim() && isFinite(minX)) sink.runs.push({ rect: { x: minX, y: top, w: Math.max(0, maxX - minX), h: lh }, text: joined });
      },
    });
  });
  return units;
}

function linkRef(link: string, rect: LinkRef["rect"]): LinkRef {
  return link.startsWith("#") ? { rect, kind: "internal", target: link } : { rect, kind: "url", target: link };
}

const CELL_PAD_X = 5.4, CELL_PAD_Y = 2;

function tableUnits(t: Table, width: number, m: TextMeasurer, depth: number): Unit[] {
  const total = t.grid.reduce((a, b) => a + b, 0) || 1;
  const scale = total > width ? width / total : 1;
  const grid = t.grid.map((g) => g * scale);
  const units: Unit[] = [];
  for (const row of t.rows) {
    let col = 0;
    const cells = row.cells.map((c) => {
      const x = grid.slice(0, col).reduce((a, b) => a + b, 0);
      const w = grid.slice(col, col + c.span).reduce((a, b) => a + b, 0) || grid[col] || 72;
      col += c.span;
      const inner = c.vmerge === "cont" ? [] : blockUnits(c.blocks, Math.max(12, w - CELL_PAD_X * 2), m, depth + 1);
      const h = inner.reduce((a, u) => a + u.h, 0) + CELL_PAD_Y * 2;
      return { c, x, w, inner, h };
    });
    const rowH = Math.max(14, ...cells.map((c) => c.h));
    units.push({
      h: rowH, keepNext: false, breakBefore: false, breakAfter: false, marks: [],
      draw(sink, x0, y0) {
        for (const cell of cells) {
          if (cell.c.shade) sink.items.push({ type: "rect", x: x0 + cell.x, y: y0, w: cell.w, h: rowH, fill: cell.c.shade });
          if (cell.c.borders) sink.items.push({ type: "rect", x: x0 + cell.x, y: y0, w: cell.w, h: rowH, stroke: "#000000", strokeWidth: 0.5 });
          let y = y0 + CELL_PAD_Y;
          for (const u of cell.inner) { u.draw(sink, x0 + cell.x + CELL_PAD_X, y); y += u.h; }
        }
      },
    });
  }
  return units;
}

function blockUnits(blocks: Block[], width: number, m: TextMeasurer, depth = 0): Unit[] {
  const out: Unit[] = [];
  for (const b of blocks) {
    if (b.t === "p") out.push(...paraUnits(b, width, m));
    else if (depth < 6) out.push(...tableUnits(b, width, m, depth));
  }
  return out;
}

export function layoutDocument(model: { blocks: Block[]; finalSection: SectionProps }, m: TextMeasurer, maxPages: number): LayoutResult {
  // Section properties apply to the blocks up to and including the paragraph that carries them.
  const secOf: SectionProps[] = new Array(model.blocks.length);
  let start = 0;
  model.blocks.forEach((b, i) => {
    if (b.t === "p" && b.sectionEnd) { for (let k = start; k <= i; k++) secOf[k] = b.sectionEnd; start = i + 1; }
  });
  for (let k = start; k < model.blocks.length; k++) secOf[k] = model.finalSection;

  const flat: { u: Unit; sec: SectionProps }[] = [];
  model.blocks.forEach((b, i) => {
    const sec = secOf[i]!;
    for (const u of blockUnits([b], sec.w - sec.left - sec.right, m)) flat.push({ u, sec });
  });
  if (flat.length === 0) flat.push({ u: { h: 0, keepNext: false, breakBefore: false, breakAfter: false, marks: [], draw() {} }, sec: model.finalSection });

  const pages: { sec: SectionProps; sink: Sink }[] = [];
  const headings: Heading[] = [];
  const anchors = new Map<string, number>();
  let y = 0;
  let forceBreak = false;
  let truncated = false;

  const newPage = (sec: SectionProps) => {
    pages.push({ sec, sink: { items: [], links: [], runs: [], marks: [] } });
    y = sec.top;
  };

  for (let i = 0; i < flat.length; i++) {
    const { u, sec } = flat[i]!;
    let page = pages[pages.length - 1];
    const sameSec = page?.sec === sec;
    const contOk = !!page && sec.continuous && page.sec.w === sec.w && page.sec.h === sec.h;
    const bottom = (page ? page.sec : sec).h - (page ? page.sec : sec).bottom;
    if (!page || (!sameSec && !contOk) || forceBreak || (u.breakBefore && y > sec.top + 0.5)) {
      if (pages.length >= maxPages) { truncated = true; break; }
      newPage(sec); page = pages[pages.length - 1]!;
    } else if (y + u.h > bottom + 0.01 && y > page.sec.top + 0.5) {
      if (pages.length >= maxPages) { truncated = true; break; }
      newPage(page.sec); page = pages[pages.length - 1]!;
    } else if (u.keepNext && flat[i + 1] && y + u.h + flat[i + 1]!.u.h > bottom && y > page.sec.top + 0.5 && flat[i + 1]!.sec === sec) {
      if (pages.length >= maxPages) { truncated = true; break; }
      newPage(page.sec); page = pages[pages.length - 1]!;
    }
    forceBreak = false;
    const idx = pages.length - 1;
    u.draw(page.sink, page.sec.left, y);
    for (const nm of page.sink.marks.splice(0)) if (!anchors.has(nm)) anchors.set(nm, idx);
    if (u.heading) headings.push({ ...u.heading, page: idx });
    y += u.h;
    if (u.breakAfter) forceBreak = true;
  }

  const results: PageResult[] = pages.map((p) => ({
    scene: { width: p.sec.w, height: p.sec.h, background: "#ffffff", items: p.sink.items },
    links: p.sink.links.map((l) => {
      if (l.kind === "internal" && l.target.startsWith("#")) {
        const pg = anchors.get(l.target.slice(1));
        if (pg !== undefined) return { ...l, target: `page:${pg}` };
      }
      return l;
    }),
    runs: p.sink.runs,
  }));
  return { pages: results, headings, anchors, truncated };
}
