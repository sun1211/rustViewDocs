// PPTX reader + slide renderer: master -> layout -> slide inheritance, shapes, groups, pictures, tables, text.

import { corrupt, type FontSpec, type LinkRef, type Scene, type SceneItem, type TextMeasurer, type TextRun } from "@viewdocs/core";
import { OpcPackage, mimeForPart } from "../opc.js";
import { attr, kid, kids, numAttr, path, textOf, type XNode } from "../xml.js";
import { EMU_PER_PT, mix } from "../util.js";
import { ELLIPSE, LINES, POLY, ROUND, ellipsePath, polyPath } from "./shapes.js";
import { colorOf, fillOf, lineOf, parseTheme, type Theme } from "./theme.js";

export interface PlacedShape { shapeId: number; rect: { x: number; y: number; w: number; h: number }; link?: LinkRef }
export interface SlideRender { scene: Scene; links: LinkRef[]; runs: TextRun[]; shapes: PlacedShape[] }

export interface SlideDef {
  part: string; layout?: string; master?: string; hidden: boolean; notes?: string; title?: string;
  clicks: number; transition?: string; section?: string; text: string;
}

export interface Deck {
  pkg: OpcPackage;
  size: { w: number; h: number };
  slides: SlideDef[];
  warnings: string[];
  title?: string; author?: string;
  sections: { name: string; slides: number[] }[];
  fonts: Set<string>;
}

const findDesc = (n: XNode | undefined, test: (x: XNode) => boolean): XNode | undefined => {
  if (!n) return undefined;
  // Iterative depth-first search with a caller-supplied predicate (no recursion on untrusted depth)
  const stack: XNode[] = [n];
  while (stack.length) {
    // Test the node, then queue its element children
    const c = stack.pop()!;
    if (test(c)) return c;
    for (let i = c.children.length - 1; i >= 0; i--) { const k = c.children[i]!; if (typeof k !== "string") stack.push(k); }
  }
  return undefined;
};
const countDesc = (n: XNode | undefined, test: (x: XNode) => boolean): number => {
  // Counts matching descendants (used to count animation click steps)
  let cnt = 0;
  // An absent tree has no matches
  if (!n) return 0;
  const stack: XNode[] = [n];
  while (stack.length) {
    const c = stack.pop()!;
    if (test(c)) cnt++;
    // Queue every element child; text nodes cannot match
    for (const k of c.children) if (typeof k !== "string") stack.push(k);
  }
  return cnt;
};

function shapeText(sp: XNode): string {
  return kids(kid(sp, "txBody"), "p").map((p) => textOf(p)).join("\n");
}

function phOf(sp: XNode): { type?: string; idx?: string } | undefined {
  const ph = path(sp, "nvSpPr", "nvPr", "ph") ?? path(sp, "nvPicPr", "nvPr", "ph") ?? path(sp, "nvGraphicFramePr", "nvPr", "ph");
  return ph ? { type: attr(ph, "type"), idx: attr(ph, "idx") } : undefined;
}

export function readPptx(pkg: OpcPackage): Deck {
  const declared = pkg.relsOfType("", "officeDocument")[0]?.target;
  // 1. Find the presentation part (falling back to the conventional path if the relationship is bad)
  const rootRel = declared && pkg.has(declared) ? declared : "ppt/presentation.xml";
  const pres = pkg.xml(rootRel);
  if (!pres) throw corrupt("missing ppt/presentation.xml");
  // Slide size in EMU -> points; reject impossible sizes
  const sz = kid(pres, "sldSz");
  const size = { w: (numAttr(sz, "cx") ?? 9144000) / EMU_PER_PT, h: (numAttr(sz, "cy") ?? 6858000) / EMU_PER_PT };
  if (size.w < 10 || size.h < 10 || size.w > 14400 || size.h > 14400) throw corrupt("invalid slide size");

  // 2. The slide list holds relationship ids; resolve each to a slide part, in presentation order
  const rels = pkg.rels(rootRel);
  const warnings: string[] = [];
  const ids: string[] = [];
  const slides: SlideDef[] = [];
  // Order of sldId elements is the slide order
  for (const s of kids(kid(pres, "sldIdLst"), "sldId")) {
    const rel = rels.find((r) => r.id === (attr(s, "r:id") ?? ""));
    ids.push(attr(s, "id") ?? "");
    // A dangling slide reference is skipped with a warning instead of failing the deck
    if (!rel || rel.external || !pkg.has(rel.target)) { warnings.push("A slide part is missing and was skipped."); ids.pop(); continue; }
    const sx = pkg.xml(rel.target);
    if (!sx) continue;
    const srel = pkg.rels(rel.target);
    // Each slide points at a layout, which points at a master; the chain supplies inherited geometry and styles
    const layout = srel.find((r) => r.type === "slideLayout")?.target;
    const master = layout ? pkg.rels(layout).find((r) => r.type === "slideMaster")?.target : undefined;
    // Speaker notes live in a separate part linked from the slide
    const notesPart = srel.find((r) => r.type === "notesSlide")?.target;
    let notes: string | undefined;
    if (notesPart) {
      const nx = pkg.xml(notesPart);
      const body = findDesc(nx, (x) => x.name === "sp" && phOf(x)?.type === "body");
      notes = body ? shapeText(body) : undefined;
    }
    const spTree = path(sx, "cSld", "spTree");
    const titleSp = kids(spTree, "sp").find((sp) => ["title", "ctrTitle"].includes(phOf(sp)?.type ?? ""));
    const allText = kids(spTree, "sp").map(shapeText).filter(Boolean);
    const trans = findDesc(sx, (x) => x.name === "transition");
    slides.push({
      part: rel.target, layout, master, hidden: attr(sx, "show") === "0", notes: notes || undefined,
      title: (titleSp ? shapeText(titleSp) : allText[0] ?? "").replace(/\s+/g, " ").trim() || undefined,
      // Each clickEffect timing node is one click step in the slideshow
      clicks: countDesc(sx, (x) => x.name === "cTn" && x.attrs.nodeType === "clickEffect"),
      // The transition's first child names its type (fade, push, wipe...)
      transition: trans ? kids(trans)[0]?.name : undefined,
      text: allText.join("\n"),
    });
  }
  if (slides.length === 0) warnings.push("The presentation has no slides.");

  const sections: Deck["sections"] = [];
  // 3. Sections (named groups of slides) are stored in an extension list keyed by slide id
  const secList = findDesc(pres, (x) => x.name === "sectionLst");
  for (const sec of kids(secList, "section")) {
    // Map the section's slide ids to slide positions
    const idx = kids(kid(sec, "sldIdLst"), "sldId").map((s) => ids.indexOf(attr(s, "id") ?? "")).filter((i) => i >= 0);
    sections.push({ name: attr(sec, "name") ?? "Section", slides: idx });
    for (const i of idx) slides[i]!.section = attr(sec, "name");
  }
  const core = pkg.xml("docProps/core.xml");
  return {
    pkg, size, slides, warnings, sections, fonts: new Set(),
    title: textOf(kid(core, "title")) || undefined, author: textOf(kid(core, "creator")) || undefined,
  };
}

