// DOCX reader: document.xml + styles + numbering + relationships -> WordModel.

import { corrupt, type OpenLimits } from "@viewdocs/core";
import { OpcPackage, mimeForPart } from "../opc.js";
import { attr, kid, kids, numAttr, onOff, path, textOf, type XNode } from "../xml.js";
import { emuToPt, hex6, twipToPt } from "../util.js";
import type { Block, Inline, Para, ParaProps, RunStyle, SectionProps, Table, TableCell, WordModel } from "./model.js";

const MAX_IMAGE_BYTES = 32 * 1024 * 1024;

interface StyleDef { id: string; name: string; type: string; basedOn?: string; pPr?: XNode; rPr?: XNode; tblPr?: XNode; isDefault: boolean }

function descendant(n: XNode | undefined, name: string): XNode | undefined {
  if (!n) return undefined;
  const stack: XNode[] = [n];
  while (stack.length) {
    const c = stack.pop()!;
    if (c.name === name) return c;
    for (let i = c.children.length - 1; i >= 0; i--) { const k = c.children[i]!; if (typeof k !== "string") stack.push(k); }
  }
  return undefined;
}

const HIGHLIGHT: Record<string, string> = {
  yellow: "#ffff00", green: "#00ff00", cyan: "#00ffff", magenta: "#ff00ff", blue: "#0000ff", red: "#ff0000",
  darkBlue: "#000080", darkCyan: "#008080", darkGreen: "#008000", darkMagenta: "#800080", darkRed: "#800000",
  darkYellow: "#808000", darkGray: "#808080", lightGray: "#c0c0c0", black: "#000000", white: "#ffffff",
};

class Ctx {
  styles = new Map<string, StyleDef>();
  defaultPara?: StyleDef;
  docRPr?: XNode;
  docPPr?: XNode;
  nums = new Map<string, { abstractId: string; overrides: Map<number, number> }>();
  abstracts = new Map<string, Map<number, { fmt: string; text: string; start: number; left?: number; hanging?: number }>>();
  counters = new Map<string, number[]>();
  fonts = new Set<string>();
  warnings: string[] = [];
  skippedImages = 0;
  constructor(readonly pkg: OpcPackage, readonly part: string, readonly limits: OpenLimits) {}
}

function loadStyles(ctx: Ctx, x: XNode | undefined): void {
  if (!x) return;
  ctx.docRPr = path(x, "docDefaults", "rPrDefault", "rPr");
  ctx.docPPr = path(x, "docDefaults", "pPrDefault", "pPr");
  for (const s of kids(x, "style")) {
    const id = attr(s, "styleId");
    if (!id) continue;
    const def: StyleDef = {
      id, name: attr(kid(s, "name"), "val") ?? id, type: attr(s, "type") ?? "paragraph",
      basedOn: attr(kid(s, "basedOn"), "val"), pPr: kid(s, "pPr"), rPr: kid(s, "rPr"), tblPr: kid(s, "tblPr"),
      isDefault: attr(s, "default") === "1",
    };
    ctx.styles.set(id, def);
    if (def.isDefault && def.type === "paragraph") ctx.defaultPara = def;
  }
}

function chain(ctx: Ctx, id: string | undefined): StyleDef[] {
  const out: StyleDef[] = [];
  const seen = new Set<string>();
  while (id && !seen.has(id)) {
    seen.add(id);
    const s = ctx.styles.get(id);
    if (!s) break;
    out.unshift(s);
    id = s.basedOn;
  }
  return out;
}

function baseRun(): RunStyle {
  return { font: "Calibri", size: 11, bold: false, italic: false, underline: false, strike: false, caps: false };
}

