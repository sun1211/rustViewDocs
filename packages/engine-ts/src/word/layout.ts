// Word layout: blocks -> line units -> pages. Greedy line breaking with an injectable text measurer.

import type { FontSpec, LinkRef, Scene, SceneItem, TextMeasurer, TextRun } from "@viewdocs/core";
import type { Block, Inline, Para, RunStyle, SectionProps, Table } from "./model.js";

export interface PageResult { scene: Scene; links: LinkRef[]; runs: TextRun[] }
export interface Heading { title: string; level: number; page: number }
export interface LayoutResult { pages: PageResult[]; headings: Heading[]; anchors: Map<string, number>; truncated: boolean }

interface Sink { items: SceneItem[]; links: LinkRef[]; runs: TextRun[]; marks: string[]; page?: number; pages?: number }

interface Unit {
  h: number;
  keepNext: boolean;
  breakBefore: boolean;
  breakAfter: boolean;
  marks: string[];
  heading?: { title: string; level: number };
  /** Footnote numbers referenced from this unit; their bodies are placed at the page bottom. */
  fn?: number[];
  draw(sink: Sink, x: number, y: number): void;
}

type Atom =
  | { k: "word"; text: string; w: number; style: RunStyle; link?: string; field?: "page" | "pages"; fn?: number }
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
  // The label takes its look from the first text run
  const first = p.inlines.find((i): i is Extract<Inline, { t: "text" }> => i.t === "text");
  // List paragraphs start with their number/bullet followed by a tab to the text indent
  if (p.props.label) {
    const st = first?.style ?? { font: "Calibri", size: 11, bold: false, italic: false, underline: false, strike: false, caps: false };
    const plain = { ...st, underline: false, strike: false };
    atoms.push({ k: "word", text: p.props.label, w: m.measure(p.props.label, fontOf(plain)), style: plain });
    atoms.push({ k: "tab", style: plain });
  }
  for (const i of p.inlines) {
    if (i.t === "text") {
      // Caps are applied at layout time so measuring matches drawing
      const text = i.style.caps ? i.text.toUpperCase() : i.text;
      // Split into words and whitespace; each becomes an atom the line breaker can place
      for (const part of text.split(/(\s+)/)) {
        if (part === "") continue;
        // Runs of spaces collapse to at most 8 so a hostile document cannot create huge atoms
        const space = /^\s+$/.test(part);
        const t = space ? " ".repeat(Math.min(part.length, 8)) : part;
        atoms.push({ k: space ? "space" : "word", text: t, w: m.measure(t, fontOf(i.style)), style: i.style, link: i.link });
      }
    } else if (i.t === "field") atoms.push({ k: "word", text: "0", w: m.measure("00", fontOf(i.style)), style: i.style, field: i.kind });
    else if (i.t === "fnref") atoms.push({ k: "word", text: String(i.num), w: m.measure(String(i.num), fontOf(i.style)), style: i.style, fn: i.num });
    else if (i.t === "tab") atoms.push({ k: "tab", style: i.style });
    else if (i.t === "br") atoms.push({ k: "br", page: i.kind !== "line" });
    else {
      let { w, h } = i;
      // Images wider than the text area are scaled down proportionally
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
  // Tab stops: custom ones plus the hanging-indent position for list labels
  const stops = [...props.tabs, ...(props.firstLine < 0 ? [props.left] : [])].sort((a, b) => a - b);
  let cur: Placed[] = [];
  // First line starts at left indent + first-line (or hanging) offset
  let x = props.left + props.firstLine;
  const limit = () => width - props.right;
  const defaultSize = (first: Atom | undefined) => (first && "style" in first ? first.style.size : 11);

  // Close the current line: drop trailing spaces, then measure width and height
  const finish = (endsWithBreak: boolean, breakAfter = false) => {
    while (cur.length && cur[cur.length - 1]!.atom.k === "space") cur.pop();
    const last = cur[cur.length - 1];
    const w = last ? last.x + last.w : 0;
    // Line height is driven by the largest font (or inline image) on the line
    let maxSize = 0, imgH = 0;
    for (const pl of cur) {
      if (pl.atom.k === "image") imgH = Math.max(imgH, pl.atom.h);
      else if ("style" in pl.atom) maxSize = Math.max(maxSize, pl.atom.style.vert ? pl.atom.style.size * 0.65 : pl.atom.style.size);
    }
    if (maxSize === 0) maxSize = defaultSize(atoms[0]);
    // Ascent/descent split: text sits on a baseline near the top, images sit on it
    lines.push({ placed: cur, width: w, ascent: Math.max(maxSize * 0.95, imgH), descent: maxSize * 0.25, endsWithBreak, hasImage: imgH > 0, maxSize, breakAfter });
    cur = [];
    x = props.left;
  };

  // Place an atom at the running x and advance
  const put = (atom: Atom, w: number) => { cur.push({ x, atom, w }); x += w; };

  for (const a of atoms) {
    // An explicit line or page break ends the line immediately
    if (a.k === "br") { finish(true, a.page); continue; }
    // Jump to the next tab stop (custom, then every 36 pt), never past the right edge
    if (a.k === "tab") {
      const next = stops.find((s) => s > x + 0.5) ?? (Math.floor(x / 36) + 1) * 36;
      put(a, Math.max(0, Math.min(next, limit()) - x));
      continue;
    }
    if (a.k === "space") {
      // Spaces at the start of a wrapped line are dropped
      if (cur.length === 0) continue; // spaces at the start of a wrapped line are dropped
      put(a, a.w);
      continue;
    }
    const w = a.w;
    // Greedy wrap: if the word does not fit and the line already has content, start a new line
    if (x + w > limit() + 0.01 && cur.some((c) => c.atom.k !== "space")) finish(false);
    // A single word wider than the whole line is broken by characters
    if (a.k === "word" && x + a.w > limit() + 0.01 && width - props.right - props.left > 8) {
      // A single word wider than the line: split it by characters.
      let rest = a.text;
      // Find the longest prefix that still fits, place it, continue on the next line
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
  // Natural height of the line before spacing rules
  const natural = l.ascent + l.descent;
  const props = p.props;
  // Lines with images ignore proportional spacing so pictures are not stretched apart
  if (l.hasImage) return natural;
  // Exact spacing fixes the height regardless of content
  if (props.lineExact !== undefined) return props.lineExact;
  if (props.lineAtLeast !== undefined) return Math.max(natural * 1.0, props.lineAtLeast);
  // Proportional spacing: 1.2 x font size is the single-line height
  return l.maxSize * 1.2 * props.lineMul;
}

function paraUnits(p: Para, width: number, m: TextMeasurer): Unit[] {
  const props = p.props;
  // 1. Flatten inlines into atoms (words, spaces, tabs, breaks, images)
  const atoms = toAtoms(p, m, Math.max(24, width - props.left - props.right));
  // 2. Greedy line breaking into the available width
  const lines = breakLines(p, atoms, width, m);
  const units: Unit[] = [];
  const text = paragraphText(p);

  // 3. Each line becomes one page-flow unit so paragraphs can split across pages
  lines.forEach((line, idx) => {
    const isFirst = idx === 0, isLast = idx === lines.length - 1;
    // Line height, plus paragraph spacing on the first and last line
    const lh = lineHeight(p, line);
    const before = isFirst ? props.before : 0, after = isLast ? props.after : 0;
    const avail = width - props.left - props.right;
    let shift = 0, extra = 0;
    // Alignment: shift of the whole line inside the available width
    if (props.align === "center") shift = (avail - (line.width - props.left)) / 2;
    else if (props.align === "right") shift = avail - (line.width - props.left);
    // Justify: spread the free space over the gaps, except on the last line or before a forced break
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
      // Footnote numbers referenced on this line; their bodies must fit on the same page
      fn: line.placed.flatMap((pl) => (pl.atom.k === "word" && pl.atom.fn ? [pl.atom.fn] : [])),
      heading: isFirst && props.heading && text ? { title: text, level: props.heading } : undefined,
      // Draw: shading, then text runs, images and link rectangles at the page position given by the paginator
      draw(sink, x0, y0) {
        const top = y0 + before;
        for (const nm of (isFirst ? p.bookmarks : [])) sink.marks.push(nm);
        // Paragraph shading sits behind the text
        if (props.shade) sink.items.push({ type: "rect", x: x0 + props.left, y: y0, w: avail, h: before + lh + after, fill: props.shade });
        // Baseline = line top + half the leading + ascent
        const baseline = top + (lh - (line.ascent + line.descent)) / 2 + line.ascent;
        let spaceSeen = 0;
        const xs: number[] = [];
        // Final x of each atom (justify adds an equal share of extra space after every gap)
        for (let i = 0; i < line.placed.length; i++) {
          const pl = line.placed[i]!;
          if (pl.atom.k === "space" && i > 0) spaceSeen++;
          xs.push(pl.x + shift + (extra ? extra * spaceSeen : 0));
        }
        // Merge adjacent atoms of the same style into one text item.
        let i = 0;
        const lineText: string[] = [];
        let minX = Infinity, maxX = -Infinity;
        // Walk atoms left to right
        while (i < line.placed.length) {
          const pl = line.placed[i]!;
          const a = pl.atom;
          const px = x0 + xs[i]!;
          minX = Math.min(minX, px); maxX = Math.max(maxX, px + pl.w);
          // Inline image: bottom edge sits on the baseline
          if (a.k === "image") {
            sink.items.push({ type: "image", x: px, y: baseline - a.h, w: a.w, h: a.h, mime: a.mime, bytes: a.bytes });
            if (a.link) sink.links.push(linkRef(a.link, { x: px, y: top, w: a.w, h: lh }));
            i++; continue;
          }
          if (a.k === "tab" || a.k === "br") { lineText.push(a.k === "tab" ? " " : ""); i++; continue; }
          let j = i, text = "", w = 0;
          // Merge neighbouring atoms with the same style and link into one text item (fewer, longer runs)
          while (j < line.placed.length) {
            const b = line.placed[j]!.atom;
            if (b.k === "tab" || b.k === "br" || b.k === "image" || b.style !== a.style || b.link !== a.link) break;
            if (b.k === "word" && (b.field || b.fn) && j > i) break;
            if (a.k === "word" && (a.field || a.fn) && j > i) break;
            if (j > i && Math.abs(xs[j]! - (xs[j - 1]! + line.placed[j - 1]!.w)) > 0.01) break;
            text += b.text; w += line.placed[j]!.w; j++;
          }
          // Page-number fields are filled in at draw time (page count is known only after pagination)
          if (a.k === "word" && a.field) text = String(a.field === "page" ? (sink.page ?? 0) + 1 : sink.pages ?? 1);
          const st = a.style;
          const f = fontOf(st);
          // Links default to blue and underline unless the author styled them
          const color = st.color ?? (a.link ? LINK_COLOR : "#000000");
          if (st.highlight) sink.items.push({ type: "rect", x: px, y: top, w, h: lh, fill: st.highlight });
          // Superscript/subscript shift the baseline
          const dy = st.vert === "sup" ? -st.size * 0.35 : st.vert === "sub" ? st.size * 0.15 : 0;
          sink.items.push({ type: "text", x: px, y: baseline + dy, text, font: f, color, width: w, underline: st.underline || (!!a.link && st.color === undefined), strike: st.strike });
          if (a.link) sink.links.push(linkRef(a.link, { x: px, y: top, w, h: lh }));
          lineText.push(text);
          maxX = Math.max(maxX, px + w);
          i = j;
        }
        const joined = lineText.join("");
        // One text run per line for selection and search (whitespace-only lines are skipped)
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
  // Table width: scale columns down if the grid is wider than the text area
  const total = t.grid.reduce((a, b) => a + b, 0) || 1;
  const scale = total > width ? width / total : 1;
  const grid = t.grid.map((g) => g * scale);
  const units: Unit[] = [];
  // Each row is one unbreakable unit; cell content is laid out first to learn the row height
  for (const row of t.rows) {
    let col = 0;
    const cells = row.cells.map((c) => {
      // Column offset = sum of the widths before this cell's first column
      const x = grid.slice(0, col).reduce((a, b) => a + b, 0);
      const w = grid.slice(col, col + c.span).reduce((a, b) => a + b, 0) || grid[col] || 72;
      col += c.span;
      // Continuation cells of a vertical merge draw no content
      const inner = c.vmerge === "cont" ? [] : blockUnits(c.blocks, Math.max(12, w - CELL_PAD_X * 2), m, depth + 1);
      const h = inner.reduce((a, u) => a + u.h, 0) + CELL_PAD_Y * 2;
      return { c, x, w, inner, h };
    });
    // Row height = tallest cell (minimum 14 pt)
    const rowH = Math.max(14, ...cells.map((c) => c.h));
    units.push({
      h: rowH, keepNext: false, breakBefore: false, breakAfter: false, marks: [],
      draw(sink, x0, y0) {
        for (const cell of cells) {
          // Cell shading, then borders, then the stacked content units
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
  // Paragraphs expand into line units; tables into row units (nesting depth is capped)
  for (const b of blocks) {
    if (b.t === "p") out.push(...paraUnits(b, width, m));
    else if (depth < 6) out.push(...tableUnits(b, width, m, depth));
  }
  return out;
}

export function layoutDocument(model: { blocks: Block[]; finalSection: SectionProps; footnotes?: Map<number, Block[]> }, m: TextMeasurer, maxPages: number): LayoutResult {
  // Section properties apply to the blocks up to and including the paragraph that carries them.
  // 1. Map every block to its section (a section's properties sit on its last paragraph)
  const secOf: SectionProps[] = new Array(model.blocks.length);
  let start = 0;
  model.blocks.forEach((b, i) => {
    if (b.t === "p" && b.sectionEnd) { for (let k = start; k <= i; k++) secOf[k] = b.sectionEnd; start = i + 1; }
  });
  for (let k = start; k < model.blocks.length; k++) secOf[k] = model.finalSection;

  // 2. Lay out every block into units at its section's width
  const flat: { u: Unit; sec: SectionProps }[] = [];
  model.blocks.forEach((b, i) => {
    const sec = secOf[i]!;
    for (const u of blockUnits([b], sec.w - sec.left - sec.right, m)) flat.push({ u, sec });
  });
  if (flat.length === 0) flat.push({ u: { h: 0, keepNext: false, breakBefore: false, breakAfter: false, marks: [], draw() {} }, sec: model.finalSection });

  // 3. Paginate: a page keeps its section, drawing sink and footnote reservation
  interface Pg { sec: SectionProps; sink: Sink; foot: { nums: number[]; h: number } }
  const pages: Pg[] = [];
  const headings: Heading[] = [];
  const anchors = new Map<string, number>();
  let y = 0;
  let forceBreak = false;
  let truncated = false;

  const fnCache = new Map<number, Unit[]>();
  // Footnote bodies are laid out once and reused when drawn at the bottom of a page
  const fnUnits = (num: number, sec: SectionProps): Unit[] => {
    let u = fnCache.get(num);
    if (!u) { u = blockUnits(model.footnotes?.get(num) ?? [], sec.w - sec.left - sec.right, m); fnCache.set(num, u); }
    return u;
  };
  const fnHeight = (nums: number[], sec: SectionProps) => nums.reduce((a, n) => a + fnUnits(n, sec).reduce((x, u) => x + u.h, 0), 0);
  const SEP = 10;

  const newPage = (sec: SectionProps) => {
    pages.push({ sec, sink: { items: [], links: [], runs: [], marks: [] }, foot: { nums: [], h: 0 } });
    y = sec.top;
  };
  // Extra footnote height this unit would add to the page (separator counted once).
  // Footnotes referenced by a unit must fit on the same page: reserve their height (plus one separator)
  const extraFor = (pg: Pg, u: Unit) => {
    const fresh = (u.fn ?? []).filter((n) => !pg.foot.nums.includes(n) && model.footnotes?.has(n));
    return { fresh, h: fnHeight(fresh, pg.sec) + (fresh.length && pg.foot.nums.length === 0 ? SEP : 0) };
  };

  for (let i = 0; i < flat.length; i++) {
    const { u, sec } = flat[i]!;
    let page = pages[pages.length - 1];
    const sameSec = page?.sec === sec;
    const contOk = !!page && sec.continuous && page.sec.w === sec.w && page.sec.h === sec.h;
    const room = (pg: Pg, extra: number) => pg.sec.h - pg.sec.bottom - pg.foot.h - extra;
    // New page when: first unit, section change, forced break, or page-break-before
    let needNew = !page || (!sameSec && !contOk) || forceBreak || (u.breakBefore && y > sec.top + 0.5);
    if (!needNew && page) {
      const ex = extraFor(page, u);
      // Not enough room left (after footnotes): continue on a new page, unless the page is still empty
      if (y + u.h > room(page, 0) + 0.01 + 0 && y + u.h + ex.h > room(page, 0) + 0.01 && y > page.sec.top + 0.5) needNew = true;
      // Keep-with-next (headings): move together with the following unit if both do not fit
      else if (u.keepNext && flat[i + 1] && y + u.h + flat[i + 1]!.u.h > room(page, 0) && y > page.sec.top + 0.5 && flat[i + 1]!.sec === sec) needNew = true;
    }
    if (needNew) {
      // Page cap: stop and flag the result as truncated
      if (pages.length >= maxPages) { truncated = true; break; }
      newPage(page && sameSec ? page.sec : sec);
      page = pages[pages.length - 1]!;
    }
    forceBreak = false;
    const pg = page!;
    const idx = pages.length - 1;
    const ex = extraFor(pg, u);
    pg.foot.nums.push(...ex.fresh);
    pg.foot.h += ex.h;
    // Draw the unit at the running y and record anchors/headings found on this page
    u.draw(pg.sink, pg.sec.left, y);
    for (const nm of pg.sink.marks.splice(0)) if (!anchors.has(nm)) anchors.set(nm, idx);
    if (u.heading) headings.push({ ...u.heading, page: idx });
    y += u.h;
    // A manual page break forces the next unit onto a new page
    if (u.breakAfter) forceBreak = true;
  }

  // Second pass: headers, footers and footnotes (page count is only known now).
  const hfCache = new Map<Block[], Unit[]>();
  // 4. Second pass: headers and footers laid out once per block list and drawn on every page (page count now known)
  const hf = (blocks: Block[] | undefined, sec: SectionProps) => {
    if (!blocks) return [];
    // Header/footer blocks are shared by many pages, so lay them out only once
    let u = hfCache.get(blocks);
    if (!u) { u = blockUnits(blocks, sec.w - sec.left - sec.right, m); hfCache.set(blocks, u); }
    return u;
  };
  // Draw header, footer and footnotes onto every page, now that the page count is known
  pages.forEach((pg, idx) => {
    // Per-page setup: which section's header/footer variant applies
    const sec = pg.sec;
    pg.sink.page = idx; pg.sink.pages = pages.length;
    // Title-page sections show the "first" header/footer on their first page only
    const first = idx === 0 || pages[idx - 1]!.sec !== sec;
    const useFirst = !!sec.titlePg && first;
    const header = hf(useFirst ? sec.firstHeader : sec.header, sec);
    const footer = hf(useFirst ? sec.firstFooter : sec.footer, sec);
    let hy = sec.headerDist ?? 36;
    for (const u of header) { u.draw(pg.sink, sec.left, hy); hy += u.h; }
    // Footers grow upward from the bottom distance
    let fy = sec.h - (sec.footerDist ?? 36) - footer.reduce((a, u) => a + u.h, 0);
    for (const u of footer) { u.draw(pg.sink, sec.left, fy); fy += u.h; }
    // Footnotes: short separator rule, then each body stacked above the bottom margin
    if (pg.foot.nums.length) {
      let y0 = sec.h - sec.bottom - pg.foot.h + SEP;
      pg.sink.items.push({ type: "line", x1: sec.left, y1: y0 - SEP / 2, x2: sec.left + 72, y2: y0 - SEP / 2, color: "#000000", width: 0.5 });
      for (const n of pg.foot.nums) for (const u of fnUnits(n, sec)) { u.draw(pg.sink, sec.left, y0); y0 += u.h; }
    }
  });

  // 5. Package the finished pages: scene, link rectangles and text lines
  const results: PageResult[] = pages.map((p) => ({
    scene: { width: p.sec.w, height: p.sec.h, background: "#ffffff", items: p.sink.items },
    // 5. Resolve internal links: bookmark names become "page:N" targets now that every anchor has a page
    links: p.sink.links.map((l) => {
      if (l.kind === "internal" && l.target.startsWith("#")) {
        // Look up the page that holds the bookmark
        const pg = anchors.get(l.target.slice(1));
        if (pg !== undefined) return { ...l, target: `page:${pg}` };
      }
      // External and unresolved links are kept as they are
      return l;
    }),
    runs: p.sink.runs,
  }));
  return { pages: results, headings, anchors, truncated };
}