// ---------------- rendering ----------------

interface Xf { x: number; y: number; w: number; h: number; rot: number; flipH: boolean; flipV: boolean }
interface GroupMap { ox: number; oy: number; sx: number; sy: number }

function readXfrm(x: XNode | undefined): Xf | undefined {
  if (!x) return undefined;
  // Offset and extent in EMU (914400 per inch, 12700 per point)
  const off = kid(x, "off"), ext = kid(x, "ext");
  if (!off || !ext) return undefined;
  return {
    x: (numAttr(off, "x") ?? 0) / EMU_PER_PT, y: (numAttr(off, "y") ?? 0) / EMU_PER_PT,
    w: (numAttr(ext, "cx") ?? 0) / EMU_PER_PT, h: (numAttr(ext, "cy") ?? 0) / EMU_PER_PT,
    // Rotation is stored in 60000ths of a degree
    rot: (numAttr(x, "rot") ?? 0) / 60000, flipH: attr(x, "flipH") === "1", flipV: attr(x, "flipV") === "1",
  };
}
const mapXf = (xf: Xf, g: GroupMap): Xf => ({ ...xf, x: g.ox + xf.x * g.sx, y: g.oy + xf.y * g.sy, w: xf.w * g.sx, h: xf.h * g.sy });

interface TextProps {
  size?: number; bold?: boolean; italic?: boolean; underline?: boolean; strike?: boolean; color?: string; font?: string;
  align?: string; marL?: number; indent?: number; spcBef?: { pct?: number; pts?: number }; spcAft?: { pct?: number; pts?: number };
  lnPct?: number; bullet?: { char?: string; auto?: boolean; none?: boolean };
}

function mergeLevel(into: TextProps, pPr: XNode | undefined, t: Theme, fonts: Theme): void {
  if (!pPr) return;
  // Paragraph properties from one list-style level: alignment, indents (EMU -> pt), spacing, bullets
  const al = attr(pPr, "algn"); if (al) into.align = al;
  const ml = numAttr(pPr, "marL"); if (ml !== undefined) into.marL = ml / EMU_PER_PT;
  const ind = numAttr(pPr, "indent"); if (ind !== undefined) into.indent = ind / EMU_PER_PT;
  // Spacing is either absolute points (spcPts, 1/100 pt) or a percentage of the line (spcPct)
  const sp = (n: XNode | undefined) => (n ? (kid(n, "spcPts") ? { pts: (numAttr(kid(n, "spcPts"), "val") ?? 0) / 100 } : { pct: (numAttr(kid(n, "spcPct"), "val") ?? 0) / 100000 }) : undefined);
  const sb = sp(kid(pPr, "spcBef")); if (sb) into.spcBef = sb;
  const sa = sp(kid(pPr, "spcAft")); if (sa) into.spcAft = sa;
  const ln = kid(kid(pPr, "lnSpc"), "spcPct"); if (ln) into.lnPct = (numAttr(ln, "val") ?? 100000) / 100000;
  // Bullets: none, a character, or auto numbering
  if (kid(pPr, "buNone")) into.bullet = { none: true };
  else if (kid(pPr, "buChar")) into.bullet = { char: attr(kid(pPr, "buChar"), "char") ?? "•" };
  else if (kid(pPr, "buAutoNum")) into.bullet = { auto: true };
  // The level's default run properties (size, bold, colour, font)
  mergeRun(into, kid(pPr, "defRPr"), t, fonts);
}

