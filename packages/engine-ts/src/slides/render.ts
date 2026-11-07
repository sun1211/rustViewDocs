// Slide renderer: master → layout → slide inheritance, shapes, groups, pictures (crop), tables, charts, text,
// links, media and the text layer. Produces a scene; `render-scene.ts` rasterises it.
// Engine: $DECKCRAFT render::place_slide / render_slide, model::resolve (placeholder inheritance).

import type { LinkRegion, LinkTarget, MediaItem, RectPt, TextRun } from "@viewdocs/core";
import { chartDrawing } from "../chart/chart.js";
import { EMU_PER_PT, mix } from "../color.js";
import type { FontDb } from "../fonts/font-db.js";
import { mimeForPart } from "../package/opc.js";
import { attr, kid, kids, numAttr, path, textOf, type XNode } from "../package/xml.js";
import { metafileItems, parseMetafile } from "../image/metafile.js";
import { offsetItem } from "../scene/offset.js";
import type { FontSpec, Glow, Paint, Reflection, Scene, SceneItem, Shadow } from "../scene/scene.js";
import type { OpcPackage } from "../package/opc.js";
import { allDesc, findDesc, phOf, type Deck } from "./deck.js";
import { ELLIPSE, LINES, POLY, ROUND, ellipsePath, polyPath } from "./shapes.js";
import { colorOf, fillOf, lineOf, parseTheme, type Fill, type Theme } from "./theme.js";

/** A shape on the slide for hit testing and animation targeting. */
export interface PlacedShape {
  readonly shapeId: number; readonly rect: RectPt; readonly link?: LinkRegion;
  /** The shape's name (cNvPr name) and text, used to match shapes between slides (Morph). */
  readonly name?: string; readonly text?: string;
}
/** Everything a slide render produces. */
export interface SlideRender {
  readonly scene: Scene; readonly links: LinkRegion[]; readonly runs: TextRun[]; readonly shapes: PlacedShape[]; readonly media: MediaItem[];
  /** The slide's theme (animation colours are resolved against it). */
  readonly theme?: Theme;
  /** Index of the first scene item of the slide's own shapes (earlier items are master and layout decorations). */
  firstShapeItem?: number;
}

/** The font metrics slide text needs (the font database, or the Word layout's measurer). */
type TextMetrics = Pick<FontDb, "measure" | "edges" | "vertical">;

/** Where a shape sits when the host draws its text: the box in the drawing's space, its turn and its flips. */
export interface ShapeBox { readonly rect: RectPt; readonly rot: number; readonly flipH: boolean; readonly flipV: boolean }

/** What a host that lays shape text out itself (Word text boxes) hands back: primitives, text runs and links in the drawing's space. */
export interface HostText { readonly items: readonly SceneItem[]; readonly runs: readonly TextRun[]; readonly links?: readonly LinkRegion[] }

/** Draws the text of a shape that has no `txBody` (Word's `wps:txbx`); `undefined` = the shape has no text for the host. */
export type ShapeTextHook = (sp: XNode, box: ShapeBox) => HostText | undefined;

interface Xf { x: number; y: number; w: number; h: number; rot: number; flipH: boolean; flipV: boolean }
interface GroupMap { ox: number; oy: number; sx: number; sy: number }

/** xfrm → transform in points; rotation in degrees. */
function readXfrm(x: XNode | undefined): Xf | undefined {
  // Offset and extent in EMU (12700 per point); a transform without both is unusable
  const off = kid(x, "off"), ext = kid(x, "ext");
  if (!off || !ext) return undefined;
  return {
    x: (numAttr(off, "x") ?? 0) / EMU_PER_PT, y: (numAttr(off, "y") ?? 0) / EMU_PER_PT,
    w: (numAttr(ext, "cx") ?? 0) / EMU_PER_PT, h: (numAttr(ext, "cy") ?? 0) / EMU_PER_PT,
    // Rotation is stored in 60000ths of a degree
    rot: (numAttr(x, "rot") ?? 0) / 60000, flipH: attr(x, "flipH") === "1", flipV: attr(x, "flipV") === "1",
  };
}
/** Maps a child transform through a group transform. */
const mapXf = (xf: Xf, g: GroupMap): Xf => ({ ...xf, x: g.ox + xf.x * g.sx, y: g.oy + xf.y * g.sy, w: xf.w * g.sx, h: xf.h * g.sy });

/** Paragraph/run properties accumulated through the style cascade. */
interface TextProps {
  size?: number; bold?: boolean; italic?: boolean; underline?: boolean; strike?: boolean; color?: string; font?: string; baseline?: number;
  align?: string; marL?: number; indent?: number; spcBef?: { pct?: number; pts?: number }; spcAft?: { pct?: number; pts?: number };
  lnPct?: number; lnPts?: number; bullet?: { char?: string; auto?: string; none?: boolean; start?: number }; buColor?: string; buFont?: string;
}

/** Merges one list-style level (or a paragraph's pPr). */
function mergeLevel(into: TextProps, pPr: XNode | undefined, t: Theme): void {
  if (!pPr) return;
  // Alignment, indents (EMU → pt), spacing, bullets
  const al = attr(pPr, "algn"); if (al) into.align = al;
  const ml = numAttr(pPr, "marL"); if (ml !== undefined) into.marL = ml / EMU_PER_PT;
  const ind = numAttr(pPr, "indent"); if (ind !== undefined) into.indent = ind / EMU_PER_PT;
  // Spacing is absolute (spcPts, 1/100 pt) or a percentage of the line (spcPct)
  const sp = (n: XNode | undefined): { pct?: number; pts?: number } | undefined => (n ? (kid(n, "spcPts") ? { pts: (numAttr(kid(n, "spcPts"), "val") ?? 0) / 100 } : { pct: (numAttr(kid(n, "spcPct"), "val") ?? 0) / 100000 }) : undefined);
  const sb = sp(kid(pPr, "spcBef")); if (sb) into.spcBef = sb;
  const sa = sp(kid(pPr, "spcAft")); if (sa) into.spcAft = sa;
  const ln = kid(pPr, "lnSpc");
  if (kid(ln, "spcPct")) { into.lnPct = (numAttr(kid(ln, "spcPct"), "val") ?? 100000) / 100000; delete into.lnPts; }
  if (kid(ln, "spcPts")) { into.lnPts = (numAttr(kid(ln, "spcPts"), "val") ?? 1200) / 100; delete into.lnPct; }
  // Bullets: none, a character, or automatic numbering (scheme + start)
  if (kid(pPr, "buNone")) into.bullet = { none: true };
  else if (kid(pPr, "buChar")) into.bullet = { char: attr(kid(pPr, "buChar"), "char") ?? "•" };
  else if (kid(pPr, "buAutoNum")) into.bullet = { auto: attr(kid(pPr, "buAutoNum"), "type") ?? "arabicPeriod", start: numAttr(kid(pPr, "buAutoNum"), "startAt") ?? 1 };
  const bc = colorOf(kid(pPr, "buClr"), t); if (bc) into.buColor = bc;
  const bf = attr(kid(pPr, "buFont"), "typeface"); if (bf) into.buFont = bf;
  mergeRun(into, kid(pPr, "defRPr"), t);
}