function applyRPr(ctx: Ctx, s: RunStyle, rPr: XNode | undefined): void {
  if (!rPr) return;
  const rf = kid(rPr, "rFonts");
  if (rf) {
    const f = attr(rf, "ascii") ?? attr(rf, "hAnsi") ?? attr(rf, "eastAsia");
    if (f) s.font = f;
    else if (attr(rf, "asciiTheme")) s.font = attr(rf, "asciiTheme")!.startsWith("major") ? "Calibri Light" : "Calibri";
    ctx.fonts.add(s.font);
  }
  const sz = numAttr(kid(rPr, "sz"), "val");
  if (sz !== undefined && sz > 0) s.size = sz / 2;
  const b = onOff(kid(rPr, "b")); if (b !== undefined) s.bold = b;
  const i = onOff(kid(rPr, "i")); if (i !== undefined) s.italic = i;
  const st = onOff(kid(rPr, "strike")); if (st !== undefined) s.strike = st;
  const caps = onOff(kid(rPr, "caps")) ?? onOff(kid(rPr, "smallCaps")); if (caps !== undefined) s.caps = caps;
  const u = kid(rPr, "u"); if (u) s.underline = attr(u, "val") !== "none";
  const col = kid(rPr, "color"); if (col) { const v = attr(col, "val"); s.color = v === "auto" ? undefined : hex6(v) ?? s.color; }
  const hl = attr(kid(rPr, "highlight"), "val"); if (hl) s.highlight = HIGHLIGHT[hl];
  const shd = kid(rPr, "shd"); if (shd && hex6(attr(shd, "fill"))) s.highlight = hex6(attr(shd, "fill"));
  const va = attr(kid(rPr, "vertAlign"), "val"); if (va) s.vert = va === "superscript" ? "sup" : va === "subscript" ? "sub" : undefined;
}

function baseParaProps(): ParaProps {
  return { align: "left", left: 0, right: 0, firstLine: 0, before: 0, after: 0, lineMul: 1, keepNext: false, pageBreakBefore: false, tabs: [] };
}

function applyPPr(p: ParaProps, pPr: XNode | undefined): void {
  if (!pPr) return;
  const jc = attr(kid(pPr, "jc"), "val");
  if (jc) p.align = jc === "center" ? "center" : jc === "right" || jc === "end" ? "right" : jc === "both" || jc === "distribute" ? "justify" : "left";
  const ind = kid(pPr, "ind");
  if (ind) {
    const l = numAttr(ind, "left") ?? numAttr(ind, "start"), r = numAttr(ind, "right") ?? numAttr(ind, "end");
    if (l !== undefined) p.left = twipToPt(l);
    if (r !== undefined) p.right = twipToPt(r);
    const fl = numAttr(ind, "firstLine"), hg = numAttr(ind, "hanging");
    if (hg !== undefined) p.firstLine = -twipToPt(hg); else if (fl !== undefined) p.firstLine = twipToPt(fl);
  }
  const sp = kid(pPr, "spacing");
  if (sp) {
    const b = numAttr(sp, "before"), a = numAttr(sp, "after"), line = numAttr(sp, "line"), rule = attr(sp, "lineRule");
    if (b !== undefined) p.before = twipToPt(b);
    if (a !== undefined) p.after = twipToPt(a);
    if (line !== undefined) {
      p.lineExact = p.lineAtLeast = undefined;
      if (rule === "exact") p.lineExact = twipToPt(line);
      else if (rule === "atLeast") p.lineAtLeast = twipToPt(line);
      else p.lineMul = line / 240;
    }
  }
  const kn = onOff(kid(pPr, "keepNext")); if (kn !== undefined) p.keepNext = kn;
  const pb = onOff(kid(pPr, "pageBreakBefore")); if (pb !== undefined) p.pageBreakBefore = pb;
  const shd = kid(pPr, "shd"); if (shd) p.shade = hex6(attr(shd, "fill")) ?? p.shade;
  const tabs = kid(pPr, "tabs");
  if (tabs) p.tabs = kids(tabs, "tab").filter((t) => attr(t, "val") !== "clear").map((t) => twipToPt(numAttr(t, "pos") ?? 0)).sort((a, b) => a - b);
}

function loadNumbering(ctx: Ctx, x: XNode | undefined): void {
  if (!x) return;
  for (const a of kids(x, "abstractNum")) {
    const id = attr(a, "abstractNumId");
    if (!id) continue;
    const lv = new Map<number, { fmt: string; text: string; start: number; left?: number; hanging?: number }>();
    for (const l of kids(a, "lvl")) {
      const ind = path(l, "pPr", "ind");
      lv.set(numAttr(l, "ilvl") ?? 0, {
        fmt: attr(kid(l, "numFmt"), "val") ?? "decimal", text: attr(kid(l, "lvlText"), "val") ?? "",
        start: numAttr(kid(l, "start"), "val") ?? 1,
        left: numAttr(ind, "left") !== undefined ? twipToPt(numAttr(ind, "left")!) : undefined,
        hanging: numAttr(ind, "hanging") !== undefined ? twipToPt(numAttr(ind, "hanging")!) : undefined,
      });
    }
    ctx.abstracts.set(id, lv);
  }
  for (const n of kids(x, "num")) {
    const id = attr(n, "numId"), abs = attr(kid(n, "abstractNumId"), "val");
    if (!id || !abs) continue;
    const overrides = new Map<number, number>();
    for (const o of kids(n, "lvlOverride")) {
      const s = numAttr(kid(o, "startOverride"), "val");
      if (s !== undefined) overrides.set(numAttr(o, "ilvl") ?? 0, s);
    }
    ctx.nums.set(id, { abstractId: abs, overrides });
  }
}