function mergeRun(into: TextProps, r: XNode | undefined, t: Theme, fonts: Theme): void {
  if (!r) return;
  // Font size is in hundredths of a point
  const sz = numAttr(r, "sz"); if (sz !== undefined) into.size = sz / 100;
  const b = attr(r, "b"); if (b !== undefined) into.bold = b === "1" || b === "true";
  const i = attr(r, "i"); if (i !== undefined) into.italic = i === "1" || i === "true";
  const u = attr(r, "u"); if (u !== undefined) into.underline = u !== "none";
  const s = attr(r, "strike"); if (s !== undefined) into.strike = s !== "noStrike";
  const fill = kid(r, "solidFill"); if (fill) { const c = colorOf(fill, t); if (c) into.color = c; }
  // +mj-lt / +mn-lt refer to the theme's major (headings) and minor (body) fonts
  const lat = attr(kid(r, "latin"), "typeface");
  if (lat) into.font = lat === "+mj-lt" ? fonts.major : lat === "+mn-lt" ? fonts.minor : lat;
}

export interface RenderEnv { measurer: TextMeasurer; deck: Deck }

interface Ctx {
  sink: { items: SceneItem[]; links: LinkRef[]; runs: TextRun[]; shapes: PlacedShape[] };
  theme: Theme;
  slideIndex: number;
  slidePart: string;
  layoutPh: XNode[]; masterPh: XNode[];
  masterStyles: XNode | undefined;
  env: RenderEnv;
  tablePart: string;
  warnings: Set<string>;
}

function phMatch(list: XNode[], ph: { type?: string; idx?: string } | undefined): XNode | undefined {
  // Shapes that are not placeholders inherit nothing
  if (!ph) return undefined;
  const norm = (t: string | undefined) => (t === "ctrTitle" ? "title" : t === "subTitle" ? "body" : t ?? "body");
  const byIdx = ph.idx !== undefined ? list.find((s) => phOf(s)?.idx === ph.idx && norm(phOf(s)?.type) === norm(ph.type)) : undefined;
  // Fallback by type alone; titles match regardless of index
  return byIdx ?? list.find((s) => norm(phOf(s)?.type) === norm(ph.type) && (ph.idx === undefined || phOf(s)?.idx === undefined || ph.type === "title" || ph.type === "ctrTitle"));
}

function styleKey(type: string | undefined): "titleStyle" | "bodyStyle" | "otherStyle" {
  if (type === "title" || type === "ctrTitle") return "titleStyle";
  if (type === undefined || ["body", "subTitle", "obj"].includes(type)) return "bodyStyle";
  return "otherStyle";
}

function drawSolid(c: Ctx, path: string | undefined, rect: { x: number; y: number; w: number; h: number }, kind: "rect" | "round" | "ellipse" | "path", fill: string | undefined, stroke: string | undefined, sw: number, radius = 0): void {
  if (kind === "rect" || kind === "round") {
    if (fill || stroke) c.sink.items.push({ type: "rect", ...rect, fill, stroke, strokeWidth: sw, radius: kind === "round" ? radius : undefined });
  } else if (path) c.sink.items.push({ type: "path", d: path, fill, stroke, strokeWidth: sw });
}

function resolveRel(c: Ctx, id: string | undefined) {
  return id ? c.env.deck.pkg.relById(c.slidePart, id) : undefined;
}

function linkFrom(c: Ctx, click: XNode | undefined, rect: LinkRef["rect"]): LinkRef | undefined {
  if (!click) return undefined;
  // Relationships of the slide part are used for every link on the slide
  const rel = resolveRel(c, attr(click, "r:id") ?? attr(click, "id"));
  const action = attr(click, "action") ?? "";
  // External hyperlink
  if (rel?.external) return { rect, kind: "url", target: rel.target };
  // Jump to another slide: map the target part back to its slide index
  if (rel && action.includes("sldjump")) {
    const i = c.env.deck.slides.findIndex((s) => s.part === rel.target);
    if (i >= 0) return { rect, kind: "slide", target: String(i) };
  }
  // Built-in navigation actions
  if (action.includes("nextslide")) return { rect, kind: "action", target: "next" };
  if (action.includes("previousslide") || action.includes("prevslide")) return { rect, kind: "action", target: "prev" };
  if (action.includes("firstslide")) return { rect, kind: "action", target: "first" };
  if (action.includes("lastslide")) return { rect, kind: "action", target: "last" };
  return undefined;
}

interface RunAtom { text: string; w: number; font: FontSpec; color: string; underline: boolean; strike: boolean; link?: XNode; space: boolean; br?: boolean }