/** Merges run properties (size in 1/100 pt, theme fonts, colours, baseline shift). */
function mergeRun(into: TextProps, r: XNode | undefined, t: Theme): void {
  if (!r) return;
  // Size in hundredths of a point (bounded); toggles only override when present
  const sz = numAttr(r, "sz"); if (sz !== undefined && sz > 0 && sz < 400000) into.size = sz / 100;
  const b = attr(r, "b"); if (b !== undefined) into.bold = b === "1" || b === "true";
  const i = attr(r, "i"); if (i !== undefined) into.italic = i === "1" || i === "true";
  const u = attr(r, "u"); if (u !== undefined) into.underline = u !== "none";
  const s = attr(r, "strike"); if (s !== undefined) into.strike = s !== "noStrike";
  // Baseline shift in thousandths of a percent: positive = superscript, negative = subscript
  const bl = numAttr(r, "baseline"); if (bl !== undefined) into.baseline = bl / 100000;
  // Run colour: solid fill, or the first stop of a gradient fill
  const fill = kid(r, "solidFill") ?? kid(r, "gradFill"); if (fill) { const c = colorOf(fill.name === "gradFill" ? kid(kid(fill, "gsLst"), "gs") : fill, t); if (c) into.color = c; }
  // +mj-lt / +mn-lt refer to the theme's major (headings) and minor (body) fonts
  const lat = attr(kid(r, "latin"), "typeface");
  if (lat) into.font = lat === "+mj-lt" ? t.major : lat === "+mn-lt" ? t.minor : lat;
}

/** Automatic numbering label (arabic, roman, letters; period or parentheses). */
function autoLabel(scheme: string, n: number): string {
  // Numeral systems: Roman (greedy by value) and bijective base-26 letters
  const roman = (k: number): string => { let o = ""; for (const [v, s] of [[1000, "m"], [900, "cm"], [500, "d"], [400, "cd"], [100, "c"], [90, "xc"], [50, "l"], [40, "xl"], [10, "x"], [9, "ix"], [5, "v"], [4, "iv"], [1, "i"]] as const) while (k >= v) { o += s; k -= v; } return o; };
  const alpha = (k: number): string => { let s = ""; for (let x = k; x > 0; x = Math.floor((x - 1) / 26)) s = String.fromCharCode(97 + ((x - 1) % 26)) + s; return s; };
  // Pick the system from the scheme name, then the punctuation (period, right parenthesis, both, plain)
  const base = scheme.startsWith("romanLc") ? roman(n) : scheme.startsWith("romanUc") ? roman(n).toUpperCase() : scheme.startsWith("alphaLc") ? alpha(n) : scheme.startsWith("alphaUc") ? alpha(n).toUpperCase() : String(n);
  return scheme.endsWith("ParenBoth") ? `(${base})` : scheme.endsWith("ParenR") ? `${base})` : scheme.endsWith("Plain") ? base : `${base}.`;
}

/** Rendering context for one slide. */
interface Ctx {
  readonly out: SlideRender;
  readonly items: SceneItem[];
  readonly theme: Theme;
  readonly slideIndex: number;
  part: string;
  readonly layoutPh: XNode[];
  readonly masterPh: XNode[];
  readonly masterStyles: XNode | undefined;
  readonly deck: Deck;
  readonly fonts: TextMetrics;
  readonly maxMediaBytes: number;
  /** Shape id stamped on every item emitted while drawing a shape (animation targeting). */
  shape: number | undefined;
  /** While drawing the inside of a graphic frame (SmartArt), the frame's id owns every item and hit area. */
  owner?: number | undefined;
  /** Lays out the text of shapes the host owns (Word text boxes); slides leave it unset. */
  hostText?: ShapeTextHook | undefined;
}

/** Adds an item, tagged with the owning frame or the current shape. */
function emit(c: Ctx, it: SceneItem): void {
  const tag = c.owner ?? c.shape;
  c.items.push(tag === undefined ? it : { ...it, shape: tag });
}

/** Records a placed shape for hit testing, unless it is part of a frame that is already recorded. */
function place(c: Ctx, sh: PlacedShape): void {
  if (c.owner === undefined) c.out.shapes.push(sh);
}

/** Matching placeholder in a layout/master list (same index and type, else same type). */
function phMatch(list: readonly XNode[], ph: { type?: string | undefined; idx?: string | undefined } | undefined): XNode | undefined {
  if (!ph) return undefined;
  // Title-like and body-like types are interchangeable between slide and layout
  const norm = (t: string | undefined): string => (t === "ctrTitle" ? "title" : t === "subTitle" ? "body" : t ?? "body");
  const byIdx = ph.idx !== undefined ? list.find((s) => phOf(s)?.idx === ph.idx && norm(phOf(s)?.type) === norm(ph.type)) : undefined;
  return byIdx ?? list.find((s) => norm(phOf(s)?.type) === norm(ph.type) && (ph.idx === undefined || phOf(s)?.idx === undefined || ph.type === "title" || ph.type === "ctrTitle"));
}

/** Master text style for a placeholder type. */
function styleKey(type: string | undefined): "titleStyle" | "bodyStyle" | "otherStyle" {
  if (type === "title" || type === "ctrTitle") return "titleStyle";
  if (type === undefined || ["body", "subTitle", "obj"].includes(type)) return "bodyStyle";
  return "otherStyle";
}

/** Relationship of the part being drawn (slide, or layout/master while drawing their decorations). */
function rel(c: Ctx, id: string | undefined): ReturnType<Deck["pkg"]["relById"]> {
  return id ? c.deck.pkg.relById(c.part, id) : undefined;
}

/** a:hlinkClick → link target (external URL, slide jump, or show action). External links are never fetched. */
function linkFrom(c: Ctx, click: XNode | undefined, rect: RectPt): LinkRegion | undefined {
  if (!click) return undefined;
  // The click's relationship gives external URLs and slide-jump targets; built-in actions are named in the action attribute
  const r = rel(c, attr(click, "r:id") ?? attr(click, "id"));
  const action = attr(click, "action") ?? "";
  let target: LinkTarget | undefined;
  // External hyperlink (shown to the user, opened only after the link policy check)
  if (r?.external) target = { kind: "url", url: r.target };
  else if (r && action.includes("sldjump")) { const i = c.deck.slides.findIndex((s) => s.part === r.target); if (i >= 0) target = { kind: "slide", slide: i }; }
  else if (action.includes("nextslide")) target = { kind: "action", action: "next" };
  else if (action.includes("previousslide") || action.includes("prevslide")) target = { kind: "action", action: "previous" };
  else if (action.includes("firstslide")) target = { kind: "action", action: "first" };
  else if (action.includes("lastslide")) target = { kind: "action", action: "last" };
  else if (action.includes("endshow")) target = { kind: "action", action: "end-show" };
  return target ? { rect, target } : undefined;
}

interface RunAtom { text: string; w: number; font: FontSpec; color: string; underline: boolean; strike: boolean; link?: XNode | undefined; space: boolean; br?: boolean; dy: number }