const roman = (n: number, lower: boolean): string => {
  const t: [number, string][] = [[1000, "M"], [900, "CM"], [500, "D"], [400, "CD"], [100, "C"], [90, "XC"], [50, "L"], [40, "XL"], [10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"]];
  let out = "";
  for (const [v, s] of t) while (n >= v) { out += s; n -= v; }
  return lower ? out.toLowerCase() : out;
};
const letters = (n: number, lower: boolean): string => {
  let s = "";
  for (let k = n; k > 0; k = Math.floor((k - 1) / 26)) s = String.fromCharCode(65 + ((k - 1) % 26)) + s;
  return lower ? s.toLowerCase() : s;
};
function formatNum(n: number, fmt: string): string {
  switch (fmt) {
    case "lowerLetter": return letters(n, true);
    case "upperLetter": return letters(n, false);
    case "lowerRoman": return roman(n, true);
    case "upperRoman": return roman(n, false);
    case "decimalZero": return String(n).padStart(2, "0");
    case "none": return "";
    default: return String(n);
  }
}

function numberLabel(ctx: Ctx, numId: string, ilvl: number): { label: string; left?: number; hanging?: number } | undefined {
  if (numId === "0") return undefined;
  const num = ctx.nums.get(numId);
  const levels = num && ctx.abstracts.get(num.abstractId);
  const lvl = levels?.get(ilvl);
  if (!num || !levels || !lvl) return undefined;
  if (lvl.fmt === "bullet") {
    const t = lvl.text;
    const ch = t === "" || /[-]/.test(t) ? "•" : t === "o" ? "◦" : t === "§" ? "▪" : t;
    return { label: ch, left: lvl.left, hanging: lvl.hanging };
  }
  let c = ctx.counters.get(numId);
  if (!c) { c = []; ctx.counters.set(numId, c); }
  c[ilvl] = (c[ilvl] ?? (num.overrides.get(ilvl) ?? lvl.start) - 1) + 1;
  c.length = ilvl + 1;
  const label = lvl.text.replace(/%(\d)/g, (_m, d: string) => {
    const li = Number(d) - 1;
    const l = levels.get(li);
    return formatNum(c![li] ?? l?.start ?? 1, l?.fmt ?? "decimal");
  });
  return { label, left: lvl.left, hanging: lvl.hanging };
}

function loadImage(ctx: Ctx, drawing: XNode): Inline | undefined {
  const blip = descendant(drawing, "blip");
  const rid = attr(blip, "embed");
  const ext = descendant(drawing, "extent");
  if (!rid || !ext) return undefined;
  const rel = ctx.pkg.relById(ctx.part, rid);
  const w = emuToPt(numAttr(ext, "cx") ?? 0), h = emuToPt(numAttr(ext, "cy") ?? 0);
  if (!rel || rel.external || w <= 0 || h <= 0) return undefined;
  const mime = mimeForPart(rel.target);
  const bytes = mime ? ctx.pkg.bytes(rel.target) : undefined;
  if (!mime || !bytes || bytes.length > MAX_IMAGE_BYTES) { ctx.skippedImages++; return undefined; }
  return { t: "image", w, h, mime, bytes };
}

interface ParaCtx { links: Map<string, string>; }

function runsOf(ctx: Ctx, n: XNode, style: RunStyle, link: string | undefined, out: Inline[], marks: string[]): void {
  for (const c of kids(n)) {
    switch (c.name) {
      case "r": {
        const st: RunStyle = { ...style };
        const rs = attr(path(c, "rPr", "rStyle"), "val");
        if (rs) for (const d of chain(ctx, rs)) applyRPr(ctx, st, d.rPr);
        applyRPr(ctx, st, kid(c, "rPr"));
        for (const k of kids(c)) {
          if (k.name === "t") out.push({ t: "text", text: textOf(k), style: st, link });
          else if (k.name === "tab") out.push({ t: "tab", style: st });
          else if (k.name === "br" || k.name === "cr") {
            const ty = attr(k, "type");
            out.push({ t: "br", kind: ty === "page" ? "page" : ty === "column" ? "column" : "line", style: st });
          }
          else if (k.name === "noBreakHyphen") out.push({ t: "text", text: "‑", style: st, link });
          else if (k.name === "sym") { const ch = attr(k, "char"); if (ch) out.push({ t: "text", text: "•", style: st, link }); }
          else if (k.name === "drawing") {
            const img = loadImage(ctx, k);
            if (img) out.push(link && img.t === "image" ? { ...img, link } : img);
          }
        }
        break;
      }
      case "hyperlink": {
        const rel = ctx.pkg.relById(ctx.part, attr(c, "r:id") ?? attr(c, "id"));
        const target = rel?.external ? rel.target : attr(c, "anchor") ? `#${attr(c, "anchor")}` : undefined;
        runsOf(ctx, c, style, target ?? link, out, marks);
        break;
      }
      case "ins": case "smartTag": case "fldSimple": case "sdt": case "sdtContent": case "customXml":
        runsOf(ctx, c, style, link, out, marks);
        break;
      case "bookmarkStart": { const nm = attr(c, "name"); if (nm) marks.push(nm); break; }
      default: break; // del, proofErr, commentRangeStart and friends carry no visible content
    }
  }
}

function parseSectPr(s: XNode | undefined, fallback?: SectionProps): SectionProps {
  const base: SectionProps = fallback ?? { w: 612, h: 792, top: 72, bottom: 72, left: 72, right: 72, continuous: false };
  if (!s) return base;
  const sz = kid(s, "pgSz"), mar = kid(s, "pgMar");
  let w = numAttr(sz, "w") !== undefined ? twipToPt(numAttr(sz, "w")!) : base.w;
  let h = numAttr(sz, "h") !== undefined ? twipToPt(numAttr(sz, "h")!) : base.h;
  if (attr(sz, "orient") === "landscape" && w < h) [w, h] = [h, w];
  const m = (k: string, d: number) => (numAttr(mar, k) !== undefined ? twipToPt(numAttr(mar, k)!) : d);
  const out = { w, h, top: m("top", base.top), bottom: m("bottom", base.bottom), left: m("left", base.left), right: m("right", base.right), continuous: attr(kid(s, "type"), "val") === "continuous" };
  // Guard against margins that leave no content area.
  if (out.w - out.left - out.right < 36 || out.h - out.top - out.bottom < 36 || out.w < 72 || out.h < 72 || out.w > 14400 || out.h > 14400) return base;
  return out;
}

function tableBorders(ctx: Ctx, tblPr: XNode | undefined): boolean {
  const has = (b: XNode | undefined) => !!b && kids(b).some((e) => !["nil", "none"].includes(attr(e, "val") ?? "none"));
  let on = false;
  const styleId = attr(kid(tblPr, "tblStyle"), "val");
  if (styleId) for (const d of chain(ctx, styleId)) if (d.tblPr && kid(d.tblPr, "tblBorders")) on = has(kid(d.tblPr, "tblBorders"));
  if (kid(tblPr, "tblBorders")) on = has(kid(tblPr, "tblBorders"));
  return on;
}

function parseBlocks(ctx: Ctx, parent: XNode, out: Block[], depth: number): void {
  for (const n of kids(parent)) {
    if (n.name === "p") out.push(parsePara(ctx, n));
    else if (n.name === "tbl" && depth < 8) out.push(parseTable(ctx, n, depth));
    else if (n.name === "sdt" || n.name === "sdtContent" || n.name === "ins" || n.name === "customXml") parseBlocks(ctx, n, out, depth);
  }
}

function parsePara(ctx: Ctx, p: XNode): Para {
  const pPr = kid(p, "pPr");
  const props = baseParaProps();
  const rs = baseRun();
  applyPPr(props, ctx.docPPr);
  applyRPr(ctx, rs, ctx.docRPr);
  const styleId = attr(kid(pPr, "pStyle"), "val") ?? ctx.defaultPara?.id;
  const styleChain = chain(ctx, styleId);
  let numFromStyle: XNode | undefined;
  for (const d of styleChain) { applyPPr(props, d.pPr); applyRPr(ctx, rs, d.rPr); const nm = kid(d.pPr, "numPr"); if (nm) numFromStyle = nm; }
  applyPPr(props, pPr);

  const name = (styleChain[styleChain.length - 1]?.name ?? "").toLowerCase();
  const hm = /^heading\s*(\d)$/.exec(name);
  const ol = numAttr(path(pPr, "outlineLvl"), "val") ?? numAttr(path(styleChain[styleChain.length - 1]?.pPr, "outlineLvl"), "val");
  if (hm) props.heading = Number(hm[1]);
  else if (name === "title") props.heading = 1;
  else if (ol !== undefined && ol < 9) props.heading = ol + 1;

  const numPr = kid(pPr, "numPr") ?? numFromStyle;
  if (numPr) {
    const nl = numberLabel(ctx, attr(kid(numPr, "numId"), "val") ?? "0", numAttr(kid(numPr, "ilvl"), "val") ?? 0);
    if (nl) {
      props.label = nl.label;
      if (nl.left !== undefined && numAttr(path(pPr, "ind"), "left") === undefined) props.left = nl.left;
      if (nl.hanging !== undefined && numAttr(path(pPr, "ind"), "hanging") === undefined) props.firstLine = -nl.hanging;
    }
  }

  const inlines: Inline[] = [];
  const bookmarks: string[] = [];
  runsOf(ctx, p, rs, undefined, inlines, bookmarks);
  const para: Para = { t: "p", props, inlines, bookmarks };
  const sect = kid(pPr, "sectPr");
  if (sect) para.sectionEnd = parseSectPr(sect);
  return para;
}

function parseTable(ctx: Ctx, t: XNode, depth: number): Table {
  const tblPr = kid(t, "tblPr");
  const grid = kids(kid(t, "tblGrid"), "gridCol").map((g) => twipToPt(numAttr(g, "w") ?? 0));
  const borders = tableBorders(ctx, tblPr);
  const rows = kids(t, "tr").map((tr) => ({
    cells: kids(tr, "tc").map((tc): TableCell => {
      const pr = kid(tc, "tcPr");
      const vm = kid(pr, "vMerge");
      const blocks: Block[] = [];
      parseBlocks(ctx, tc, blocks, depth + 1);
      const tcb = kid(pr, "tcBorders");
      return {
        span: Math.max(1, numAttr(kid(pr, "gridSpan"), "val") ?? 1),
        vmerge: vm ? (attr(vm, "val") === "restart" ? "restart" : "cont") : undefined,
        shade: hex6(attr(kid(pr, "shd"), "fill")),
        blocks, borders: borders || (!!tcb && kids(tcb).some((e) => !["nil", "none"].includes(attr(e, "val") ?? "none"))),
      };
    }),
  }));
  if (grid.length === 0) {
    const n = Math.max(1, ...rows.map((r) => r.cells.reduce((a, c) => a + c.span, 0)));
    for (let i = 0; i < n; i++) grid.push(72);
  }
  return { t: "tbl", grid, rows, borders };
}

export function readDocx(pkg: OpcPackage, limits: OpenLimits): WordModel {
  const declared = pkg.relsOfType("", "officeDocument")[0]?.target;
  const root = declared && pkg.has(declared) ? declared : "word/document.xml";
  const doc = pkg.xml(root);
  const body = kid(doc, "body");
  if (!doc || !body) throw corrupt("missing word/document.xml");
  const ctx = new Ctx(pkg, root, limits);
  const rel = (t: string) => pkg.relsOfType(root, t)[0]?.target;
  loadStyles(ctx, pkg.xml(rel("styles") ?? "word/styles.xml"));
  loadNumbering(ctx, pkg.xml(rel("numbering") ?? "word/numbering.xml"));

  const blocks: Block[] = [];
  parseBlocks(ctx, body, blocks, 0);
  const finalSection = parseSectPr(kid(body, "sectPr"));
  if (ctx.skippedImages) ctx.warnings.push(`${ctx.skippedImages} image(s) could not be shown (unsupported or oversized).`);
  const core = pkg.xml("docProps/core.xml");
  return {
    blocks, finalSection, warnings: ctx.warnings, fonts: ctx.fonts,
    title: textOf(kid(core, "title")) || undefined, author: textOf(kid(core, "creator")) || undefined,
  };
}