function layoutText(c: Ctx, tx: XNode, ph: { type?: string; idx?: string } | undefined, sp: XNode | undefined, box: { x: number; y: number; w: number; h: number }, isTableCell: boolean, cellDefaults?: TextProps): void {
  // Text layout inside a shape: insets, anchoring, style cascade, wrapping, autofit, then drawing line by line
  const t = c.theme;
  const bodyPr = kid(tx, "bodyPr");
  const ins = (n: string, d: number) => (numAttr(bodyPr, n) ?? d) / EMU_PER_PT;
  const l = ins("lIns", 91440), tp = ins("tIns", 45720), r = ins("rIns", 91440), b = ins("bIns", 45720);
  const width = Math.max(4, box.w - l - r), height = Math.max(4, box.h - tp - b);
  // Vertical anchor: titles default to centred, other text to the top
  const anchor = attr(bodyPr, "anchor") ?? (ph?.type === "title" || ph?.type === "ctrTitle" ? "ctr" : "t");
  const wrap = attr(bodyPr, "wrap") !== "none";
  const fontScaleAttr = numAttr(kid(bodyPr, "normAutofit"), "fontScale");
  const hasNormAutofit = !!kid(bodyPr, "normAutofit");

  // Style cascade, lowest priority first: master text styles, master shape, layout shape, the shape itself
  const sources: (XNode | undefined)[] = [];
  const key = ph ? styleKey(ph.type) : "otherStyle";
  const masterShape = phMatch(c.masterPh, ph), layoutShape = phMatch(c.layoutPh, ph);
  const levelNode = (root: XNode | undefined, lvl: number) => kid(root, `lvl${lvl + 1}pPr`);
  const lstOf = (s: XNode | undefined) => path(s, "txBody", "lstStyle");
  sources.push(isTableCell ? kid(c.masterStyles, "otherStyle") : kid(c.masterStyles, key), lstOf(masterShape), lstOf(layoutShape), kid(tx, "lstStyle"));

  const paras = kids(tx, "p");
  // Lay out all paragraphs at a given font scale (so autofit can retry smaller)
  const build = (scale: number) => {
    const out: { atoms: RunAtom[][]; props: TextProps; lh: number[]; label?: string; height: number; first: number }[] = [];
    let autoNum = 0;
    for (const p of paras) {
      const pPr = kid(p, "pPr");
      // Paragraph level (0-8) selects which list-style level applies
      const lvl = Math.min(8, numAttr(pPr, "lvl") ?? 0);
      // Merge the cascade, then the paragraph's own properties
      const props: TextProps = { ...cellDefaults };
      for (const s of sources) mergeLevel(props, levelNode(s, lvl), t, t);
      mergeLevel(props, pPr, t, t);
      const baseSize = (props.size ?? 18) * scale;
      const atoms: RunAtom[] = [];
      // Runs and fields become measured word atoms; line breaks force a new line
      for (const child of kids(p)) {
        if (child.name === "r" || child.name === "fld") {
          const rp: TextProps = { ...props };
          mergeRun(rp, kid(child, "rPr"), t, t);
          // Slide-number fields show the live slide number
          const raw = child.name === "fld" && attr(child, "type")?.startsWith("slidenum") ? String(c.slideIndex + 1) : textOf(kid(child, "t"));
          const size = (rp.size ?? 18) * scale;
          const font: FontSpec = { family: rp.font ?? t.minor, size, bold: !!rp.bold, italic: !!rp.italic };
          c.env.deck.fonts.add(font.family);
          const color = rp.color ?? (isTableCell ? "#000000" : "#000000");
          const link = kid(kid(child, "rPr"), "hlinkClick");
          // Words and spaces measured separately so wrapping can break between words
          for (const part of raw.split(/(\s+)/)) {
            if (!part) continue;
            const space = /^\s+$/.test(part);
            const txt = space ? " " : part;
            atoms.push({ text: txt, w: c.env.measurer.measure(txt, font), font, color: link && !rp.color ? "#0563c1" : color, underline: !!rp.underline || !!link, strike: !!rp.strike, link, space });
          }
        } else if (child.name === "br") atoms.push({ text: "", w: 0, font: { family: t.minor, size: baseSize, bold: false, italic: false }, color: "#000", underline: false, strike: false, space: false, br: true });
      }
      const endSize = numAttr(kid(p, "endParaRPr"), "sz");
      const indentLeft = props.marL ?? 0;
      const first = indentLeft + (props.indent ?? 0);
      let label: string | undefined;
      if (props.bullet && !props.bullet.none && atoms.some((a) => !a.space)) {
        label = props.bullet.auto ? `${++autoNum}.` : props.bullet.char ?? "•";
      } else autoNum = 0;
      // Greedy wrap
      // Greedy wrapping into lines using the shape's inner width
      const lines: RunAtom[][] = [[]];
      let x = (label ? first : indentLeft);
      let cur = lines[0]!;
      for (const a of atoms) {
        if (a.br) { cur = []; lines.push(cur); x = indentLeft; continue; }
        if (a.space && cur.length === 0) continue;
        // Start a new line when a word does not fit (unless wrapping is off)
        if (wrap && !a.space && x + a.w > width + 0.01 && cur.some((q) => !q.space)) { cur = []; lines.push(cur); x = indentLeft; }
        cur.push(a); x += a.w;
      }
      // Line height comes from the largest font on the paragraph
      const size = atoms.length ? Math.max(...atoms.map((a) => a.font.size)) : ((endSize ? endSize / 100 : props.size ?? 18) * scale);
      const lnMul = props.lnPct ?? 1;
      // 1.2 x font size is a single line; lnSpc scales it
      const lh = size * 1.2 * lnMul;
      const sb = props.spcBef?.pts ?? (props.spcBef?.pct ?? 0) * size * 1.2;
      const sa = props.spcAft?.pts ?? (props.spcAft?.pct ?? 0) * size * 1.2;
      out.push({ atoms: lines, props, lh: lines.map(() => lh), label, height: sb + lines.length * lh + sa, first: sb });
    }
    return out;
  };

  // Autofit: use the stored fontScale if the file has one
  let scale = fontScaleAttr !== undefined ? fontScaleAttr / 100000 : 1;
  let laid = build(scale);
  // No stored scale: shrink in 10% steps (down to ~53%) until the text fits
  if (hasNormAutofit && fontScaleAttr === undefined) {
    // No stored scale: shrink until the text fits (min 50%) so overflow does not spill off the slide.
    for (let k = 0; k < 6 && laid.reduce((a, q) => a + q.height, 0) > height; k++) { scale *= 0.9; laid = build(scale); }
  }
  const total = laid.reduce((a, q) => a + q.height, 0);
  // Start y depends on the vertical anchor (top, centre, bottom)
  let y = box.y + tp + (anchor === "ctr" ? (height - total) / 2 : anchor === "b" ? height - total : 0);

  // Draw paragraph by paragraph, line by line
  for (const q of laid) {
    y += q.first;
    q.atoms.forEach((line, li) => {
      const lh = q.lh[li]!;
      const trimmed = [...line]; while (trimmed.length && trimmed[trimmed.length - 1]!.space) trimmed.pop();
      const lw = trimmed.reduce((a, s) => a + s.w, 0);
      const left = q.props.marL ?? 0;
      // The first line of a bulleted paragraph starts at the hanging position; later lines at the left margin
      const startOff = li === 0 && q.label ? left + (q.props.indent ?? 0) : left;
      const avail = width;
      const algn = q.props.align ?? "l";
      // Horizontal start by alignment (centre/right use the measured line width)
      let x0 = box.x + l + (algn === "ctr" ? left + (avail - left - lw) / 2 : algn === "r" ? avail - lw : startOff);
      // Draw the bullet or number at the hanging position, then start the text at the margin
      if (li === 0 && q.label) {
        const size = trimmed[0]?.font.size ?? (q.props.size ?? 18) * scale;
        const lf: FontSpec = { family: trimmed[0]?.font.family ?? t.minor, size, bold: false, italic: false };
        const lx = box.x + l + startOff;
        c.sink.items.push({ type: "text", x: lx, y: y + lh * 0.8, text: q.label, font: lf, color: trimmed[0]?.color ?? "#000000", width: c.env.measurer.measure(q.label, lf) });
        x0 = box.x + l + left + (algn === "ctr" || algn === "r" ? 0 : 0);
        if (algn !== "ctr" && algn !== "r") x0 = box.x + l + left;
      }
      let i = 0, minX = Infinity, maxX = -Infinity;
      const texts: string[] = [];
      let x = x0;
      // Merge neighbouring atoms with identical look into single text items
      while (i < trimmed.length) {
        const a = trimmed[i]!;
        let j = i, text = "", w = 0;
        while (j < trimmed.length && trimmed[j]!.font === a.font && trimmed[j]!.color === a.color && trimmed[j]!.link === a.link && trimmed[j]!.underline === a.underline) { text += trimmed[j]!.text; w += trimmed[j]!.w; j++; }
        c.sink.items.push({ type: "text", x, y: y + lh * 0.8, text, font: a.font, color: a.color, width: w, underline: a.underline, strike: a.strike });
        // Run-level hyperlinks get a rectangle for hit testing
        if (a.link) { const lr = linkFrom(c, a.link, { x, y, w, h: lh }); if (lr) c.sink.links.push(lr); }
        texts.push(text); minX = Math.min(minX, x); maxX = Math.max(maxX, x + w);
        x += w; i = j;
      }
      const joined = texts.join("");
      if (joined.trim()) c.sink.runs.push({ rect: { x: minX, y, w: maxX - minX, h: lh }, text: joined });
      y += lh;
    });
    y += Math.max(0, q.height - q.first - q.lh.reduce((a, b) => a + b, 0));
  }
}