/** Lays out and draws a text body in a box: insets, anchoring, cascade, wrapping, autofit, bullets. */
function drawText(c: Ctx, tx: XNode, ph: { type?: string | undefined; idx?: string | undefined } | undefined, box: RectPt, isCell: boolean, defaults: TextProps = {}): void {
  const t = c.theme, bodyPr = kid(tx, "bodyPr");
  // Insets in EMU (defaults 0.1" left/right, 0.05" top/bottom)
  const ins = (n: string, d: number): number => (numAttr(bodyPr, n) ?? d) / EMU_PER_PT;
  const l = ins("lIns", 91440), tp = ins("tIns", 45720), r = ins("rIns", 91440), b = ins("bIns", 45720);
  const width = Math.max(4, box.w - l - r), height = Math.max(4, box.h - tp - b);
  // Vertical anchor: titles default to centre, others to the top
  const anchor = attr(bodyPr, "anchor") ?? (ph?.type === "title" || ph?.type === "ctrTitle" ? "ctr" : "t");
  const wrap = attr(bodyPr, "wrap") !== "none";
  const fontScaleAttr = numAttr(kid(bodyPr, "normAutofit"), "fontScale");
  const lnReduce = (numAttr(kid(bodyPr, "normAutofit"), "lnSpcReduction") ?? 0) / 100000;
  const hasNormAutofit = !!kid(bodyPr, "normAutofit");
  // Cascade, lowest priority first: master text styles, master shape, layout shape, the shape itself
  const key = ph ? styleKey(ph.type) : "otherStyle";
  const lstOf = (s: XNode | undefined): XNode | undefined => path(s, "txBody", "lstStyle");
  const sources = [isCell ? kid(c.masterStyles, "otherStyle") : kid(c.masterStyles, key), lstOf(phMatch(c.masterPh, ph)), lstOf(phMatch(c.layoutPh, ph)), kid(tx, "lstStyle")];
  const paras = kids(tx, "p");
  interface Laid { lines: RunAtom[][]; props: TextProps; lh: number; label?: string | undefined; labelFont?: FontSpec | undefined; labelColor?: string | undefined; before: number; after: number }
  // Lays out every paragraph at a font scale (autofit retries smaller)
  const build = (scale: number): Laid[] => {
    // One laid-out entry per paragraph; auto-number counters per list level
    const out: Laid[] = [];
    const counters = new Map<number, number>();
    for (const p of paras) {
      // Paragraph level selects the list-style level of every cascade source
      const pPr = kid(p, "pPr");
      const lvl = Math.min(8, numAttr(pPr, "lvl") ?? 0);
      const props: TextProps = { ...defaults };
      for (const s of sources) mergeLevel(props, kid(s, `lvl${lvl + 1}pPr`), t);
      mergeLevel(props, pPr, t);
      const atoms: RunAtom[] = [];
      // Runs and fields become measured word atoms; line breaks force a new line
      for (const child of kids(p)) {
        if (child.name === "r" || child.name === "fld") {
          const rp: TextProps = { ...props };
          mergeRun(rp, kid(child, "rPr"), t);
          // Slide-number fields show the live number; date fields their stored text
          const raw = child.name === "fld" && attr(child, "type")?.startsWith("slidenum") ? String(c.slideIndex + 1) : textOf(kid(child, "t"));
          const shift = rp.baseline ?? 0;
          const size = (rp.size ?? 18) * scale * (shift ? 0.67 : 1);
          const font: FontSpec = { family: rp.font ?? t.minor, size, bold: !!rp.bold, italic: !!rp.italic };
          c.deck.fonts.add(font.family);
          const link = kid(kid(child, "rPr"), "hlinkClick");
          const color = rp.color ?? (link ? t.colors.hlink ?? "#0563c1" : "#000000");
          // Words and spaces are measured separately so wrapping breaks between words
          for (const part of raw.split(/(\s+)/)) {
            if (!part) continue;
            const space = /^\s+$/.test(part), txt = space ? " " : part;
            atoms.push({ text: txt, w: c.fonts.measure(txt, font), font, color, underline: !!rp.underline || !!link, strike: !!rp.strike, link, space, dy: -shift * (rp.size ?? 18) * scale });
          }
        } else if (child.name === "br") atoms.push({ text: "", w: 0, font: { family: t.minor, size: (props.size ?? 18) * scale, bold: false, italic: false }, color: "#000000", underline: false, strike: false, space: false, br: true, dy: 0 });
      }
      const endSize = numAttr(kid(p, "endParaRPr"), "sz");
      const marL = props.marL ?? 0;
      // Bullets: characters, or automatic numbers counted per level (reset by unnumbered paragraphs)
      let label: string | undefined;
      if (props.bullet && !props.bullet.none && atoms.some((a) => !a.space)) {
        if (props.bullet.auto) { const n = (counters.get(lvl) ?? (props.bullet.start ?? 1) - 1) + 1; counters.set(lvl, n); label = autoLabel(props.bullet.auto, n); }
        else label = props.bullet.char ?? "•";
      } else counters.delete(lvl);
      // Greedy wrap into the box width
      const lines: RunAtom[][] = [[]];
      // Wrapped text starts at the left margin; the bullet sits in the hanging indent before it
      let x = marL;
      let cur = lines[0]!;
      for (const a of atoms) {
        if (a.br) { cur = []; lines.push(cur); x = marL; continue; }
        if (a.space && cur.length === 0) continue;
        if (wrap && !a.space && x + a.w > width + 0.01 && cur.some((q) => !q.space)) { cur = []; lines.push(cur); x = marL; }
        cur.push(a); x += a.w;
      }
      // Paragraph font size: the largest run, or the end-of-paragraph size for empty paragraphs
      const size = atoms.length ? Math.max(...atoms.map((a) => a.font.size)) : (endSize ? endSize / 100 : props.size ?? 18) * scale;
      // Line height: font metrics × spacing percentage (minus autofit reduction) or absolute points
      const v = c.fonts.vertical({ family: atoms[0]?.font.family ?? t.minor, size, bold: false, italic: false });
      const natural = (v.ascent + v.descent + v.lineGap) || size * 1.2;
      const lh = props.lnPts !== undefined ? props.lnPts * scale : natural * Math.max(0.5, (props.lnPct ?? 1) - lnReduce);
      const before = props.spcBef?.pts ?? (props.spcBef?.pct ?? 0) * size * 1.2, after = props.spcAft?.pts ?? (props.spcAft?.pct ?? 0) * size * 1.2;
      const labelFont = label ? { family: props.buFont && !/symbol|wingding/i.test(props.buFont) ? props.buFont : atoms[0]?.font.family ?? t.minor, size: atoms[0]?.font.size ?? size, bold: false, italic: false } : undefined;
      out.push({ lines, props, lh, label, labelFont, labelColor: props.buColor ?? atoms.find((a) => !a.space)?.color, before, after });
    }
    return out;
  };
  // Autofit: the stored scale, or shrink in 10 % steps until the text fits (minimum ~53 %)
  let scale = fontScaleAttr !== undefined ? fontScaleAttr / 100000 : 1;
  let laid = build(scale);
  const total = (ls: Laid[]): number => ls.reduce((a, q, i) => a + (i ? q.before : 0) + q.lines.length * q.lh + (i < ls.length - 1 ? q.after : 0), 0);
  if (hasNormAutofit && fontScaleAttr === undefined) for (let k = 0; k < 6 && total(laid) > height; k++) { scale *= 0.9; laid = build(scale); }
  let y = box.y + tp + (anchor === "ctr" ? (height - total(laid)) / 2 : anchor === "b" ? height - total(laid) : 0);
  laid.forEach((q, qi) => {
    if (qi) y += q.before;
    q.lines.forEach((line, li) => {
      const trimmed = [...line];
      while (trimmed.length && trimmed[trimmed.length - 1]!.space) trimmed.pop();
      const lw = trimmed.reduce((a, s) => a + s.w, 0);
      const marL = q.props.marL ?? 0, algn = q.props.align ?? "l";
      const baseline = y + q.lh * 0.8;
      // Alignment within the text box (centre/right measure the line)
      let x = box.x + l + (algn === "ctr" ? marL + (width - marL - lw) / 2 : algn === "r" ? width - lw : marL);
      if (li === 0 && q.label && q.labelFont) {
        // The bullet sits at marL + indent (hanging), the text at marL
        const lx = box.x + l + Math.max(0, marL + (q.props.indent ?? 0));
        emit(c, { type: "text", x: algn === "l" ? lx : x - c.fonts.measure(`${q.label} `, q.labelFont), y: baseline, text: q.label, font: q.labelFont, color: q.labelColor ?? "#000000", width: c.fonts.measure(q.label, q.labelFont) });
      }
      const texts: string[] = [], edges: number[] = [];
      for (let i = 0; i < trimmed.length;) {
        // Merge neighbouring atoms with identical look into single text items
        const a = trimmed[i]!;
        let j = i, text = "", w = 0;
        while (j < trimmed.length && trimmed[j]!.font === a.font && trimmed[j]!.color === a.color && trimmed[j]!.link === a.link && trimmed[j]!.underline === a.underline && trimmed[j]!.dy === a.dy) { text += trimmed[j]!.text; w += trimmed[j]!.w; j++; }
        emit(c, { type: "text", x, y: baseline + a.dy, text, font: a.font, color: a.color, width: w, underline: a.underline, strike: a.strike });
        if (a.link) { const lr = linkFrom(c, a.link, { x, y, w, h: q.lh }); if (lr) c.out.links.push(lr); }
        // Text layer: character edges across the merged run
        const e = c.fonts.edges(text, a.font);
        if (edges.length === 0) edges.push(x);
        for (let k = 1; k < e.length; k++) edges.push(x + (e[k] ?? 0));
        texts.push(text);
        x += w; i = j;
      }
      const joined = texts.join("");
      if (joined.trim() && edges.length === joined.length + 1) c.out.runs.push({ rect: { x: edges[0]!, y, w: edges[edges.length - 1]! - edges[0]!, h: q.lh }, text: joined, edgesPt: edges });
      y += q.lh;
    });
    y += q.after;
  });
}

