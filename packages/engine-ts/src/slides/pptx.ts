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
  const stack: XNode[] = [n];
  while (stack.length) {
    const c = stack.pop()!;
    if (test(c)) return c;
    for (let i = c.children.length - 1; i >= 0; i--) { const k = c.children[i]!; if (typeof k !== "string") stack.push(k); }
  }
  return undefined;
};
const countDesc = (n: XNode | undefined, test: (x: XNode) => boolean): number => {
  let cnt = 0;
  if (!n) return 0;
  const stack: XNode[] = [n];
  while (stack.length) {
    const c = stack.pop()!;
    if (test(c)) cnt++;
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
  const rootRel = declared && pkg.has(declared) ? declared : "ppt/presentation.xml";
  const pres = pkg.xml(rootRel);
  if (!pres) throw corrupt("missing ppt/presentation.xml");
  const sz = kid(pres, "sldSz");
  const size = { w: (numAttr(sz, "cx") ?? 9144000) / EMU_PER_PT, h: (numAttr(sz, "cy") ?? 6858000) / EMU_PER_PT };
  if (size.w < 10 || size.h < 10 || size.w > 14400 || size.h > 14400) throw corrupt("invalid slide size");

  const rels = pkg.rels(rootRel);
  const warnings: string[] = [];
  const ids: string[] = [];
  const slides: SlideDef[] = [];
  for (const s of kids(kid(pres, "sldIdLst"), "sldId")) {
    const rel = rels.find((r) => r.id === (attr(s, "r:id") ?? ""));
    ids.push(attr(s, "id") ?? "");
    if (!rel || rel.external || !pkg.has(rel.target)) { warnings.push("A slide part is missing and was skipped."); ids.pop(); continue; }
    const sx = pkg.xml(rel.target);
    if (!sx) continue;
    const srel = pkg.rels(rel.target);
    const layout = srel.find((r) => r.type === "slideLayout")?.target;
    const master = layout ? pkg.rels(layout).find((r) => r.type === "slideMaster")?.target : undefined;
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
      clicks: countDesc(sx, (x) => x.name === "cTn" && x.attrs.nodeType === "clickEffect"),
      transition: trans ? kids(trans)[0]?.name : undefined,
      text: allText.join("\n"),
    });
  }
  if (slides.length === 0) warnings.push("The presentation has no slides.");

  const sections: Deck["sections"] = [];
  const secList = findDesc(pres, (x) => x.name === "sectionLst");
  for (const sec of kids(secList, "section")) {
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
  const off = kid(x, "off"), ext = kid(x, "ext");
  if (!off || !ext) return undefined;
  return {
    x: (numAttr(off, "x") ?? 0) / EMU_PER_PT, y: (numAttr(off, "y") ?? 0) / EMU_PER_PT,
    w: (numAttr(ext, "cx") ?? 0) / EMU_PER_PT, h: (numAttr(ext, "cy") ?? 0) / EMU_PER_PT,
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
  const al = attr(pPr, "algn"); if (al) into.align = al;
  const ml = numAttr(pPr, "marL"); if (ml !== undefined) into.marL = ml / EMU_PER_PT;
  const ind = numAttr(pPr, "indent"); if (ind !== undefined) into.indent = ind / EMU_PER_PT;
  const sp = (n: XNode | undefined) => (n ? (kid(n, "spcPts") ? { pts: (numAttr(kid(n, "spcPts"), "val") ?? 0) / 100 } : { pct: (numAttr(kid(n, "spcPct"), "val") ?? 0) / 100000 }) : undefined);
  const sb = sp(kid(pPr, "spcBef")); if (sb) into.spcBef = sb;
  const sa = sp(kid(pPr, "spcAft")); if (sa) into.spcAft = sa;
  const ln = kid(kid(pPr, "lnSpc"), "spcPct"); if (ln) into.lnPct = (numAttr(ln, "val") ?? 100000) / 100000;
  if (kid(pPr, "buNone")) into.bullet = { none: true };
  else if (kid(pPr, "buChar")) into.bullet = { char: attr(kid(pPr, "buChar"), "char") ?? "•" };
  else if (kid(pPr, "buAutoNum")) into.bullet = { auto: true };
  mergeRun(into, kid(pPr, "defRPr"), t, fonts);
}

function mergeRun(into: TextProps, r: XNode | undefined, t: Theme, fonts: Theme): void {
  if (!r) return;
  const sz = numAttr(r, "sz"); if (sz !== undefined) into.size = sz / 100;
  const b = attr(r, "b"); if (b !== undefined) into.bold = b === "1" || b === "true";
  const i = attr(r, "i"); if (i !== undefined) into.italic = i === "1" || i === "true";
  const u = attr(r, "u"); if (u !== undefined) into.underline = u !== "none";
  const s = attr(r, "strike"); if (s !== undefined) into.strike = s !== "noStrike";
  const fill = kid(r, "solidFill"); if (fill) { const c = colorOf(fill, t); if (c) into.color = c; }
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
  if (!ph) return undefined;
  const norm = (t: string | undefined) => (t === "ctrTitle" ? "title" : t === "subTitle" ? "body" : t ?? "body");
  const byIdx = ph.idx !== undefined ? list.find((s) => phOf(s)?.idx === ph.idx && norm(phOf(s)?.type) === norm(ph.type)) : undefined;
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
  const rel = resolveRel(c, attr(click, "r:id") ?? attr(click, "id"));
  const action = attr(click, "action") ?? "";
  if (rel?.external) return { rect, kind: "url", target: rel.target };
  if (rel && action.includes("sldjump")) {
    const i = c.env.deck.slides.findIndex((s) => s.part === rel.target);
    if (i >= 0) return { rect, kind: "slide", target: String(i) };
  }
  if (action.includes("nextslide")) return { rect, kind: "action", target: "next" };
  if (action.includes("previousslide") || action.includes("prevslide")) return { rect, kind: "action", target: "prev" };
  if (action.includes("firstslide")) return { rect, kind: "action", target: "first" };
  if (action.includes("lastslide")) return { rect, kind: "action", target: "last" };
  return undefined;
}

interface RunAtom { text: string; w: number; font: FontSpec; color: string; underline: boolean; strike: boolean; link?: XNode; space: boolean; br?: boolean }

function layoutText(c: Ctx, tx: XNode, ph: { type?: string; idx?: string } | undefined, sp: XNode | undefined, box: { x: number; y: number; w: number; h: number }, isTableCell: boolean, cellDefaults?: TextProps): void {
  const t = c.theme;
  const bodyPr = kid(tx, "bodyPr");
  const ins = (n: string, d: number) => (numAttr(bodyPr, n) ?? d) / EMU_PER_PT;
  const l = ins("lIns", 91440), tp = ins("tIns", 45720), r = ins("rIns", 91440), b = ins("bIns", 45720);
  const width = Math.max(4, box.w - l - r), height = Math.max(4, box.h - tp - b);
  const anchor = attr(bodyPr, "anchor") ?? (ph?.type === "title" || ph?.type === "ctrTitle" ? "ctr" : "t");
  const wrap = attr(bodyPr, "wrap") !== "none";
  const fontScaleAttr = numAttr(kid(bodyPr, "normAutofit"), "fontScale");
  const hasNormAutofit = !!kid(bodyPr, "normAutofit");

  const sources: (XNode | undefined)[] = [];
  const key = ph ? styleKey(ph.type) : "otherStyle";
  const masterShape = phMatch(c.masterPh, ph), layoutShape = phMatch(c.layoutPh, ph);
  const levelNode = (root: XNode | undefined, lvl: number) => kid(root, `lvl${lvl + 1}pPr`);
  const lstOf = (s: XNode | undefined) => path(s, "txBody", "lstStyle");
  sources.push(isTableCell ? kid(c.masterStyles, "otherStyle") : kid(c.masterStyles, key), lstOf(masterShape), lstOf(layoutShape), kid(tx, "lstStyle"));

  const paras = kids(tx, "p");
  const build = (scale: number) => {
    const out: { atoms: RunAtom[][]; props: TextProps; lh: number[]; label?: string; height: number; first: number }[] = [];
    let autoNum = 0;
    for (const p of paras) {
      const pPr = kid(p, "pPr");
      const lvl = Math.min(8, numAttr(pPr, "lvl") ?? 0);
      const props: TextProps = { ...cellDefaults };
      for (const s of sources) mergeLevel(props, levelNode(s, lvl), t, t);
      mergeLevel(props, pPr, t, t);
      const baseSize = (props.size ?? 18) * scale;
      const atoms: RunAtom[] = [];
      for (const child of kids(p)) {
        if (child.name === "r" || child.name === "fld") {
          const rp: TextProps = { ...props };
          mergeRun(rp, kid(child, "rPr"), t, t);
          const raw = child.name === "fld" && attr(child, "type")?.startsWith("slidenum") ? String(c.slideIndex + 1) : textOf(kid(child, "t"));
          const size = (rp.size ?? 18) * scale;
          const font: FontSpec = { family: rp.font ?? t.minor, size, bold: !!rp.bold, italic: !!rp.italic };
          c.env.deck.fonts.add(font.family);
          const color = rp.color ?? (isTableCell ? "#000000" : "#000000");
          const link = kid(kid(child, "rPr"), "hlinkClick");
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
      const lines: RunAtom[][] = [[]];
      let x = (label ? first : indentLeft);
      let cur = lines[0]!;
      for (const a of atoms) {
        if (a.br) { cur = []; lines.push(cur); x = indentLeft; continue; }
        if (a.space && cur.length === 0) continue;
        if (wrap && !a.space && x + a.w > width + 0.01 && cur.some((q) => !q.space)) { cur = []; lines.push(cur); x = indentLeft; }
        cur.push(a); x += a.w;
      }
      const size = atoms.length ? Math.max(...atoms.map((a) => a.font.size)) : ((endSize ? endSize / 100 : props.size ?? 18) * scale);
      const lnMul = props.lnPct ?? 1;
      const lh = size * 1.2 * lnMul;
      const sb = props.spcBef?.pts ?? (props.spcBef?.pct ?? 0) * size * 1.2;
      const sa = props.spcAft?.pts ?? (props.spcAft?.pct ?? 0) * size * 1.2;
      out.push({ atoms: lines, props, lh: lines.map(() => lh), label, height: sb + lines.length * lh + sa, first: sb });
    }
    return out;
  };

  let scale = fontScaleAttr !== undefined ? fontScaleAttr / 100000 : 1;
  let laid = build(scale);
  if (hasNormAutofit && fontScaleAttr === undefined) {
    // No stored scale: shrink until the text fits (min 50%) so overflow does not spill off the slide.
    for (let k = 0; k < 6 && laid.reduce((a, q) => a + q.height, 0) > height; k++) { scale *= 0.9; laid = build(scale); }
  }
  const total = laid.reduce((a, q) => a + q.height, 0);
  let y = box.y + tp + (anchor === "ctr" ? (height - total) / 2 : anchor === "b" ? height - total : 0);

  for (const q of laid) {
    y += q.first;
    q.atoms.forEach((line, li) => {
      const lh = q.lh[li]!;
      const trimmed = [...line]; while (trimmed.length && trimmed[trimmed.length - 1]!.space) trimmed.pop();
      const lw = trimmed.reduce((a, s) => a + s.w, 0);
      const left = q.props.marL ?? 0;
      const startOff = li === 0 && q.label ? left + (q.props.indent ?? 0) : left;
      const avail = width;
      const algn = q.props.align ?? "l";
      let x0 = box.x + l + (algn === "ctr" ? left + (avail - left - lw) / 2 : algn === "r" ? avail - lw : startOff);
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
      while (i < trimmed.length) {
        const a = trimmed[i]!;
        let j = i, text = "", w = 0;
        while (j < trimmed.length && trimmed[j]!.font === a.font && trimmed[j]!.color === a.color && trimmed[j]!.link === a.link && trimmed[j]!.underline === a.underline) { text += trimmed[j]!.text; w += trimmed[j]!.w; j++; }
        c.sink.items.push({ type: "text", x, y: y + lh * 0.8, text, font: a.font, color: a.color, width: w, underline: a.underline, strike: a.strike });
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
  if (attr(cNvPr, "hidden") === "1") return;
  const rect = { x: xf.x, y: xf.y, w: xf.w, h: xf.h };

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

  const prst = attr(kid(spPr, "prstGeom"), "prst") ?? (kid(spPr, "custGeom") ? "custGeom" : "rect");
  const isLine = LINES.has(prst) || sp.name === "cxnSp";
  if (isLine) {
    const x1 = xf.flipH ? xf.x + xf.w : xf.x, x2 = xf.flipH ? xf.x : xf.x + xf.w;
    const y1 = xf.flipV ? xf.y + xf.h : xf.y, y2 = xf.flipV ? xf.y : xf.y + xf.h;
    c.sink.items.push({ type: "line", x1, y1, x2, y2, color: stroke ?? "#000000", width: sw, dash: ln?.dash });
  } else if (ELLIPSE.has(prst)) drawSolid(c, ellipsePath(rect.x, rect.y, rect.w, rect.h), rect, "path", fillColor, stroke, sw);
  else if (POLY[prst]) drawSolid(c, polyPath(POLY[prst]!, rect.x, rect.y, rect.w, rect.h, xf.rot, xf.flipH, xf.flipV), rect, "path", fillColor, stroke, sw);
  else if (prst === "custGeom") {
    const d = custPath(kid(spPr, "custGeom"), rect);
    if (d) drawSolid(c, d, rect, "path", fillColor, stroke, sw); else drawSolid(c, undefined, rect, "rect", fillColor, stroke, sw);
  } else if (xf.rot && fillColor) drawSolid(c, polyPath([[0, 0], [1, 0], [1, 1], [0, 1]], rect.x, rect.y, rect.w, rect.h, xf.rot, xf.flipH, xf.flipV), rect, "path", fillColor, stroke, sw);
  else {
    const round = ROUND.has(prst);
    drawSolid(c, undefined, rect, round ? "round" : "rect", fillColor, stroke, sw, round ? Math.min(rect.w, rect.h) * (prst === "flowChartTerminator" ? 0.5 : 0.16667) : 0);
  }

  const tx = kid(sp, "txBody");
  if (tx && !(inherited && ph)) {
    if (kids(tx, "p").some((p) => textOf(p).trim() !== "" || kids(p, "r").length)) layoutText(c, tx, ph, sp, rect, false);
  }
  const link = linkFrom(c, kid(cNvPr, "hlinkClick"), rect);
  if (link) c.sink.links.push(link);
  c.sink.shapes.push({ shapeId, rect, link });
}

function custPath(cg: XNode | undefined, r: { x: number; y: number; w: number; h: number }): string | undefined {
  const paths = kids(kid(cg, "pathLst"), "path");
  if (!paths.length) return undefined;
  const n = (v: number) => Math.round(v * 100) / 100;
  let d = "";
  for (const p of paths) {
    const pw = numAttr(p, "w") || 1, ph = numAttr(p, "h") || 1;
    const pt = (q: XNode | undefined) => `${n(r.x + ((numAttr(q, "x") ?? 0) / pw) * r.w)} ${n(r.y + ((numAttr(q, "y") ?? 0) / ph) * r.h)}`;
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
  const xf0 = readXfrm(path(pic, "spPr", "xfrm"));
  if (!xf0) return;
  const xf = mapXf(xf0, g);
  const rel = resolveRel(c, attr(path(pic, "blipFill", "blip"), "embed"));
  const rect = { x: xf.x, y: xf.y, w: xf.w, h: xf.h };
  const cNvPr = path(pic, "nvPicPr", "cNvPr");
  const mime = rel && !rel.external ? mimeForPart(rel.target) : undefined;
  const bytes = mime && rel ? c.env.deck.pkg.bytes(rel.target) : undefined;
  if (bytes && mime && bytes.length < 32 * 1024 * 1024) c.sink.items.push({ type: "image", ...rect, mime, bytes });
  else c.sink.items.push({ type: "rect", ...rect, fill: "#eeeeee", stroke: "#bbbbbb", strokeWidth: 0.5 });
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
  const grid = kids(kid(tbl, "tblGrid"), "gridCol").map((q) => (numAttr(q, "w") ?? 0) / EMU_PER_PT * (xf.w / Math.max(1, xf0.w)));
  const pr = kid(tbl, "tblPr");
  const firstRow = attr(pr, "firstRow") === "1", band = attr(pr, "bandRow") === "1";
  const accent = c.theme.colors.accent1 ?? "#4472c4";
  let y = rect.y;
  kids(tbl, "tr").forEach((tr, ri) => {
    const h = ((numAttr(tr, "h") ?? 370840) / EMU_PER_PT) * (xf.h / Math.max(1, xf0.h));
    let x = rect.x, col = 0;
    for (const tc of kids(tr, "tc")) {
      const span = numAttr(tc, "gridSpan") ?? 1;
      if (attr(tc, "hMerge") === "1" || attr(tc, "vMerge") === "1") { col += 1; x += grid[col - 1] ?? 0; continue; }
      const w = grid.slice(col, col + span).reduce((a, b) => a + b, 0);
      col += span;
      const tcPr = kid(tc, "tcPr");
      const explicit = fillOf(tcPr, c.theme);
      const fillColor = explicit?.kind === "solid" ? explicit.color : explicit?.kind === "none" ? undefined
        : attr(pr, "tableStyleId") || firstRow ? (firstRow && ri === 0 ? accent : band ? mix(accent, "#ffffff", ri % 2 ? 0.8 : 0.9) : undefined) : undefined;
      c.sink.items.push({ type: "rect", x, y, w, h, fill: fillColor, stroke: "#999999", strokeWidth: 0.5 });
      const tx = kid(tc, "txBody");
      if (tx) {
        const headerStyle: TextProps | undefined = firstRow && ri === 0 && !explicit ? { bold: true, color: "#ffffff", size: 14 } : { size: 14 };
        layoutText(c, tx, undefined, undefined, { x, y, w, h }, true, headerStyle);
      }
      x += w;
    }
    y += h;
  });
}

function drawTree(c: Ctx, tree: XNode | undefined, g: GroupMap, inherited: boolean): void {
  for (const n of kids(tree)) {
    switch (n.name) {
      case "sp": case "cxnSp": drawShape(c, n, g, inherited); break;
      case "pic": if (!inherited) drawPic(c, n, g); break;
      case "graphicFrame": if (!inherited) drawFrame(c, n, g); break;
      case "grpSp": {
        const xp = kid(kid(n, "grpSpPr"), "xfrm");
        const off = kid(xp, "off"), ext = kid(xp, "ext"), cho = kid(xp, "chOff"), che = kid(xp, "chExt");
        if (!off || !ext || !cho || !che) { drawTree(c, n, g, inherited); break; }
        const cw = (numAttr(che, "cx") ?? 1) || 1, ch = (numAttr(che, "cy") ?? 1) || 1;
        const sx = ((numAttr(ext, "cx") ?? cw) / cw) * g.sx, sy = ((numAttr(ext, "cy") ?? ch) / ch) * g.sy;
        const sub: GroupMap = {
          sx, sy,
          ox: g.ox + (((numAttr(off, "x") ?? 0) / EMU_PER_PT) - ((numAttr(cho, "x") ?? 0) / EMU_PER_PT) * ((numAttr(ext, "cx") ?? cw) / cw)) * g.sx,
          oy: g.oy + (((numAttr(off, "y") ?? 0) / EMU_PER_PT) - ((numAttr(cho, "y") ?? 0) / EMU_PER_PT) * ((numAttr(ext, "cy") ?? ch) / ch)) * g.sy,
        };
        // Child xfrm values are in EMU/12700 pt units already; map them through the group transform.
        drawTree(c, n, { ...sub, ox: sub.ox, oy: sub.oy }, inherited);
        break;
      }
      case "AlternateContent": drawTree(c, kid(n, "Choice") ?? n, g, inherited); break;
      default: break;
    }
  }
}

function background(node: XNode | undefined, t: Theme): string | undefined {
  const bg = path(node, "cSld", "bg");
  if (!bg) return undefined;
  const f = fillOf(kid(bg, "bgPr"), t);
  if (f?.kind === "solid") return f.color;
  const ref = kid(bg, "bgRef");
  return ref ? colorOf(ref, t) : undefined;
}

export function renderSlide(deck: Deck, index: number, measurer: TextMeasurer): SlideRender {
  const def = deck.slides[index]!;
  const pkg = deck.pkg;
  const slideX = pkg.xml(def.part)!;
  const layoutX = def.layout ? pkg.xml(def.layout) : undefined;
  const masterX = def.master ? pkg.xml(def.master) : undefined;
  const themeRel = def.master ? pkg.rels(def.master).find((r) => r.type === "theme") : undefined;
  const theme = parseTheme(themeRel ? pkg.xml(themeRel.target) : undefined, kid(masterX, "clrMap"));
  // A layout may override the master's colour mapping.
  const override = kid(kid(layoutX, "clrMapOvr"), "overrideClrMapping");
  if (override) for (const [k, v] of Object.entries(override.attrs)) theme.clrMap[k] = v;

  const phOnly = (tree: XNode | undefined) => kids(tree, "sp").filter((s) => phOf(s));
  const sink: SlideRender = { scene: { width: deck.size.w, height: deck.size.h, items: [] }, links: [], runs: [], shapes: [] };
  const ctx: Ctx = {
    sink: { items: sink.scene.items, links: sink.links, runs: sink.runs, shapes: sink.shapes },
    theme, slideIndex: index, slidePart: def.part,
    layoutPh: phOnly(path(layoutX, "cSld", "spTree")), masterPh: phOnly(path(masterX, "cSld", "spTree")),
    masterStyles: kid(masterX, "txStyles"), env: { measurer, deck }, tablePart: def.part, warnings: new Set(),
  };

  sink.scene.background = background(slideX, theme) ?? background(layoutX, theme) ?? background(masterX, theme) ?? "#ffffff";
  const ident: GroupMap = { ox: 0, oy: 0, sx: 1, sy: 1 };

  // Non-placeholder shapes of the master and layout sit under the slide's own shapes.
  const showMaster = attr(slideX, "showMasterSp") !== "0" && attr(layoutX, "showMasterSp") !== "0";
  const drawDecor = (x: XNode | undefined, part: string) => {
    const tree = path(x, "cSld", "spTree");
    const saved = ctx.slidePart; ctx.slidePart = part;
    const shapes = kids(tree).filter((s) => !(s.name === "sp" && phOf(s)));
    const fake: XNode = { name: "spTree", attrs: {}, children: shapes };
    drawTree(ctx, fake, ident, false);
    ctx.slidePart = saved;
  };
  if (showMaster && def.master) drawDecor(masterX, def.master);
  if (def.layout && attr(layoutX, "showMasterSp") !== "0") drawDecor(layoutX, def.layout);

  // Master/layout decorations must not count as clickable slide shapes.
  sink.shapes.length = 0; sink.links.length = 0; sink.runs.length = 0;
  drawTree(ctx, path(slideX, "cSld", "spTree"), ident, false);
  for (const w of ctx.warnings) if (!deck.warnings.includes(w)) deck.warnings.push(w);
  return sink;
}