function drawShape(c: Ctx, sp: XNode, g: GroupMap, inherited: boolean): void {
  // Shape drawing: geometry, fill, outline, text, then link rectangle and hit-test entry
  const spPr = kid(sp, "spPr");
  const ph = phOf(sp);
  let xf = readXfrm(kid(spPr, "xfrm"));
  if (!xf && ph) {
    xf = readXfrm(path(phMatch(c.layoutPh, ph), "spPr", "xfrm")) ?? readXfrm(path(phMatch(c.masterPh, ph), "spPr", "xfrm"));
    if (xf) xf = { ...xf };
  } else if (xf) xf = mapXf(xf, g);
  if (!xf) return;
  if (!kid(spPr, "xfrm") && ph) xf = mapXf(xf, g);

  const cNvPr = path(sp, "nvSpPr", "cNvPr") ?? path(sp, "nvCxnSpPr", "cNvPr");
  const shapeId = numAttr(cNvPr, "id") ?? 0;
  // Hidden shapes are not drawn
  if (attr(cNvPr, "hidden") === "1") return;
  const rect = { x: xf.x, y: xf.y, w: xf.w, h: xf.h };

  // Theme style references supply fill/line colours when the shape has none of its own
  const style = kid(sp, "style");
  const fillRefColor = colorOf(kid(style, "fillRef"), c.theme);
  const lnRefColor = colorOf(kid(style, "lnRef"), c.theme);
  let fill = fillOf(spPr, c.theme);
  if (!fill && ph) {
    fill = fillOf(path(phMatch(c.layoutPh, ph), "spPr"), c.theme) ?? fillOf(path(phMatch(c.masterPh, ph), "spPr"), c.theme);
  }
  const fillColor = fill ? (fill.kind === "solid" ? fill.color : undefined) : (numAttr(kid(style, "fillRef"), "idx") ?? 0) > 0 ? fillRefColor : undefined;
  const ln = lineOf(spPr, c.theme, lnRefColor);
  const stroke = ln ? (ln.none ? undefined : ln.color ?? lnRefColor) : (numAttr(kid(style, "lnRef"), "idx") ?? 0) > 0 ? lnRefColor : undefined;
  const sw = ln?.width ?? 1;

  // Geometry: preset name or a custom path
  const prst = attr(kid(spPr, "prstGeom"), "prst") ?? (kid(spPr, "custGeom") ? "custGeom" : "rect");
  // Lines and connectors are drawn corner to corner, honouring flips
  const isLine = LINES.has(prst) || sp.name === "cxnSp";
  if (isLine) {
    const x1 = xf.flipH ? xf.x + xf.w : xf.x, x2 = xf.flipH ? xf.x : xf.x + xf.w;
    const y1 = xf.flipV ? xf.y + xf.h : xf.y, y2 = xf.flipV ? xf.y : xf.y + xf.h;
    c.sink.items.push({ type: "line", x1, y1, x2, y2, color: stroke ?? "#000000", width: sw, dash: ln?.dash });
  // Ellipses as SVG arcs, other known presets as polygons
  } else if (ELLIPSE.has(prst)) drawSolid(c, ellipsePath(rect.x, rect.y, rect.w, rect.h), rect, "path", fillColor, stroke, sw);
  else if (POLY[prst]) drawSolid(c, polyPath(POLY[prst]!, rect.x, rect.y, rect.w, rect.h, xf.rot, xf.flipH, xf.flipV), rect, "path", fillColor, stroke, sw);
  // Custom geometry: path commands scaled into the shape box
  else if (prst === "custGeom") {
    const d = custPath(kid(spPr, "custGeom"), rect);
    if (d) drawSolid(c, d, rect, "path", fillColor, stroke, sw); else drawSolid(c, undefined, rect, "rect", fillColor, stroke, sw);
  // Rotated rectangles become polygons because scenes have no transform
  } else if (xf.rot && fillColor) drawSolid(c, polyPath([[0, 0], [1, 0], [1, 1], [0, 1]], rect.x, rect.y, rect.w, rect.h, xf.rot, xf.flipH, xf.flipV), rect, "path", fillColor, stroke, sw);
  else {
    // Rounded rectangles use a corner radius (terminators are fully round)
    const round = ROUND.has(prst);
    drawSolid(c, undefined, rect, round ? "round" : "rect", fillColor, stroke, sw, round ? Math.min(rect.w, rect.h) * (prst === "flowChartTerminator" ? 0.5 : 0.16667) : 0);
  }

  // Text is drawn on top of the geometry
  const tx = kid(sp, "txBody");
  if (tx && !(inherited && ph)) {
    if (kids(tx, "p").some((p) => textOf(p).trim() !== "" || kids(p, "r").length)) layoutText(c, tx, ph, sp, rect, false);
  }
  // Shape-level hyperlink covers the whole shape
  const link = linkFrom(c, kid(cNvPr, "hlinkClick"), rect);
  if (link) c.sink.links.push(link);
  c.sink.shapes.push({ shapeId, rect, link });
}