/** Arrowhead triangle at the end of a line pointing from (x0,y0) to (x1,y1). */
function arrowHead(x0: number, y0: number, x1: number, y1: number, w: number): string {
  const len = Math.hypot(x1 - x0, y1 - y0) || 1, ux = (x1 - x0) / len, uy = (y1 - y0) / len;
  // Head size scales with the line width (Office "medium" ≈ 3× the width)
  const s = Math.max(4, w * 3), bx = x1 - ux * s, by = y1 - uy * s;
  return `M${x1} ${y1} L${bx - uy * s * 0.5} ${by + ux * s * 0.5} L${bx + uy * s * 0.5} ${by - ux * s * 0.5} Z`;
}

/** Converts a fill to a paint (pictures are drawn separately). */
function paintOf(f: Fill): Paint | undefined {
  // Pictures and "no fill" have no paint; they are handled by the caller
  if (!f) return undefined;
  if (f.kind === "solid") return f.color;
  if (f.kind === "gradient") return f.gradient;
  return undefined;
}

/**
 * Outer shadow of a shape (a:effectLst/a:outerShdw): distance and direction give the offset, blurRad the softness,
 * the colour child (with alpha) the paint. Engine: $DECKCRAFT model Effect::OuterShadow.
 */
function shadowOf(spPr: XNode | undefined, t: Theme): Shadow | undefined {
  const sh = kid(kid(spPr, "effectLst"), "outerShdw");
  if (!sh) return undefined;
  // EMU distances, direction in 60000ths of a degree (0 = right, 90 = down)
  const dist = Math.min(200, (numAttr(sh, "dist") ?? 0) / EMU_PER_PT), dir = ((numAttr(sh, "dir") ?? 0) / 60000) * (Math.PI / 180);
  const blur = Math.min(100, Math.max(0, (numAttr(sh, "blurRad") ?? 0) / EMU_PER_PT));
  const color = colorOf(sh, t) ?? "#00000066";
  return { dx: Math.cos(dir) * dist, dy: Math.sin(dir) * dist, blur, color };
}

/** Effects drawn by the scene renderer, read from a:effectLst. */
interface ShapeEffects { shadow?: Shadow; glow?: Glow; softEdge?: number; reflection?: Reflection }

/** Effect-list children the renderer draws; others are reported with `effect-not-drawn`. */
const DRAWN_EFFECTS = new Set(["outerShdw", "glow", "softEdge", "reflection"]);

/**
 * Outer shadow, glow, soft edges and reflection of a shape (a:effectLst). Sizes are EMU, alphas and positions in
 * thousandths of a percent. Engine: $DECKCRAFT model style::Effects (Glow, soft_edge, Reflection).
 */
function effectsOf(spPr: XNode | undefined, t: Theme): ShapeEffects {
  const lst = kid(spPr, "effectLst"), out: ShapeEffects = {};
  const shadow = shadowOf(spPr, t);
  if (shadow) out.shadow = shadow;
  // Glow: radius and colour (Office's default glow colours carry an alpha)
  const gl = kid(lst, "glow"), grad = Math.min(150, Math.max(0, (numAttr(gl, "rad") ?? 0) / EMU_PER_PT));
  if (gl && grad > 0) out.glow = { radius: grad, color: colorOf(gl, t) ?? "#ffff00" };
  // Soft edges: the radius of the fade inside the outline
  const se = Math.min(150, Math.max(0, (numAttr(kid(lst, "softEdge"), "rad") ?? 0) / EMU_PER_PT));
  if (se > 0) out.softEdge = se;
  // Reflection: schema defaults are full opacity at the start, none at the end, over the whole height
  const rf = kid(lst, "reflection");
  if (rf) {
    const pct = (name: string, d: number): number => Math.min(1, Math.max(0, (numAttr(rf, name) ?? d) / 100000));
    out.reflection = {
      blur: Math.min(100, Math.max(0, (numAttr(rf, "blurRad") ?? 0) / EMU_PER_PT)), startA: pct("stA", 100000), endA: pct("endA", 0),
      endPos: Math.max(0.01, pct("endPos", 100000)), dist: Math.min(200, Math.max(0, (numAttr(rf, "dist") ?? 0) / EMU_PER_PT)),
      scale: Math.min(2, Math.max(0.01, Math.abs(numAttr(rf, "sy") ?? 100000) / 100000)),
    };
  }
  return out;
}