function custPath(cg: XNode | undefined, r: { x: number; y: number; w: number; h: number }): string | undefined {
  // Custom geometry: one or more paths in their own coordinate space (w x h)
  const paths = kids(kid(cg, "pathLst"), "path");
  if (!paths.length) return undefined;
  const n = (v: number) => Math.round(v * 100) / 100;
  let d = "";
  for (const p of paths) {
    const pw = numAttr(p, "w") || 1, ph = numAttr(p, "h") || 1;
    // Path point -> slide coordinates
    const pt = (q: XNode | undefined) => `${n(r.x + ((numAttr(q, "x") ?? 0) / pw) * r.w)} ${n(r.y + ((numAttr(q, "y") ?? 0) / ph) * r.h)}`;
    // Supported commands: move, line, cubic and quadratic curves, close (arcs are skipped)
    for (const cmd of kids(p)) {
      if (cmd.name === "moveTo") d += `M${pt(kid(cmd, "pt"))} `;
      else if (cmd.name === "lnTo") d += `L${pt(kid(cmd, "pt"))} `;
      else if (cmd.name === "cubicBezTo") d += `C${kids(cmd, "pt").map(pt).join(" ")} `;
      else if (cmd.name === "quadBezTo") d += `Q${kids(cmd, "pt").map(pt).join(" ")} `;
      else if (cmd.name === "close") d += "Z ";
    }
  }
  return d.trim() || undefined;
}

function drawPic(c: Ctx, pic: XNode, g: GroupMap): void {
  // Picture: position from its transform, image from its relationship
  const xf0 = readXfrm(path(pic, "spPr", "xfrm"));
  if (!xf0) return;
  const xf = mapXf(xf0, g);
  const rel = resolveRel(c, attr(path(pic, "blipFill", "blip"), "embed"));
  const rect = { x: xf.x, y: xf.y, w: xf.w, h: xf.h };
  const cNvPr = path(pic, "nvPicPr", "cNvPr");
  // Only internal parts with a known image type are loaded (no network fetches)
  const mime = rel && !rel.external ? mimeForPart(rel.target) : undefined;
  const bytes = mime && rel ? c.env.deck.pkg.bytes(rel.target) : undefined;
  if (bytes && mime && bytes.length < 32 * 1024 * 1024) c.sink.items.push({ type: "image", ...rect, mime, bytes });
  else c.sink.items.push({ type: "rect", ...rect, fill: "#eeeeee", stroke: "#bbbbbb", strokeWidth: 0.5 });
  // Picture-level hyperlink covers the whole picture
  const link = linkFrom(c, kid(cNvPr, "hlinkClick"), rect);
  if (link) c.sink.links.push(link);
  c.sink.shapes.push({ shapeId: numAttr(cNvPr, "id") ?? 0, rect, link });
}

function drawFrame(c: Ctx, gf: XNode, g: GroupMap): void {
  const xf0 = readXfrm(kid(gf, "xfrm"));
  if (!xf0) return;
  const xf = mapXf(xf0, g);
  const rect = { x: xf.x, y: xf.y, w: xf.w, h: xf.h };
  const shapeId = numAttr(path(gf, "nvGraphicFramePr", "cNvPr"), "id") ?? 0;
  // A graphic frame holds a table, chart or embedded object; only tables are drawn
  const tbl = findDesc(kid(gf, "graphic"), (x) => x.name === "tbl");
  c.sink.shapes.push({ shapeId, rect });
  if (!tbl) {
    c.sink.items.push({ type: "rect", ...rect, fill: "#f3f3f3", stroke: "#bbbbbb", strokeWidth: 0.75 });
    const label = "Chart or embedded object (not shown)";
    const f: FontSpec = { family: c.theme.minor, size: 12, bold: false, italic: true };
    c.sink.items.push({ type: "text", x: rect.x + rect.w / 2, y: rect.y + rect.h / 2, text: label, font: f, color: "#666666", width: c.env.measurer.measure(label, f), anchor: "middle" });
    c.warnings.add("A chart or embedded object is not drawn.");
    return;
  }
  // Column widths scaled from the stored frame size to the placed size
  const grid = kids(kid(tbl, "tblGrid"), "gridCol").map((q) => (numAttr(q, "w") ?? 0) / EMU_PER_PT * (xf.w / Math.max(1, xf0.w)));
  const pr = kid(tbl, "tblPr");
  // Table style flags: header row and banded rows (styles themselves are approximated)
  const firstRow = attr(pr, "firstRow") === "1", band = attr(pr, "bandRow") === "1";
  const accent = c.theme.colors.accent1 ?? "#4472c4";
  let y = rect.y;
  // Rows stack downward; each cell gets fill, border and text
  kids(tbl, "tr").forEach((tr, ri) => {
    const h = ((numAttr(tr, "h") ?? 370840) / EMU_PER_PT) * (xf.h / Math.max(1, xf0.h));
    let x = rect.x, col = 0;
    for (const tc of kids(tr, "tc")) {
      const span = numAttr(tc, "gridSpan") ?? 1;
      // Cells swallowed by a merge draw nothing
      if (attr(tc, "hMerge") === "1" || attr(tc, "vMerge") === "1") { col += 1; x += grid[col - 1] ?? 0; continue; }
      const w = grid.slice(col, col + span).reduce((a, b) => a + b, 0);
      col += span;
      const tcPr = kid(tc, "tcPr");
      const explicit = fillOf(tcPr, c.theme);
      // Explicit cell fill wins; otherwise approximate the table style (accent header, banded rows)
      const fillColor = explicit?.kind === "solid" ? explicit.color : explicit?.kind === "none" ? undefined
        : attr(pr, "tableStyleId") || firstRow ? (firstRow && ri === 0 ? accent : band ? mix(accent, "#ffffff", ri % 2 ? 0.8 : 0.9) : undefined) : undefined;
      c.sink.items.push({ type: "rect", x, y, w, h, fill: fillColor, stroke: "#999999", strokeWidth: 0.5 });
      const tx = kid(tc, "txBody");
      if (tx) {
        // Header row text defaults to bold white on the accent colour
        const headerStyle: TextProps | undefined = firstRow && ri === 0 && !explicit ? { bold: true, color: "#ffffff", size: 14 } : { size: 14 };
        layoutText(c, tx, undefined, undefined, { x, y, w, h }, true, headerStyle);
      }
      x += w;
    }
    y += h;
  });
}

function drawTree(c: Ctx, tree: XNode | undefined, g: GroupMap, inherited: boolean): void {
  // Z-order is document order: later shapes draw on top
  for (const n of kids(tree)) {
    switch (n.name) {
      case "sp": case "cxnSp": drawShape(c, n, g, inherited); break;
      case "pic": if (!inherited) drawPic(c, n, g); break;
      case "graphicFrame": if (!inherited) drawFrame(c, n, g); break;
      // Groups remap child coordinates (child space -> slide space) before drawing their children
      case "grpSp": {
        const xp = kid(kid(n, "grpSpPr"), "xfrm");
        const off = kid(xp, "off"), ext = kid(xp, "ext"), cho = kid(xp, "chOff"), che = kid(xp, "chExt");
        if (!off || !ext || !cho || !che) { drawTree(c, n, g, inherited); break; }
        const cw = (numAttr(che, "cx") ?? 1) || 1, ch = (numAttr(che, "cy") ?? 1) || 1;
        const sx = ((numAttr(ext, "cx") ?? cw) / cw) * g.sx, sy = ((numAttr(ext, "cy") ?? ch) / ch) * g.sy;
        // Scale = group extent / child extent; offset aligns the child origin with the group's position
        const sub: GroupMap = {
          sx, sy,
          ox: g.ox + (((numAttr(off, "x") ?? 0) / EMU_PER_PT) - ((numAttr(cho, "x") ?? 0) / EMU_PER_PT) * ((numAttr(ext, "cx") ?? cw) / cw)) * g.sx,
          oy: g.oy + (((numAttr(off, "y") ?? 0) / EMU_PER_PT) - ((numAttr(cho, "y") ?? 0) / EMU_PER_PT) * ((numAttr(ext, "cy") ?? ch) / ch)) * g.sy,
        };
        // Child xfrm values are in EMU/12700 pt units already; map them through the group transform.
        drawTree(c, n, { ...sub, ox: sub.ox, oy: sub.oy }, inherited);
        break;
      }
      // Markup-compatibility wrapper: use the first choice that we understand
      case "AlternateContent": drawTree(c, kid(n, "Choice") ?? n, g, inherited); break;
      default: break;
    }
  }
}