/** Draws a geometry with paint and outline. */
function drawGeometry(c: Ctx, prst: string, spPr: XNode | undefined, xf: Xf, fill: Paint | undefined, stroke: string | undefined, sw: number, dash: boolean): void {
  // Shared paint/outline properties (and the shape's effects), then the geometry by preset family
  const rect = { x: xf.x, y: xf.y, w: xf.w, h: xf.h };
  const fx = effectsOf(spPr, c.theme);
  const stroked = { ...(stroke ? { stroke, strokeWidth: sw, ...(dash ? { dash } : {}) } : {}), ...fx };
  const filled = fill ? { fill } : {};
  if (!fill && !stroke) return;
  // Ellipses as SVG arcs, known presets as polygons, custom geometry as its own paths
  if (ELLIPSE.has(prst)) emit(c, { type: "path", d: ellipsePath(rect.x, rect.y, rect.w, rect.h), ...filled, ...stroked });
  else if (POLY[prst]) emit(c, { type: "path", d: polyPath(POLY[prst]!, rect.x, rect.y, rect.w, rect.h, xf.rot, xf.flipH, xf.flipV), ...filled, ...stroked });
  else if (prst === "custGeom") {
    const d = custPath(kid(spPr, "custGeom"), rect);
    emit(c, d ? { type: "path", d, ...filled, ...stroked } : { type: "rect", ...rect, ...filled, ...stroked });
  // Rotated rectangles become polygons because scenes carry no transforms
  } else if (xf.rot) emit(c, { type: "path", d: polyPath([[0, 0], [1, 0], [1, 1], [0, 1]], rect.x, rect.y, rect.w, rect.h, xf.rot, xf.flipH, xf.flipV), ...filled, ...stroked });
  else {
    // Rounded rectangles: corner radius from the adjust value (default 16.667 %), terminators fully round
    const round = ROUND.has(prst);
    const adj = Number(/val\s+(\d+)/.exec(attr(kid(kid(kid(spPr, "prstGeom"), "avLst"), "gd"), "fmla") ?? "")?.[1] ?? 16667) / 100000;
    const radius = round ? Math.min(rect.w, rect.h) * (prst === "flowChartTerminator" ? 0.5 : adj) : 0;
    emit(c, { type: "rect", ...rect, ...filled, ...stroked, ...(radius ? { radius } : {}) });
  }
}

/** A shape (sp or cxnSp): position (own or inherited), fills, outline, arrowheads, text, link. */
function drawShape(c: Ctx, sp: XNode, g: GroupMap): void {
  const spPr = kid(sp, "spPr"), ph = phOf(sp);
  // Position: own transform, else the matching layout/master placeholder's
  let xf = readXfrm(kid(spPr, "xfrm")) ?? (ph ? readXfrm(path(phMatch(c.layoutPh, ph), "spPr", "xfrm")) ?? readXfrm(path(phMatch(c.masterPh, ph), "spPr", "xfrm")) : undefined);
  if (!xf) return;
  xf = mapXf(xf, g);
  // PresentationML nests cNvPr in nvSpPr/nvCxnSpPr; Word's wps:wsp carries it directly
  const cNvPr = path(sp, "nvSpPr", "cNvPr") ?? path(sp, "nvCxnSpPr", "cNvPr") ?? kid(sp, "cNvPr");
  if (attr(cNvPr, "hidden") === "1") return;
  const shapeId = numAttr(cNvPr, "id") ?? 0;
  c.shape = shapeId;
  const rect = { x: xf.x, y: xf.y, w: xf.w, h: xf.h };
  // Fill: own, else inherited from the placeholder, else the theme style reference (fillRef idx > 0)
  const style = kid(sp, "style");
  const fillRefColor = colorOf(kid(style, "fillRef"), c.theme), lnRefColor = colorOf(kid(style, "lnRef"), c.theme);
  let fill = fillOf(spPr, c.theme) ?? (ph ? fillOf(path(phMatch(c.layoutPh, ph), "spPr"), c.theme) ?? fillOf(path(phMatch(c.masterPh, ph), "spPr"), c.theme) : undefined);
  if (!fill && (numAttr(kid(style, "fillRef"), "idx") ?? 0) > 0 && fillRefColor) fill = { kind: "solid", color: fillRefColor };
  const ln = lineOf(spPr, c.theme, lnRefColor);
  const stroke = ln ? (ln.none ? undefined : ln.color ?? lnRefColor) : (numAttr(kid(style, "lnRef"), "idx") ?? 0) > 0 ? lnRefColor : undefined;
  const sw = ln?.width ?? 1;
  const prst = attr(kid(spPr, "prstGeom"), "prst") ?? (kid(spPr, "custGeom") ? "custGeom" : "rect");
  // Outer shadows, glow, soft edges and reflection are drawn; other effects (inner shadows, blur, 3-D) are reported
  if (kids(kid(spPr, "effectLst")).some((e) => !DRAWN_EFFECTS.has(e.name))) c.deck.warnings.set("effect-not-drawn", (c.deck.warnings.get("effect-not-drawn") ?? 0) + 1);
  if (LINES.has(prst) || sp.name === "cxnSp") {
    // Lines go corner to corner honouring flips; arrowheads at either end
    const x1 = xf.flipH ? xf.x + xf.w : xf.x, x2 = xf.flipH ? xf.x : xf.x + xf.w, y1 = xf.flipV ? xf.y + xf.h : xf.y, y2 = xf.flipV ? xf.y : xf.y + xf.h;
    const color = stroke ?? "#000000";
    emit(c, { type: "line", x1, y1, x2, y2, color, width: sw, ...(ln?.dash ? { dash: true } : {}) });
    if (ln?.tail) emit(c, { type: "path", d: arrowHead(x1, y1, x2, y2, sw), fill: color });
    if (ln?.head) emit(c, { type: "path", d: arrowHead(x2, y2, x1, y1, sw), fill: color });
  } else {
    // Picture fills draw the image stretched over the shape box, then the outline
    if (fill?.kind === "picture") {
      const r = rel(c, fill.rid), mime = r && !r.external ? mimeForPart(r.target) : undefined, bytes = mime && r ? c.deck.pkg.bytes(r.target) : undefined;
      if (bytes && mime) emit(c, { type: "image", ...rect, mime, bytes, ...(fill.crop ? { crop: fill.crop } : {}) });
    }
    drawGeometry(c, prst, spPr, xf, paintOf(fill), stroke, sw, ln?.dash ?? false);
  }
  // Text on top of the geometry
  const tx = kid(sp, "txBody");
  if (tx && kids(tx, "p").some((p) => textOf(p).trim() !== "")) drawText(c, tx, ph, rect, false);
  else if (c.hostText) {
    // Word text boxes: the host lays the w:txbxContent paragraphs out itself and gives back primitives in this space
    const host = c.hostText(sp, { rect, rot: xf.rot, flipH: xf.flipH, flipV: xf.flipV });
    if (host) {
      for (const it of host.items) emit(c, it);
      c.out.runs.push(...host.runs);
      if (host.links) c.out.links.push(...host.links);
    }
  }
  const link = linkFrom(c, kid(cNvPr, "hlinkClick"), rect);
  if (link) c.out.links.push(link);
  const name = attr(cNvPr, "name"), text = tx ? kids(tx, "p").map((p) => textOf(p)).join("\n") : "";
  place(c, { shapeId, rect, ...(link ? { link } : {}), ...(name ? { name } : {}), ...(text ? { text } : {}) });
  c.shape = undefined;
}