function background(node: XNode | undefined, t: Theme): string | undefined {
  const bg = path(node, "cSld", "bg");
  if (!bg) return undefined;
  // Background: explicit fill, else a background style reference resolved to a colour
  const f = fillOf(kid(bg, "bgPr"), t);
  if (f?.kind === "solid") return f.color;
  const ref = kid(bg, "bgRef");
  return ref ? colorOf(ref, t) : undefined;
}

export function renderSlide(deck: Deck, index: number, measurer: TextMeasurer): SlideRender {
  // Render one slide: resolve slide, layout, master and theme, then draw in z-order
  const def = deck.slides[index]!;
  const pkg = deck.pkg;
  const slideX = pkg.xml(def.part)!;
  const layoutX = def.layout ? pkg.xml(def.layout) : undefined;
  const masterX = def.master ? pkg.xml(def.master) : undefined;
  // The master's theme gives colours and fonts
  const themeRel = def.master ? pkg.rels(def.master).find((r) => r.type === "theme") : undefined;
  const theme = parseTheme(themeRel ? pkg.xml(themeRel.target) : undefined, kid(masterX, "clrMap"));
  // A layout may override the master's colour mapping.
  // A layout may remap colours (e.g. dark variants)
  const override = kid(kid(layoutX, "clrMapOvr"), "overrideClrMapping");
  if (override) for (const [k, v] of Object.entries(override.attrs)) theme.clrMap[k] = v;

  // Placeholders from layout and master are only used for inheritance, never drawn themselves
  const phOnly = (tree: XNode | undefined) => kids(tree, "sp").filter((s) => phOf(s));
  const sink: SlideRender = { scene: { width: deck.size.w, height: deck.size.h, items: [] }, links: [], runs: [], shapes: [] };
  const ctx: Ctx = {
    sink: { items: sink.scene.items, links: sink.links, runs: sink.runs, shapes: sink.shapes },
    theme, slideIndex: index, slidePart: def.part,
    layoutPh: phOnly(path(layoutX, "cSld", "spTree")), masterPh: phOnly(path(masterX, "cSld", "spTree")),
    masterStyles: kid(masterX, "txStyles"), env: { measurer, deck }, tablePart: def.part, warnings: new Set(),
  };

  // Background cascade: slide, then layout, then master, white by default
  sink.scene.background = background(slideX, theme) ?? background(layoutX, theme) ?? background(masterX, theme) ?? "#ffffff";
  const ident: GroupMap = { ox: 0, oy: 0, sx: 1, sy: 1 };

  // Non-placeholder shapes of the master and layout sit under the slide's own shapes.
  // Layouts and slides can hide the master's decorative shapes
  const showMaster = attr(slideX, "showMasterSp") !== "0" && attr(layoutX, "showMasterSp") !== "0";
  // Master/layout decorations (logos, bars) are drawn first, underneath the slide's shapes
  const drawDecor = (x: XNode | undefined, part: string) => {
    const tree = path(x, "cSld", "spTree");
    // Relationships (images) of decorations belong to the master/layout part, not the slide: switch the base part while drawing them
    const saved = ctx.slidePart; ctx.slidePart = part;
    // Skip placeholders: they are templates, not visible content
    const shapes = kids(tree).filter((s) => !(s.name === "sp" && phOf(s)));
    // Wrap the remaining shapes so drawTree can walk them like a normal shape tree
    const fake: XNode = { name: "spTree", attrs: {}, children: shapes };
    drawTree(ctx, fake, ident, false);
    // Restore the slide as the base part for its own shapes
    ctx.slidePart = saved;
  };
  if (showMaster && def.master) drawDecor(masterX, def.master);
  if (def.layout && attr(layoutX, "showMasterSp") !== "0") drawDecor(layoutX, def.layout);

  // Master/layout decorations must not count as clickable slide shapes.
  // Decorations are not interactive: clear hit-test shapes, links and text collected so far
  sink.shapes.length = 0; sink.links.length = 0; sink.runs.length = 0;
  // Finally the slide's own shapes
  drawTree(ctx, path(slideX, "cSld", "spTree"), ident, false);
  // Surface render warnings (charts not drawn) once per deck
  for (const w of ctx.warnings) if (!deck.warnings.includes(w)) deck.warnings.push(w);
  return sink;
}