/** Custom geometry: path commands scaled into the box (arcs are approximated by their end points). */
function custPath(cg: XNode | undefined, r: RectPt): string | undefined {
  // Each path has its own coordinate space (w × h) scaled into the shape box
  const paths = kids(kid(cg, "pathLst"), "path");
  if (!paths.length) return undefined;
  const n = (v: number): number => Math.round(v * 100) / 100;
  let d = "";
  // Commands: move, line, cubic and quadratic Béziers, close (arcs are skipped)
  for (const p of paths) {
    const pw = numAttr(p, "w") || 1, ph = numAttr(p, "h") || 1;
    const pt = (q: XNode | undefined): string => `${n(r.x + ((numAttr(q, "x") ?? 0) / pw) * r.w)} ${n(r.y + ((numAttr(q, "y") ?? 0) / ph) * r.h)}`;
    // Path point → slide coordinates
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

/** Media MIME type by extension. */
function mediaMime(name: string): { mime: string; kind: "audio" | "video" } | undefined {
  // MIME type and media kind from the part's extension
  const ext = name.slice(name.lastIndexOf(".") + 1).toLowerCase();
  const video: Record<string, string> = { mp4: "video/mp4", m4v: "video/mp4", mov: "video/quicktime", wmv: "video/x-ms-wmv", avi: "video/x-msvideo", mpg: "video/mpeg", mpeg: "video/mpeg", webm: "video/webm" };
  const audio: Record<string, string> = { mp3: "audio/mpeg", m4a: "audio/mp4", wav: "audio/wav", wma: "audio/x-ms-wma", aac: "audio/aac", ogg: "audio/ogg" };
  return video[ext] ? { mime: video[ext]!, kind: "video" } : audio[ext] ? { mime: audio[ext]!, kind: "audio" } : undefined;
}

/** A picture: crop, placeholder box when undecodable, link, and media (the poster frame is the picture). */
function drawPic(c: Ctx, pic: XNode, g: GroupMap): void {
  // Position: the picture's own transform, or its layout placeholder's
  const ph = phOf(pic);
  const xf0 = readXfrm(path(pic, "spPr", "xfrm")) ?? (ph ? readXfrm(path(phMatch(c.layoutPh, ph), "spPr", "xfrm")) : undefined);
  if (!xf0) return;
  const xf = mapXf(xf0, g);
  // Every item drawn for the picture is tagged with its shape id (animations target it)
  const cNvPr = path(pic, "nvPicPr", "cNvPr");
  const shapeId = numAttr(cNvPr, "id") ?? 0;
  c.shape = shapeId;
  const rect = { x: xf.x, y: xf.y, w: xf.w, h: xf.h };
  // Only internal parts with a known image type are loaded (no network fetches)
  const r = rel(c, attr(path(pic, "blipFill", "blip"), "embed"));
  const mime = r && !r.external ? mimeForPart(r.target) : undefined;
  const bytes = mime && r ? c.deck.pkg.bytes(r.target) : undefined;
  // Picture crop (a:srcRect) in thousandths of a percent of each edge
  const sr = path(pic, "blipFill", "srcRect");
  const crop = sr ? { l: (numAttr(sr, "l") ?? 0) / 100000, t: (numAttr(sr, "t") ?? 0) / 100000, r: (numAttr(sr, "r") ?? 0) / 100000, b: (numAttr(sr, "b") ?? 0) / 100000 } : undefined;
  const fx = effectsOf(kid(pic, "spPr"), c.theme);
  // EMF/WMF pictures are drawn from their records; everything else through the image decoders
  const meta = bytes && (mime === "image/x-emf" || mime === "image/x-wmf") ? parseMetafile(bytes) : undefined;
  if (meta && meta.items.length) for (const it of metafileItems(meta, rect)) emit(c, it);
  else if (bytes && mime && bytes.length < 32 * 1024 * 1024 && mime !== "image/svg+xml" && !meta) emit(c, { type: "image", ...rect, mime, bytes, ...(crop ? { crop } : {}), ...(xf.flipH ? { flipH: true } : {}), ...(xf.flipV ? { flipV: true } : {}), ...fx });
  else { emit(c, { type: "rect", ...rect, fill: "#eeeeee", stroke: "#bbbbbb", strokeWidth: 0.5 }); c.deck.warnings.set("image-skipped", (c.deck.warnings.get("image-skipped") ?? 0) + 1); }
  // Embedded video/audio: a:videoFile/a:audioFile (link) or p14:media (embed) → bytes for the UI's player
  const nvPr = path(pic, "nvPicPr", "nvPr");
  const mref = kid(nvPr, "videoFile") ?? kid(nvPr, "audioFile") ?? findDesc(kid(nvPr, "extLst"), (x) => x.name === "media");
  const mrel = rel(c, attr(mref, "r:embed") ?? attr(mref, "embed") ?? attr(mref, "r:link") ?? attr(mref, "link"));
  const mm = mrel && !mrel.external ? mediaMime(mrel.target) : undefined;
  // Media bytes are handed to the UI only within the media size limit
  if (mrel && mm) {
    const mb = c.deck.pkg.bytes(mrel.target);
    if (mb && mb.length <= c.maxMediaBytes) c.out.media.push({ id: `${c.slideIndex}:${shapeId}`, kind: mm.kind, mime: mm.mime, rect, bytes: mb });
  }
  const link = linkFrom(c, kid(cNvPr, "hlinkClick"), rect);
  if (link) c.out.links.push(link);
  const name = attr(cNvPr, "name");
  place(c, { shapeId, rect, ...(link ? { link } : {}), ...(name ? { name } : {}) });
  c.shape = undefined;
}

/**
 * SmartArt: the drawing PowerPoint saves next to the diagram data (`dsp:drawing`, relationship type
 * diagramDrawing). Its shapes are positioned relative to the frame. Engine: $DECKCRAFT pptx diagram fallback.
 */
function smartArtTree(c: Ctx, data: XNode | undefined): { part: string; tree: XNode } | undefined {
  // Only frames whose graphic data is a diagram (dgm:relIds) have a SmartArt drawing
  const ids = kid(data, "relIds");
  if (!ids) return undefined;
  // The data part names its drawing (dataModelExt relId, a relationship of the slide); else the slide's only drawing
  const dm = rel(c, attr(ids, "r:dm") ?? attr(ids, "dm"));
  const dataX = dm && !dm.external ? c.deck.pkg.xml(dm.target) : undefined;
  const extId = attr(findDesc(dataX, (x) => x.name === "dataModelExt"), "relId");
  const byId = extId ? rel(c, extId) : undefined;
  const drawing = byId ?? c.deck.pkg.rels(c.part).find((r) => r.type.endsWith("diagramDrawing") && !r.external);
  // Linked (external) drawings are never fetched
  if (!drawing || drawing.external) return undefined;
  const tree = kid(c.deck.pkg.xml(drawing.target), "spTree");
  return tree ? { part: drawing.target, tree } : undefined;
}

/** Graphic frame: table, chart (rendered from its part), or a labelled placeholder for other objects. */
function drawFrame(c: Ctx, gf: XNode, g: GroupMap): void {
  // Frame position, mapped through any enclosing group
  const xf0 = readXfrm(kid(gf, "xfrm"));
  if (!xf0) return;
  const xf = mapXf(xf0, g);
  const rect = { x: xf.x, y: xf.y, w: xf.w, h: xf.h };
  // The frame is a hit-test target even when its content is a placeholder box
  const shapeId = numAttr(path(gf, "nvGraphicFramePr", "cNvPr"), "id") ?? 0, name = attr(path(gf, "nvGraphicFramePr", "cNvPr"), "name");
  c.shape = shapeId;
  place(c, { shapeId, rect, ...(name ? { name } : {}) });
  // Graphic data decides: table, chart, or anything else
  const data = path(gf, "graphic", "graphicData");
  const tbl = kid(data, "tbl");
  const chartRef = kid(data, "chart");
  try {
    if (tbl) { drawTable(c, tbl, xf, xf0); return; }
    if (chartRef) {
      // Charts use the shared chart renderer (same primitives as sheet charts), offset into the frame
      const r = rel(c, attr(chartRef, "r:id") ?? attr(chartRef, "id"));
      const cx = r && !r.external ? c.deck.pkg.xml(r.target) : undefined;
      if (cx && rect.w > 4 && rect.h > 4) {
        for (const it of chartDrawing(cx, rect.w, rect.h).drawing.items) emit(c, offsetItem(it, rect.x, rect.y));
        return;
      }
    }
    // SmartArt: draw its saved drawing inside the frame, owned by the frame (one hit area, one animation target)
    const sa = smartArtTree(c, data);
    if (sa && c.owner === undefined) {
      const part = c.part;
      c.part = sa.part; c.owner = shapeId;
      try { drawTree(c, sa.tree, { ox: xf.x, oy: xf.y, sx: g.sx, sy: g.sy }, 1); } finally { c.part = part; c.owner = undefined; }
      return;
    }
    // SmartArt, OLE objects and others: a labelled box so nothing silently disappears
    emit(c, { type: "rect", ...rect, fill: "#f3f3f3", stroke: "#bbbbbb", strokeWidth: 0.75 });
    const f: FontSpec = { family: c.theme.minor, size: 12, bold: false, italic: true };
    const label = "Object not shown";
    emit(c, { type: "text", x: rect.x + rect.w / 2, y: rect.y + rect.h / 2, text: label, font: f, color: "#666666", width: c.fonts.measure(label, f), anchor: "middle" });
    c.deck.warnings.set("object-not-drawn", (c.deck.warnings.get("object-not-drawn") ?? 0) + 1);
  } finally {
    c.shape = undefined;
  }
}

/** A table with explicit cell fills or an approximated table style (accent header, banded rows). */
function drawTable(c: Ctx, tbl: XNode, xf: Xf, xf0: Xf): void {
  // Column widths scaled from the stored frame size to the placed size
  const grid = kids(kid(tbl, "tblGrid"), "gridCol").map((q) => ((numAttr(q, "w") ?? 0) / EMU_PER_PT) * (xf.w / Math.max(1, xf0.w)));
  const pr = kid(tbl, "tblPr");
  const firstRow = attr(pr, "firstRow") === "1", band = attr(pr, "bandRow") === "1";
  const accent = c.theme.colors.accent1 ?? "#4472c4";
  let y = xf.y;
  // Rows stack downward; each cell gets its fill, border and text
  kids(tbl, "tr").forEach((tr, ri) => {
    const h = ((numAttr(tr, "h") ?? 370840) / EMU_PER_PT) * (xf.h / Math.max(1, xf0.h));
    let x = xf.x, col = 0;
    for (const tc of kids(tr, "tc")) {
      const span = numAttr(tc, "gridSpan") ?? 1;
      // Cells swallowed by a merge draw nothing
      if (attr(tc, "hMerge") === "1" || attr(tc, "vMerge") === "1") { col += 1; x += grid[col - 1] ?? 0; continue; }
      const w = grid.slice(col, col + span).reduce((a, b) => a + b, 0);
      col += span;
      // Explicit cell fill wins; otherwise approximate the table style (accent header, banded rows)
      const explicit = fillOf(kid(tc, "tcPr"), c.theme);
      const styleFill = attr(pr, "tableStyleId") || firstRow ? (firstRow && ri === 0 ? accent : band ? mix(accent, "#ffffff", ri % 2 ? 0.8 : 0.9) : undefined) : undefined;
      const fill = explicit?.kind === "none" ? undefined : paintOf(explicit) ?? styleFill;
      emit(c, { type: "rect", x, y, w, h, ...(fill ? { fill } : {}), stroke: "#999999", strokeWidth: 0.5 });
      const tx = kid(tc, "txBody");
      // Header-row text defaults to bold white on the accent colour
      if (tx) drawText(c, tx, undefined, { x, y, w, h }, true, firstRow && ri === 0 && !explicit ? { bold: true, color: "#ffffff", size: 14 } : { size: 14 });
      x += w;
    }
    y += h;
  });
}

/** Walks a shape tree in z-order (document order). */
function drawTree(c: Ctx, tree: XNode | undefined, g: GroupMap, depth = 0): void {
  // Depth guard for hostile nesting of groups
  if (depth > 32) return;
  // Z-order is document order: later shapes draw on top
  for (const n of kids(tree)) {
    switch (n.name) {
      // Word's wps:wsp is a shape and its wpg:wgp / wpg:grpSp are groups; local names are all the reader sees
      case "sp": case "wsp": case "cxnSp": drawShape(c, n, g); break;
      case "pic": drawPic(c, n, g); break;
      case "graphicFrame": drawFrame(c, n, g); break;
      case "grpSp": case "wgp": {
        // Groups map child coordinates (child space → slide space): scale = ext/chExt, offset aligns the origins
        const xp = kid(kid(n, "grpSpPr"), "xfrm");
        const off = kid(xp, "off"), ext = kid(xp, "ext"), cho = kid(xp, "chOff"), che = kid(xp, "chExt");
        if (!off || !ext || !cho || !che) { drawTree(c, n, g, depth + 1); break; }
        const cw = numAttr(che, "cx") || 1, ch = numAttr(che, "cy") || 1;
        const kx = (numAttr(ext, "cx") ?? cw) / cw, ky = (numAttr(ext, "cy") ?? ch) / ch;
        drawTree(c, n, {
          sx: kx * g.sx, sy: ky * g.sy,
          ox: g.ox + ((numAttr(off, "x") ?? 0) / EMU_PER_PT - ((numAttr(cho, "x") ?? 0) / EMU_PER_PT) * kx) * g.sx,
          oy: g.oy + ((numAttr(off, "y") ?? 0) / EMU_PER_PT - ((numAttr(cho, "y") ?? 0) / EMU_PER_PT) * ky) * g.sy,
        }, depth + 1);
        break;
      }
      // Markup compatibility: use the first choice we understand
      case "AlternateContent": drawTree(c, kid(n, "Choice") ?? n, g, depth + 1); break;
      default: break;
    }
  }
}

/** Slide background: explicit fill, else a background style reference. */
function background(node: XNode | undefined, t: Theme): string | undefined {
  // Background: explicit fill (gradients use their first stop), else a background style reference
  const bg = path(node, "cSld", "bg");
  if (!bg) return undefined;
  const f = fillOf(kid(bg, "bgPr"), t);
  if (f?.kind === "solid") return f.color;
  if (f?.kind === "gradient") return f.gradient.stops[0]?.color;
  // Style reference: the theme background colour given with the reference
  const ref = kid(bg, "bgRef");
  return ref ? colorOf(ref, t) : undefined;
}

/**
 * Draws a DrawingML shape tree (a SmartArt drawing part) into a w × h box at the origin, outside any slide.
 * Used by Word documents, whose SmartArt is stored the same way. Rels of `part` resolve pictures inside it.
 */
export function drawDiagram(pkg: OpcPackage, part: string, tree: XNode, theme: Theme, fonts: TextMetrics): { items: SceneItem[]; runs: TextRun[] } {
  // Only the drawing's own shapes are drawn, in the box's own space
  const c = detachedContext(pkg, part, theme, fonts);
  drawTree(c, tree, { ox: 0, oy: 0, sx: 1, sy: 1 }, 1);
  return { items: c.items, runs: c.out.runs };
}

/** A deck-shaped context with no slides, masters or layouts, for drawings that live outside a slide. */
function detachedContext(pkg: OpcPackage, part: string, theme: Theme, fonts: TextMetrics): Ctx {
  // An empty deck: shapes outside a slide need only the package (relationships of pictures), never slides or masters
  const deck: Deck = { pkg, size: { w: 0, h: 0 }, slides: [], warnings: new Map(), sections: [], fonts: new Set(), customShows: new Map(), embeddedFonts: [] };
  const items: SceneItem[] = [];
  const out: SlideRender = { scene: { width: 0, height: 0, items }, links: [], runs: [], shapes: [], media: [] };
  return { out, items, theme, slideIndex: 0, part, layoutPh: [], masterPh: [], masterStyles: undefined, deck, fonts, maxMediaBytes: 0, shape: undefined };
}

/** The transform of a drawing's root: child-space units → points (scale) and the point the child-space origin lands on. */
export interface ShapeRoot { readonly ox: number; readonly oy: number; readonly sx: number; readonly sy: number }

/**
 * Draws a Word shape tree (a `wpg:wgp` group, a lone `wps:wsp` or a drawing canvas) into its frame at the origin.
 * `root` maps the group's child space into the frame; `hostText` lays the text boxes out. Same drawing code as slides
 * and SmartArt. Engine: $WORDCRAFT render of InlineObject::Group / Shape (reduced: no 3-D, no shape-level hyperlinks).
 */
export function drawShapeTree(pkg: OpcPackage, part: string, tree: XNode, root: ShapeRoot, theme: Theme, fonts: TextMetrics, hostText: ShapeTextHook): { items: SceneItem[]; runs: TextRun[]; links: LinkRegion[] } {
  // 1. A context outside any slide whose text goes to the host
  const c = detachedContext(pkg, part, theme, fonts);
  c.hostText = hostText;
  // 2. Children are drawn in document order through the root transform (depth 1: the tree itself is level 0)
  drawTree(c, tree, { ox: root.ox, oy: root.oy, sx: root.sx, sy: root.sy }, 1);
  return { items: c.items, runs: c.out.runs, links: c.out.links };
}

/** The shape tree of a drawing part, if the part is a SmartArt drawing (`dsp:drawing`). */
export function diagramTree(pkg: OpcPackage, part: string): XNode | undefined {
  return kid(pkg.xml(part), "spTree");
}

/** Renders one slide to a scene plus links, text runs, shapes and media. */
export function renderSlide(deck: Deck, index: number, fonts: FontDb, maxMediaBytes: number): SlideRender {
  const def = deck.slides[index]!;
  const pkg = deck.pkg;
  const slideX = pkg.xml(def.part);
  const layoutX = def.layout ? pkg.xml(def.layout) : undefined;
  const masterX = def.master ? pkg.xml(def.master) : undefined;
  // The master's theme gives colours and fonts; a layout may remap colours
  const themeRel = def.master ? pkg.rels(def.master).find((r) => r.type === "theme") : undefined;
  const theme = parseTheme(themeRel ? pkg.xml(themeRel.target) : undefined, kid(masterX, "clrMap"));
  const override = kid(kid(layoutX, "clrMapOvr"), "overrideClrMapping");
  if (override) for (const [k, v] of Object.entries(override.attrs)) theme.clrMap[k] = v;
  // Placeholders of layout and master are templates for inheritance, never drawn themselves
  const phOnly = (tree: XNode | undefined): XNode[] => allDesc(tree, (s) => (s.name === "sp" || s.name === "pic") && !!phOf(s), 500);
  const items: SceneItem[] = [];
  const out: SlideRender = { scene: { width: deck.size.w, height: deck.size.h, items, background: background(slideX, theme) ?? background(layoutX, theme) ?? background(masterX, theme) ?? "#ffffff" }, links: [], runs: [], shapes: [], media: [], theme };
  const c: Ctx = { out, items, theme, slideIndex: index, part: def.part, layoutPh: phOnly(path(layoutX, "cSld", "spTree")), masterPh: phOnly(path(masterX, "cSld", "spTree")), masterStyles: kid(masterX, "txStyles"), deck, fonts, maxMediaBytes, shape: undefined };
  const ident: GroupMap = { ox: 0, oy: 0, sx: 1, sy: 1 };
  // Master and layout decorations (logos, bars) go underneath; they are not interactive
  const decor = (x: XNode | undefined, part: string): void => {
    const shapes = kids(path(x, "cSld", "spTree")).filter((s) => !((s.name === "sp" || s.name === "pic") && phOf(s)));
    c.part = part;
    drawTree(c, { name: "spTree", attrs: {}, children: shapes }, ident);
  };
  const showMaster = attr(slideX, "showMasterSp") !== "0" && attr(layoutX, "showMasterSp") !== "0";
  if (showMaster && def.master) decor(masterX, def.master);
  if (def.layout && attr(slideX, "showMasterSp") !== "0") decor(layoutX, def.layout);
  out.shapes.length = 0; out.links.length = 0; out.runs.length = 0; out.media.length = 0;
  // Decorations are not the slide's shapes: they lose their ids (so animations of a slide shape with the same id do
  // not move them) and the slide's own items start after them
  for (let i = 0; i < items.length; i++) { const { shape: _s, ...rest } = items[i]!; items[i] = rest; }
  out.firstShapeItem = items.length;
  // The slide's own shapes on top
  c.part = def.part;
  drawTree(c, path(slideX, "cSld", "spTree"), ident);
  return out;
}
